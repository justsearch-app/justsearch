//! The drawing helper owns all decoding and its allocator/deadline bounds.
mod inside_view;
mod paper_view;
mod picture_view;
mod saved_cover;
mod sheet_view;
mod slide_view;
mod text_view;
mod view;
use super::{ALLOCATOR, text, usage};
use jsr_engine::{Bounds, Result};
use jsr_scans::drawing::{DESCRIBED, LIST, MAX_TEXT, PAPER, SHEETS, SLIDES, read_u64, write_text};
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    sync::mpsc,
    time::{Duration, Instant},
};

pub(super) fn helper(args: &[OsString]) -> Result<u8> {
    // A stopped process cannot run its watchdog. Arm this before any
    // input or decoding, while the spawning thread owns the drawing.
    #[cfg(target_os = "linux")]
    if !jsr_engine::plant("page-helpers-outlive-owner") {
        nix::sys::prctl::set_pdeathsig(nix::sys::signal::Signal::SIGKILL)
            .map_err(io::Error::from)?;
    }
    let (kind, rest) = args
        .split_first()
        .ok_or_else(|| usage("draw <pdf|picture|odt|pptx|mail|mbox|msg|zip> <bound>..."))?;
    let kind = text(kind)?;
    let container = jsr_scans::container(kind);
    let texts = jsr_scans::drawing::TEXTS.contains(&kind);
    let described = DESCRIBED.contains(&kind);
    if !container && !texts && !described && !["pdf", "picture", "odt", "pptx"].contains(&kind) {
        return Err(usage("drawing kind"));
    }
    let mut bounds = Bounds::default();
    let mut display_color = false;
    let mut whole_view = false;
    let mut book = None;
    let mut max_pixels = jsr_scans::drawing::DEFAULT_MAX_PIXELS;
    for pair in rest {
        let pair = text(pair)?;
        if pair == "display-rgb" {
            display_color = true;
        } else if pair == "display-view" {
            whole_view = true;
        } else if let Some(value) = pair.strip_prefix("book=") {
            let two = value.split_once('-').ok_or_else(|| usage("book"))?;
            let read = |v: &str| v.parse::<usize>().map_err(|_| usage("book"));
            book = Some((read(two.0)?, read(two.1)?));
        } else if let Some(value) = pair.strip_prefix("max-pixels=") {
            max_pixels = value.parse().map_err(|_| usage("pixel bound"))?;
        } else {
            bounds.set(pair)?;
        }
    }
    if container && display_color {
        return Err(usage("attachment display unavailable"));
    }
    if kind == "odt" && !display_color {
        return Err(usage("saved letter covers are display-only"));
    }
    if whole_view
        && ((!["pdf", "picture"].contains(&kind) && !texts && !described && !container)
            || display_color)
    {
        return Err(usage(
            "a view of all pages requires a PDF, a picture, slides, sheets, a text or a mail",
        ));
    }
    if book.is_some() && !(container && whole_view) {
        return Err(usage("only a mail or an archive has a PDF in it"));
    }
    if (texts || described) && !whole_view {
        return Err(usage("this kind has no single page"));
    }
    // Independent of the caller: a lost caller cannot leave a decoder running forever.
    let (timer, resets) = mpsc::channel::<Option<Instant>>();
    let ms = bounds.ms;
    super::reader_rights::spawn_watchdog(move || {
        let mut deadline: Option<Instant> = None;
        loop {
            let event = match deadline {
                Some(end) => resets.recv_timeout(end.saturating_duration_since(Instant::now())),
                None => match resets.recv() {
                    Ok(end) => Ok(end),
                    Err(_) => return,
                },
            };
            match event {
                Ok(end) => deadline = end,
                Err(mpsc::RecvTimeoutError::Timeout) => std::process::exit(124),
                Err(_) => return,
            }
        }
    })?;
    let arm = || -> Result<()> {
        let deadline = Instant::now()
            .checked_add(Duration::from_millis(ms))
            .ok_or_else(|| usage("time bound too large"))?;
        timer
            .send(Some(deadline))
            .map_err(|_| usage("drawing timer ended"))?;
        Ok(())
    };
    arm()?;
    ALLOCATOR
        .set_limit(bounds.memory_bytes)
        .map_err(|_| usage("memory bound below current use"))?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    if let Err(why) = super::reader_rights::enter(None) {
        // Report before the first byte of the original document is admitted.
        output.write_all(b"P")?;
        let reason: String = why
            .message
            .chars()
            .take(200)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        write_text(&mut output, &reason)?;
        output.flush()?;
        return Ok(jsr_engine::helper::UNREAD);
    }
    let len = read_u64(&mut input)?;
    if len > bounds.file_bytes && !jsr_engine::plant("draw-input-unbounded") {
        return Err(usage("over file-bytes"));
    }
    let len = usize::try_from(len).map_err(|_| usage("drawing input size"))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| usage("cannot hold drawing input"))?;
    bytes.resize(len, 0);
    input.read_exact(&mut bytes)?;
    let mut confirm = [0];
    input.read_exact(&mut confirm)?;
    if confirm != [1] && !jsr_engine::plant("draw-before-confirmation") {
        return Ok(0);
    }
    let mut expected = [0; 32];
    if container && !whole_view {
        input.read_exact(&mut expected)?;
    }
    let mut saved: Vec<jsr_extract::Attachment> = Vec::new();
    let mut first_saved = 0;
    // No page tree, EXIF, decoder or renderer is opened before this confirmation.
    output.write_all(b"R")?;
    output.flush()?;
    timer.send(None).map_err(|_| usage("drawing timer ended"))?;
    let rest = || timer.send(None).map_err(|_| usage("drawing timer ended"));
    if whole_view {
        let within = super::extract_kind(kind).ok().filter(|_| container);
        let open = |bytes: &[u8], line| -> std::result::Result<Box<dyn view::Pages>, _> {
            if let (Some(kind), Some(book)) = (within, book) {
                return Ok(Box::new(inside_view::book(bytes, kind, book, ms)?));
            }
            if let Some(kind) = within {
                return Ok(Box::new(inside_view::Inside::open(bytes, kind, line, ms)?));
            }
            Ok(match kind {
                kind if texts => Box::new(text_view::Texts::open(bytes, kind, line, ms)?),
                SLIDES => Box::new(slide_view::Slides::open(bytes, ms)?),
                PAPER => Box::new(paper_view::Sheets::open(bytes, ms)?),
                SHEETS => Box::new(sheet_view::Cells::open(bytes, ms)?),
                LIST => Box::new(sheet_view::Cells::list(bytes, line, ms)?),
                "picture" => Box::new(picture_view::Pictures::open(bytes)?),
                _ => Box::new(jsr_render::Book::open(bytes)?),
            })
        };
        return view::serve(
            bytes,
            open,
            max_pixels,
            &mut input,
            &mut output,
            &arm,
            &rest,
        );
    }
    loop {
        // EOF between requests is the caller closing its session; a partial request fails.
        let mut first = [0];
        if input.read(&mut first)? == 0 {
            return Ok(0);
        }
        arm()?;
        let mut number = [0; 8];
        number[0] = first[0];
        input.read_exact(&mut number[1..])?;
        let number = usize::try_from(u64::from_le_bytes(number))
            .map_err(|_| usage("drawing page number"))?;
        let (source, number, draw_kind) = if container {
            if number < first_saved || number >= first_saved + saved.len() {
                saved.clear();
                saved = match jsr_extract::attachments(
                    &bytes,
                    super::extract_kind(kind)?,
                    &super::extract_limits(&bounds),
                    number,
                    expected,
                ) {
                    Ok(saved) => saved,
                    Err(error) if error == jsr_extract::LIST_MISMATCH => {
                        output.write_all(&[2])?;
                        write_text(&mut output, jsr_scans::LIST_MISMATCH)?;
                        output.flush()?;
                        return Ok(0);
                    }
                    Err(_) => return Err(usage("attachment unavailable under drawing bounds")),
                };
                first_saved = number;
            }
            let a = &saved[number - first_saved];
            (&*a.bytes, a.page, if a.pdf { "pdf" } else { "picture" })
        } else {
            (bytes.as_slice(), number, kind)
        };
        let result = if draw_kind == "pdf" {
            let settings = jsr_render::Settings {
                max_pixels,
                ..Default::default()
            };
            if display_color {
                jsr_render::color_page(&bytes, number, settings)
                    .map(|p| (3, p.width, p.height, p.rgb, p.notes))
            } else {
                jsr_render::page(source, number, settings)
                    .map(|p| (0, p.width, p.height, p.gray, p.notes))
            }
            .map_err(|e| match e {
                jsr_render::Error::OverPixels => None,
                jsr_render::Error::Failed(s) => Some(s),
                jsr_render::Error::Memory => {
                    if jsr_engine::plant("drawing-resource-is-failed") {
                        Some("cannot allocate grey page".into())
                    } else {
                        std::process::exit(70);
                    }
                }
            })
        } else {
            let settings = jsr_pictures::Settings { max_pixels };
            let grey = || {
                jsr_pictures::page(source, number, settings)
                    .map(|p| (0, p.width, p.height, p.gray, p.notes))
            };
            if kind == "odt" {
                saved_cover::page(&bytes, number, settings, ms)
                    .map(|p| (3, p.width, p.height, p.rgb, p.notes))
            } else if kind == "pptx" {
                let deadline = Instant::now()
                    .checked_add(Duration::from_millis(ms))
                    .ok_or_else(|| usage("drawing time bound too large"))?;
                jsr_extract::slide_image::page(&bytes, number, max_pixels, deadline)
                    .map(|p| (0, p.width, p.height, p.gray, p.notes))
            } else if display_color {
                jsr_pictures::display_page(&bytes, number, settings).map(|p| match p {
                    jsr_pictures::DisplayPage::Color(p) => (3, p.width, p.height, p.rgb, p.notes),
                    jsr_pictures::DisplayPage::Gray(p) => (0, p.width, p.height, p.gray, p.notes),
                })
            } else {
                grey()
            }
            .map_err(|e| match e {
                jsr_pictures::Error::OverPixels => None,
                jsr_pictures::Error::Failed(s) => Some(s),
                jsr_pictures::Error::Memory => {
                    if jsr_engine::plant("drawing-resource-is-failed") {
                        Some("cannot allocate image".into())
                    } else {
                        std::process::exit(70);
                    }
                }
            })
        };
        match result {
            Ok((code, w, h, pixels, notes)) => {
                output.write_all(&[code])?;
                output.write_all(&w.to_le_bytes())?;
                output.write_all(&h.to_le_bytes())?;
                write_text(&mut output, &notes)?;
                output.write_all(&(pixels.len() as u64).to_le_bytes())?;
                output.write_all(&pixels)?;
            }
            Err(None) => output.write_all(&[1])?,
            Err(Some(reason)) => {
                let reason: String = reason
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .take(MAX_TEXT / 4)
                    .collect();
                output.write_all(&[2])?;
                write_text(&mut output, &reason)?;
            }
        }
        output.flush()?;
        timer.send(None).map_err(|_| usage("drawing timer ended"))?;
    }
}
