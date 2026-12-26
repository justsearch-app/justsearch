//! A web page, a note or a plain text for as long as its view is open: taken apart once and handed
//! over in pieces. Only the blocks of `jsr_office::form` ever leave this process.
use super::view::{Answer, Pages, failed, soon, told, unknown};
use jsr_office::form::{self, Form};
use jsr_render::Error;
use jsr_scans::drawing::{ASK_FORM, ASK_SIZES, GATHERED, Gathered, LAID};
use serde_json::json;

pub(super) struct Texts {
    pieces: Vec<Vec<form::Block>>,
    cut: bool,
}
impl Texts {
    /// Of a long one the part around the line that was found.
    pub(super) fn open(
        bytes: &[u8],
        kind: &str,
        line: Option<u32>,
        ms: u64,
    ) -> Result<Self, Error> {
        let form = look(kind, bytes, ms, line.map(|n| n as usize));
        let (pieces, cut) = form::split(form.ok_or_else(|| failed("no text"))?);
        Ok(Self { pieces, cut })
    }
}
impl Pages for Texts {
    fn answer(&self, ask: u8, number: usize, _: u32, _: u64) -> Result<Answer, Error> {
        match ask {
            ASK_SIZES => Ok(told(json!({"pieces": self.pieces.len(), "cut": self.cut}))),
            ASK_FORM => {
                let piece = number.checked_sub(1).and_then(|n| self.pieces.get(n));
                Ok(told(form::piece(piece.ok_or_else(unknown)?)))
            }
            _ => Err(unknown()),
        }
    }
}

fn look(kind: &str, bytes: &[u8], ms: u64, near: Option<usize>) -> Option<Form> {
    let limits = jsr_office::Limits {
        deadline: soon(ms),
        ..Default::default()
    };
    if kind == "web" {
        let charset = jsr_office::html::choose_charset(bytes).ok()?;
        return Some(form::web(
            &jsr_office::html::decode(bytes, charset).0,
            &limits,
        ));
    }
    if kind == "word" {
        return form::word(std::io::Cursor::new(bytes), &limits).ok();
    }
    if LAID.contains(&kind) {
        return jsr_extract::laid_out(kind, bytes, &limits);
    }
    if kind == GATHERED {
        let all: Gathered = serde_json::from_slice(bytes).ok()?;
        return Some(gathered(&all, &limits));
    }
    let text = jsr_extract::decode_text(bytes)?;
    Some(match kind {
        "note" => form::markdown(&text, &limits),
        "table" => form::separated(&text, near),
        _ => form::plain(&text, kind == "code", near),
    })
}

/// The files of an archive one after the other, each as it looks on its own.
fn gathered(all: &Gathered, limits: &jsr_office::Limits) -> Form {
    let mut to = form::Gathering::default();
    for (kind, text, marks, hidden) in all {
        let marks = jsr_record::parse_marks(marks, text).unwrap_or_default();
        let hidden: Vec<_> = hidden.iter().map(|(a, b)| *a..*b).collect();
        let more = to.add(match kind.as_str() {
            "name" => form::name(text),
            "note" => form::markdown(text, limits),
            "code" | "plain" => form::plain(text, kind == "code", None),
            // Its values were taken apart when it was read.
            "table" => form::saved("tsv", text, &[], &[]),
            kind => form::saved(kind, text, &marks, &hidden),
        });
        if !more {
            break;
        }
    }
    to.form
}
