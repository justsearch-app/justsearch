//! An Outlook data file read as a mailbox: each message of the file is written out as the
//! mail it was (sender, recipients, subject, day, body and attachments) and read like a mail
//! of a mailbox, so that it is its own message with its own sender and day. Folders, contacts
//! and appointments are messages of the file as well and are read the same way.
use super::{Context, MESSAGES, encoding, plant};
#[cfg(test)]
use crate::Kind;
use jsr_office::Error;
use jsr_office::pst::{
    ATTACHMENT, BINARY, NORMAL_MESSAGE, Properties, Pst, STRING8, TIME, UNICODE,
};
use std::io::{Read, Seek};
use std::time::Instant;

/// Bytes of blocks read in all from one file; four times the largest mailbox.
const READ_BOUND: u64 = 16 << 30;
/// Attached messages inside attached messages.
const NESTED: u32 = 3;
/// Most attachments of one message.
const ATTACHMENTS: usize = 1_000;

const SUBJECT: u16 = 0x0037;
const TRANSPORT_HEADERS: u16 = 0x007D;
const SENDER_NAME: u16 = 0x0C1A;
const SENT_FOR_NAME: u16 = 0x0042;
const SENDER_SMTP: u16 = 0x5D01;
const SENDER_ADDRESS: u16 = 0x0C1F;
const DISPLAY_TO: u16 = 0x0E04;
const DISPLAY_CC: u16 = 0x0E03;
const DELIVERED: u16 = 0x0E06;
const SUBMITTED: u16 = 0x0039;
const CREATED: u16 = 0x3007;
const NATIVE_BODY: u16 = 0x1016;
const PLAIN: u16 = 0x1000;
const RTF: u16 = 0x1009;
const HTML: u16 = 0x1013;
const INTERNET_CPID: u16 = 0x3FDE;
const ATTACH_DATA: u16 = 0x3701;
const ATTACH_LONG_NAME: u16 = 0x3707;
const ATTACH_NAME: u16 = 0x3704;
const DISPLAY_NAME: u16 = 0x3001;
const ATTACH_MIME: u16 = 0x370E;
const ATTACH_METHOD: u16 = 0x3705;

impl Context<'_> {
    /// Reads the messages of an Outlook data file, the newest first when they do not all fit.
    /// Time is shared out so that what was read is kept when a slow disk cannot give all of
    /// it: the days of the messages are gathered for a quarter of the time, those with the
    /// highest node numbers (the latest made) first; the newest that fit are measured in a
    /// third of what is left, and the reading stops a tenth before the file's time bound.
    /// Messages left out for time are said to be missing (`pst-time`).
    pub(super) fn pst_file<R: Read + Seek>(&mut self, file: R) -> Result<(), String> {
        self.time()?;
        let start = Instant::now();
        let left = self.deadline.saturating_duration_since(start);
        let soft = start + left.mul_f64(0.9);
        let gather = start + left / 4;
        let mut pst = Pst::open(file, Some(soft), READ_BOUND).map_err(|e| e.to_string())?;
        if pst.password().map_err(|e| e.to_string())? {
            return Err(crate::PASSWORD.into());
        }
        let (mut nodes, more) = pst
            .nodes(&[NORMAL_MESSAGE], MESSAGES as usize)
            .map_err(|e| e.to_string())?;
        nodes.sort_by_key(|n| std::cmp::Reverse(n.nid));
        let max = self.limits.max_input_bytes;
        // Each message's day, read from its properties; a message that cannot be read is left
        // out and named in a warning.
        let mut found = Vec::with_capacity(nodes.len());
        let mut unreadable = 0usize;
        let mut late = false;
        for node in nodes {
            if Instant::now() >= gather {
                late = true;
                break;
            }
            match pst.properties(node.data, node.sub, max) {
                Ok(p) => {
                    let at = [DELIVERED, SUBMITTED, CREATED]
                        .into_iter()
                        .find_map(|id| time(&mut pst, &p, id));
                    found.push((at, node));
                }
                Err(Error::TimeLimit) => {
                    late = true;
                    break;
                }
                Err(e @ Error::Io(_)) => return Err(e.to_string()),
                Err(_) => unreadable += 1,
            }
        }
        if found.is_empty() && unreadable > 0 {
            return Err("not a readable pst: no message could be read".into());
        }
        // Oldest first, as a mailbox keeps them; undated ones first.
        found.sort_by_key(|&(at, node)| (at, node.nid));
        let days: Vec<Option<String>> = found
            .iter()
            .map(|(at, _)| at.and_then(|t| super::date(&rfc5322(t))))
            .collect();
        let mut keep = vec![true; found.len()];
        if !plant("pst-keeps-oldest") {
            let now = Instant::now();
            let measure = now + soft.saturating_duration_since(now) / 3;
            let (chosen, stopped) = self.pst_newest(&days, measure, &mut |n| {
                let (_, node) = found[n];
                mail(&mut pst, node.data, node.sub, max, 0)
            })?;
            keep = chosen;
            late |= stopped;
            self.newest = true;
        }
        let mut cut = false;
        for (n, &(_, node)) in found.iter().enumerate() {
            if !keep[n] {
                continue;
            }
            if Instant::now() >= soft {
                late = true;
                break;
            }
            let message = match mail(&mut pst, node.data, node.sub, max, 0) {
                Ok((m, c)) => {
                    cut |= c;
                    m
                }
                Err(Error::TimeLimit) => {
                    late = true;
                    break;
                }
                Err(e @ Error::Io(_)) => return Err(e.to_string()),
                Err(_) => {
                    unreadable += 1;
                    continue;
                }
            };
            if self.mailbox_message(n, &message, 1, true)? {
                break;
            }
        }
        if cut {
            self.file_cut();
        }
        if unreadable > 0 {
            self.own("damaged");
            self.warnings.add(
                "pst",
                format!("{unreadable} message(s) of the file could not be read (damaged)"),
            );
        }
        if late && plant("pst-late-loses-all") {
            return Err("time limit reached".into());
        }
        if late {
            self.own("time");
            self.warnings.add(
                "pst",
                "older messages are missing: the file could not be read in time",
            );
        }
        if more && !self.chars_cut {
            self.own("messages");
        }
        if !late && keep.contains(&false) {
            self.cut_chars();
        }
        Ok(())
    }

    /// Which messages to read so that the newest fill the text bound, as `newest_mails` does
    /// for a mailbox: each measured in a reading of its own that is thrown away, until the
    /// next would not fit. When `deadline` comes first, the newest measured so far are kept and
    /// `true` says that older ones are missing.
    fn pst_newest(
        &self,
        days: &[Option<String>],
        deadline: Instant,
        mail: &mut dyn FnMut(usize) -> Result<(Vec<u8>, bool), Error>,
    ) -> Result<(Vec<bool>, bool), String> {
        let mut dispatch = super::Dispatch::new(self.dispatch.kind, self.limits, deadline);
        dispatch.native_only = self.dispatch.native_only;
        let mut order: Vec<usize> = (0..days.len()).collect();
        order.sort_by(|&a, &b| (&days[b], b).cmp(&(&days[a], a)));
        let mut keep = vec![false; days.len()];
        let mut used = 0usize;
        let mut kept = 0usize;
        for &i in &order {
            if Instant::now() >= deadline {
                return Ok((keep, true));
            }
            let bytes = match mail(i) {
                Ok((m, _)) => m,
                Err(Error::TimeLimit) => return Ok((keep, true)),
                Err(e @ Error::Io(_)) => return Err(e.to_string()),
                // Unreadable: left out here and counted when read.
                Err(_) => {
                    keep[i] = true;
                    continue;
                }
            };
            let mut scratch = Context::new(self.limits, &dispatch);
            scratch.top = self.top;
            dispatch.parts.set(0);
            if scratch.message(&bytes, 1, false, false).is_err() {
                return Ok((keep, true));
            }
            used = used.saturating_add(scratch.chars + 1);
            if kept > 0 && (used > self.limits.max_chars || scratch.chars_cut) {
                break;
            }
            keep[i] = true;
            kept += 1;
            if used > self.limits.max_chars || scratch.chars_cut {
                break;
            }
        }
        Ok((keep, false))
    }
}

/// The `Date` field of a mail's own headers, when it names a day.
fn written_date(headers: &str) -> Option<String> {
    let mut value: Option<String> = None;
    for line in headers.lines() {
        if line.is_empty() {
            break;
        }
        if line.starts_with([' ', '\t']) {
            if let Some(v) = value.as_mut() {
                v.push(' ');
                v.push_str(line.trim());
            }
            continue;
        }
        if value.is_some() {
            break;
        }
        if let Some(v) = line
            .get(..5)
            .filter(|n| n.eq_ignore_ascii_case("date:"))
            .and_then(|_| line.get(5..))
        {
            value = Some(v.trim().to_owned());
        }
    }
    value.filter(|v| super::date(v).is_some())
}

fn time<R: Read + Seek>(pst: &mut Pst<R>, p: &Properties, id: u16) -> Option<u64> {
    if p.kind(id) != Some(TIME) {
        return None;
    }
    let v = pst.value(p, id, 8).ok()??;
    let t = u64::from_le_bytes(v.get(..8)?.try_into().ok()?);
    (t > 0).then_some(t)
}

/// A string property, of either string type.
fn string<R: Read + Seek>(
    pst: &mut Pst<R>,
    p: &Properties,
    id: u16,
    max: u64,
) -> Result<Option<String>, Error> {
    let kind = p.kind(id);
    if !matches!(kind, Some(UNICODE | STRING8)) {
        return Ok(None);
    }
    let Some(v) = pst.value(p, id, max)? else {
        return Ok(None);
    };
    let s = if kind == Some(UNICODE) {
        let units: Vec<u16> = v
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        encoding::page(&v, 1252)
    };
    let s = s.trim_end_matches('\0').to_owned();
    Ok((!s.trim().is_empty()).then_some(s))
}

/// The day and time of a FILETIME as an RFC 5322 date in UTC.
fn rfc5322(filetime: u64) -> String {
    let secs = (filetime / 10_000_000) as i64 - 11_644_473_600;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{day} {} {year} {:02}:{:02}:{:02} +0000",
        MONTHS[(month - 1) as usize],
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4 + bytes.len() / 57 * 2);
    for (i, c) in bytes.chunks(3).enumerate() {
        if i > 0 && i % 19 == 0 {
            out.push_str("\r\n");
        }
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                out.push(ABC[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A header value: ASCII as it is, anything else as an RFC 2047 word. Line ends are dropped.
fn header(value: &str) -> String {
    let value: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if value.is_ascii() {
        value
    } else {
        format!(
            "=?utf-8?b?{}?=",
            base64(value.as_bytes()).replace("\r\n", "")
        )
    }
}

/// The character set HTML bytes are in, from the message's code page.
fn charset(cpid: Option<u32>) -> Option<&'static str> {
    Some(match cpid? {
        65001 => "utf-8",
        1250 => "windows-1250",
        1251 => "windows-1251",
        1252 => "windows-1252",
        1253 => "windows-1253",
        1254 => "windows-1254",
        1257 => "windows-1257",
        28591 => "iso-8859-1",
        28592 => "iso-8859-2",
        28605 => "iso-8859-15",
        20127 => "us-ascii",
        20866 => "koi8-r",
        21866 => "koi8-u",
        932 => "shift_jis",
        936 => "gbk",
        949 => "euc-kr",
        950 => "big5",
        50220 => "iso-2022-jp",
        51932 => "euc-jp",
        _ => return None,
    })
}

/// A value read without letting it end the message: the time limit ends the reading, any
/// other fault (damage, a value over its bound) leaves the value out.
fn soft<T>(r: Result<T, Error>) -> Result<Option<T>, Error> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e @ (Error::TimeLimit | Error::Io(_))) => Err(e),
        Err(_) => Ok(None),
    }
}

/// A text field of a written mail: read up to 1 MiB and cut to `chars` characters; a longer
/// or damaged one is left out. A list of thousands of recipients stays a field of its own.
fn field<R: Read + Seek>(
    pst: &mut Pst<R>,
    p: &Properties,
    id: u16,
    chars: usize,
) -> Result<Option<String>, Error> {
    if plant("pst-long-field-ends-mail") {
        return string(pst, p, id, 65_536);
    }
    Ok(soft(string(pst, p, id, 1 << 20))?
        .flatten()
        .map(|s| s.chars().take(chars).collect()))
}

/// The bytes `len` bytes take in base64, as they are written into a mail.
fn encoded(len: usize) -> u64 {
    (len as u64).div_ceil(3) * 4 + (len as u64) / 57 * 2
}

/// One message of the file written out as a MIME mail: headers from its properties, its body
/// in the form it was written in, and its attachments; attached messages as mails within.
/// The values written are bounded by `max` bytes in all, counted as written in base64, the body first, then the attachments
/// while they fit; an attachment that does not fit, cannot be read or that no reader reads
/// (pictures, unknown kinds) keeps its name only. `true` when something was left out for the
/// bound.
fn mail<R: Read + Seek>(
    pst: &mut Pst<R>,
    data: u64,
    sub: u64,
    max: u64,
    nested: u32,
) -> Result<(Vec<u8>, bool), Error> {
    let mut left = max;
    let mut cut = false;
    let bytes = write_mail(pst, data, sub, &mut left, &mut cut, nested)?;
    Ok((bytes, cut))
}

fn write_mail<R: Read + Seek>(
    pst: &mut Pst<R>,
    data: u64,
    sub: u64,
    left: &mut u64,
    cut: &mut bool,
    nested: u32,
) -> Result<Vec<u8>, Error> {
    let p = pst.properties(data, sub, (*left).min(1 << 24))?;
    let mut out = String::new();
    let name = match field(pst, &p, SENDER_NAME, 512)? {
        Some(n) => Some(n),
        None => field(pst, &p, SENT_FOR_NAME, 512)?,
    };
    let address = match field(pst, &p, SENDER_SMTP, 512)? {
        Some(a) => Some(a),
        None => field(pst, &p, SENDER_ADDRESS, 512)?,
    }
    .filter(|a| a.contains('@'));
    match (name, address) {
        (Some(n), Some(a)) => out.push_str(&format!("From: {} <{}>\r\n", header(&n), header(&a))),
        (Some(n), None) => out.push_str(&format!("From: {}\r\n", header(&n))),
        (None, Some(a)) => out.push_str(&format!("From: <{}>\r\n", header(&a))),
        (None, None) => {}
    }
    for (id, name) in [(DISPLAY_TO, "To"), (DISPLAY_CC, "Cc")] {
        if let Some(v) = field(pst, &p, id, 8_192)? {
            out.push_str(&format!("{name}: {}\r\n", header(&v)));
        }
    }
    if let Some(mut s) = field(pst, &p, SUBJECT, 4_096)? {
        // Outlook keeps the length of the subject's prefix ("RE: ") before it.
        if s.starts_with('\u{1}') {
            s = s.chars().skip(2).collect();
        }
        out.push_str(&format!("Subject: {}\r\n", header(&s)));
    }
    // The day as the sender wrote it, from the headers the mail arrived with; else the day
    // Outlook received, sent or made it, in UTC.
    let written = field(pst, &p, TRANSPORT_HEADERS, 1 << 20)?
        .and_then(|h| written_date(&h))
        .filter(|_| !plant("pst-day-in-utc"));
    if let Some(d) = written {
        out.push_str(&format!("Date: {}\r\n", header(&d)));
    } else if let Some(t) = [DELIVERED, SUBMITTED, CREATED]
        .into_iter()
        .find_map(|id| time(pst, &p, id))
    {
        out.push_str(&format!("Date: {}\r\n", rfc5322(t)));
    }
    let boundary = "=_jsr-pst-part_0a1b2c3d4e5f";
    out.push_str(&format!(
        "MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n"
    ));
    let mut bytes = out.into_bytes();
    let part = |bytes: &mut Vec<u8>, head: &str, body: &[u8]| {
        bytes.extend_from_slice(format!("--{boundary}\r\n{head}").as_bytes());
        bytes.extend_from_slice(b"Content-Transfer-Encoding: base64\r\n\r\n");
        bytes.extend_from_slice(base64(body).as_bytes());
        bytes.extend_from_slice(b"\r\n");
    };
    match body(pst, &p, *left / 4 * 3) {
        Ok(Some((ty, body))) => {
            *left = left.saturating_sub(encoded(body.len()));
            part(&mut bytes, &format!("Content-Type: {ty}\r\n"), &body);
        }
        Ok(None) => {}
        Err(e @ (Error::TimeLimit | Error::Io(_))) => return Err(e),
        Err(Error::TooLarge(_)) => *cut = true,
        Err(_) => {}
    }
    for (n, id) in p.subnodes_of(ATTACHMENT).into_iter().enumerate() {
        if n >= ATTACHMENTS {
            *cut = true;
            break;
        }
        let Some(a) = soft(pst.sub_properties(&p, id, 1 << 24))? else {
            continue;
        };
        let name = match field(pst, &a, ATTACH_LONG_NAME, 1024)? {
            Some(n) => Some(n),
            None => match field(pst, &a, ATTACH_NAME, 1024)? {
                Some(n) => Some(n),
                None => field(pst, &a, DISPLAY_NAME, 1024)?,
            },
        };
        let disposition = name.as_deref().map_or_else(
            || "Content-Disposition: attachment\r\n".to_owned(),
            |n| {
                let encoded: String = n
                    .bytes()
                    .map(|b| {
                        if b.is_ascii_alphanumeric() || b"._-".contains(&b) {
                            (b as char).to_string()
                        } else {
                            format!("%{b:02X}")
                        }
                    })
                    .collect();
                format!("Content-Disposition: attachment; filename*=utf-8''{encoded}\r\n")
            },
        );
        // An attached message (method 5) is kept as an object holding a whole message.
        if a.integer(ATTACH_METHOD) == Some(5) {
            if nested >= NESTED {
                continue;
            }
            let object = soft(a.object(ATTACH_DATA))?.flatten();
            let inner = match object.and_then(|o| a.subnode(o)) {
                Some((d, s)) => soft(write_mail(pst, d, s, left, cut, nested + 1))?,
                None => None,
            };
            match inner {
                Some(m) => part(&mut bytes, "Content-Type: message/rfc822\r\n", &m),
                None => part(
                    &mut bytes,
                    &format!("Content-Type: application/octet-stream\r\n{disposition}"),
                    &[],
                ),
            }
            continue;
        }
        let ty = field(pst, &a, ATTACH_MIME, 128)?
            .filter(|t| t.contains('/') && t.is_ascii() && !t.contains(['\r', '\n', ';', '"']))
            .unwrap_or_else(|| "application/octet-stream".into());
        // Only what a reader reads is taken from the file; pictures here are not recognised.
        let read = super::route(name.as_deref(), Some(&ty))
            .is_some_and(|k| k != crate::Kind::Picture)
            || plant("pst-pictures-read");
        let data = if read && a.kind(ATTACH_DATA) == Some(BINARY) {
            match pst.value(&a, ATTACH_DATA, *left / 4 * 3) {
                Ok(v) => v.unwrap_or_default(),
                Err(e @ (Error::TimeLimit | Error::Io(_))) => return Err(e),
                Err(Error::TooLarge(_)) if !plant("pst-attachment-ends-mail") => {
                    *cut = true;
                    Vec::new()
                }
                Err(e @ Error::TooLarge(_)) => return Err(e),
                Err(_) => Vec::new(),
            }
        } else {
            Vec::new()
        };
        if !plant("pst-mail-unbounded") {
            *left = left.saturating_sub(encoded(data.len()));
        }
        part(
            &mut bytes,
            &format!("Content-Type: {ty}\r\n{disposition}"),
            &data,
        );
    }
    bytes.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(bytes)
}

/// The body in the form the message was written in (as Outlook's own reading does), then
/// HTML, RTF and plain text. RTF is read to text here.
fn body<R: Read + Seek>(
    pst: &mut Pst<R>,
    p: &Properties,
    max: u64,
) -> Result<Option<(String, Vec<u8>)>, Error> {
    let native = match p.integer(NATIVE_BODY) {
        Some(1) => Some(PLAIN),
        Some(2) => Some(RTF),
        Some(3) => Some(HTML),
        _ => None,
    };
    for id in native.into_iter().chain(
        [HTML, RTF, PLAIN]
            .into_iter()
            .filter(|&id| Some(id) != native),
    ) {
        match (id, p.kind(id)) {
            (PLAIN, Some(UNICODE | STRING8)) => {
                if let Some(s) = string(pst, p, PLAIN, max)? {
                    let s = s.replace("\r\n", "\n");
                    return Ok(Some(("text/plain; charset=utf-8".into(), s.into_bytes())));
                }
            }
            (HTML, Some(BINARY)) => {
                let Some(v) = pst.value(p, HTML, max)? else {
                    continue;
                };
                if v.is_empty() {
                    continue;
                }
                let ty = match charset(p.integer(INTERNET_CPID)) {
                    Some(c) => format!("text/html; charset={c}"),
                    None => "text/html".into(),
                };
                return Ok(Some((ty, v)));
            }
            (HTML, Some(UNICODE | STRING8)) => {
                if let Some(s) = string(pst, p, HTML, max)? {
                    return Ok(Some(("text/html; charset=utf-8".into(), s.into_bytes())));
                }
            }
            (RTF, Some(BINARY)) => {
                let Some(v) = pst.value(p, RTF, max)? else {
                    continue;
                };
                let Ok(raw) = jsr_office::msg::decompress_rtf(
                    &v,
                    max,
                    std::time::Instant::now() + std::time::Duration::from_secs(10),
                    |_| {},
                    |_| {},
                ) else {
                    continue;
                };
                let limits = jsr_office::Limits {
                    max_input_bytes: max,
                    ..jsr_office::Limits::default()
                };
                if let Ok(d) = jsr_office::rtf::read_message(&raw, &limits)
                    && !d.text.trim().is_empty()
                {
                    return Ok(Some((
                        "text/plain; charset=utf-8".into(),
                        d.text.into_bytes(),
                    )));
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

// The writer of the reader's own tests, and what it takes from the reader.
#[cfg(test)]
use jsr_office::pst::{INTEGER32, OBJECT, PERMUTE_DECODE};
#[cfg(test)]
#[path = "../../../office/src/pst/write.rs"]
#[allow(dead_code)] // Attached messages are written only by the reader's own tests.
mod write;

#[cfg(test)]
mod tests {
    use super::write::{Message, Value, Writer, unicode};
    use super::*;
    use crate::{Limits, extract_stream};

    fn read_with(
        file: impl Read + Seek,
        limits: &Limits,
        time: std::time::Duration,
    ) -> Result<crate::Extracted, crate::Failure> {
        extract_stream(file, Kind::Pst, limits, Instant::now() + time)
    }

    fn note(subject: &str, day: u64, body: &str) -> Message {
        Message {
            properties: vec![
                (0x0037, unicode(subject)),
                (0x0C1A, unicode("Anna Berger")),
                (0x0E06, Value::Time(day * 86_400 * 10_000_000)),
                (0x1000, unicode(body)),
            ],
            attachments: Vec::new(),
        }
    }

    fn attached(name: &str, mime: &str, data: Vec<u8>) -> Message {
        Message {
            properties: vec![
                (0x3705, Value::Int(1)),
                (0x3707, unicode(name)),
                (0x370E, unicode(mime)),
                (0x3701, Value::Bytes(BINARY, data)),
            ],
            attachments: Vec::new(),
        }
    }

    #[test]
    fn an_attachment_or_field_over_its_bound_leaves_out_only_itself() {
        let limits = Limits {
            max_input_bytes: 1 << 20,
            ..Limits::default()
        };
        let mut m = note("Nebenkosten", 154_204, "Der Brief bleibt.");
        // A distribution list of thousands of names.
        m.properties
            .push((0x0E04, unicode(&"Verteiler Nord; ".repeat(6_000))));
        m.attachments
            .push(attached("Gesamt.txt", "text/plain", vec![b'x'; 2 << 20]));
        m.attachments.push(attached(
            "Notiz.txt",
            "text/plain",
            b"kleiner Anhang".to_vec(),
        ));
        let file = Writer::new().finish(&[m]);
        let d = read_with(std::io::Cursor::new(file), &limits, limits.time).unwrap();
        assert_eq!(d.outcome, "cut file-bytes", "{:?}", d.warnings);
        for kept in [
            "Der Brief bleibt.",
            "Gesamt.txt",
            "Notiz.txt\nkleiner Anhang",
        ] {
            assert!(d.text.contains(kept), "{kept}: {}", d.text);
        }
        assert_eq!(d.messages.lines().count(), 1);
        // A picture is not taken from the file at all: no reader reads it here.
        let mut m = note("Urlaub", 154_204, "Fotos vom Strand.");
        m.attachments
            .push(attached("Strand.jpg", "image/jpeg", vec![0xFF; 2 << 20]));
        let file = Writer::new().finish(&[m]);
        let d = read_with(std::io::Cursor::new(file), &limits, limits.time).unwrap();
        assert_eq!(d.outcome, "full", "{:?}", d.warnings);
        assert!(
            d.text.contains("Fotos vom Strand.\nStrand.jpg"),
            "{}",
            d.text
        );
    }

    #[test]
    fn a_small_file_naming_one_value_again_and_again_writes_a_mail_within_the_file_bound() {
        let shared = "Wiederholte Zeile im Anhang.\n".repeat(9_000).into_bytes();
        let mut m = note("Viele Anhänge", 154_204, "Ein Brief.");
        for n in 0..1_000 {
            m.attachments.push(attached(
                &format!("Teil {n}.txt"),
                "text/plain",
                shared.clone(),
            ));
        }
        let mut w = Writer::new();
        w.shared = true;
        let file = w.finish(&[m]);
        assert!(file.len() < 1 << 20, "{}", file.len());
        // 1,000 times 261 kB named; one written mail holds at most the file bound of 2 MiB.
        let limits = Limits {
            max_input_bytes: 2 << 20,
            ..Limits::default()
        };
        let d = read_with(std::io::Cursor::new(file), &limits, limits.time).unwrap();
        assert_eq!(d.outcome, "cut file-bytes", "{:?}", d.warnings);
        assert!(d.text.len() < 2 << 20, "{}", d.text.len());
        assert!(d.text.contains("Teil 999.txt"));
        assert!(
            d.text.starts_with("Viele Anhänge"),
            "{:?}",
            d.text.get(..100)
        );
        assert!(d.text.chars().count() <= limits.max_chars);
    }

    /// Reads slowly, as a spinning disk does, or fails after some reads, as a file another
    /// program holds may.
    struct Disk<R> {
        inner: R,
        pause: std::time::Duration,
        fail_after: Option<usize>,
        reads: usize,
    }
    impl<R: Read> Read for Disk<R> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.reads += 1;
            if self.fail_after.is_some_and(|n| self.reads > n) {
                return Err(std::io::Error::other("the process cannot access the file"));
            }
            std::thread::sleep(self.pause);
            self.inner.read(buf)
        }
    }
    impl<R: Seek> Seek for Disk<R> {
        fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
            self.inner.seek(to)
        }
    }

    #[test]
    fn a_slow_disk_keeps_the_newest_mails_read_in_time_and_says_older_are_missing() {
        let messages: Vec<Message> = (0..600)
            .map(|n| {
                note(
                    &format!("Nachricht {n}"),
                    150_000 + n,
                    &format!("Inhalt {n}"),
                )
            })
            .collect();
        let file = Writer::new().finish(&messages);
        let slow = Disk {
            inner: std::io::Cursor::new(file),
            pause: std::time::Duration::from_millis(3),
            fail_after: None,
            reads: 0,
        };
        let limits = Limits::default();
        let d = read_with(slow, &limits, std::time::Duration::from_millis(1500)).unwrap();
        assert_eq!(d.outcome, "cut pst-time", "{:?}", d.warnings);
        assert!(d.text.contains("Nachricht 599\n"), "{}", d.text);
        assert!(!d.text.contains("Nachricht 0\n"));
        assert!(
            d.warnings
                .iter()
                .any(|w| w.contains("older messages are missing"))
        );
    }

    #[test]
    fn a_file_another_program_holds_is_a_circumstance_tried_again_not_a_damaged_file() {
        let file = Writer::new().finish(&[note("Gehalt", 154_204, "Abrechnung")]);
        let held = Disk {
            inner: std::io::Cursor::new(file),
            pause: std::time::Duration::ZERO,
            fail_after: Some(3),
            reads: 0,
        };
        let limits = Limits::default();
        let failure = read_with(held, &limits, limits.time).unwrap_err();
        // `io: ` makes the reading "unopened": the earlier text serves and the file is tried
        // again on the next run (`decide::action`, test
        // `ordinary_edits_moves_and_deletions_are_visible_and_unopened_edits_keep_text`).
        assert!(failure.reason.starts_with("io: "), "{}", failure.reason);
    }

    #[test]
    fn a_file_larger_than_the_text_bound_keeps_its_newest_mails() {
        let sample = include_bytes!("../../../jsr/tests/data/outlook.pst");
        let read = |max_chars| {
            let limits = Limits {
                max_chars,
                ..Limits::default()
            };
            let deadline = std::time::Instant::now() + limits.time;
            extract_stream(
                std::io::Cursor::new(sample.to_vec()),
                Kind::Pst,
                &limits,
                deadline,
            )
            .unwrap()
        };
        let whole = read(Limits::default().max_chars);
        assert_eq!(whole.outcome, "full");
        assert!(whole.text.contains("Techniker") && whole.text.contains("Fußmatte"));
        assert_eq!(whole.messages.lines().count(), 2, "{}", whole.messages);
        // The first mail and its attachment do not fit beside the second: the second, newer
        // one is kept whole.
        let newest = read(400);
        assert!(
            newest.newest_mails && newest.truncated,
            "{}",
            newest.outcome
        );
        assert!(
            newest.text.starts_with("Re: Heizungswartung\n"),
            "{}",
            newest.text
        );
        assert!(newest.text.contains("48213") && !newest.text.contains("Techniker"));
    }

    #[test]
    fn filetimes_become_the_days_they_name() {
        // 30 Aug 2017 14:03:05 UTC.
        let t = (1_504_101_785u64 + 11_644_473_600) * 10_000_000;
        assert_eq!(rfc5322(t), "30 Aug 2017 14:03:05 +0000");
        assert_eq!(
            rfc5322(11_644_473_600 * 10_000_000),
            "1 Jan 1970 00:00:00 +0000"
        );
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(header("Grüße"), "=?utf-8?b?R3LDvMOfZQ==?=");
        // A mail written just after midnight in Berlin keeps the day its sender wrote.
        let headers = "Received: from x\r\nDate: Wed, 15 Mar 2023 00:30:00\r\n +0100\r\nFrom: a\r\n\r\nDate: 1 Jan 2000";
        assert_eq!(
            written_date(headers).as_deref(),
            Some("Wed, 15 Mar 2023 00:30:00 +0100")
        );
        assert_eq!(written_date("Date: someday\r\n"), None);
        // A raw character across the fifth byte of a header line is no date and no fault.
        assert_eq!(
            written_date("X-äöü: 1\r\nDate: 1 Mar 2023 10:00 +0100\r\n").as_deref(),
            Some("1 Mar 2023 10:00 +0100")
        );
        assert_eq!(written_date("Dätüm: 1 Mar 2023\r\n"), None);
    }
}
