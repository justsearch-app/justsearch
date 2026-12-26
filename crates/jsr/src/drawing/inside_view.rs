//! The pictures in one mail or archive, for as long as its view asks for them.
use super::picture_view::Pictures;
use super::view::{self, Answer, Pages};
use jsr_extract::{Kind, Limits};
use jsr_render::{Book, Error};
use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES};
use serde_json::json;
use std::time::Duration;

pub(super) struct Inside(jsr_extract::Inside);

/// How much of the file is looked at, well before the watchdog ends the process.
fn limits(bytes: &[u8], ms: u64) -> Limits {
    Limits {
        max_input_bytes: bytes.len() as u64,
        time: Duration::from_millis(ms / 2),
        ..Limits::default()
    }
}

/// One PDF in it, as if it were the file.
pub(super) fn book(
    bytes: &[u8],
    kind: Kind,
    (mail, number): (usize, usize),
    ms: u64,
) -> Result<Book, Error> {
    let mail = Some(mail).filter(|n| *n > 0);
    let own = jsr_extract::pdf_in(bytes, kind, &limits(bytes, ms), mail, number);
    Book::open(&own.map_err(Error::Failed)?)
}

impl Inside {
    /// `mail`: the one that is shown of a mailbox.
    pub(super) fn open(
        bytes: &[u8],
        kind: Kind,
        mail: Option<u32>,
        ms: u64,
    ) -> Result<Self, Error> {
        let mail = mail.map(|n| n as usize);
        jsr_extract::pictures_in(bytes, kind, &limits(bytes, ms), mail)
            .map(Self)
            .map_err(Error::Failed)
    }
}

impl Pages for Inside {
    fn answer(&self, ask: u8, page: usize, width: u32, most: u64) -> Result<Answer, Error> {
        match ask {
            ASK_SIZES => {
                let all: Vec<_> = self.0.pictures.iter().map(|p| (&p.name, p.page)).collect();
                let mut told = json!({ "inside": all });
                for (what, names) in [("pdfs", &self.0.pdfs), ("locked", &self.0.locked)] {
                    if !names.is_empty() {
                        told[what] = json!(names);
                    }
                }
                Ok(view::told(told))
            }
            ASK_DRAW => {
                let one = page.checked_sub(1).and_then(|n| self.0.pictures.get(n));
                let one = one.ok_or_else(view::unknown)?;
                let open: Box<dyn Pages> = if one.pdf {
                    Box::new(Book::open(&one.bytes)?)
                } else {
                    Box::new(Pictures::open(&one.bytes)?)
                };
                open.answer(ASK_DRAW, one.page, width, most)
            }
            _ => Err(view::unknown()),
        }
    }
}
