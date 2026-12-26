//! A single-pass MIME structure scanner. Parts borrow ranges of the input; decoding is deferred.
use super::encoding::{parameter, parameters};
use std::collections::HashMap;
use std::ops::Range;
use std::time::Instant;
#[derive(Default)]
pub struct Part {
    pub body: Range<usize>,
    pub ty: String,
    pub charset: Option<String>,
    pub transfer: String,
    pub attachment: bool,
    pub name: Option<String>,
    pub subject: String,
    pub locations: [Option<String>; 2],
    pub from: String,
    pub date: String,
    pub id: String,
    pub start: Option<String>,
    pub boundary: Option<String>,
    pub children: Vec<usize>,
}
pub struct Tree {
    pub parts: Vec<Part>,
    pub parts_cut: bool,
    pub header_cut: bool,
    pub warnings: Vec<&'static str>,
}
fn line(bytes: &[u8], start: usize) -> (usize, &[u8]) {
    let end = bytes[start..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |n| start + n + 1);
    let mut text = &bytes[start..end];
    if let Some(s) = text.strip_suffix(b"\n") {
        text = s;
    }
    if let Some(s) = text.strip_suffix(b"\r") {
        text = s;
    }
    (end, text)
}
fn headers(bytes: &[u8], start: usize, max: usize) -> (Part, bool, bool) {
    let mut pos = start;
    let mut values: Vec<(String, String)> = Vec::new();
    let mut valid = false;
    while pos < bytes.len() {
        let (end, l) = line(bytes, pos);
        if end - start > max {
            return (
                Part {
                    body: bytes.len()..bytes.len(),
                    ..Part::default()
                },
                false,
                true,
            );
        }
        if l.is_empty() {
            pos = end;
            valid = true;
            break;
        }
        if l.first().is_some_and(|b| matches!(b, b' ' | b'\t')) {
            if let Some((_, v)) = values.last_mut() {
                v.push(' ');
                v.push_str(&super::encoding::text(l, None).0);
            } else {
                return (plain(start, bytes.len()), true, false);
            }
        } else {
            let Some(colon) = l.iter().position(|&b| b == b':') else {
                return (plain(start, bytes.len()), true, false);
            };
            if colon == 0
                || !l[..colon]
                    .iter()
                    .all(|&b| (33..=126).contains(&b) && b != b':')
            {
                return (plain(start, bytes.len()), true, false);
            }
            let k = String::from_utf8_lossy(&l[..colon]).to_ascii_lowercase();
            // Retain only values needed by MIME or message fields, but preserve folding context.
            let keep = matches!(
                k.as_str(),
                "content-type"
                    | "content-disposition"
                    | "content-transfer-encoding"
                    | "content-id"
                    | "content-location"
                    | "snapshot-content-location"
                    | "subject"
                    | "from"
                    | "date"
            );
            values.push((
                if keep { k } else { String::new() },
                if keep {
                    super::encoding::text(&l[colon + 1..], None)
                        .0
                        .trim()
                        .to_owned()
                } else {
                    String::new()
                },
            ));
        }
        pos = end;
    }
    if !valid {
        return (plain(start, bytes.len()), true, false);
    }
    let get = |k: &str| {
        values
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    let (ty, params) = parameters(get("content-type").unwrap_or("text/plain"));
    let (_, disposition) = parameters(get("content-disposition").unwrap_or(""));
    let name = parameter(&disposition, "filename").or_else(|| parameter(&params, "name"));
    (
        Part {
            body: pos..bytes.len(),
            charset: parameter(&params, "charset"),
            attachment: get("content-disposition").is_some_and(|s| {
                s.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("attachment")
            }),
            transfer: get("content-transfer-encoding").unwrap_or("").to_owned(),
            locations: ["snapshot-content-location", "content-location"]
                .map(|header| get(header).map(super::encoding::clean)),
            subject: get("subject").unwrap_or("").to_owned(),
            from: get("from").unwrap_or("").to_owned(),
            date: get("date").unwrap_or("").to_owned(),
            id: get("content-id").unwrap_or("").trim().to_owned(),
            start: parameter(&params, "start"),
            boundary: parameter(&params, "boundary"),
            ty,
            name,
            children: Vec::new(),
        },
        false,
        false,
    )
}
fn plain(start: usize, end: usize) -> Part {
    Part {
        body: start..end,
        ty: "text/plain".into(),
        ..Part::default()
    }
}
fn activate(
    parts: &mut [Part],
    id: usize,
    active: &mut Vec<usize>,
    lookup: &mut HashMap<Vec<u8>, Vec<usize>>,
    warnings: &mut Vec<&'static str>,
) -> bool {
    if !parts[id].ty.starts_with("multipart/") {
        return false;
    }
    if let Some(boundary) = parts[id].boundary.as_ref().filter(|s| !s.is_empty()) {
        lookup
            .entry(boundary.as_bytes().to_vec())
            .or_default()
            .push(active.len());
        active.push(id);
        true
    } else {
        warnings.push("multipart without boundary: body read as text/plain");
        parts[id].ty = "text/plain".into();
        parts[id].charset = None;
        false
    }
}
fn pop(parts: &[Part], active: &mut Vec<usize>, lookup: &mut HashMap<Vec<u8>, Vec<usize>>) {
    if let Some(id) = active.pop()
        && let Some(b) = &parts[id].boundary
        && let Some(stack) = lookup.get_mut(b.as_bytes())
    {
        stack.pop();
    }
}
/// `max_parts` is the caller's remaining record budget, or a fresh per-message mailbox budget.
pub fn parse(
    bytes: &[u8],
    max_parts: usize,
    max_header: usize,
    deadline: Instant,
    unix_envelope: bool,
) -> Result<Tree, String> {
    let mut tree = Tree {
        parts: Vec::new(),
        parts_cut: max_parts == 0,
        header_cut: false,
        warnings: Vec::new(),
    };
    if max_parts == 0 {
        return Ok(tree);
    }
    // EML development inputs also use a Unix envelope before a valid RFC header block.
    // Do not discard a headerless message merely because its body begins with `From `.
    let (root, malformed, cut) = if unix_envelope && bytes.starts_with(b"From ") {
        let (after, _) = line(bytes, 0);
        let parsed = headers(bytes, after, max_header);
        if !parsed.1 {
            parsed
        } else {
            headers(bytes, 0, max_header)
        }
    } else {
        headers(bytes, 0, max_header)
    };
    tree.header_cut = cut;
    if malformed {
        tree.warnings
            .push("message without header block: treating text as body");
    }
    let mut pos = root.body.start;
    tree.parts.push(root);
    let mut active = Vec::new();
    let mut lookup = HashMap::new();
    let mut current = if activate(
        &mut tree.parts,
        0,
        &mut active,
        &mut lookup,
        &mut tree.warnings,
    ) {
        None
    } else {
        Some(0)
    };
    while pos < bytes.len() {
        if Instant::now() >= deadline {
            return Err("time limit reached".into());
        }
        let (end, l) = line(bytes, pos);
        let stripped = l.strip_prefix(b"--").map(|s| s.trim_ascii_end());
        let found = stripped.and_then(|s| {
            lookup
                .get(s)
                .and_then(|v| v.last())
                .map(|&idx| (idx, false))
                .or_else(|| {
                    s.strip_suffix(b"--")
                        .and_then(|s| lookup.get(s))
                        .and_then(|v| v.last())
                        .map(|&idx| (idx, true))
                })
        });
        if let Some((idx, close)) = found {
            let mut content_end = pos;
            if let Some(id) = current.take() {
                if content_end > tree.parts[id].body.start
                    && bytes.get(content_end - 1) == Some(&b'\n')
                {
                    content_end -= 1;
                    if content_end > tree.parts[id].body.start
                        && bytes.get(content_end - 1) == Some(&b'\r')
                    {
                        content_end -= 1;
                    }
                }
                tree.parts[id].body.end = content_end;
            }
            while active.len() > idx + 1 {
                tree.warnings
                    .push("ancestor boundary closed child multipart without closing boundary");
                pop(&tree.parts, &mut active, &mut lookup);
            }
            let parent = active[idx];
            if close {
                pop(&tree.parts, &mut active, &mut lookup);
                pos = end;
                continue;
            }
            if tree.parts.len() >= max_parts {
                tree.parts_cut = true;
                break;
            }
            let (part, bad, cut) = headers(bytes, end, max_header);
            tree.header_cut |= cut;
            if bad {
                tree.warnings
                    .push("part without header block: treating text as body");
            }
            pos = part.body.start;
            let id = tree.parts.len();
            tree.parts.push(part);
            tree.parts[parent].children.push(id);
            current = if activate(
                &mut tree.parts,
                id,
                &mut active,
                &mut lookup,
                &mut tree.warnings,
            ) {
                None
            } else {
                Some(id)
            };
            // An overlarge header cannot be interpreted. Resume only at an enclosing boundary.
            if cut {
                pos = end;
                current = None;
            }
        } else {
            pos = end;
        }
    }
    if !active.is_empty() {
        tree.warnings
            .push("multipart missing closing boundary: read to enclosing end");
    }
    Ok(tree)
}
/// Mailbox envelope positions; the empty line before an envelope is separator-owned.
/// Message data is returned one at a time, and mboxrd is unescaped once at this layer.
pub fn mailbox<'a>(bytes: &'a [u8]) -> Result<Mailbox<'a>, String> {
    if !bytes.starts_with(b"From ") {
        return Err("not a mailbox: first line must begin From ".into());
    }
    Ok(Mailbox { bytes, next: 0 })
}
pub struct Mailbox<'a> {
    bytes: &'a [u8],
    next: usize,
}
impl Iterator for Mailbox<'_> {
    type Item = Vec<u8>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.bytes.len() {
            return None;
        }
        let (start, _) = line(self.bytes, self.next);
        let mut pos = start;
        let mut previous_empty = None;
        let end = loop {
            if pos >= self.bytes.len() {
                self.next = self.bytes.len();
                break self.bytes.len();
            }
            let (after, l) = line(self.bytes, pos);
            // The empty line before an envelope is the separator's; without one, the line
            // end before it is.
            let cut = if l.starts_with(b"From ") {
                previous_empty.or_else(|| {
                    (pos > start
                        && dated_envelope(l)
                        && after < self.bytes.len()
                        && header_line(line(self.bytes, after).1))
                    .then_some(pos)
                })
            } else {
                None
            };
            if let Some(blank) = cut {
                self.next = pos;
                let mut end = blank;
                if end > start && self.bytes[end - 1] == b'\n' {
                    end -= 1;
                    if end > start && self.bytes[end - 1] == b'\r' {
                        end -= 1;
                    }
                }
                break end;
            }
            previous_empty = if l.is_empty() { Some(pos) } else { None };
            pos = after;
        };
        Some(unescape(&self.bytes[start..end]))
    }
}
/// Longest envelope line looked at for its date; a real one is well under it.
const ENVELOPE_BYTES: usize = 160;
/// Whether an envelope line carries the full mbox date ("From - Mon Dec  7 22:33:48 2026"):
/// such a line followed by a header line starts a mail even without an empty line before it,
/// as some programs write mailboxes. A sentence beginning "From " carries no such date.
fn dated_envelope(l: &[u8]) -> bool {
    let l = l.strip_suffix(b"\n").unwrap_or(l);
    let l = l.strip_suffix(b"\r").unwrap_or(l);
    if l.len() > ENVELOPE_BYTES || super::plant("mailbox-needs-empty-line") {
        return false;
    }
    let Ok(text) = std::str::from_utf8(&l[5..]) else {
        return false;
    };
    let words: Vec<&str> = text.split_ascii_whitespace().collect();
    // Sender, weekday, month, day, time, year, and at most a zone.
    if !(6..=7).contains(&words.len()) {
        return false;
    }
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let digits = |w: &str, n: std::ops::RangeInclusive<usize>| {
        n.contains(&w.len()) && w.bytes().all(|b| b.is_ascii_digit())
    };
    let time = words[4].split(':').collect::<Vec<_>>();
    DAYS.contains(&words[1])
        && MONTHS.contains(&words[2])
        && digits(words[3], 1..=2)
        && (2..=3).contains(&time.len())
        && time.iter().all(|part| digits(part, 2..=2))
        && digits(words[5], 4..=4)
        && words.get(6).is_none_or(|zone| {
            zone.len() == 5
                && matches!(zone.as_bytes()[0], b'+' | b'-')
                && digits(&zone[1..], 4..=4)
        })
}
/// Whether a line is a header line `Name: value` (letters, digits and hyphens before the colon).
fn header_line(l: &[u8]) -> bool {
    let name = l
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'-')
        .count();
    name > 0 && l.get(name) == Some(&b':')
}
/// A mail's data as stored in a mailbox, with one `>` taken from each `>From ` line (mboxrd).
fn unescape(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut pos = 0;
    while pos < data.len() {
        let (after, l) = line(data, pos);
        let greater = l.iter().take_while(|&&b| b == b'>').count();
        let skip = usize::from(greater > 0 && l[greater..].starts_with(b"From "));
        out.extend_from_slice(&data[pos + skip..after]);
        pos = after;
    }
    out
}
/// Where one mail of a mailbox file lies (its data after the envelope line, as `mailbox`
/// splits it), the day of its own `Date` and whether Thunderbird marked it deleted.
#[derive(Clone, Debug, PartialEq)]
pub struct MailPlace {
    pub start: u64,
    pub end: u64,
    pub day: Option<String>,
    pub expunged: bool,
}
/// One line of a file read in a stream: where it starts, how long it is with its line end,
/// and its first and last bytes.
struct StreamLine {
    start: u64,
    len: u64,
    head: [u8; HEAD_BYTES],
    tail: [u8; 2],
}
/// The bytes of a line kept for looking at it: a whole envelope line with its line end.
const HEAD_BYTES: usize = ENVELOPE_BYTES + 2;
impl StreamLine {
    /// The line holds nothing but its line end (`line` gives an empty text).
    fn empty(&self) -> bool {
        match self.len {
            1 => matches!(self.tail[1], b'\n' | b'\r'),
            2 => self.tail == *b"\r\n",
            _ => false,
        }
    }
    fn envelope(&self) -> bool {
        self.len >= 5 && self.head[..5] == *b"From "
    }
    /// The line's first bytes as kept, with its line end when the whole line was kept.
    fn kept(&self) -> &[u8] {
        &self.head[..(self.len as usize).min(HEAD_BYTES)]
    }
    /// An envelope carrying the full mbox date (`dated_envelope`).
    fn dated(&self) -> bool {
        self.envelope() && self.len as usize <= HEAD_BYTES && dated_envelope(self.kept())
    }
    fn crlf(&self) -> bool {
        self.len >= 2 && self.tail == *b"\r\n"
    }
}
/// The next line of `input`; its bytes are added to `keep` up to `cap` bytes in all.
fn stream_line(
    input: &mut impl std::io::BufRead,
    at: &mut u64,
    mut keep: Option<&mut Vec<u8>>,
    cap: usize,
) -> std::io::Result<Option<StreamLine>> {
    let mut l = StreamLine {
        start: *at,
        len: 0,
        head: [0; HEAD_BYTES],
        tail: [0; 2],
    };
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        let (n, done) = buf
            .iter()
            .position(|&b| b == b'\n')
            .map_or((buf.len(), false), |i| (i + 1, true));
        let chunk = &buf[..n];
        let from = (l.len as usize).min(HEAD_BYTES);
        let copy = (HEAD_BYTES - from).min(n);
        l.head[from..from + copy].copy_from_slice(&chunk[..copy]);
        if n >= 2 {
            l.tail = [chunk[n - 2], chunk[n - 1]];
        } else {
            l.tail = [l.tail[1], chunk[0]];
        }
        if let Some(keep) = keep.as_deref_mut() {
            let room = cap.saturating_sub(keep.len()).min(n);
            keep.extend_from_slice(&chunk[..room]);
        }
        l.len += n as u64;
        input.consume(n);
        if done {
            break;
        }
    }
    *at += l.len;
    Ok((l.len > 0).then_some(l))
}
/// Whether a mail's header says Thunderbird deleted it: the expunged flag (0x0008) of its
/// first `X-Mozilla-Status`. Such a mail stays in the file until the folder is compacted.
pub fn expunged(header: &[u8]) -> bool {
    for line in header.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            break;
        }
        let name = b"x-mozilla-status:";
        if line.len() > name.len() && line[..name.len()].eq_ignore_ascii_case(name) {
            let value = String::from_utf8_lossy(&line[name.len()..]);
            return u32::from_str_radix(value.trim(), 16).is_ok_and(|flags| flags & 0x0008 != 0);
        }
    }
    false
}
/// The mails of a mailbox file found in one pass, keeping one header at a time: split as
/// `mailbox` splits them, with each one's day (`day`, over at most `header` bytes of its
/// header) and expunged flag. At most `max` mails; `true` when there are more.
pub fn mailbox_places(
    input: impl std::io::Read,
    max: usize,
    header: usize,
    day: impl Fn(&[u8]) -> Option<String>,
    time: impl Fn() -> Result<(), String>,
) -> Result<(Vec<MailPlace>, bool), String> {
    let io = |e: std::io::Error| format!("io: {e}");
    let mut input = std::io::BufReader::with_capacity(1 << 20, input);
    let mut at = 0u64;
    let mut places = Vec::new();
    let mut kept = Vec::new();
    let Some(first) = stream_line(&mut input, &mut at, None, 0).map_err(io)? else {
        return Err("not a mailbox: first line must begin From ".into());
    };
    if !first.envelope() {
        return Err("not a mailbox: first line must begin From ".into());
    }
    let mut start = at;
    let mut in_header = true;
    // The empty line before an envelope, and whether the line before it ended in CR LF.
    let mut blank: Option<(u64, bool)> = None;
    let mut previous_crlf = false;
    let mut checked = 0u64;
    let close = |kept: &mut Vec<u8>, start: u64, end: u64, places: &mut Vec<MailPlace>| {
        places.push(MailPlace {
            start,
            end,
            day: day(kept),
            expunged: expunged(kept),
        });
        kept.clear();
    };
    // A line read ahead after a dated envelope, already added to the header it belongs to.
    // With it, how long the header was before that line was added.
    let mut ahead: Option<(StreamLine, usize)> = None;
    loop {
        if at >= checked + (64 << 20) {
            checked = at;
            time()?;
        }
        let (l, mark) = match ahead.take() {
            Some(ahead) => ahead,
            None => {
                let mark = kept.len();
                let keep = in_header.then_some(&mut kept);
                let Some(l) = stream_line(&mut input, &mut at, keep, header).map_err(io)? else {
                    close(&mut kept, start, at, &mut places);
                    return Ok((places, false));
                };
                (l, mark)
            }
        };
        // Without an empty line before it, an envelope starts a mail when it carries the
        // full date and a header line follows (`Mailbox`).
        let mut first = None;
        let cut = match blank {
            Some(cut) if l.envelope() => Some(cut),
            None if l.start > start && l.dated() => {
                let mut next_header = Vec::new();
                match stream_line(&mut input, &mut at, Some(&mut next_header), header)
                    .map_err(io)?
                {
                    Some(next) if header_line(next.kept()) => {
                        // The envelope belongs to the next mail, not to this one's header.
                        kept.truncate(mark);
                        first = Some((next, next_header));
                        Some((l.start, previous_crlf))
                    }
                    next => {
                        let mark = kept.len();
                        if in_header {
                            let room = header.saturating_sub(kept.len()).min(next_header.len());
                            kept.extend_from_slice(&next_header[..room]);
                        }
                        ahead = next.map(|next| (next, mark));
                        None
                    }
                }
            }
            _ => None,
        };
        if let Some((b, crlf)) = cut {
            let mut end = b;
            if end > start {
                end -= 1;
                if crlf && end > start && !super::plant("mailbox-stream-keeps-cr") {
                    end -= 1;
                }
            }
            close(&mut kept, start, end, &mut places);
            if places.len() >= max {
                return Ok((places, true));
            }
            start = l.start + l.len;
            in_header = true;
            blank = None;
            previous_crlf = l.crlf();
            if let Some((next, next_header)) = first {
                kept = next_header;
                previous_crlf = next.crlf();
            }
            continue;
        }
        if l.empty() {
            in_header = false;
            blank = Some((l.start, previous_crlf));
        } else {
            blank = None;
        }
        previous_crlf = l.crlf();
    }
}
/// The data of one mail of a mailbox file, as `mailbox` gives it; `None` when it is larger
/// than `max` bytes.
pub fn mail_at(
    input: &mut (impl std::io::Read + std::io::Seek),
    place: &MailPlace,
    max: u64,
) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    let io = |e: std::io::Error| format!("io: {e}");
    let len = place.end - place.start;
    if len > max {
        return Ok(None);
    }
    input
        .seek(std::io::SeekFrom::Start(place.start))
        .map_err(io)?;
    let mut data = Vec::with_capacity(len as usize);
    input.take(len).read_to_end(&mut data).map_err(io)?;
    if data.len() as u64 != len {
        return Err("io: the mailbox became shorter while it was read".into());
    }
    Ok(Some(unescape(&data)))
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Gives at most a few bytes per read, so that lines cross every buffer boundary.
    struct Trickle<'a>(&'a [u8], usize);
    impl std::io::Read for Trickle<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            self.1 = self.1 % 3 + 1;
            let n = self.1.min(out.len()).min(self.0.len());
            out[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }
    /// Three mails as some programs write them: no empty line before each envelope.
    const WITHOUT_EMPTY_LINES: &[u8] = b"From - Mon Dec 07 22:33:48 2026\nX-Mozilla-Status: 0001\n\
        Subject: Kontoauszug\nDate: Mon, 07 Dec 2026 22:33:48 +0100\n\nHallo Anna,\nGruss\n\
        From - Tue Dec 08 11:05:00 2026\nX-Mozilla-Status: 0001\nSubject: Ihre Laborwerte\n\
        Date: Tue, 08 Dec 2026 11:05:00 +0100\n\nVitamin D ist niedrig.\n\
        From praxis@example.org Tue Dec  8 15:54:26 2026 +0100\nSubject: Abschlag\n\nAbschlag\n";
    /// One mail whose body holds lines beginning "From " that start no mail: a sentence, an
    /// escaped envelope, a dated envelope followed by text, a forwarded header.
    const STAYING_WHOLE: &[u8] = b"From - Mon Dec 07 22:33:48 2026\nSubject: Weitergeleitet\n\nHallo,\n\
        From here on: Subject: none\n>From - Tue Dec 08 11:05:00 2026\nX-Mozilla-Status: 0001\n\
        From - Tue Dec 08 11:05:00 2026\nHallo Anna\nFrom: Praxis <p@example.org>\n\
        From - Tue Dec 08 11:05:00 2026 remote\nSubject: x\nFrom Tue Dec 08 11:05:00 2026\nSubject: y\n";
    #[test]
    fn an_envelope_with_its_date_and_a_header_after_it_starts_a_mail_without_an_empty_line() {
        let mails: Vec<Vec<u8>> = mailbox(WITHOUT_EMPTY_LINES).unwrap().collect();
        let subjects: Vec<&[u8]> = mails.iter().map(|m| line(m, line(m, 0).0).1).collect();
        assert_eq!(subjects.len(), 3, "{mails:?}");
        assert_eq!(subjects[1], b"Subject: Ihre Laborwerte");
        assert!(
            mails[0].ends_with(b"Gruss"),
            "the line end before the envelope is its own"
        );
        assert!(mails[2].starts_with(b"Subject: Abschlag"));
        let whole: Vec<Vec<u8>> = mailbox(STAYING_WHOLE).unwrap().collect();
        assert_eq!(whole.len(), 1, "{whole:?}");
    }
    #[test]
    fn a_mailbox_read_from_its_file_splits_exactly_as_one_held_whole() {
        let boxes: [&[u8]; 16] = [
            b"From a\nSubject: one\n\nbody\n\nFrom b\nSubject: two\n\nmore\n",
            b"From a\r\nSubject: one\r\n\r\nbody\r\n\r\nFrom b\r\nSubject: two\r\n\r\nx",
            b"From a\n>From quoted\n>>From twice\nFrom not split\n\nFrom b\n",
            b"From a\n\nFrom b\n\nFrom c\n",
            b"From a\n",
            b"From a",
            b"From a\n\n\n\nFrom b\nx\n\n",
            b"From a\nx\r\n\r\nFrom b\n\r\n\nFrom c\r\nDate: 1 Mar 2016 10:00 +0100\r\n\r\n",
            b"From a\nDate: Fri, 4 Mar 2016 09:12:00 +0100\nX-Mozilla-Status: 0009\n\nb\n\nFrom b\nX-Mozilla-Status: 0001\nDate: 5 Mar 2016\n\nc\n",
            b"From a\n\r\nFrom b\n",
            b"From a\nx\n\r",
            b"From a\n\nFrom \n\n\nFrom c\nDate:\n 7 Apr 2019 00:00 +0000\n\n",
            WITHOUT_EMPTY_LINES,
            b"From - Mon Dec 07 22:33:48 2026\nSubject: a\n\nx\r\nFrom - Mon Dec 07 22:33:48 2026\r\nX-Mozilla-Status: 0001\r\n",
            STAYING_WHOLE,
            b"From a\nDate: 5 Mar 2016\nFrom b Sat Mar  5 10:00:00 2016\nDate: 6 Mar 2016\n\nc\nFrom c Sun Mar  6 10:00:00 2016\nnot a header\nFrom d Mon Mar  7 10:00:00 2016\nDate: 7 Mar 2016\n",
        ];
        for bytes in boxes {
            let whole: Vec<Vec<u8>> = mailbox(bytes).unwrap().collect();
            let (places, more) = mailbox_places(
                Trickle(bytes, 0),
                usize::MAX,
                1 << 20,
                super::super::header_date,
                || Ok(()),
            )
            .unwrap();
            assert!(!more);
            let mut file = std::io::Cursor::new(bytes);
            let read: Vec<Vec<u8>> = places
                .iter()
                .map(|p| mail_at(&mut file, p, u64::MAX).unwrap().unwrap())
                .collect();
            assert_eq!(read, whole, "{}", String::from_utf8_lossy(bytes));
            let days: Vec<_> = whole.iter().map(|m| super::super::header_date(m)).collect();
            let found: Vec<_> = places.iter().map(|p| p.day.clone()).collect();
            assert_eq!(found, days);
        }
        let (places, _) = mailbox_places(
            boxes[8],
            usize::MAX,
            1 << 20,
            super::super::header_date,
            || Ok(()),
        )
        .unwrap();
        let deleted: Vec<bool> = places.iter().map(|p| p.expunged).collect();
        assert_eq!(deleted, [true, false]);
        assert!(mailbox_places(&b"Subject: x\n"[..], 9, 9, |_| None, || Ok(())).is_err());
        let (first, more) = mailbox_places(boxes[3], 2, 1 << 20, |_| None, || Ok(())).unwrap();
        assert_eq!((first.len(), more), (2, true));
    }
}
