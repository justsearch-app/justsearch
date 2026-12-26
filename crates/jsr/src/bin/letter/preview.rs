//! Isolated, bounded rendering from exactly the bytes behind a stored result.
//! Only a handful of visible pages are pending; a new request replaces the
//! pending queue instead of deepening it. No disk cache, no document scripting.
mod paper;
mod small;

use crate::{
    desk::post,
    identity::{Item, Result},
    original::checked,
    search::Rack,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use jsr_pictures::reduce;
use jsr_scans::{
    Bounds,
    drawing::{Drawing, Pixels, Refused},
};
use jsr_sys::window::{self, Port};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    thread,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub ticket: String,
    pub page: u32,
    pub small: small::Size,
}
struct Draw {
    job: Job,
    id: u32,
    item: Result<Item>,
}

#[derive(Default)]
struct Queue {
    latest: AtomicU32,
    pending: Mutex<VecDeque<Draw>>,
    changed: Condvar,
}
impl Queue {
    fn next(&self) -> Option<Draw> {
        let mut pending = self.pending.lock().ok()?;
        loop {
            if let Some(draw) = pending.pop_front() {
                return Some(draw);
            }
            pending = self.changed.wait(pending).ok()?;
        }
    }
}

#[derive(Clone)]
pub struct Preview(Arc<Queue>);
impl Preview {
    pub fn start(port: Port, programs: PathBuf) -> std::io::Result<Self> {
        let queue = Arc::new(Queue::default());
        // Results show many small pictures at once. Half the processors at most, so typing,
        // which drops them all, never waits for them.
        let workers = thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 3));
        for _ in 0..workers {
            let (next, port, programs) = (queue.clone(), port.clone(), programs.clone());
            thread::Builder::new()
                .name("letter-in-paper".into())
                .spawn(move || work(&next, &port, &programs))?;
        }
        Ok(Self(queue))
    }
    pub fn request(&self, id: u32, jobs: Vec<Job>, rack: &Rack) {
        if let Ok(mut pending) = self.0.pending.lock() {
            self.0.latest.store(id, Ordering::Release);
            pending.clear();
            pending.extend(jobs.into_iter().take(VISIBLE).map(|job| {
                let item = rack.find(&job.ticket);
                Draw { job, id, item }
            }));
            self.0.changed.notify_all()
        }
    }
}

/// As many as a very large window shows at once, and the one opened under its row.
const VISIBLE: usize = 64;

fn work(next: &Queue, port: &Port, programs: &Path) {
    while let Some(Draw { job, id, item }) = next.next() {
        let current = || next.latest.load(Ordering::Acquire) == id;
        if !current() {
            continue;
        }
        let mut why = None;
        let result = item
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|item| render(programs, item, &job, current, &mut why));
        if !current() {
            continue;
        }
        post(port, answer(id, &job, result, why))
    }
}

const UNAVAILABLE: &str = "No preview is available for this page.";
/// Something beside the file was in the way: a busy computer, or a file being written.
const PASSING: &str = "The preview couldn’t be made just now.";
pub(crate) const CHANGED: &str = "The file changed. Its preview is no longer available.";
const LIMIT: &str = "This document is too large to preview here.";
const NO_PHOTO_READER: &str = "JustSearch can’t show iPhone photos (HEIC) on this computer.";
const NO_VIDEO_READER: &str = "JustSearch can’t show this video on this computer.";
pub(crate) const UNSEEN: &str = "This video has only sound, no picture.";
pub(crate) const NOT_STARTED: &str = "The preview couldn’t start. The file itself may be fine.";

fn answer(id: u32, job: &Job, result: Result<Value>, why: Option<String>) -> Value {
    let mut answer =
        json!({"kind":"preview","id":id,"ticket":job.ticket,"page":job.page,"small":job.small});
    match result {
        Ok(image) => answer["image"] = image,
        Err(message) => {
            answer["error"] = json!(message);
            answer["state"] = json!(crate::original::state(&message));
            // Only what the file itself is the reason of stays so; the window asks again for the rest.
            answer["lost"] = match message.as_str() {
                UNAVAILABLE if why.is_none() => json!("broken"),
                PASSING if jsr_engine::plant("desktop-passing-blamed") => json!("broken"),
                LIMIT => json!("large"),
                NO_PHOTO_READER | NO_VIDEO_READER => json!("program"),
                UNSEEN if !jsr_engine::plant("desktop-sound-asked-again") => json!("sound"),
                _ => Value::Null,
            };
            answer["why"] = json!(why);
        }
    }
    answer
}

/// A sentence of its own for a photo no program here reads; otherwise the technical reason.
fn not_ready(refused: &Refused) -> std::result::Result<&'static str, &'static str> {
    match refused {
        Refused::NoReader(why) if why.starts_with(jsr_scans::film::NO_DECODER) => {
            Err(NO_VIDEO_READER)
        }
        Refused::NoReader(_) if !jsr_engine::plant("desktop-hides-missing-photo-reader") => {
            Err(NO_PHOTO_READER)
        }
        Refused::Timeout => Ok(LATE),
        _ => Ok("The reader stopped before it was ready."),
    }
}

/// Why a start that was only too slow failed.
pub(crate) const LATE: &str = "The reader was not ready in time.";

/// The reader protects itself before it decodes a byte, so a failed start is about this
/// computer and never about the file. `why` keeps the technical reason.
pub(crate) fn start(draw: &mut Drawing, why: &mut Option<String>) -> Result<()> {
    let reason = match draw.start(|_| {}) {
        Ok(Ok(())) => return Ok(()),
        Ok(Err(Refused::Changed)) => {
            return Err(CHANGED.into());
        }
        Ok(Err(refused)) => not_ready(&refused)?.into(),
        Err(e) => e.to_string(),
    };
    if jsr_engine::plant("desktop-hides-refused-reader") {
        return Err(UNAVAILABLE.into());
    }
    *why = Some(reason);
    Err(NOT_STARTED.into())
}

/// A video as large as it can be is not read again for each picture: its size and time answer.
pub(crate) fn unwritten(item: &Item, original: &window::Original) -> Result<()> {
    let file = original.reader().map_err(|_| PASSING)?;
    match &item.listed {
        Some((size, changed)) if jsr_api::opened_as_listed(&file, *size, changed) => Ok(()),
        _ => Err(CHANGED.into()),
    }
}

fn render(
    programs: &Path,
    item: &Item,
    job: &Job,
    current: impl Fn() -> bool,
    why: &mut Option<String>,
) -> Result<Value> {
    let verified = checked(programs, item)?;
    let film = verified.kind == jsr_engine::FILM;
    if !(matches!(verified.kind.as_str(), "pdf" | "picture") || film) || job.page == 0 {
        return Err(UNAVAILABLE.into());
    }
    let exe = crate::support::program(verified.mine.programs()).ok_or(crate::support::MISSING)?;
    let file_limit = 48 * 1024 * 1024;
    // The system's program reads a video where it lies; only one frame reaches the reader.
    if film {
        unwritten(item, &verified.original)?;
    } else if verified.original.length > file_limit {
        return Err(LIMIT.into());
    }
    let page = if film {
        item.film_page(job.page)
    } else {
        job.page
    };
    let pdf = verified.kind == "pdf";
    let mut color = None;
    let image = paper::page(pdf, |pixels, ms| {
        if !current() {
            return Err(UNAVAILABLE.into());
        }
        let mut input = verified.original.reader().map_err(|_| PASSING)?;
        // Each attempt uses the same opened, checked original. try_clone shares the cursor.
        std::io::Seek::rewind(&mut input).map_err(|_| PASSING)?;
        let bounds = Bounds {
            file_bytes: file_limit,
            chars: 1_000_000,
            memory_bytes: if pdf { 272 << 20 } else { 512 << 20 },
            ms,
            pixels,
        };
        let draw = Drawing::open(
            input,
            verified.fingerprint,
            &verified.kind,
            &[exe.as_os_str().to_owned(), "helper".into()],
            bounds,
            pixels,
        )
        .map_err(|_| PASSING)?
        .map_err(|e| match e {
            Refused::OverFileBytes => LIMIT,
            _ => PASSING,
        })?;
        let mut draw = draw.with_display_color();
        if !current() {
            return Err(UNAVAILABLE.into());
        }
        start(&mut draw, why)?;
        let frame = draw.frame(u64::from(page)).map_err(|_| PASSING)?;
        color = frame.rgb;
        Ok(frame.page)
    })?;
    if !current() {
        return Err(UNAVAILABLE.into());
    }
    let mut picture = small::picture(image, color, job.small, pdf)?;
    if let Some(limits) = &verified.limits {
        picture["limits"] = limits.clone();
    }
    verified.original.confirm().map_err(|_| PASSING)?;
    item.check(&verified.mine)?;
    Ok(picture)
}

/// A drawn page as large as a window shows it.
pub(crate) fn scale(p: Pixels, rgb: Option<Vec<u8>>) -> Result<Value> {
    let (w, h) = (p.width as usize, p.height as usize);
    let limit = 1500;
    let step = w.div_ceil(limit).max(h.div_ceil(limit * 3 / 2));
    reduced(&p.gray, rgb.as_deref(), [w, h], step)
}

/// A picture for the page, each `step` by `step` points of the drawing one point of it: in its
/// colours where it has any. Refused where the points are not as many as the size says.
fn reduced(gray: &[u8], rgb: Option<&[u8]>, [w, h]: [usize; 2], step: usize) -> Result<Value> {
    let whole = w.checked_mul(h).filter(|n| *n > 0 && *n == gray.len());
    let whole = whole.ok_or(UNAVAILABLE)?;
    let (width, height) = (w.div_ceil(step), h.div_ceil(step));
    let png = match rgb {
        Some(rgb) if whole.checked_mul(3) != Some(rgb.len()) => return Err(UNAVAILABLE.into()),
        Some(rgb) => encode(&reduce::<3>(rgb, w, h, step), width, height, true)?,
        None => encode(&reduce::<1>(gray, w, h, step), width, height, false)?,
    };
    Ok(json!({"width":width,"height":height,"png":png,"color":rgb.is_some()}))
}

pub(crate) fn encode(pixels: &[u8], width: usize, height: usize, color: bool) -> Result<String> {
    let kind = if color {
        png::ColorType::Rgb
    } else {
        png::ColorType::Grayscale
    };
    encoded(pixels, width, height, kind)
}
/// The same with how much of each point is there.
pub(crate) fn encode_clear(rgba: &[u8], width: usize, height: usize) -> Result<String> {
    encoded(rgba, width, height, png::ColorType::Rgba)
}
fn encoded(pixels: &[u8], width: usize, height: usize, kind: png::ColorType) -> Result<String> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width as u32, height as u32);
    encoder.set_color(kind);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|_| UNAVAILABLE)?;
    writer.write_image_data(pixels).map_err(|_| UNAVAILABLE)?;
    writer.finish().map_err(|_| UNAVAILABLE)?;
    Ok(STANDARD.encode(&png))
}

#[cfg(test)]
mod color_tests {
    use super::*;
    #[test]
    fn channels_average_separately_and_keep_the_partial_right_edge() {
        let six = [
            255, 0, 0, 0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 255, 0, 255, 0,
        ];
        assert_eq!(reduce::<3>(&six, 3, 2, 2), [127, 0, 127, 0, 255, 0]);
        assert_eq!(reduce::<1>(&[76, 29, 150, 76, 29, 150], 3, 2, 2), [52, 150]);
    }
}

#[cfg(all(test, unix))]
mod refused_reader_tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::{ffi::OsString, fs::File};

    /// Stand-ins for the reader speak its actual start protocol to the actual parent.
    fn shown(
        reader: &str,
        fingerprint: Option<[u8; 32]>,
    ) -> std::result::Result<Value, Box<dyn std::error::Error>> {
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pictures/tests/data/color.png");
        let bytes = std::fs::read(&image)?;
        let command = ["/bin/sh", "-c", reader].map(OsString::from);
        let mut draw = Drawing::open(
            File::open(&image)?,
            fingerprint.unwrap_or_else(|| Sha256::digest(&bytes).into()),
            "picture",
            &command,
            Bounds {
                file_bytes: 1_000_000,
                chars: 1000,
                memory_bytes: 1_000_000,
                ms: 10_000,
                pixels: 1_000_000,
            },
            1_000_000,
        )
        .map_err(|e| e.to_string())?
        .map_err(|_| "an ordinary picture was refused")?;
        let job = Job {
            ticket: "7:0:0".into(),
            page: 1,
            small: small::Size::Tile,
        };
        let mut why = None;
        let result = start(&mut draw, &mut why).map(|()| json!("pixels"));
        Ok(answer(7, &job, result, why))
    }

    fn told(message: &str) -> Value {
        let job = Job {
            ticket: "7:0:0".into(),
            page: 1,
            small: small::Size::Tile,
        };
        answer(7, &job, Err(message.into()), None)
    }

    #[test]
    fn a_photo_no_program_here_reads_says_so_and_blames_neither_reader_nor_file() {
        let none = not_ready(&Refused::NoReader("no /usr/bin/magick".into()));
        assert_eq!(none, Err(NO_PHOTO_READER));
        let video = format!("{}: no /usr/bin/ffprobe", jsr_scans::film::NO_DECODER);
        assert_eq!(not_ready(&Refused::NoReader(video)), Err(NO_VIDEO_READER));
        assert!(not_ready(&Refused::Died).is_ok() && not_ready(&Refused::Timeout).is_ok());
    }

    #[test]
    fn a_reader_that_cannot_start_is_told_apart_from_a_page_without_preview()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let refused = shown(r"printf 'P\012\000no policy.'; exec cat >/dev/null", None)?;
        assert_eq!(refused["error"], NOT_STARTED);
        assert!(
            refused["why"]
                .as_str()
                .is_some_and(|why| why.contains("no policy.")),
            "{refused}"
        );
        let ended = shown("exit 3", None)?;
        assert_eq!(ended["error"], NOT_STARTED);
        assert_eq!(ended["why"], "The reader stopped before it was ready.");
        // The same file with a reader that starts, and one that really changed.
        let ready = "head -c 8 >/dev/null; printf R; exec cat >/dev/null";
        let good = shown(ready, None)?;
        assert_eq!(good["image"], "pixels", "{good}");
        let changed = shown(ready, Some([0; 32]))?;
        assert_eq!(
            changed["error"],
            "The file changed. Its preview is no longer available."
        );
        assert!(changed["why"].is_null());
        for (answer, lost) in [
            (&refused, json!(null)),
            (&changed, json!(null)),
            (&told(PASSING), json!(null)),
            (&told(UNAVAILABLE), json!("broken")),
            (&told(LIMIT), json!("large")),
            (&told(NO_PHOTO_READER), json!("program")),
            (&told(NO_VIDEO_READER), json!("program")),
            (&told(UNSEEN), json!("sound")),
        ] {
            assert_eq!(answer["lost"], lost, "{answer}");
        }
        Ok(())
    }
}
