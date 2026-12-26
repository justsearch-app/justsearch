//! Intersect a citation with evidence in the very same served record.
//! Missing or malformed optional metadata leaves the stored passage usable.
pub(crate) mod scan;
use crate::CitedLine;
use jsr_record::{Mark, MarkKind};
use std::ops::Range;

#[derive(Debug)]
pub struct SourceSpan {
    /// Half-open UTF-8 byte range in the whole stored reading.
    pub range: Range<usize>,
    pub location: Location,
}

impl SourceSpan {
    pub fn jump(&self, version: &str) -> String {
        format!("{version}:{}:{}", self.range.start, self.range.end)
    }
}

#[derive(Debug)]
pub enum Location {
    Text,
    /// Saved attachment label and physical page, not a path or a page of the outer file.
    ScanLabel {
        label: String,
        page: usize,
    },
    Page(usize),
    Slide(usize),
    /// The minute of a recording in which this is said, as a player shows it: from 0.
    Minute(usize),
    Cell {
        sheet: String,
        cell: String,
        /// The citation contains the entire stored value in a complete reading, not just an intersection.
        whole: bool,
    },
    Member {
        members: Vec<Member>,
        member_line: usize,
    },
    /// The mail of a mailbox this text belongs to, as its message map names it.
    Mail {
        number: usize,
        subject: String,
        from: String,
        date: Option<String>,
        /// Which mail it is, wherever it stands by now: see `MailEntry`.
        print: String,
        /// The attachment of this mail the text stands in, if any (see `Attachment`).
        attachment: Option<String>,
    },
    /// An attachment of a mail read on its own (.eml, .msg): its file name, or the subject of an
    /// attached mail. For a zip attached, the member the text stands in.
    Attachment {
        name: String,
    },
}

/// The headings of a mail's reading that name an attachment, by offset, and the offsets where a
/// mail begins (its own subject heading starts there and names no attachment). A line stands in
/// the attachment whose heading comes last before it, in the same mail. A part without a name
/// (the mail's own text) has no heading, so a text after an attachment would count as in it; a
/// mail writes its own text first.
struct Attachments<'t> {
    headings: Vec<(usize, Option<&'t str>)>,
    mails: Vec<usize>,
}

impl<'t> Attachments<'t> {
    fn new(text: &'t str, marks: &[Mark], mails: Vec<usize>) -> Self {
        let headings = marks
            .iter()
            .filter(|m| matches!(m.kind, MarkKind::Heading(_)) && m.offset < text.len())
            .filter(|m| text.is_char_boundary(m.offset))
            .map(|m| {
                let name = text[m.offset..].lines().next().unwrap_or_default().trim();
                let subject = mails.binary_search(&m.offset).is_ok();
                let name = (!subject && !name.is_empty() && name.len() <= 1024).then_some(name);
                (m.offset, name)
            })
            .collect();
        Attachments { headings, mails }
    }
    fn at(&self, at: usize) -> Option<&'t str> {
        if crate::plant("attachment-unnamed") {
            return None;
        }
        let mail = self
            .mails
            .partition_point(|&m| m <= at)
            .checked_sub(1)
            .map(|i| self.mails[i]);
        let i = self
            .headings
            .partition_point(|&(o, _)| o <= at)
            .checked_sub(1)?;
        let (offset, name) = self.headings[i];
        if mail.is_some_and(|m| offset < m) {
            return None;
        }
        name
    }
}

#[derive(Debug)]
pub struct Member {
    /// Decoded heading, never a path to resolve.
    pub name: String,
    /// Position in this central directory, counting from one.
    pub entry: usize,
}

fn pages(lines: &mut [CitedLine], marks: &[Mark], end: usize, at: fn(usize) -> Location) {
    let mut previous = 0;
    for mark in marks {
        match mark.kind {
            MarkKind::Page(n) if n > previous => previous = n,
            MarkKind::Page(_) => return,
            MarkKind::AfterPages => previous = usize::MAX,
            _ => {}
        }
    }
    let mut stop = end;
    for mark in marks.iter().rev() {
        match mark.kind {
            MarkKind::Page(n) => {
                for line in &mut *lines {
                    let range =
                        line.start.max(mark.offset)..(line.start + line.text.len()).min(stop);
                    if !range.is_empty() {
                        line.sources.push(SourceSpan {
                            range,
                            location: at(n),
                        });
                    }
                }
            }
            MarkKind::AfterPages => {}
            _ => continue,
        }
        stop = mark.offset;
    }
    for line in lines {
        line.sources.reverse();
    }
}

fn address(row: usize, mut col: usize) -> String {
    let mut name = String::new();
    while col != 0 {
        col -= 1;
        name.insert(0, (b'A' + (col % 26) as u8) as char);
        col /= 26;
    }
    format!("{name}{row}")
}

fn numbers<const N: usize>(row: &str) -> Option<[usize; N]> {
    let mut values = [0; N];
    let mut parts = row.split(' ');
    for v in &mut values {
        let n = parts.next()?;
        if !n.as_bytes().first()?.is_ascii_digit() {
            return None;
        }
        *v = n.parse().ok()?;
    }
    parts.next().is_none().then_some(values)
}

/// Verify the entire saved sheet map before callers show what they collected.
pub(super) fn visit_cells<'a>(
    text: &'a str,
    map: &str,
    mut visit: impl FnMut(&'a str, usize, usize, usize, usize, usize),
) -> Option<()> {
    let mut previous = 0;
    let mut last_sheet = None;
    let mut sheets = std::collections::BTreeSet::new();
    let mut position = (0, 0);
    for record in map.lines() {
        let [a, b, start, end, row, col] = numbers(record)?;
        let sheet = text.get(a..b)?;
        text.get(start..end)?;
        // A stored range remains useful even if the workbook gives
        // different values the same address. Reject such maps as a unit.
        if last_sheet != Some((a, b)) {
            if a < previous
                || sheet.is_empty()
                || sheet.len() > 512
                || (a != 0 && !text[..a].ends_with('\n'))
                || !text.get(b..start)?.starts_with('\n')
                || (!sheets.insert(sheet.to_lowercase())
                    && !crate::plant("accept-ambiguous-sheets"))
            {
                return None;
            }
            last_sheet = Some((a, b));
            position = (0, 0);
        }
        if (row, col) <= position
            || start < previous
            || start >= end
            || !(1..=1_048_576).contains(&row)
            || !(1..=16_384).contains(&col)
        {
            return None;
        }
        previous = end;
        position = (row, col);
        visit(sheet, a, row, col, start, end);
    }
    Some(())
}

fn cells(lines: &mut [CitedLine], text: &str, map: &str, full_reading: bool) -> Option<()> {
    let mut cited = 0;
    let mut budget: usize = 8192;
    visit_cells(text, map, |sheet, _, row, col, start, end| {
        while cited < lines.len() && lines[cited].start + lines[cited].text.len() <= start {
            cited += 1;
        }
        for line in lines[cited..]
            .iter_mut()
            .take_while(|line| line.start < end)
        {
            let range = start.max(line.start)..end.min(line.start + line.text.len());
            // Bound incidental references separately from the one matched
            // cell per quoted fragment. A wide row can contain hundreds.
            let focus = line.focus.is_some_and(|at| range.contains(&at));
            if !range.is_empty() && (focus || sheet.len() + 32 <= budget) {
                budget = budget.saturating_sub(sheet.len() + 32);
                let whole = full_reading && range.start == start && range.end == end;
                line.sources.push(SourceSpan {
                    range,
                    location: Location::Cell {
                        whole,
                        sheet: sheet.into(),
                        cell: address(row, col),
                    },
                });
            }
        }
    })
}

/// Where a member's name stands, where its text begins, its name and its place in its archive.
type Named<'t> = (usize, usize, &'t str, usize);

/// Every member with those around it, itself last, and where its text ends: parents before
/// children, the latest first.
fn visit_members<'t>(
    text: &'t str,
    map: &str,
    mut visit: impl FnMut(&[Named<'t>], usize),
) -> Option<()> {
    // Reverse postorder visits parents before children, latest sibling first.
    let mut stack: Vec<Named<'t>> = Vec::new();
    let mut right = text.len();
    for record in map.lines().rev() {
        let [a, b, start, end, entry] = numbers(record)?;
        let name = text.get(a..b)?;
        text.get(start..end)?;
        if (a > 0 && !text[..a].ends_with('\n'))
            || !text[..start].ends_with('\n')
            || name.is_empty()
            || !matches!(text.get(b..start)?, "" | "\n")
            || start >= end
            || end > right
            || !(1..=10_000).contains(&entry)
        {
            return None;
        }
        let mut upper = usize::MAX;
        while let Some(&(parent, body, _, ordinal)) = stack.last() {
            if a >= body {
                break;
            }
            if end > parent {
                return None;
            }
            upper = ordinal;
            stack.pop();
        }
        if stack.len() >= 8 || entry >= upper {
            return None;
        }
        stack.push((a, start, name, entry));
        visit(&stack, end);
        right = end;
    }
    Some(())
}

/// One member of an archive as its reading holds it.
#[derive(Debug, PartialEq, Eq)]
pub struct MemberText<'t> {
    pub name: &'t str,
    /// Where its name begins, and its text.
    pub at: usize,
    pub text: Range<usize>,
}

/// The members of an archive reading in the order they stand there, an inner archive before its
/// own; `None` when the reading does not say.
pub fn member_texts<'t>(
    record: &jsr_record::Record<'_>,
    text: &'t str,
) -> Option<Vec<MemberText<'t>>> {
    let part = record.parts.iter().find(|p| p.name == "field-locations")?;
    texts(text, std::str::from_utf8(part.bytes).ok()?)
}
fn texts<'t>(text: &'t str, map: &str) -> Option<Vec<MemberText<'t>>> {
    let mut all = Vec::new();
    visit_members(text, map, |path, end| {
        if let Some(&(at, start, name, _)) = path.last() {
            all.push(MemberText {
                name,
                at,
                text: start..end,
            });
        }
    })?;
    all.sort_by_key(|m| m.at);
    Some(all)
}

fn members(lines: &mut [CitedLine], text: &str, map: &str) -> Option<()> {
    let mut paths = vec![Vec::new(); lines.len()];
    visit_members(text, map, |stack, end| {
        let start = stack.last().map_or(end, |m| m.1);
        for (line, path) in lines.iter().zip(&mut paths) {
            if line.start >= start && line.start + line.text.len() <= end {
                *path = stack.to_vec();
            }
        }
    })?;
    // A stored line can include several CR-separated lines. Count CRLF
    // once, including across context lines omitted from the excerpt.
    let mut budget = 8192;
    let mut last_body = None;
    let mut counted = 0;
    let mut number = 1;
    for (line, path) in lines.iter_mut().zip(paths) {
        let Some(&(_, body, _, _)) = path.last() else {
            continue;
        };
        if last_body != Some(body) {
            counted = body;
            number = 1;
            last_body = Some(body);
        }
        let prior = &text[counted..line.start];
        number += prior.matches(['\r', '\n']).count() - prior.matches("\r\n").count();
        counted = line.start;
        let cost: usize = path.iter().map(|(_, _, name, _)| name.len() + 16).sum();
        let mut at = line.start;
        for (i, part) in line.text.split('\r').enumerate() {
            let start = at;
            at += part.len() + 1;
            if part.is_empty()
                || cost > 8192
                || (cost > budget
                    && !line
                        .focus
                        .is_some_and(|at| (start..start + part.len()).contains(&at)))
            {
                continue;
            }
            budget = budget.saturating_sub(cost);
            let members = path
                .iter()
                .map(|&(_, _, s, entry)| Member {
                    name: s.into(),
                    entry,
                })
                .collect();
            line.sources.push(SourceSpan {
                range: start..start + part.len(),
                location: Location::Member {
                    members,
                    member_line: number + i,
                },
            });
        }
    }
    Some(())
}

/// Name the mail of every cited line inside one, from a mailbox's message map. A line in no
/// mail (recognised attachment text after the last) keeps its other sources.
pub(crate) fn mails(lines: &mut [CitedLine], text: &str, map: &str, marks: &[Mark]) {
    let Some(messages) = crate::messages::parse(map, text) else {
        return;
    };
    if crate::plant("mail-cites-no-message") {
        return;
    }
    let attachments = Attachments::new(
        text,
        marks,
        messages.iter().map(|m| m.range.start).collect(),
    );
    let mut prints = std::collections::HashMap::new();
    for line in lines.iter_mut().filter(|l| !l.text.is_empty()) {
        let end = line.start + line.text.len();
        let at = messages.partition_point(|m| m.range.end <= line.start);
        let Some(m) = messages.get(at).filter(|m| m.range.start < end) else {
            continue;
        };
        let range = line.start.max(m.range.start)..end.min(m.range.end);
        // The whole line stays one jump; the mail is said once for it.
        line.sources
            .retain(|s| !matches!(s.location, Location::Text));
        line.sources.push(SourceSpan {
            range,
            location: Location::Mail {
                number: m.number,
                subject: m.subject.to_owned(),
                from: m.from.to_owned(),
                date: m.date.map(str::to_owned),
                print: prints
                    .entry(at)
                    .or_insert_with(|| crate::view::mails::print(text, m))
                    .clone(),
                attachment: attachments.at(line.start).map(str::to_owned),
            },
        });
    }
}

/// Only an ordered physical-page map written by the ordinary direct picture
/// composer can locate its OCR text. A lone photo keeps its plain text citation.
pub(crate) fn direct_picture_marks(maker: &str, raw: Option<&[u8]>, text: &str) -> Vec<Mark> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    if raw == b"0 page 1\n" || raw.is_empty() {
        return Vec::new();
    }
    let Some(c) = jsr_record::Composed::parse(maker.as_bytes()) else {
        return Vec::new();
    };
    if c.reader != jsr_extract::Kind::Picture.maker()
        || c.drawing != "pictures 1"
        || !matches!(c.compose.as_str(), "2-lf" | jsr_record::COMPOSE)
    {
        return Vec::new();
    }
    let Some(marks) = std::str::from_utf8(raw)
        .ok()
        .and_then(|s| jsr_record::parse_marks(s, text).ok())
    else {
        return Vec::new();
    };
    if marks.len() > 1
        && marks[0].offset == 0
        && marks
            .iter()
            .enumerate()
            .all(|(i, m)| matches!(m.kind, MarkKind::Page(n) if n == i + 1))
    {
        marks
    } else {
        Vec::new()
    }
}

pub(crate) fn locate(
    lines: &mut [CitedLine],
    text: &str,
    maker: &str,
    marks: &[Mark],
    map: Option<&str>,
    notes: &str,
    full_reading: bool,
) {
    // Attachment OCR is appended after the native text. A composed ZIP
    // therefore retains the reader's original byte ranges.
    let maker = maker
        .split_once(" + pictures attachments-")
        .map_or(maker, |(reader, _)| reader);
    let kind = maker.split([' ', ':']).next().unwrap_or_default();
    let map = map.filter(|m| {
        maker.ends_with(if kind == "zip" { "-l1" } else { "-l2" })
            && m.len() <= 1_048_576
            && m.ends_with('\n')
    });
    let valid = match (kind, map) {
        ("zip", Some(map)) if !crate::plant("omit-member-addresses") => members(lines, text, map),
        ("xlsx" | "xls" | "ods", Some(map)) if !crate::plant("omit-sheet-addresses") => {
            cells(lines, text, map, full_reading)
        }
        ("sound", _) if !crate::plant("omit-sound-minutes") => {
            // Marks count from 1.
            let minute = |n: usize| Location::Minute(n.saturating_sub(1));
            pages(lines, marks, text.len(), minute);
            Some(())
        }
        ("pptx" | "ppt" | "odp" | "pdf" | "picture", _) => {
            if !crate::plant("omit-page-addresses")
                && (kind != "pdf" || !notes.contains("page numbers are in recovery order"))
            {
                let at = if matches!(kind, "pdf" | "picture") {
                    Location::Page
                } else {
                    Location::Slide
                };
                pages(lines, marks, text.len(), at);
            }
            Some(())
        }
        _ => Some(()),
    };
    for line in lines.iter_mut() {
        if valid.is_none() {
            line.sources.clear();
        }
        if let Some(at) = line.focus
            && !line.sources.iter().any(|s| s.range.contains(&at))
        {
            // If the budget covered only incidental cells, retain a way to
            // follow the match without attaching an unrelated address.
            line.sources.clear();
        }
        if line.sources.is_empty() && !line.text.is_empty() {
            line.sources.push(SourceSpan {
                range: line.start..line.start + line.text.len(),
                location: Location::Text,
            });
        }
    }
    // A mail read on its own begins with its subject; a later heading names an attachment.
    if matches!(kind, "mail" | "msg") {
        let attachments = Attachments::new(text, marks, vec![0]);
        for line in lines {
            if let Some(name) = attachments.at(line.start) {
                for source in &mut line.sources {
                    if matches!(source.location, Location::Text) {
                        source.location = Location::Attachment {
                            name: name.to_owned(),
                        };
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod complete_cell_tests {
    use super::*;
    #[test]
    fn incomplete_readings_keep_the_ordinary_jump_but_do_not_establish_a_whole_cell() {
        let text = "Menu\nWillow Pier\n";
        for full in [false, true] {
            let mut line = CitedLine {
                start: 5,
                focus: Some(5),
                sources: vec![],
                line: 2,
                text: "Willow Pier".into(),
                offset: None,
                unseen: None,
            };
            cells(
                std::slice::from_mut(&mut line),
                text,
                "0 4 5 16 1 1\n",
                full,
            )
            .unwrap();
            let src = &line.sources[0];
            assert_eq!(src.jump("v"), "v:5:16");
            assert!(matches!(src.location, Location::Cell { whole, .. } if whole == full));
        }
    }
}

#[cfg(test)]
mod picture_citations {
    use super::*;
    const MAKER: &str = "picture 2 + pictures 1 + tesseract 1;program=5.5.0;language=eng;data=7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2;oem=1;psm=3 + compose 2-lf";

    #[test]
    fn blank_sheets_do_not_own_the_following_saved_words() {
        let text = "Amber plate";
        let marks = direct_picture_marks(MAKER, Some(b"0 page 1\n0 page 2\n0 page 3\n"), text);
        let mut lines = [CitedLine {
            start: 0,
            focus: Some(0),
            sources: vec![],
            line: 1,
            text: text.into(),
            offset: None,
            unseen: None,
        }];
        locate(&mut lines, text, MAKER, &marks, None, "", true);
        assert_eq!(lines[0].sources.len(), 1);
        assert!(matches!(lines[0].sources[0].location, Location::Page(3)));
        assert_eq!(lines[0].sources[0].range, 0..text.len());
    }

    #[test]
    fn words_of_a_recording_stand_at_their_minute() {
        let text = "first minute\n\nsixth minute";
        let marks = [(0, 1), (14, 6)].map(|(offset, n)| Mark {
            offset,
            kind: MarkKind::Page(n),
        });
        let at = |start: usize| {
            let mut lines = [CitedLine {
                start,
                focus: Some(start),
                sources: vec![],
                line: 1,
                text: text[start..start + 12].into(),
                offset: None,
                unseen: None,
            }];
            locate(&mut lines, text, "sound 1;any", &marks, None, "", false);
            match lines[0].sources[0].location {
                Location::Minute(n) => Some(jsr_record::clock(n)),
                _ => None,
            }
        };
        assert_eq!(at(0).as_deref(), Some("0:00"));
        assert_eq!(at(14).as_deref(), Some("5:00"));
        assert_eq!(jsr_record::clock(61), "1:01:00");
    }

    #[test]
    fn a_single_photo_or_a_different_composer_keeps_plain_citations() {
        let text = "Front\nBack";
        let ordinary = b"0 page 1\n6 page 2\n";
        assert_eq!(direct_picture_marks(MAKER, Some(ordinary), text).len(), 2);
        for (m, raw) in [
            (MAKER, &b"0 page 1\n"[..]),
            ("picture 2", ordinary),
            (&MAKER.replacen("picture 2", "pdf 1", 1), ordinary),
            (MAKER, &b"0 page 1\n6 page 3\n"[..]),
        ] {
            assert!(direct_picture_marks(m, Some(raw), text).is_empty());
        }
    }
}
