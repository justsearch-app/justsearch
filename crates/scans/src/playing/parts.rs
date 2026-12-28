//! Playing on Windows: the system's own media parts read the file, in this program's closed-off
//! helper (`jsr_sys::spawn_player`), which reaches no other file, no folder and no network, and
//! hands out bare samples. The one that plays makes small pictures of them.
use super::{
    picture::{HD, HDR, Layout, Shape, TV, finished, in_pieces, matroska_pictures, size, upright},
    steady::{Steady, Timed, UNITS, after_a_jump, units},
    *,
};
use crate::film::NO_DECODER;
use jsr_sys::media::{self, Kind, Reader};
use std::{ffi::OsString, io::Write, os::windows::fs::FileExt};

const ANSWER_BYTES: usize = 4096;
/// The word of an answer for a file whose coding the system has no part for.
const LACKING: &str = "lacking";
/// The same where only its sound has none.
const SILENT: &str = "lacking sound";
/// A Matroska file names its tracks within this.
const HEAD: usize = 1 << 20;
/// Before the end of a file there is a picture within this, if anywhere near it.
const NEAR_END: f64 = 3.;

pub fn about(source: &Source) -> Result<About, Failed> {
    // Half of it, a video without its sound, would be played as if that were all.
    match told(source)? {
        (_, true) => Err(Failed::Lacks(NO_DECODER.into())),
        (about, false) => Ok(about),
    }
}

/// What it says of itself, and whether the system has no part for its sound.
pub(crate) fn told(source: &Source) -> Result<(About, bool), Failed> {
    let said = answer(source, &["about"], ANSWER_BYTES, PROBE, &|| false)?;
    let said = String::from_utf8_lossy(&said);
    if said.lines().any(|line| line == LACKING) {
        return Err(Failed::Lacks(NO_DECODER.into()));
    }
    let about = described(&said);
    if !about.pictures && !about.sound {
        return Err(Failed::Refused);
    }
    Ok((about, said.lines().any(|line| line == SILENT)))
}

/// The picture at a second, upright and in the shape it is played in. `stop`: nobody waits for it
/// any more.
pub fn still(source: &Source, second: f64, stop: &dyn Fn() -> bool) -> Result<Still, Failed> {
    let most = POINTS as usize * 3 + 64;
    let bytes = answer(source, &["still", &at(second)], most, PATIENCE, stop)?;
    plain(bytes).ok_or(Failed::Refused)
}

/// Thousandths of a second.
fn at(second: f64) -> String {
    (units(second) / (UNITS / 1000)).to_string()
}

pub(super) fn start(
    playing: &mut Playing,
    source: &Source,
    second: f64,
    size: Option<(u32, u32)>,
    sound: bool,
) -> Result<(), String> {
    let from = at(second);
    let mut begin = |args: &[&str]| {
        let mut child = begun(source, args).map_err(|_| "not started")?;
        let out = child.stdout.take();
        playing.programs.push(child);
        out.ok_or("no output")
    };
    if let Some((w, h)) = size {
        let out = begin(&["pictures", &from, &w.to_string(), &h.to_string()])?;
        playing.pictures = Some(drawn(out, (w, h))?);
    }
    if sound {
        playing.sound = Some(ahead(begin(&["sound", &from])?, heard)?);
    }
    Ok(())
}

fn begun(source: &Source, args: &[&str]) -> Result<ReaderChild, Failed> {
    let file = source.file.try_clone().map_err(|_| Failed::Refused)?;
    let mut command =
        jsr_sys::document_helper_command(source.helper.as_os_str(), &["helper".into()]);
    command.arg("media").args(args);
    jsr_sys::spawn_player(&command, file).map_err(|_| Failed::Open)
}

/// All that a helper says, if it comes in time and is no more than that.
fn answer(
    source: &Source,
    args: &[&str],
    most: usize,
    time: Duration,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Failed> {
    let end = Instant::now() + time;
    let mut child = begun(source, args)?;
    let said = child.stdout.take().and_then(|out| {
        let all = ahead(out, move |from| {
            let mut all = Vec::new();
            from.take(most as u64 + 1).read_to_end(&mut all).ok()?;
            (!all.is_empty()).then_some(all)
        });
        taken(Some(&all.ok()?), end, stop)
    });
    let _ = child.kill();
    let _ = child.wait();
    said.filter(|said| !said.is_empty() && said.len() <= most)
        .ok_or(Failed::Refused)
}

/// The closed-off side: `media about`, `still <ms>`, `pictures <ms> <w> <h>` or `sound <ms>`, over
/// the file it was given as its input.
pub fn helper(args: &[OsString]) -> u8 {
    let args: Vec<_> = args.iter().filter_map(|arg| arg.to_str()).collect();
    u8::from(read(&args).is_none())
}

fn read(args: &[&str]) -> Option<()> {
    let mut out = std::io::stdout().lock();
    let file = jsr_sys::stdin_file().ok()?;
    // Windows leaves out a picture track of a coding it does not know, as if there were only sound.
    let mut unseen = false;
    let pieces = in_pieces(|from| {
        let mut head = [0; 16];
        (file.seek_read(&mut head, from).ok()? == head.len()).then_some(head)
    });
    if *args == ["about"] {
        let mut head = vec![0; HEAD];
        let read = file.seek_read(&mut head, 0).ok()?;
        unseen = matroska_pictures(&head[..read]);
    }
    let reader = match Reader::open(file) {
        Ok(reader) => reader,
        Err(why) => return media::without(&why).then(|| writeln!(out, "{LACKING}").ok())?,
    };
    let second = |ms: &str| Some(f64::from(ms.parse::<u32>().ok()?) / 1000.);
    match *args {
        ["about"] => {
            tell(&reader, !pieces, &mut out)?;
            if unseen && !reader.has(Kind::Pictures) {
                writeln!(out, "{LACKING}").ok()?;
            }
        }
        ["still", ms] => one(&reader, second(ms)?, &mut out)?,
        ["pictures", ms, w, h] => {
            let size = (w.parse().ok()?, h.parse().ok()?);
            if u64::from(size.0) * u64::from(size.1) > POINTS {
                return None;
            }
            reader.choose(Kind::Pictures, RATE).ok()?;
            let first = first(&reader, Kind::Pictures, second(ms)?, pieces)?;
            let mut steady = Steady::new(second(ms)?);
            let mut give = |many: usize, picture: Option<(Shape, Vec<u8>)>| {
                if let Some((shape, bytes)) = picture.filter(|_| many > 0) {
                    let bytes = upright(&shape, &bytes, size)?;
                    for _ in 0..many {
                        out.write_all(&bytes).ok()?;
                    }
                }
                Some(())
            };
            for (at, picture) in pictures(&reader, first) {
                let (many, before) = steady.next(at, picture);
                give(many, before)?;
            }
            give(1, steady.end())?;
        }
        ["sound", ms] => {
            reader.choose(Kind::Sound, RATE).ok()?;
            let mut first = first(&reader, Kind::Sound, second(ms)?, pieces)?;
            let mut timed = Timed::new(second(ms)?);
            while let Some((at, bytes)) = first.take().or_else(|| next(&reader, Kind::Sound)) {
                let (silence, bytes) = timed.next(at, &bytes);
                std::io::copy(&mut std::io::repeat(0).take(silence as u64), &mut out).ok()?;
                out.write_all(bytes).ok()?;
            }
        }
        _ => return None,
    }
    out.flush().ok()
}

/// In the words that `ffprobe` has on Linux.
fn tell(reader: &Reader, whole: bool, out: &mut impl Write) -> Option<()> {
    if let Some(seconds) = reader.seconds().filter(|_| whole) {
        writeln!(out, "format.duration={seconds}").ok()?;
    }
    let kinds = [(Kind::Pictures, "video"), (Kind::Sound, "audio")];
    for (n, (kind, name)) in kinds
        .into_iter()
        .filter(|(kind, _)| reader.has(*kind))
        .enumerate()
    {
        writeln!(out, "streams.stream.{n}.codec_type={name}").ok()?;
        if reader.choose(kind, RATE).is_err() {
            let lacking = match kind {
                Kind::Pictures => LACKING,
                Kind::Sound => SILENT,
            };
            writeln!(out, "{lacking}").ok()?;
        }
    }
    Some(())
}

/// What is seen at a second. The last picture can stand long before the end of the file.
fn one(reader: &Reader, second: f64, out: &mut impl Write) -> Option<()> {
    reader.choose(Kind::Pictures, RATE).ok()?;
    let end = reader.seconds().unwrap_or(0.) - NEAR_END;
    for (from, until) in [(second, second), (end, second), (0., 0.)] {
        let mut seen = None;
        if reader.seek(from).is_err() {
            continue;
        }
        for (at, picture) in pictures(reader, None) {
            if seen.is_some() && at > units(until) {
                break;
            }
            seen = Some(picture);
        }
        if let Some((shape, bytes)) = seen {
            let (w, h) = size(&shape);
            write!(out, "P6\n{w} {h}\n255\n").ok()?;
            let made = upright(&shape, &bytes, (w, h))?;
            return out.write_all(&finished(&made, w as usize)).ok();
        }
    }
    None
}

type Piece = (i64, Vec<u8>);

fn next(reader: &Reader, kind: Kind) -> Option<Piece> {
    reader.next(kind).ok()?
}

/// The first piece from a second on. A file written in pieces may know no place but its beginning:
/// then all of it is gone through, and who takes it leaves out what comes too early.
fn first(reader: &Reader, kind: Kind, second: f64, pieces: bool) -> Option<Option<Piece>> {
    let sought = reader.seek(second).ok();
    let first = sought.and_then(|()| next(reader, kind));
    if first.is_none() && pieces {
        reader.seek(0.).ok()?;
        return Some(next(reader, kind));
    }
    sought.map(|()| first)
}

/// The pictures from where the reader stands, after the one that was already taken.
fn pictures(
    reader: &Reader,
    mut first: Option<Piece>,
) -> impl Iterator<Item = (i64, (Shape, Vec<u8>))> {
    let all = std::iter::from_fn(move || {
        let (at, bytes) = first.take().or_else(|| next(reader, Kind::Pictures))?;
        Some((at, (shape(reader), bytes)))
    });
    after_a_jump(all, |(shape, bytes)| {
        let bright = shape.height as usize * shape.stride.unsigned_abs() as usize;
        let black = |bright: &[u8]| bright.iter().all(|b| *b <= 16);
        shape.layout == Layout::Nv12 && bytes.get(..bright).is_some_and(black)
    })
}

fn shape(reader: &Reader) -> Shape {
    let now = reader.shape();
    Shape {
        layout: match now.layout {
            media::Layout::Nv12 => Layout::Nv12,
            media::Layout::P010 => Layout::P010,
            media::Layout::Rgb32 => Layout::Rgb32,
        },
        height: now.height,
        stride: now.stride,
        x: now.x,
        y: now.y,
        wide: now.wide,
        high: now.high,
        aspect: now.aspect,
        turn: now.turn,
        // Files that do not say it are taken as every player takes them: by their size.
        shares: match now.matrix {
            Some(1) => HD,
            Some(4 | 5) => HDR,
            None if now.high >= 720 => HD,
            _ => TV,
        },
        full: now.range == Some(1),
    }
}
