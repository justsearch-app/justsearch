//! Explicit, bounded stored readings: the words under a result, and what a file says of itself.
//! Of the original only its size and time are looked at, to say whether it changed since the
//! last check; never its bytes.
use crate::{
    desk::post,
    identity::{Item, Result},
    search::Rack,
};
use jsr_sys::window::Port;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::mpsc::{self, SyncSender},
    thread,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub(super) id: u32,
    ticket: String,
    #[serde(default)]
    line: usize,
    jump: Option<String>,
    /// Only this mail of a mailbox, by its number: never its neighbours' text.
    mail: Option<u64>,
    /// Of a mailbox found by its name under a filter by days: only a mail from this day to that one.
    days: Option<[Option<String>; 2]>,
}

#[derive(Clone)]
pub struct Reader(SyncSender<(Read, Item)>);
impl Reader {
    pub fn start(port: Port, programs: PathBuf) -> std::io::Result<Self> {
        let (sender, recv) = mpsc::sync_channel::<(Read, Item)>(4);
        thread::Builder::new().name("letter-read".into()).spawn(move||{
            for (request,item) in recv{
                let result=read(&programs,&item,&request);
                let response=match result{
                    Ok(body)=>json!({"kind":"reading","id":request.id,"ticket":request.ticket,"body":body}),
                    Err(message)=>json!({"kind":"reading","id":request.id,"ticket":request.ticket,"error":message}),
                };
                post(&port,response);
            }
        })?;
        Ok(Self(sender))
    }
    pub fn send(&self, request: Read, rack: &Rack, port: &Port) {
        let id = request.id;
        let key = request.ticket.clone();
        let queued = rack.find(&key).and_then(|item| {
            self.0.try_send((request, item)).map_err(|_| {
                "The previous readings are still opening. Try again shortly.".to_string()
            })
        });
        if let Err(message) = queued {
            post(
                port,
                json!({"kind":"reading","id":id,"ticket":key,"error":message}),
            )
        }
    }
}

fn read(programs: &std::path::Path, item: &Item, request: &Read) -> Result<Value> {
    let (mine, index) = item.recorded(programs)?;
    // One mail alone: its own lines.
    let mail = match request.mail {
        None => match &request.days {
            None => None,
            Some(days) => {
                let list = item.mails(&index, jsr_engine::MailsAsked::Every)?;
                let mails = list.map_or_else(Vec::new, |list| list.mails);
                Some(newest_of(mails, days).ok_or("No mail in this mailbox is from these days.")?)
            }
        },
        Some(n) => Some(
            item.mails(&index, jsr_engine::MailsAsked::Number(n))?
                .and_then(|list| list.mails.into_iter().next())
                .ok_or("This mail is no longer in the saved reading. Search again.")?,
        ),
    };
    // A name can show its first recorded cells. A cited workbook must show this exact
    // stored position instead; never switch to the first sheet if the jump is hidden.
    let cell_focus = if mail.is_some() {
        None
    } else if let Some(token) = request.jump.as_deref() {
        let mut f = token.split(':');
        let version = f.next();
        let from = f.next().and_then(|n| n.parse::<usize>().ok());
        let to = f.next().and_then(|n| n.parse::<usize>().ok());
        match (from, to) {
            (Some(a), Some(b))
                if a < b
                    && f.next().is_none()
                    && version.is_some()
                    && version == item.version.as_deref() =>
            {
                Some(jsr_engine::SheetFocus::Byte(a))
            }
            _ => None,
        }
    } else if request.line <= 1 {
        Some(jsr_engine::SheetFocus::First)
    } else {
        None
    };
    let reading = item.read_for_display(&index, cell_focus)?;
    let row: Value = serde_json::from_str(&reading.row).map_err(|e| e.to_string())?;
    let mut body = json!({"limits":crate::limits::limits(&reading, &row)});
    if let Some(m) = &mail {
        body["mail"] = json!({"line":m.lines.0});
    }
    for (key, property) in [
        ("creator_property", reading.saved_creator.as_ref()),
        ("from_property", reading.saved_mail_from.as_ref()),
        ("subject_property", reading.saved_mail_subject.as_ref()),
    ] {
        if let Some(property) = property {
            use jsr_engine::SavedPropertyValue;
            body[key] = match property {
                SavedPropertyValue::Value(value) => json!({"value":value}),
                SavedPropertyValue::Unavailable => json!({}),
                SavedPropertyValue::TooLong => json!({"long":true}),
            };
        }
    }
    if let Some(scans) = reading.saved_mail_scans.as_ref() {
        body["scan_labels"] = json!({"total":scans.total_labels, "first":scans.first});
    }
    if let Some(grid) = reading.sheet.as_ref() {
        let cells: Vec<_> = grid
            .cells
            .iter()
            .map(|c| json!({"r":c.row,"c":c.column,"v":c.value,"cited":c.cited}))
            .collect();
        body["sheet"] = json!({"name":grid.sheet,"cells":cells,"whole":grid.whole});
    }
    if let Some(whole) = reading.text.as_deref() {
        // A mail is read as a text of its own lines; positions stay those of the mailbox.
        let (text, lines_before, bytes_before) = match &mail {
            None => (whole, 0, 0),
            Some(m) => mail_text(whole, m.lines)
                .ok_or("This mail is no longer in the saved reading. Search again.")?,
        };
        let line = match (&mail, request.mail) {
            (Some(m), None) => m.lines.0,
            _ => request.line.max(1),
        };
        let (chunk, start) =
            piece(text, line.checked_sub(lines_before).ok_or(PLACE)?).ok_or(PLACE)?;
        body["from"] = json!(line);
        body["text"] = json!(chunk);
        let first = start + bytes_before;
        let end = first + chunk.len();
        let hidden: Vec<_> = reading
            .hidden
            .iter()
            .filter(|h| h.start < end && first < h.end)
            .take(1000)
            .map(|h| json!([h.start.saturating_sub(first), h.end.min(end) - first]))
            .collect();
        body["hidden"] = json!(hidden);
    }
    if let Some(since) = since_last_check(item, &row) {
        body["since"] = json!(since);
    }
    item.check(&mine)?;
    Ok(body)
}

/// The newest mail from the first of these days to the last, either of which may be open.
fn newest_of(
    mails: Vec<jsr_engine::MailEntry>,
    [from, to]: &[Option<String>; 2],
) -> Option<jsr_engine::MailEntry> {
    let asked = |mail: &jsr_engine::MailEntry| {
        mail.date.as_ref().is_some_and(|day| {
            from.as_ref().is_none_or(|from| day >= from) && to.as_ref().is_none_or(|to| day <= to)
        }) || jsr_engine::plant("desktop-unfolded-mail-of-any-day")
    };
    let asked = mails.into_iter().filter(asked);
    asked.max_by(|a, b| a.date.cmp(&b.date))
}

const VIEW: usize = 16 * 1024;
const LINES: usize = 240;
const PLACE: &str = "This place is no longer in the saved reading. Search again to choose it.";

/// As much of a text as a window shows, from this line on (counting from one), and the byte it
/// starts at; `None` when the text has no such line.
fn piece(text: &str, line: usize) -> Option<(&str, usize)> {
    let start = match line {
        0 => return None,
        1 => 0,
        n => text.match_indices('\n').nth(n - 2)?.0 + 1,
    };
    if start > 0 && start == text.len() {
        return None;
    }
    let most = text.floor_char_boundary(start.saturating_add(VIEW));
    let bytes = (text[start..most].split_inclusive('\n').take(LINES))
        .map(str::len)
        .sum::<usize>();
    Some((&text[start..start + bytes], start))
}

/// The lines `first..=last` (counting from one) of a text, with how many lines and bytes
/// come before them; `None` when the text has no such lines.
pub(crate) fn mail_text(text: &str, (first, last): (usize, usize)) -> Option<(&str, usize, usize)> {
    if first == 0 || last < first {
        return None;
    }
    let mut starts = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1));
    let start = starts.nth(first - 1).filter(|&s| s < text.len())?;
    let end = starts.nth(last - first).unwrap_or(text.len());
    Some((&text[start..end], first - 1, start))
}

/// Whether the file is gone or changed since the last check saw it, by one look at its
/// size and modification time. Nothing when it can't be told: its whole place is away, or
/// the check recorded no time.
fn since_last_check(item: &Item, row: &Value) -> Option<&'static str> {
    if crate::original::is_gone(item) {
        return Some("gone");
    }
    let now = item.path().ok()?.symlink_metadata().ok()?;
    changed(row, now.len(), now.modified().ok()?).then_some("changed")
}

fn changed(row: &Value, size: u64, modified: std::time::SystemTime) -> bool {
    let seen = row["mtime"].as_i64().map(i128::from);
    let size_seen = row["size"].as_u64();
    seen.is_some_and(|t| t != jsr_sys::nanos(modified)) || size_seen.is_some_and(|n| n != size)
}

#[cfg(test)]
mod piece_tests {
    use super::{LINES, VIEW, piece};

    #[test]
    fn a_piece_starts_at_its_line_and_ends_at_a_whole_character() {
        assert_eq!(piece("", 1), Some(("", 0)));
        assert_eq!(piece("eins\nzwei\ndrei", 2), Some(("zwei\ndrei", 5)));
        assert_eq!(piece("eins\n", 2), None, "nothing follows the last line");
        assert_eq!(piece("eins", 0), None);
        assert_eq!(piece("eins", 3), None);
        let long = format!("a{}", "🌅".repeat(VIEW));
        let (text, start) = piece(&long, 1).unwrap();
        assert_eq!((text.len(), start), (VIEW - 3, 0));
        let many = "x\n".repeat(LINES + 9);
        assert_eq!(piece(&many, 5), Some((&many[8..8 + LINES * 2], 8)));
    }
}

#[cfg(test)]
mod since_tests {
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn a_file_differs_from_the_last_check_by_size_or_time() {
        // Windows keeps times in steps of 100 nanoseconds.
        let (time, step) = if cfg!(windows) {
            (1_772_445_600_123_456_700, 100)
        } else {
            (1_772_445_600_123_456_789, 1)
        };
        let (at, step) = (
            UNIX_EPOCH + Duration::from_nanos(time),
            Duration::from_nanos(step),
        );
        let row = serde_json::json!({"size":120,"mtime":time});
        assert!(!super::changed(&row, 120, at));
        assert!(
            super::changed(&row, 121, at),
            "overwritten with other bytes"
        );
        assert!(super::changed(&row, 120, at + step), "saved again");
        assert!(
            !super::changed(&serde_json::json!({}), 5, at),
            "nothing recorded, nothing said"
        );
    }
}

#[cfg(test)]
mod mail_tests {
    #[test]
    fn a_mailbox_under_a_filter_by_days_unfolds_its_newest_mail_of_those() {
        let mail = |number: u64, date: Option<&str>| jsr_engine::MailEntry {
            number,
            subject: String::new(),
            from: String::new(),
            date: date.map(str::to_owned),
            lines: (1, 1),
            words: 0,
            print: String::new(),
        };
        let all = || {
            vec![
                mail(1, Some("2019-05-03")),
                mail(2, Some("2024-06-20")),
                mail(3, Some("2024-06-12")),
                mail(4, None),
                mail(5, Some("2026-10-01")),
            ]
        };
        let of = |from: Option<&str>, to: Option<&str>| {
            let days = [from.map(str::to_owned), to.map(str::to_owned)];
            super::newest_of(all(), &days).map(|mail| mail.number)
        };
        assert_eq!(of(Some("2024-06-01"), Some("2024-06-20")), Some(2));
        assert_eq!(of(Some("2024-06-12"), Some("2024-06-12")), Some(3));
        assert_eq!(of(None, Some("2020-01-01")), Some(1));
        assert_eq!(of(Some("2025-01-01"), None), Some(5));
        assert_eq!(of(Some("2025-01-01"), Some("2025-12-31")), None);
    }

    #[test]
    fn a_mail_is_only_its_own_lines() {
        let text = "From a\nSubject: one\nbody one\nFrom b\nSubject: two\nbody two";
        assert_eq!(
            super::mail_text(text, (4, 6)),
            Some(("From b\nSubject: two\nbody two", 3, 29))
        );
        assert_eq!(
            super::mail_text(text, (1, 3)),
            Some(("From a\nSubject: one\nbody one\n", 0, 0))
        );
        assert_eq!(
            super::mail_text(text, (2, 2)),
            Some(("Subject: one\n", 1, 7))
        );
        assert_eq!(super::mail_text(text, (7, 8)), None, "past the end");
        assert_eq!(super::mail_text(text, (0, 2)), None);
        assert_eq!(super::mail_text(text, (3, 2)), None);
    }
}
