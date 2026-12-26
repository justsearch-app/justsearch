//! A mailbox reading's mails for Read and assistants: the mails that hold a question's words
//! best, chosen as the row's mail is (citations `mail_order`), or one mail by its number.
use super::{Index, Result};
use crate::{Folder, citations, messages};
use sha2::{Digest, Sha256};

/// Which mails of a mailbox are asked for.
#[derive(Clone, Copy, Debug)]
pub enum MailsAsked<'q> {
    /// Those holding this question's words best, at most twenty, best first.
    Matching(&'q str),
    /// The mail at this place in the mailbox, counting from one.
    Number(u64),
    /// All of them, in the order of the mailbox.
    Every,
    /// The mail that was seen before, wherever it stands now; none rather than one like it.
    Again(MailSeen<'q>),
}

/// What tells a mail again after its mailbox changed.
#[derive(Clone, Copy, Debug)]
pub struct MailSeen<'q> {
    /// Its place then: only a hint, a mailbox put in order gives it to another mail.
    pub number: u64,
    /// As `mail_name` shortens them.
    pub subject: &'q str,
    pub from: &'q str,
    pub date: Option<&'q str>,
    pub print: &'q str,
    pub reader: &'q str,
    /// The mailbox file still has the bytes it had then.
    pub same_file: bool,
}

const NAME: usize = 200;

/// A subject or sender as it is remembered: one line, never longer than this.
pub fn mail_name(text: &str) -> String {
    let clean = |c: char| if c.is_control() { ' ' } else { c };
    text.trim().chars().take(NAME).map(clean).collect()
}

/// Which reader made a text, as it is remembered beside a mail: never longer than a name. A
/// mailbox with pictures names every program that read them; that is known by its hash.
fn reader_name(reader: &[u8]) -> String {
    let name = String::from_utf8_lossy(reader);
    if mail_name(&name) == name || crate::plant("mail-reader-named-in-full") {
        name.into_owned()
    } else {
        crate::hex(&Sha256::digest(reader))
    }
}

/// One mail of a mailbox reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailEntry {
    /// Its place in the mailbox, counting from one.
    pub number: u64,
    pub subject: String,
    pub from: String,
    /// `YYYY-MM-DD`, when the mail says.
    pub date: Option<String>,
    /// Its first and last line in the stored text, counting from one.
    pub lines: (usize, usize),
    /// How many of the asked words it holds.
    pub words: u32,
    /// The SHA-256 of its stored text: the same mail read the same way, wherever it stands.
    pub print: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailList {
    /// Which reader made the stored text: another one can word the same mail differently.
    pub reader: String,
    pub mails: Vec<MailEntry>,
    /// How many mails hold every asked word, and how many hold any of them.
    pub holding_all: usize,
    pub holding_any: usize,
    /// How many different words were asked.
    pub words: u32,
}

impl Index {
    /// The place's row, and its mails as asked; `None` for a place that is no mailbox
    /// reading with a message map.
    pub fn mails(
        &self,
        folder: &Folder,
        path: &[u8],
        asked: MailsAsked<'_>,
    ) -> Result<Option<(String, Option<MailList>)>> {
        let found = self.text_place(folder, path, |p| {
            self.read_served_text(p, |text, record| -> Option<Result<MailList>> {
                if !record.maker.starts_with(b"mbox ") && !record.maker.starts_with(b"pst ") {
                    return None;
                }
                let map = record
                    .parts
                    .iter()
                    .find(|part| part.name == messages::PART)
                    .and_then(|part| std::str::from_utf8(part.bytes).ok())?;
                let all = messages::parse(map, text)?;
                Some(list(text, map, &all, asked, record.maker))
            })
        })?;
        Ok(match found {
            None => None,
            Some((row, list)) => Some((row, list.flatten().transpose()?)),
        })
    }
}

/// One mail of a mailbox, and which come before and after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailPlace {
    /// Where it stands in the text.
    pub range: std::ops::Range<usize>,
    /// Its first line, counting from one.
    pub line: usize,
    /// Its place, counting from one, and among how many.
    pub at: usize,
    pub of: usize,
    /// Those are the mails holding the asked words, best first; otherwise all of the mailbox.
    pub found: bool,
    /// As in `MailEntry`; empty for what stands after the last mail.
    pub print: String,
    /// The first lines of the mails beside it.
    pub before: Option<usize>,
    pub after: Option<usize>,
    /// The prints of these two: by the time one of them is asked for, its line can be another's.
    pub beside: [Option<String>; 2],
    /// Its place in the mailbox, counting from one.
    pub number: Option<usize>,
    /// The mails holding the asked words, best first.
    pub list: Vec<MailNear>,
}

/// A mail as it stands in the list of those that were found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailNear {
    /// Its first line, counting from one.
    pub line: usize,
    /// As in `MailEntry`.
    pub print: String,
    pub subject: String,
    pub from: String,
    /// `YYYY-MM-DD`, when the mail says.
    pub date: Option<String>,
}

/// The mail of a mailbox reading that holds this line, the first one without a line. For a line
/// after the last mail, among what was read from pictures in them, only that text. With a print
/// only the mail that has it, wherever it stands.
pub fn mail_at(
    record: &jsr_record::Record<'_>,
    text: &str,
    line: Option<usize>,
    print: Option<&str>,
    asked: &str,
) -> Option<MailPlace> {
    let part = record
        .parts
        .iter()
        .find(|part| part.name == messages::PART)?;
    let map = std::str::from_utf8(part.bytes).ok()?;
    let line = match print {
        Some(print) => Some(line_of(text, map, line, print)?),
        None => line,
    };
    place(text, map, line, asked)
}

/// The first line of the mail with this print: the one at this line, if it is that one.
fn line_of(text: &str, map: &str, line: Option<usize>, known: &str) -> Option<usize> {
    let all = messages::parse(map, text)?;
    let is =
        |mail: &usize| print(text, &all[*mail]) == known || crate::plant("mail-shown-by-its-line");
    let here = messages::with_line(&all, text, line.unwrap_or(1)).filter(is);
    let start = all[here.or_else(|| (0..all.len()).find(is))?].range.start;
    Some(line_numbers(text, [start].into_iter())[&start])
}

fn place(text: &str, map: &str, line: Option<usize>, asked: &str) -> Option<MailPlace> {
    let all = messages::parse(map, text)?;
    let Some(mail) = messages::with_line(&all, text, line.unwrap_or(1)) else {
        let end = all.last()?.range.end;
        let start = end + text[end..].find(|c| c != '\n')?;
        return Some(MailPlace {
            range: start..text.len(),
            line: line_numbers(text, [start].into_iter())[&start],
            at: 0,
            of: 0,
            found: false,
            print: String::new(),
            before: None,
            after: None,
            beside: [None, None],
            number: None,
            list: Vec::new(),
        });
    };
    // A question it doesn't hold, or none: its neighbours in the mailbox.
    let best = super::parse(asked, None)
        .ok()
        .filter(|_| !asked.trim().is_empty() && !crate::plant("mails-beside-in-file-order"))
        .map(|(query, _)| {
            let (breaks, heads) = messages::mailbox(Some(map), text);
            citations::matching_mails(text, &breaks, &heads, &query.compile()).best
        })
        .and_then(|best| {
            let at = best.iter().position(|&(m, _)| m == mail)?;
            Some((best, at))
        });
    let beside = |by: isize| match &best {
        Some((best, at)) => Some(best.get(at.checked_add_signed(by)?)?.0),
        None => mail.checked_add_signed(by).filter(|&m| m < all.len()),
    };
    let start = |m: usize| all[m].range.start;
    let (before, after) = (beside(-1), beside(1));
    let known = |m: usize| match crate::plant("mail-beside-under-this-print") {
        true => print(text, &all[mail]),
        false => print(text, &all[m]),
    };
    let prints = [before.map(known), after.map(known)];
    let (before, after) = (before.map(start), after.map(start));
    let found = || best.iter().flat_map(|(best, _)| best.iter().map(|b| b.0));
    let lines = line_numbers(
        text,
        [Some(start(mail)), before, after]
            .into_iter()
            .flatten()
            .chain(found().map(start)),
    );
    let mut found: Vec<_> = found().collect();
    if crate::plant("mail-list-in-file-order") {
        found.sort_unstable();
    }
    let list = found.into_iter().map(|m| MailNear {
        line: lines[&start(m)],
        print: known(m),
        subject: all[m].subject.to_owned(),
        from: all[m].from.to_owned(),
        date: all[m].date.map(str::to_owned),
    });
    Some(MailPlace {
        range: all[mail].range.clone(),
        line: lines[&start(mail)],
        at: best.as_ref().map_or(mail, |b| b.1) + 1,
        of: best.as_ref().map_or(all.len(), |b| b.0.len()),
        found: best.is_some(),
        print: print(text, &all[mail]),
        before: before.map(|b| lines[&b]),
        after: after.map(|a| lines[&a]),
        beside: prints,
        number: Some(all[mail].number),
        list: list.collect(),
    })
}

fn list(
    text: &str,
    map: &str,
    all: &[messages::Message<'_>],
    asked: MailsAsked<'_>,
    reader: &[u8],
) -> Result<MailList> {
    let one = |mail: Option<usize>| {
        let chosen = mail.into_iter().map(|i| (i, 0)).collect();
        (chosen, MailList::default())
    };
    let (chosen, mut out) = match asked {
        MailsAsked::Every => (
            (0..all.len()).map(|i| (i, 0)).collect(),
            MailList::default(),
        ),
        MailsAsked::Again(seen) => one(again(text, all, &seen, reader)),
        MailsAsked::Number(n) => one(all.iter().position(|m| m.number as u64 == n)),
        MailsAsked::Matching(question) => {
            let (query, _) = super::parse(question, None)?;
            let (breaks, heads) = messages::mailbox(Some(map), text);
            let found = citations::matching_mails(text, &breaks, &heads, &query.compile());
            (
                found.best,
                MailList {
                    reader: String::new(),
                    mails: Vec::new(),
                    holding_all: found.all,
                    holding_any: found.any,
                    words: found.words,
                },
            )
        }
    };
    let chosen: Vec<_> = chosen
        .into_iter()
        .filter_map(|(i, words)| all.get(i).map(|m| (m, words)))
        .collect();
    let lines = line_numbers(
        text,
        chosen.iter().flat_map(|(m, _)| {
            [
                m.range.start,
                m.range.end.saturating_sub(1).max(m.range.start),
            ]
        }),
    );
    out.reader = reader_name(reader);
    out.mails = chosen
        .iter()
        .map(|(m, words)| MailEntry {
            number: m.number as u64,
            subject: m.subject.to_owned(),
            from: m.from.to_owned(),
            date: m.date.map(str::to_owned),
            lines: (
                lines[&m.range.start],
                lines[&m.range.end.saturating_sub(1).max(m.range.start)],
            ),
            words: *words,
            print: print(text, m),
        })
        .collect();
    Ok(out)
}

pub(crate) fn print(text: &str, mail: &messages::Message<'_>) -> String {
    let own = text.get(mail.range.clone()).unwrap_or_default();
    crate::hex(&Sha256::digest(own.trim().as_bytes()))
}

/// By its own text; of two that say the same the one nearer to its old place. In the very same
/// file only another reader can have worded it anew, and there it still has its place and its
/// name. Anything else would be a guess, and another mail in its card: then it is gone.
fn again(
    text: &str,
    all: &[messages::Message<'_>],
    seen: &MailSeen<'_>,
    reader: &[u8],
) -> Option<usize> {
    if crate::plant("mail-again-by-its-number") {
        return all.iter().position(|m| m.number as u64 == seen.number);
    }
    let far = |i: &usize| (all[*i].number as u64).abs_diff(seen.number);
    let same = (0..all.len()).filter(|&i| print(text, &all[i]) == seen.print);
    if let Some(mail) = same.min_by_key(far) {
        return Some(mail);
    }
    let named = |i: &usize| {
        let mail = &all[*i];
        mail.date == seen.date
            && mail_name(mail.subject) == seen.subject
            && mail_name(mail.from) == seen.from
    };
    if crate::plant("mail-again-by-its-name") {
        return (0..all.len()).find(named);
    }
    if crate::plant("mail-again-after-an-update") && reader_name(reader) != seen.reader {
        let mut alike = (0..all.len()).filter(named);
        return alike.next().filter(|_| alike.next().is_none());
    }
    if !seen.same_file || reader_name(reader) == seen.reader {
        return None;
    }
    (0..all.len()).find(|i| far(i) == 0 && named(i))
}

/// The line, counting from one, of each byte offset, in one pass up to the last of them.
fn line_numbers(
    text: &str,
    offsets: impl Iterator<Item = usize>,
) -> std::collections::BTreeMap<usize, usize> {
    let mut offsets: Vec<usize> = offsets.collect();
    offsets.sort_unstable();
    offsets.dedup();
    let (mut at, mut line) = (0, 1);
    offsets
        .into_iter()
        .map(|offset| {
            let offset = offset.min(text.len());
            line += text.as_bytes()[at..offset]
                .iter()
                .filter(|&&b| b == b'\n')
                .count();
            at = offset;
            (offset, line)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mailbox reading of these mails, as subject, sender, day and body.
    fn mailbox(mails: &[(&str, &str, &str, &str)]) -> (String, String) {
        let (mut text, mut map) = (String::new(), String::new());
        for (i, (subject, from, day, body)) in mails.iter().enumerate() {
            let start = text.len();
            text += subject;
            let name = text.len();
            text += "\nFrom: ";
            let sender = text.len();
            text += from;
            let end = text.len();
            text += &format!(" · {day}\n{body}");
            map += &format!(
                "{start} {} {start} {name} {sender} {end} {} {day} {} {} 1\n",
                text.len(),
                i + 1,
                i * 10,
                i * 10 + 9
            );
            text += "\n\n";
        }
        (text, map)
    }

    #[test]
    fn a_mail_is_found_again_as_itself_or_not_at_all() {
        let day = "2025-02-10";
        let (a, b) = (
            ("Tickets", "Rail <t@rail.example>", day, "Coach 7"),
            ("Tickets", "Rail <t@rail.example>", day, "Coach 9"),
        );
        let other = ("Garden", "Ida", "2025-03-01", "Beans");
        let ask = |mails: &[(&str, &str, &str, &str)], asked, reader: &[u8]| {
            let (text, map) = mailbox(mails);
            let all = messages::parse(&map, &text).unwrap();
            let list = list(&text, &map, &all, asked, reader).unwrap();
            let line = |m: &MailEntry| text.lines().nth(m.lines.0 + 1).unwrap().to_owned();
            let one = list.mails.first();
            one.map(|m| (m.number, line(m), m.print.clone()))
        };
        let seen = ask(&[a, b, other], MailsAsked::Number(2), b"mbox 14").unwrap();
        assert_eq!((seen.0, &*seen.1), (2, "Coach 9"));
        let again = |mails: &[(&str, &str, &str, &str)], reader: &[u8], same_file| {
            let kept = MailSeen {
                number: 2,
                subject: a.0,
                from: a.1,
                date: Some(day),
                print: &seen.2,
                reader: "mbox 14",
                same_file,
            };
            ask(mails, MailsAsked::Again(kept), reader).map(|m| (m.0, m.1))
        };
        let nine = |n| Some((n, "Coach 9".to_owned()));
        // The mailbox grew, or was put in order: another mail has its number now.
        assert_eq!(again(&[a, b, other, other], b"mbox 14", false), nine(2));
        assert_eq!(again(&[b, other], b"mbox 14", false), nine(1));
        assert_eq!(again(&[a, other, b, b], b"mbox 14", false), nine(3));
        // Deleted: the other mail of that day is not it, whatever its number.
        assert_eq!(again(&[a, other], b"mbox 14", false), None);
        assert_eq!(again(&[other, a], b"mbox 14", false), None);
        // Another reader words it differently.
        let new = ("Tickets", "Rail <t@rail.example>", day, "Coach nine");
        let read = |n| Some((n, "Coach nine".to_owned()));
        assert_eq!(again(&[a, new], b"mbox 15", true), read(2), "same file");
        assert_eq!(again(&[a, new], b"mbox 15", false), None, "either of them");
        assert_eq!(again(&[other, other, new], b"mbox 15", false), None);
        assert_eq!(again(&[a, new], b"mbox 14", true), None);
        let long = "x\t".repeat(300);
        assert_eq!(mail_name(&long), "x ".repeat(100));
        // Many programs read a mailbox with pictures; it is remembered no longer than a name.
        let many = format!("mbox 15 + pictures {}", "tesseract ".repeat(40));
        let reader = |many: &str| {
            let (text, map) = mailbox(&[a]);
            let all = messages::parse(&map, &text).unwrap();
            let one = MailsAsked::Number(1);
            let list = list(&text, &map, &all, one, many.as_bytes()).unwrap();
            list.reader
        };
        assert_eq!(reader("mbox 14"), "mbox 14");
        assert_eq!(mail_name(&reader(&many)), reader(&many));
        assert_ne!(reader(&many), reader(&(many.clone() + "5")));
    }

    #[test]
    fn a_mail_deleted_after_an_update_is_gone_and_no_other_mail() {
        let day = "2025-02-10";
        let (a, b) = (
            ("Re: Plan", "Anna", day, "Alpha"),
            ("Re: Plan", "Anna", day, "Bravo"),
        );
        let ask = |mails: &[(&str, &str, &str, &str)], asked, reader: &[u8]| {
            let (text, map) = mailbox(mails);
            let all = messages::parse(&map, &text).unwrap();
            let list = list(&text, &map, &all, asked, reader).unwrap();
            let line = |m: &MailEntry| text.lines().nth(m.lines.0 + 1).unwrap().to_owned();
            let one = list.mails.first();
            one.map(|m| (line(m), m.print.clone()))
        };
        let seen = ask(&[a, b], MailsAsked::Number(2), b"mbox 15-raaaaaaaa").unwrap();
        // With text in pictures its name is too long, and what is kept of it is a hash.
        let long = format!("mbox 15-raaaaaaaa + pictures {}", "tesseract ".repeat(40));
        let [short, longer, other] = ["mbox 15-raaaaaaaa", &long, "mbox 15-rbbbbbbbb"];
        let readers = [
            (short, short),
            (short, other),
            (short, longer),
            (longer, longer),
            (longer, other),
        ]
        .map(|(was, now)| (reader_name(was.as_bytes()), now));
        for (was, reader) in &readers {
            let kept = MailSeen {
                number: 2,
                subject: b.0,
                from: b.1,
                date: Some(day),
                print: &seen.1,
                reader: was,
                same_file: false,
            };
            let both = ask(&[a, b], MailsAsked::Again(kept), reader.as_bytes());
            assert_eq!(both.map(|m| m.0).as_deref(), Some("Bravo"), "{reader}");
            let left = ask(&[a], MailsAsked::Again(kept), reader.as_bytes());
            assert_eq!(left, None, "{reader}");
        }
    }

    #[test]
    fn a_mail_named_by_its_print_is_shown_wherever_it_stands() {
        let mail = |body| ("Plan", "Anna", "2025-02-10", body);
        let (text, map) = mailbox(&[mail("one"), mail("two"), mail("three")]);
        let all = messages::parse(&map, &text).unwrap();
        let of = |mail: usize| print(&text, &all[mail]);
        // Lines 1, 5 and 9; the line that is told is the one it had before.
        for (line, mail, first) in [
            (Some(5), 1, 5),
            (Some(1), 2, 9),
            (None, 0, 1),
            (Some(99), 1, 5),
        ] {
            assert_eq!(line_of(&text, &map, line, &of(mail)), Some(first));
        }
        assert_eq!(place(&text, &map, Some(9), "").unwrap().print, of(2));
        assert_eq!(line_of(&text, &map, Some(5), "no such print"), None);
    }

    fn ask(text: &str, map: &str, reader: &str, asked: MailsAsked<'_>) -> Option<MailEntry> {
        let all = messages::parse(map, text)?;
        let list = list(text, map, &all, asked, reader.as_bytes()).ok()?;
        list.mails.into_iter().next()
    }

    /// Mails come, go and are put in order, and readers of another name or wording read them.
    #[test]
    fn whatever_becomes_of_its_mailbox_a_kept_mail_is_itself_or_gone() {
        let more = std::env::var("JSR_GAMES").ok();
        let games = more.and_then(|n| n.parse().ok()).unwrap_or(40);
        let (mut found, mut gone) = (0, 0);
        for seed in 1..=games {
            let mut dice = 0x9E37_79B9_7F4A_7C15_u64 ^ seed;
            let mut throw = |sides: usize| {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                (dice % sides as u64) as usize
            };
            // Each mail is its number for good; two subjects among all, all of one day.
            let mut mails: Vec<usize> = (0..6).collect();
            let (mut next, mut reader, mut wording) = (6, 0, 0);
            let body = |mail: usize, wording: usize| match mail % 3 {
                0 => format!("letter {mail} read {wording}"),
                _ => format!("letter {mail}"),
            };
            let read = |mails: &[usize], wording: usize| {
                let bodies: Vec<_> = mails.iter().map(|&m| body(m, wording)).collect();
                let named = |(m, body): (&usize, &'static str)| {
                    (["Plan", "Re: Plan"][m % 2], "Anna", "2025-02-10", body)
                };
                let bodies = bodies.into_iter().map(|b| &*b.leak());
                mailbox(&mails.iter().zip(bodies).map(named).collect::<Vec<_>>())
            };
            // What a card holds: which mail it is, and what it was last seen as.
            let mut cards: Vec<(usize, MailEntry, String, Vec<usize>, String)> = Vec::new();
            for step in 0..60 {
                match throw(6) {
                    0 => mails.insert(throw(mails.len() + 1), next),
                    1 if mails.len() > 1 => drop(mails.remove(throw(mails.len()))),
                    2 => {
                        let by = throw(mails.len());
                        mails.rotate_left(by);
                    }
                    3 => reader += 1,
                    4 if throw(2) == 0 => (reader, wording) = (reader + 1, wording + 1),
                    _ => {}
                }
                next += usize::from(mails.contains(&next));
                let bytes = mails.clone();
                let (text, map) = read(&mails, wording);
                // Every other one has read pictures too, and so a long name.
                let long = "tesseract ".repeat(40 * (reader % 2));
                let name = format!("mbox 15-r{reader}{long}");
                for (mail, seen, by, file, said) in &mut cards {
                    let kept = MailSeen {
                        number: seen.number,
                        subject: &seen.subject,
                        from: &seen.from,
                        date: seen.date.as_deref(),
                        print: &seen.print,
                        reader: by,
                        same_file: *file == bytes,
                    };
                    let now = ask(&text, &map, &name, MailsAsked::Again(kept));
                    let there = mails.contains(mail);
                    let known = body(*mail, wording) == *said || *file == bytes;
                    let context = format!("seed {seed}, step {step}, mail {mail}");
                    let Some(now) = now else {
                        assert!(!there || !known, "{context} is there");
                        gone += 1;
                        continue;
                    };
                    let line = text.lines().nth(now.lines.0 + 1).unwrap();
                    assert_eq!(line, body(*mail, wording), "{context}");
                    found += 1;
                    let own = body(*mail, wording);
                    (*seen, *by, *file, *said) =
                        (now, reader_name(name.as_bytes()), bytes.clone(), own);
                }
                let number = throw(mails.len());
                if cards.len() < 5
                    && let Some(seen) =
                        ask(&text, &map, &name, MailsAsked::Number(number as u64 + 1))
                {
                    let own = body(mails[number], wording);
                    cards.push((
                        mails[number],
                        seen,
                        reader_name(name.as_bytes()),
                        bytes,
                        own,
                    ));
                }
            }
        }
        assert!(found > 1000 && gone > 100, "{found} {gone}");
    }

    #[test]
    fn beside_a_mail_stand_those_holding_the_words_else_its_neighbours() {
        let mails = ["Pulleys\nloom", "Bobbin\nvervain", "Heddle\nloom loom loom"];
        let (mut text, mut map) = (String::new(), String::new());
        for (i, mail) in mails.iter().enumerate() {
            let (start, head) = (text.len(), mail.find('\n').unwrap());
            text += mail;
            map += &format!(
                "{start} {} {start} {} {start} {start} {} - {} {} 2\n",
                text.len(),
                start + head,
                i + 1,
                i * 10,
                i * 10 + 9
            );
            text += "\n\n";
        }
        text += "of a picture";
        let at = |line, asked| {
            place(&text, &map, line, asked)
                .map(|p| (p.line, p.at, p.of, p.found, p.before, p.after))
        };
        let best = at(Some(8), "loom").unwrap();
        assert_eq!(best, (7, 1, 2, true, None, Some(1)));
        assert_eq!(at(Some(1), "loom"), Some((1, 2, 2, true, Some(7), None)));
        assert_eq!(at(Some(4), ""), Some((4, 2, 3, false, Some(1), Some(7))));
        assert_eq!(at(Some(4), "loom"), at(Some(4), ""));
        assert_eq!(at(None, ""), Some((1, 1, 3, false, None, Some(4))));
        // The list beside it: best first, and none where nothing was asked.
        let list = |line, asked| place(&text, &map, line, asked).unwrap();
        let near = |p: MailPlace| p.list.into_iter().map(|m| (m.line, m.subject));
        let named: Vec<_> = near(list(Some(8), "loom")).collect();
        assert_eq!(named, [(7, "Heddle".to_owned()), (1, "Pulleys".to_owned())]);
        assert_eq!(near(list(Some(4), "")).count(), 0);
        assert_eq!(list(Some(8), "loom").number, Some(3));
        let tail = place(&text, &map, Some(10), "loom").unwrap();
        assert_eq!((&text[tail.range], tail.of), ("of a picture", 0));
    }

    #[test]
    fn the_mails_beside_one_are_named_by_their_prints() {
        let (mut text, mut map) = (String::new(), String::new());
        for (i, mail) in ["Pulleys\nloom", "Bobbin\nvervain", "Heddle\nloom loom"]
            .iter()
            .enumerate()
        {
            let (start, head) = (text.len(), text.len() + mail.find('\n').unwrap());
            text += mail;
            let end = text.len();
            map += &format!(
                "{start} {end} {start} {head} {start} {start} {} - {} {} 2\n",
                i + 1,
                i * 10,
                i * 10 + 9
            );
            text += "\n\n";
        }
        let at = |line, asked| place(&text, &map, Some(line), asked).unwrap();
        let own = |line| Some(at(line, "").print);
        assert_ne!(own(1), own(4));
        assert_eq!(at(4, "").beside, [own(1), own(7)]);
        assert_eq!(at(7, "").beside, [own(4), None]);
        for near in at(7, "loom").list {
            assert_eq!(Some(near.print), own(near.line));
        }
    }
}
