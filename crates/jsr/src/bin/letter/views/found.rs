//! What is known of a file before it is shown: its kind, its saved words, and that it is still the same one.
use super::{BUILT, NO_FILE, PAGED, READ, Stop, itself};
use crate::{
    identity::Item,
    original::{Checked, Stored, checked, stored},
};
use jsr_engine::MailPlace;
use jsr_office::form::{self, Form};
use jsr_scans::{
    drawing::{Gathered, PAPER, SHEETS},
    page_mark::{ReadLine, read_lines},
};
use jsr_sys::window::Original;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, path::Path};

/// The pictures in a mail or an archive, seen under their names.
pub const INSIDE: &str = "inside";

/// The file as it was found; the open index stays behind on the thread that looked.
pub struct Found {
    pub original: Original,
    pub fingerprint: [u8; 32],
    pub kind: String,
    pub mine: jsr_api::Mine,
    /// What text recognition read on the pages without words of their own.
    pub read: BTreeMap<u32, Vec<ReadLine>>,
    /// The saved text of a kind that has no drawing of its own, taken apart.
    pub saved: Option<Form>,
    /// The one mail that is shown of a mailbox.
    pub mail: Option<MailPlace>,
    /// Slides whose photo, a letter whose saved cover, or a mail or archive whose pictures can
    /// stand beside the text.
    pub pictures: Option<&'static str>,
    pub limits: Option<Value>,
    pub outcome: String,
    /// What the search knows of a Word file, for what its body does not show or when it cannot
    /// be taken apart.
    pub known: Option<Known>,
    /// The files inside an archive, from its saved text, for the helper to lay out.
    pub inside: Option<Gathered>,
    /// The saved text of a workbook, for what stands beside its cells.
    pub words: Option<String>,
}

pub struct Known {
    pub text: String,
    pub hidden: Vec<std::ops::Range<usize>>,
    pub form: Form,
}

/// The mailbox is there, and the mail that was asked for is not in it any more.
pub const NO_MAIL: &str = "This mail is no longer in its mailbox.";

/// A lost mail leads to none beside it: they would stand under its name.
pub fn alone(mail: MailPlace) -> MailPlace {
    if jsr_engine::plant("desktop-lost-mail-leads-on") {
        return mail;
    }
    MailPlace {
        at: 1,
        of: 1,
        before: None,
        after: None,
        beside: [None, None],
        list: Vec::new(),
        ..mail
    }
}

/// Only the mail that was asked for, never its mailbox or the one at its old place.
pub fn that_mail(asked: Option<&str>, found: Option<&MailPlace>) -> Result<(), String> {
    let other = |print: &str| found.is_none_or(|mail| mail.print != print);
    match asked {
        Some(print) if other(print) && !jsr_engine::plant("desktop-another-mail-shown") => {
            Err(NO_MAIL.into())
        }
        _ => Ok(()),
    }
}

impl Found {
    /// For the helper: the mail that is shown of a mailbox, else none.
    pub fn mail_number(&self) -> u32 {
        self.mail.as_ref().and_then(|m| m.number).unwrap_or(0) as u32
    }
    pub fn look(
        programs: &Path,
        item: &Item,
        (plain, words): (bool, bool),
        mail: (Option<usize>, Option<&str>, &str),
    ) -> Result<Self, String> {
        let checked = checked(programs, item)?;
        let one = mail.1;
        let read = recognized(&checked, item).unwrap_or_default();
        let mut kind = shown_as(&checked.kind, &item.path()?);
        if !plain
            && !words
            && let Some((_, built)) = BUILT.iter().find(|(k, _)| *k == kind)
        {
            kind = (*built).into();
        }
        let own = itself(&kind, plain);
        let (saved, mail) = if own {
            (None, None)
        } else {
            saved(&checked, item, mail).unzip()
        };
        that_mail(one, mail.as_ref().and_then(Option::as_ref))?;
        // Read, and nothing written in it.
        let saved =
            saved.or_else(|| (kind == "odt" && checked.outcome == "no-text").then(Form::default));
        let inside = if saved.is_some() && kind == "zip" {
            with_record(&checked, item, |record| {
                let text = record.text().ok()??;
                let members = jsr_engine::member_texts(record, text)?;
                let marks = parsed_marks(record, text)?;
                Some(gathered(text, &members, &marks, &checked.hidden))
            })
        } else {
            None
        };
        let known = (kind == "word" || kind == PAPER)
            .then(|| known(&checked, item))
            .flatten();
        let words = (kind == SHEETS).then(|| {
            with_record(&checked, item, |record| {
                Some(record.text().ok()??.to_owned())
            })
        });
        let pictures = match kind.as_str() {
            "pptx" => Some("slides"),
            "odt" if cover_alone(saved.as_ref(), &checked.outcome) => Some("cover"),
            kind if jsr_scans::container(kind)
                && saved.as_ref().is_some_and(|f| pictured(f) || bare(f)) =>
            {
                Some(INSIDE)
            }
            _ => None,
        };
        let Checked {
            original,
            stored: checked,
        } = checked;
        Ok(Self {
            read,
            saved,
            pictures,
            mail: mail.flatten(),
            original,
            fingerprint: checked.fingerprint,
            kind,
            known,
            inside,
            words: words.flatten(),
            limits: checked.limits,
            outcome: checked.outcome,
            mine: checked.mine,
        })
    }
}

/// A file that is no longer there, or out of reach: its saved words and nothing else.
pub struct Left {
    pub kind: String,
    pub form: Form,
    pub mail: Option<MailPlace>,
    pub limits: Option<Value>,
    pub outcome: String,
}

impl Left {
    /// The index has to hold it still, and the folders chosen now to include it.
    pub fn look(
        programs: &Path,
        item: &Item,
        mail: (Option<usize>, Option<&str>, &str),
    ) -> Result<Self, String> {
        let stored = stored(programs, item)?;
        let one = mail.1;
        let (form, mail) = saved(&stored, item, mail).ok_or(super::UNREAD)?;
        that_mail(one, mail.as_ref())?;
        let mail = mail.map(|mail| if one.is_some() { alone(mail) } else { mail });
        Ok(Self {
            kind: shown_as(&stored.kind, &item.path()?),
            form,
            mail,
            limits: stored.limits,
            outcome: stored.outcome,
        })
    }
}

pub fn recognized(checked: &Stored, item: &Item) -> Option<BTreeMap<u32, Vec<ReadLine>>> {
    if !PAGED.contains(&checked.kind.as_str()) && checked.kind != "pptx" {
        return None;
    }
    with_record(checked, item, |record| {
        let index = checked.index.index();
        Some(read_lines(record, &checked.kind, READ, |key| {
            index.reader.record(key).ok().flatten()
        }))
    })
}

/// The reading the index holds of exactly the file that was found.
pub fn with_record<T>(
    checked: &Stored,
    item: &Item,
    work: impl FnOnce(&jsr_record::Record<'_>) -> Option<T>,
) -> Option<T> {
    let index = checked.index.index();
    let served = index.ranked_place(&item.root, &item.path).ok()?.1.served?;
    if served.fingerprint != checked.fingerprint {
        return None;
    }
    let bytes = index.reader.record(&served.record).ok()??;
    work(&jsr_record::Record::read(&bytes, bytes.len(), Some(&served.record)).ok()?)
}

pub fn parsed_marks(record: &jsr_record::Record<'_>, text: &str) -> Option<Vec<jsr_record::Mark>> {
    let marks = record.parts.iter().find(|part| part.name == "marks");
    let marks = marks.map_or("", |part| std::str::from_utf8(part.bytes).unwrap_or(""));
    jsr_record::parse_marks(marks, text).ok()
}

/// Each file of an archive by itself, to be shown as it would be outside; what stands between
/// them as saved.
pub fn gathered(
    text: &str,
    members: &[jsr_engine::MemberText<'_>],
    marks: &[jsr_record::Mark],
    hidden: &[std::ops::Range<usize>],
) -> Gathered {
    let mut all = Gathered::new();
    let mut put = |kind: &str, range: std::ops::Range<usize>| {
        let Some(part) = text.get(range.clone()).filter(|t| !t.trim().is_empty()) else {
            return;
        };
        let within = |at: usize| at.clamp(range.start, range.end) - range.start;
        let marks: Vec<_> = marks
            .iter()
            .filter(|m| range.contains(&m.offset))
            .map(|m| jsr_record::Mark {
                offset: m.offset - range.start,
                kind: m.kind.clone(),
            })
            .collect();
        let hidden = hidden.iter().map(|h| (within(h.start), within(h.end)));
        all.push((
            kind.into(),
            part.into(),
            jsr_record::marks_text(&marks),
            hidden.filter(|(a, b)| a < b).collect(),
        ));
    };
    let mut done = 0;
    for m in members {
        put("zip", done..m.at.max(done));
        put("name", m.at..m.at + m.name.len());
        let path = Path::new(m.name);
        let kind = jsr_extract::Kind::of(path).map_or("text", |k| k.name());
        done = m.text.start;
        // An archive in it has files of its own.
        if jsr_engine::plant("desktop-zip-as-one-text") {
            put("zip", m.text.clone());
            done = m.text.end;
        } else if kind != "zip" {
            put(&shown_as(kind, path), m.text.clone());
            done = m.text.end;
        }
    }
    put("zip", done..text.len());
    all
}

/// A letter without words was read all the same: the small picture it was saved with is all there
/// is to see of it. Beside its words that says nothing more.
pub fn cover_alone(form: Option<&Form>, outcome: &str) -> bool {
    let none = form.is_some_and(|f| f.blocks.is_empty());
    ["full", "no-text"].contains(&outcome)
        && (none || form.is_some() && jsr_engine::plant("desktop-cover-beside-the-words"))
}

/// Whether something in it is called like a picture, or like a file that can be a scan.
fn pictured(form: &Form) -> bool {
    form.blocks.iter().any(|b| {
        let name: String = b.spans.iter().map(|s| s.text.as_str()).collect();
        let end = Path::new(name.trim()).extension().unwrap_or_default();
        matches!(b.shape, form::Shape::Heading(_))
            && ["jpg", "jpeg", "png", "webp", "tif", "tiff", "pdf"]
                .iter()
                .any(|kind| end.eq_ignore_ascii_case(kind))
    })
}

/// Whether something in it is a name and nothing more. The helper knows if it is locked.
pub fn bare(form: &Form) -> bool {
    let name = |b: Option<&form::Block>| matches!(b, Some(b) if matches!(b.shape, form::Shape::Heading(_)));
    let blocks = &form.blocks;
    (1..=blocks.len())
        .any(|n| name(blocks.get(n - 1)) && (n == blocks.len() || name(blocks.get(n))))
        && !jsr_engine::plant("desktop-locked-file-unasked")
}

/// What the files of an archive are called, as each is headed, in their order.
pub fn names(all: &Gathered) -> Vec<String> {
    let names = all.iter().filter(|(kind, ..)| kind == "name");
    let headed = names.flat_map(|(_, text, ..)| form::name(text).blocks);
    let words = |b: form::Block| b.spans.into_iter().map(|s| s.text).collect();
    headed.map(words).collect()
}

pub fn saved(
    checked: &Stored,
    item: &Item,
    (line, print, asked): (Option<usize>, Option<&str>, &str),
) -> Option<(Form, Option<MailPlace>)> {
    with_record(checked, item, |record| {
        let text = record.text().ok()??;
        let marks = parsed_marks(record, text)?;
        // Of thousands of mails the one that was found; without a line the first one.
        let mail = if jsr_engine::is_mailbox(&checked.kind) {
            jsr_engine::mail_at(record, text, line, print, asked)
        } else {
            None
        };
        let shown = mail.as_ref().map_or(0..text.len(), |m| m.range.clone());
        let within = |at: usize| at.clamp(shown.start, shown.end) - shown.start;
        let marks: Vec<_> = marks
            .into_iter()
            .filter(|m| shown.contains(&m.offset))
            .map(|m| jsr_record::Mark {
                offset: m.offset - shown.start,
                kind: m.kind,
            })
            .collect();
        let hidden: Vec<_> = checked
            .hidden
            .iter()
            .map(|h| within(h.start)..within(h.end))
            .filter(|h| !h.is_empty())
            .collect();
        let form = form::saved(&checked.kind, &text[shown], &marks, &hidden);
        Some((form, mail))
    })
}

pub fn beside(m: &MailPlace) -> Value {
    let list: Vec<_> = m
        .list
        .iter()
        .map(|m| json!({"line":m.line,"print":m.print,"subject":m.subject,"from":m.from,"date":m.date}))
        .collect();
    json!({"line":m.line,"print":m.print,"at":m.at,"of":m.of,"found":m.found,"before":m.before,"after":m.after,"beside":m.beside,"list":list})
}

pub fn known(checked: &Stored, item: &Item) -> Option<Known> {
    let (form, _) = saved(checked, item, (None, None, ""))?;
    with_record(checked, item, |record| {
        Some(Known {
            text: record.text().ok()??.to_owned(),
            hidden: checked.hidden.clone(),
            form,
        })
    })
}

/// The bytes on the disk are those the saved text was taken from.
pub fn unchanged(found: &Found) -> std::result::Result<(), Stop> {
    let file = found.original.reader().map_err(|_| Stop::from(NO_FILE))?;
    match same_bytes(file, &found.fingerprint) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Stop::Trouble("changed")),
        Err(_) => Err(NO_FILE.into()),
    }
}

pub fn same_bytes(mut file: impl Read, expected: &[u8; 32]) -> std::io::Result<bool> {
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            n => digest.update(&buffer[..n]),
        }
    }
    let same = <[u8; 32]>::from(digest.finalize()) == *expected;
    Ok(same || jsr_engine::plant("desktop-saved-text-unchecked"))
}

/// How a file is shown: Markdown is kept as plain text by the index and told by its name.
pub fn shown_as(kind: &str, path: &Path) -> String {
    let named = |ends: &[&str]| {
        path.extension()
            .is_some_and(|e| ends.iter().any(|end| e.eq_ignore_ascii_case(end)))
    };
    match kind {
        "html" => "web",
        "docx" => "word",
        "csv" | "tsv" => "table",
        "plain-note" => "plain",
        "text" if named(&["md", "markdown"]) => "note",
        "text" if named(&["txt", "log", "text"]) && !jsr_engine::plant("desktop-log-as-code") => {
            "plain"
        }
        "text" | "code" | "json" => "code",
        kind => kind,
    }
    .into()
}
