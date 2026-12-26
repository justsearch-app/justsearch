//! One file for as long as its view is open: the pages of a PDF or a picture, or what a file is made
//! of. It is taken apart once; every request has its own time limit and asks for one thing.
use jsr_engine::Result;
use jsr_render::{Before, Book, Error, Word};
use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, ASK_WORDS, MAX_TEXT, MAX_VIEW_PAGES, write_text};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

pub(super) trait Pages {
    fn answer(
        &self,
        ask: u8,
        page: usize,
        width: u32,
        most: u64,
    ) -> std::result::Result<Answer, Error>;
    /// What was written out beforehand, if this is asked for.
    fn written(&self, _ask: u8, _number: usize) -> Option<String> {
        None
    }
}
impl Pages for Book {
    fn answer(
        &self,
        ask: u8,
        page: usize,
        width: u32,
        most: u64,
    ) -> std::result::Result<Answer, Error> {
        answer(self, ask, page, width, most)
    }
}

/// `open` gets the file, and the line a long text is wanted around where the first request says one.
pub(super) fn serve(
    bytes: Vec<u8>,
    open: impl Fn(&[u8], Option<u32>) -> std::result::Result<Box<dyn Pages>, Error>,
    max_pixels: u64,
    input: &mut impl Read,
    output: &mut impl Write,
    arm: &dyn Fn() -> Result<()>,
    rest: &dyn Fn() -> Result<()>,
) -> Result<u8> {
    let mut book: std::result::Result<Box<dyn Pages>, Vec<u8>> = Err(bytes);
    loop {
        let mut ask = [0; 9];
        // EOF between requests is the caller closing its view; a partial request fails.
        if input.read(&mut ask[..1])? == 0 {
            return Ok(0);
        }
        arm()?;
        input.read_exact(&mut ask[1..])?;
        let number =
            |at: usize| u32::from_le_bytes([ask[at], ask[at + 1], ask[at + 2], ask[at + 3]]);
        let (page, width) = (number(1) as usize, number(5));
        let line = (ask[0] == ASK_SIZES && page > 0).then_some(number(1));
        let opened = match &book {
            Ok(_) => Ok(()),
            Err(bytes) => open(bytes, line).map(|open| book = Ok(open)),
        };
        let answer = opened.and_then(|()| match &book {
            Ok(open) => match open.written(ask[0], page) {
                Some(notes) => Ok(((0, 0), Vec::new(), notes)),
                None => open
                    .answer(ask[0], page, width, max_pixels)
                    .map(|(size, rgb, notes)| (size, rgb, notes.to_string())),
            },
            Err(_) => Err(unknown()),
        });
        match answer {
            Ok((size, rgb, notes)) => {
                output.write_all(&[0])?;
                output.write_all(&size.0.to_le_bytes())?;
                output.write_all(&size.1.to_le_bytes())?;
                output.write_all(&rgb)?;
                output.write_all(&(notes.len() as u64).to_le_bytes())?;
                output.write_all(notes.as_bytes())?;
            }
            Err(Error::OverPixels) if !jsr_engine::plant("whole-page-limit-ends-view") => {
                output.write_all(&[1])?
            }
            Err(Error::OverPixels | Error::Memory) => std::process::exit(70),
            Err(Error::Failed(reason)) => {
                let reason: String = reason
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .take(MAX_TEXT / 4)
                    .collect();
                output.write_all(&[2])?;
                write_text(output, &reason)?;
            }
        }
        output.flush()?;
        rest()?;
    }
}

pub(super) type Answer = ((u32, u32), Vec<u8>, Value);

/// An answer without a picture.
pub(super) fn told(notes: Value) -> Answer {
    ((0, 0), Vec::new(), notes)
}
pub(super) fn unknown() -> Error {
    Error::Failed("unknown request".into())
}
pub(super) fn failed(error: impl std::fmt::Display) -> Error {
    Error::Failed(error.to_string())
}
/// When a request ends by itself with a reason, well before the watchdog ends the process.
pub(super) fn soon(ms: u64) -> Option<Instant> {
    Instant::now().checked_add(Duration::from_millis(ms / 2))
}
/// A file to be taken apart by a reader that keeps it, and the limits for that.
pub(super) fn kept(
    bytes: &[u8],
    ms: u64,
) -> std::result::Result<(Vec<u8>, jsr_office::Limits), Error> {
    let mut own = Vec::new();
    own.try_reserve_exact(bytes.len())
        .map_err(|_| Error::Memory)?;
    own.extend_from_slice(bytes);
    let limits = jsr_office::Limits {
        max_input_bytes: own.len() as u64,
        deadline: soon(ms),
        ..Default::default()
    };
    Ok((own, limits))
}

fn answer(
    book: &Book,
    ask: u8,
    page: usize,
    width: u32,
    max_pixels: u64,
) -> std::result::Result<Answer, Error> {
    match ask {
        ASK_SIZES => {
            let shown = book.pages().min(MAX_VIEW_PAGES);
            // A page without a usable size still has its place, as a sheet of A4.
            let sizes: Vec<_> = (1..=shown)
                .map(|n| {
                    book.size(n)
                        .ok()
                        .filter(|(w, h)| {
                            (1.0..=20_000.0).contains(w) && (1.0..=20_000.0).contains(h)
                        })
                        .map_or((595.0, 842.0), |(w, h)| (tenth(w), tenth(h)))
                })
                .collect();
            Ok(told(json!({"pages": book.pages(), "sizes": sizes})))
        }
        ASK_DRAW => {
            let (picture, words) = book.draw(page, width, max_pixels)?;
            Ok((
                (picture.width, picture.height),
                picture.rgb,
                json!({"words": words.iter().map(place).collect::<Vec<_>>()}),
            ))
        }
        ASK_WORDS => {
            let text: String = book
                .words(page)?
                .iter()
                .flat_map(|w| [gap(w), w.text.as_str()].map(str::to_owned))
                .collect();
            Ok(told(json!({"text": text})))
        }
        _ => Err(unknown()),
    }
}

fn gap(word: &Word) -> &'static str {
    match word.before {
        Before::Nothing => "",
        Before::Space => " ",
        Before::Line => "\n",
    }
}

fn place(word: &Word) -> Value {
    json!({
        "text": word.text,
        "before": gap(word),
        "rect": word.rect.map(|v| tenth(v.into())),
        "edges": word.edges.iter().map(|v| tenth((*v).into())).collect::<Vec<_>>(),
        "seen": word.seen,
        "dark": word.dark,
    })
}

fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
