//! What a result says when its name matched and no line of its text did. The saved text
//! tells equal names apart; without one, the last check's outcome says why there is none.
use jsr_engine::Hidden;
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::identity::Result;

const CHARS: usize = 200;
/// Indexed words of one page's openings. A long text is not read again for one line of it.
pub const BUDGET: u64 = 400_000;

/// The first visible words, line by line. A line with hidden words never speaks for the file.
fn first_words(text: &str, hidden: &[Hidden]) -> Option<String> {
    let mut found = String::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let span = start..start + line.len();
        start = span.end;
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.chars().any(char::is_alphanumeric)
            || jsr_engine::unseen(text, span, hidden).is_some()
                && !jsr_engine::plant("desktop-opening-shows-hidden")
        {
            continue;
        }
        if !found.is_empty() {
            found.push_str(" … ");
        }
        found.push_str(&line);
        if let Some((end, _)) = found.char_indices().nth(CHARS) {
            found.truncate(end);
            found.push('…');
            break;
        }
    }
    (!found.is_empty()).then_some(found)
}

/// Whether nothing here can show this photo: settled by a run, or still waiting for one, as it
/// does for good without a scan reader. The system is asked only about a waiting photo.
fn no_photo_reader(place: &jsr_engine::Place, path: &[u8], reader: impl Fn() -> bool) -> bool {
    let photo = || {
        let end = path.get(path.len().saturating_sub(5)..).unwrap_or(path);
        end.eq_ignore_ascii_case(b".heic") || end.eq_ignore_ascii_case(b".heif")
    };
    let pages = &place.recognition;
    (jsr_scans::photo::unsupported(pages.reasons.keys())
        || pages.waiting != 0 && photo() && !reader())
        && !jsr_engine::plant("desktop-photo-reader-unnamed")
}

/// Whether there is something to say: of its text, or that a recording was not heard yet.
pub fn has(record: bool, path: &[u8]) -> bool {
    record || jsr_listen::is_sound(path, 1) && !jsr_engine::plant("desktop-recording-passed-over")
}

pub fn of(index: &jsr_engine::Index, root: &[u8], path: &[u8], left: &mut u64) -> Result<Value> {
    let failed = |e: jsr_engine::Error| e.to_string();
    let (folder, place) = index.ranked_place(root, path).map_err(failed)?;
    let pages = &place.recognition;
    let mut about = json!({"outcome":place.outcome,
        "recognition":{"waiting":pages.waiting,"failed":pages.failed,
            "no_photo_reader":no_photo_reader(&place, path, jsr_scans::photo::available)}});
    if jsr_engine::unheard(&place, path) && !jsr_engine::plant("desktop-recording-not-unheard") {
        about["unheard"] = json!(true);
    }
    let Some(served) = &place.served else {
        return Ok(about);
    };
    // A name hit can bypass grouping. Check the same identity before borrowing any text.
    if served.record.get(..32) != Some(served.fingerprint.as_slice())
        && !jsr_engine::plant("desktop-opening-borrows-record")
    {
        return Ok(about);
    }
    let words = served.lengths[1];
    if words > 0 && words <= *left {
        *left -= words;
        if let Some((_, Some(((text, hidden), _)))) =
            index.text_for_reading(folder, path, None).map_err(failed)?
        {
            let text = String::from_utf8(text).map_err(|e| e.to_string())?;
            about["text"] = json!(first_words(&text, &hidden));
        }
    }
    Ok(about)
}

/// The day a document says of itself, with the line that says it. Kept for the files read, so
/// typing on reads none of them again.
#[derive(Default)]
pub struct Dates {
    known: HashMap<(Vec<u8>, String, i128), Value>,
    /// Indexed words that may still be read for the page being answered.
    left: u64,
}

impl Dates {
    /// Words read for one page at most: a few milliseconds.
    const PAGE: u64 = 60_000;
    /// A longer document is not read for its day while somebody types.
    const FILE: u64 = 20_000;
    const KNOWN: usize = 4096;

    pub fn page(&mut self) {
        self.left = Self::PAGE;
    }

    /// `{"days":["2014-06-09"],"line":"…","named":true}`, two days where it reads two ways, else null.
    pub fn of(
        &mut self,
        index: &jsr_engine::Index,
        (root, path): (&[u8], &[u8]),
        (name, kind): (&str, &str),
    ) -> Result<Value> {
        // A mail says its day in a field of its own.
        let list = match jsr_api::gather::days::list_of_days(kind) {
            Some(list) if !matches!(kind, "mail" | "msg" | "mbox" | "pst") => list,
            _ => return Ok(Value::Null),
        };
        let failed = |e: jsr_engine::Error| e.to_string();
        let (folder, place) = index.ranked_place(root, path).map_err(failed)?;
        // As for the first words: only text that is this file's own.
        let Some(served) = place
            .served
            .as_ref()
            .filter(|s| s.record.get(..32) == Some(s.fingerprint.as_slice()))
        else {
            return Ok(Value::Null);
        };
        // The record, not the contents alone: a scan is shown before its pages are read.
        let key = (served.record.clone(), name.to_owned(), served.mtime);
        if let Some(known) = self.known.get(&key) {
            return Ok(known.clone());
        }
        let words = served.lengths[1];
        if words > self.left.min(Self::FILE) {
            return Ok(Value::Null);
        }
        self.left -= words;
        let mut found = Value::Null;
        if let Some((_, Some(((text, hidden), _)))) =
            index.text_for_reading(folder, path, None).map_err(failed)?
        {
            let text = String::from_utf8(text).map_err(|e| e.to_string())?;
            let seen = jsr_api::gather::visible(&text, &hidden);
            if let Some(said) = jsr_api::gather::dated(name, &seen, list, served.mtime) {
                let day = |(y, m, d): &(u16, u8, u8)| format!("{y:04}-{m:02}-{d:02}");
                found = json!({"days":said.days.iter().map(day).collect::<Vec<_>>()});
                if !said.line.is_empty() {
                    found["line"] = json!(said.line.chars().take(CHARS).collect::<String>());
                }
                if said.named {
                    found["named"] = json!(true);
                }
            }
        }
        if self.known.len() >= Self::KNOWN {
            self.known.clear();
        }
        self.known.insert(key, found.clone());
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_no_program_here_reads_is_told_apart_from_failed_pages()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use jsr_engine::{Engine, GeneratedSource, Index, Options, Place};
        use jsr_store::{Reader, Writer, memory::MemoryDisk};
        use std::sync::Arc;

        let disk = Arc::new(MemoryDisk::new());
        let source = GeneratedSource {
            files: 1,
            changed: 0,
        };
        Engine::on_disk(disk.clone(), Options::default())?.run(
            &["root".into()],
            &source,
            &mut std::io::sink(),
        )?;
        for (reason, told) in [
            ("the picture is broken", false),
            (jsr_scans::photo::NO_READER, true),
        ] {
            let mut writer = Writer::open(disk.clone(), Options::default().store())?;
            let row = writer.reader().range(Some(b"p"), Some(b"q"), 1)?.remove(0);
            let mut place = Place::decode(&row.1)?;
            place.recognition.failed = 1;
            place.recognition.reasons = [(format!("drawing failed {reason}"), 1)].into();
            writer.put(&row.0, &place.encode())?;
            writer.commit()?;
            drop(writer);
            let index = Index::reader(Reader::open(disk.clone(), Options::default().store())?)?;
            let about = of(
                &index,
                b"root",
                b"00000000/00000000.txt",
                &mut BUDGET.clone(),
            )?;
            assert_eq!(about["recognition"]["no_photo_reader"], told, "{reason}");
        }
        let index = Index::reader(Reader::open(disk, Options::default().store())?)?;
        let (_, mut place) = index.ranked_place(b"root", b"00000000/00000000.txt")?;
        place.recognition.reasons.clear();
        place.recognition.waiting = 1;
        assert!(no_photo_reader(&place, b"a/IMG_1.HEIC", || false));
        assert!(!no_photo_reader(&place, b"a/IMG_1.HEIC", || true));
        // Only such a photo is a reason to ask the system.
        let asked = std::cell::Cell::new(false);
        let reader = || !asked.replace(true);
        assert!(!no_photo_reader(&place, b"a/IMG_1.jpg", reader) && !asked.get());
        Ok(())
    }

    #[test]
    fn a_recording_says_that_nobody_heard_it_yet()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use jsr_engine::{Engine, GeneratedSource, Index, Options, Place};
        use jsr_store::{Reader, Writer, memory::MemoryDisk};
        use std::sync::Arc;

        let disk = Arc::new(MemoryDisk::new());
        let source = GeneratedSource {
            files: 1,
            changed: 0,
        };
        Engine::on_disk(disk.clone(), Options::default())?.run(
            &["root".into()],
            &source,
            &mut std::io::sink(),
        )?;
        let mut writer = Writer::open(disk.clone(), Options::default().store())?;
        let row = writer.reader().range(Some(b"p"), Some(b"q"), 1)?.remove(0);
        let mut place = Place::decode(&row.1)?;
        (place.kind, place.size, place.served) = ("unread-kind".into(), 9, None);
        let folder = row.0.len() - b"00000000/00000000.txt".len();
        for name in ["talk.m4a", "talk.xyz"] {
            let key = [&row.0[..folder], name.as_bytes()].concat();
            writer.put(&key, &place.encode())?;
        }
        writer.commit()?;
        drop(writer);
        let index = Index::reader(Reader::open(disk, Options::default().store())?)?;
        let unheard =
            |name: &[u8]| Ok::<_, String>(of(&index, b"root", name, &mut 0)?["unheard"].clone());
        // It has no record, and is asked about all the same.
        assert!(has(false, b"talk.m4a") && !has(false, b"talk.xyz") && has(true, b"talk.xyz"));
        assert_eq!(unheard(b"talk.m4a")?, true);
        assert_eq!(unheard(b"talk.xyz")?, Value::Null);
        assert_eq!(unheard(b"00000000/00000000.txt")?, Value::Null);
        Ok(())
    }

    #[test]
    fn opening_words_belong_to_the_listed_file()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use jsr_engine::{Engine, GeneratedSource, Index, Options, Place};
        use jsr_store::{Reader, Writer, memory::MemoryDisk};
        use std::sync::Arc;

        let disk = Arc::new(MemoryDisk::new());
        let source = GeneratedSource {
            files: 2,
            changed: 0,
        };
        Engine::on_disk(disk.clone(), Options::default())?.run(
            &["root".into()],
            &source,
            &mut std::io::sink(),
        )?;
        let read = |left: &mut u64| -> std::result::Result<_, Box<dyn std::error::Error>> {
            let index = Index::reader(Reader::open(disk.clone(), Options::default().store())?)?;
            Ok(of(&index, b"root", b"00000000/00000000.txt", left)?)
        };
        let mut left = BUDGET;
        let healthy = read(&mut left)?;
        assert_eq!(healthy["text"], "generated 00000000 alpha");
        assert!(left < BUDGET);

        // Only the record key now points at the second file.
        let mut writer = Writer::open(disk.clone(), Options::default().store())?;
        let rows = writer.reader().range(Some(b"p"), Some(b"q"), 2)?;
        let mut first = Place::decode(&rows[0].1)?;
        let other = Place::decode(&rows[1].1)?
            .served
            .ok_or("missing second record")?;
        let served = first.served.as_mut().ok_or("missing first record")?;
        assert_ne!(served.fingerprint, other.fingerprint);
        served.record = other.record;
        writer.put(&rows[0].0, &first.encode())?;
        writer.commit()?;
        drop(writer);

        let remaining = left;
        let inconsistent = read(&mut left)?;
        assert_eq!(inconsistent["text"], Value::Null);
        assert_eq!(inconsistent["outcome"], healthy["outcome"]);
        assert_eq!(left, remaining);
        Ok(())
    }

    #[test]
    fn a_line_with_hidden_words_says_no_day() {
        let text = "Paid on 3 March 2020\nMarienhafen, 24 April 2024\n";
        let hidden = [Hidden {
            start: 0,
            end: 20,
            tokens: "small".into(),
        }];
        assert_eq!(
            jsr_api::gather::visible(text, &hidden),
            "Marienhafen, 24 April 2024\n"
        );
        assert_eq!(jsr_api::gather::visible(text, &[]), text);
    }

    #[test]
    fn the_first_visible_words_speak_for_a_file_and_hidden_ones_never_do() {
        let text = "secret draft\n\n ---- \nInterview  Carstens\n14 October\n";
        let hidden = [Hidden {
            start: 0,
            end: 12,
            tokens: "small".into(),
        }];
        assert_eq!(
            first_words(text, &hidden).as_deref(),
            Some("Interview Carstens … 14 October")
        );
        assert_eq!(first_words(" \n--\n", &[]), None);
        let long = first_words(&"žaba ".repeat(100), &[]).unwrap_or_default();
        assert_eq!(long.chars().count(), CHARS + 1);
    }
}
