//! Saved event and contact details, without executing alarms or following links/attachments.
use crate::{Kind, containers::encoding};
use std::{borrow::Cow, time::Instant};

pub(crate) mod shown;

struct Record {
    body: String,
    chars: usize,
    max: usize,
    title: Option<String>,
    entries: usize,
    skipped: bool,
}
impl Record {
    fn append(&mut self, value: &str) {
        if value.is_empty() || self.chars >= self.max {
            return;
        }
        if !self.body.is_empty() {
            self.body.push('\n');
            self.chars += 1;
        }
        for c in value.chars().take(self.max.saturating_sub(self.chars)) {
            self.body.push(c);
            self.chars += 1;
        }
    }
}

fn name(head: &str) -> &str {
    head.split(';')
        .next()
        .unwrap_or("")
        .rsplit('.')
        .next()
        .unwrap_or("")
}
fn one_of(s: &str, list: &[&str]) -> bool {
    list.iter().any(|k| s.eq_ignore_ascii_case(k))
}

// Keep extension fields and future components by default. These properties
// describe serialization, record identity, synchronization or key material.
fn technical(key: &str) -> bool {
    one_of(
        key,
        &[
            "VERSION",
            "PRODID",
            "UID",
            "DTSTAMP",
            "CREATED",
            "LAST-MODIFIED",
            "REV",
            "SEQUENCE",
            "CLIENTPIDMAP",
            "KEY",
        ],
    )
}

fn quoted_printable(head: &str) -> bool {
    parameters(head).any(|(param, v)| {
        param.eq_ignore_ascii_case("ENCODING") && v.eq_ignore_ascii_case("QUOTED-PRINTABLE")
    })
}

fn decode<'a>(head: &str, value: &'a [u8]) -> Option<Cow<'a, str>> {
    let mut charset = None;
    for (param, v) in parameters(head) {
        if param.eq_ignore_ascii_case("ENCODING")
            && !one_of(v, &["7BIT", "8BIT", "QUOTED-PRINTABLE"])
            || param.eq_ignore_ascii_case("VALUE") && v.eq_ignore_ascii_case("BINARY")
        {
            return None;
        }
        if param.eq_ignore_ascii_case("CHARSET") {
            charset = Some(v);
        }
    }
    if quoted_printable(head) {
        let (bytes, _) = encoding::transfer(value, "quoted-printable", value.len());
        return Some(Cow::Owned(encoding::text(&bytes, charset).0));
    }
    // A mail attachment may already have been converted to Unicode.
    match std::str::from_utf8(value) {
        Ok(s) => Some(Cow::Borrowed(s)),
        Err(_) => Some(Cow::Owned(encoding::text(value, Some(charset?)).0)),
    }
}

fn parameter_tokens(head: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    head.split(move |c| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ';' && !quoted
    })
    .skip(1)
}

fn parameters(head: &str) -> impl Iterator<Item = (&str, &str)> {
    parameter_tokens(head)
        .filter_map(|s| s.split_once('='))
        .map(|(key, value)| (key, value.trim_matches('"')))
}

// Content IDs and UUIDs are opaque references.
fn opaque_uri(s: &str) -> bool {
    crate::data_header(s.trim_start()).is_some()
        || s.trim_start()
            .split_once(':')
            .is_some_and(|(scheme, rest)| {
                one_of(scheme, &["cid", "blob"])
                    || (scheme.eq_ignore_ascii_case("urn")
                        && rest
                            .get(..5)
                            .is_some_and(|p| p.eq_ignore_ascii_case("uuid:")))
            })
}

fn display_parameter(param: &str, value: &str) -> bool {
    // Serialization, property IDs and directory lookup pointers.
    !one_of(param, &["VALUE", "CHARSET", "ENCODING", "PID", "ALTID", "DIR"])
        && !opaque_uri(value)
        // TYPE is a token list, never a nested property header.
        && !(param.eq_ignore_ascii_case("TYPE") && value.contains([';', ':', '=']))
}

// Preserve the exact date too. Split a compact date/time into searchable
// components without inventing a time zone or expanding a recurrence.
fn date(value: &str) -> Option<String> {
    let day = value.get(..8)?;
    if !day.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut out = format!("{}-{}-{}", &day[..4], &day[4..6], &day[6..]);
    if value.len() > 8 {
        let clock = value.strip_prefix(day)?.strip_prefix(['T', 't'])?;
        let digits = clock.get(..4)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        out.push_str(&format!(" {}:{}", &digits[..2], &digits[2..]));
    }
    Some(out)
}

const FIELD_LIMIT: usize = 1 << 20;

// Unfold bytes before decoding. Old vCards also wrap quoted-printable
// values at '=' without indenting the next line. Find the first unquoted
// colon once, even when the header itself spans many lines.
fn unfold<'a>(
    first: &'a [u8],
    lines: &mut std::iter::Peekable<impl Iterator<Item = &'a [u8]>>,
) -> (Cow<'a, [u8]>, Option<usize>, bool) {
    let mut line = Cow::Borrowed(&first[..first.len().min(FIELD_LIMIT)]);
    let mut long = first.len() > FIELD_LIMIT;
    let mut quoted = false;
    let mut colon = None;
    let mut qp = false;
    let mut start = 0;
    let mut tail = first;
    loop {
        if colon.is_none() {
            for (i, &c) in line.iter().enumerate().skip(start) {
                if c == b'"' {
                    quoted = !quoted;
                } else if c == b':' && !quoted {
                    colon = Some(i);
                    qp = std::str::from_utf8(&line[..i]).is_ok_and(quoted_printable);
                    break;
                }
            }
        }
        let soft = qp && tail.ends_with(b"=");
        let Some(next) = lines.next_if(|next| {
            matches!(next.first(), Some(b' ' | b'\t'))
                || soft
                    && !next
                        .get(..6)
                        .is_some_and(|p| p.eq_ignore_ascii_case(b"BEGIN:"))
                    && !next
                        .get(..4)
                        .is_some_and(|p| p.eq_ignore_ascii_case(b"END:"))
        }) else {
            break;
        };
        tail = next
            .strip_prefix(b" ")
            .or_else(|| next.strip_prefix(b"\t"))
            .unwrap_or(next);
        start = line.len();
        if !long {
            let buf = line.to_mut();
            if soft {
                buf.pop();
            }
            if buf.len().saturating_add(tail.len()) > FIELD_LIMIT {
                long = true;
            } else {
                buf.extend_from_slice(tail);
            }
        }
    }
    (line, colon, long)
}

fn visible(value: &str, structured: bool) -> String {
    let mut out = String::new();
    let mut iter = value.chars();
    while let Some(c) = iter.next() {
        match c {
            '\\' => match iter.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(e @ (',' | ';' | '\\')) => out.push(e),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            },
            ';' | ',' if structured => {
                if !out.ends_with([' ', '\n']) {
                    out.push(' ');
                }
            }
            '\t' => out.push(' '),
            c if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out.trim().to_owned()
}

pub(crate) struct Reading {
    pub title: Option<String>,
    pub text: String,
    pub notes: Vec<String>,
    pub event_location: Option<String>,
}

pub(crate) fn read(
    bytes: &[u8],
    kind: Kind,
    max: usize,
    until: Instant,
    top: bool,
) -> Result<Reading, String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let root = if kind == Kind::Calendar {
        "VCALENDAR"
    } else {
        "VCARD"
    };
    let mut seen = false;
    let mut sole_event = true;
    let mut location_count = 0usize;
    let mut event_location = None;
    let mut stack: Vec<String> = Vec::new();
    let mut r = Record {
        body: String::new(),
        chars: 0,
        max: max.saturating_add(1),
        title: None,
        entries: 0,
        skipped: false,
    };
    let mut lines = bytes
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
        .peekable();
    while let Some(first) = lines.next() {
        if Instant::now() >= until {
            return Err("time limit reached".into());
        }
        let (line, colon, long) = unfold(first, &mut lines);
        let Some(colon) = colon else {
            if long {
                return Err("calendar/contact field exceeds 1 MiB".into());
            }
            std::str::from_utf8(&line).map_err(|_| "calendar/contact text is not UTF-8")?;
            continue;
        };
        let head = std::str::from_utf8(&line[..colon])
            .map_err(|_| "calendar/contact header is not UTF-8")?;
        let key = name(head);
        let value = &line[colon + 1..];
        // An oversized field can still supply a label, never a partial boundary.
        if long && one_of(key, &["BEGIN", "END"]) {
            return Err("calendar/contact field exceeds 1 MiB".into());
        }
        if !long
            && std::str::from_utf8(value).is_err()
            && !parameters(head)
                .any(|(param, label)| param.eq_ignore_ascii_case("CHARSET") && !label.is_empty())
        {
            return Err("calendar/contact text is not UTF-8".into());
        }
        if key.eq_ignore_ascii_case("BEGIN") {
            let value =
                std::str::from_utf8(value).map_err(|_| "invalid calendar/contact component")?;
            if (stack.is_empty() && !value.eq_ignore_ascii_case(root))
                || stack.len() >= 16
                || value.len() > 64
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err("unexpected calendar/contact structure".into());
            }
            let component = value.to_ascii_uppercase();
            stack.push(component);
            if stack.len() == 1 {
                sole_event &= !seen;
                seen = true;
            } else if stack.len() == 2 && !matches!(stack[1].as_str(), "VEVENT" | "VTIMEZONE") {
                sole_event = false;
            }
            if applicable(kind, &stack) {
                r.entries += 1;
            }
        } else if key.eq_ignore_ascii_case("END") {
            if !stack
                .pop()
                .is_some_and(|c| c.as_bytes().eq_ignore_ascii_case(value))
            {
                return Err("unmatched calendar/contact component".into());
            }
        } else if !stack.is_empty()
            && !stack
                .iter()
                .any(|c| matches!(c.as_str(), "VTIMEZONE" | "VALARM"))
        {
            let direct_location = kind == Kind::Calendar
                && stack.len() == 2
                && stack[1] == "VEVENT"
                && head
                    .split(';')
                    .next()
                    .is_some_and(|k| k.eq_ignore_ascii_case("LOCATION"));
            if direct_location {
                location_count += 1;
            }
            // Parameters such as a label or filename remain useful even
            // when the associated value is an opaque ID or binary data.
            // Only a top-level contact (version 5): an attached one keeps its embedded
            // identity, so the containers holding it are not read again.
            let contact_phone = top && kind == Kind::Contact && key.eq_ignore_ascii_case("TEL");
            for token in parameter_tokens(head) {
                if let Some((param, value)) = token.split_once('=') {
                    let label = value.trim_matches('"');
                    if display_parameter(param, label) {
                        r.append(&visible(label, false));
                    }
                } else if contact_phone
                    && one_of(token, &["HOME", "WORK", "CELL", "VOICE", "FAX", "PAGER"])
                    && !legacy_labels_dropped()
                {
                    // Older vCards write these telephone types without the TYPE= prefix.
                    // Keep the supplied word, not a default for an unlabelled number.
                    r.append(token);
                }
            }
            if technical(key) {
                continue;
            }
            let media = one_of(key, &["PHOTO", "LOGO", "SOUND", "IMAGE"]);
            let Some(value) = (!long).then(|| decode(head, value)).flatten() else {
                r.skipped |= !media;
                continue;
            };
            if opaque_uri(&value) {
                continue;
            }
            // Media without an explicit encoding can still be bare base64.
            // Retain links but never treat the inline bytes as ordinary text.
            if media
                && !value
                    .split_once(':')
                    .is_some_and(|(scheme, _)| one_of(scheme, &["https", "http", "file"]))
            {
                continue;
            }
            let structured = if kind == Kind::Calendar {
                one_of(key, &["CATEGORIES", "RESOURCES"])
            } else {
                one_of(key, &["N", "ORG", "ADR", "CATEGORIES", "NICKNAME"])
            };
            let value = visible(&value, structured);
            if direct_location
                && location_count == 1
                && !value.is_empty()
                && value.len() <= 512
                && parameters(head).all(|(k, v)| {
                    !k.eq_ignore_ascii_case("VALUE") || v.eq_ignore_ascii_case("TEXT")
                })
            {
                event_location = Some(value.clone());
            }
            if applicable(kind, &stack)
                && r.entries == 1
                && r.title.is_none()
                && !value.is_empty()
                && key.eq_ignore_ascii_case(if kind == Kind::Calendar {
                    "SUMMARY"
                } else {
                    "FN"
                })
            {
                r.title = Some(value.chars().take(512).collect());
            }
            r.append(&value);
            if one_of(
                key,
                &[
                    "COMPLETED",
                    "DTEND",
                    "DUE",
                    "DTSTART",
                    "FREEBUSY",
                    "EXDATE",
                    "RDATE",
                    "BDAY",
                    "ANNIVERSARY",
                ],
            ) {
                for part in value.split([',', '/']) {
                    if r.chars >= r.max {
                        break;
                    }
                    if let Some(day) = date(part) {
                        r.append(&day);
                    }
                }
            }
        }
    }
    if !seen || !stack.is_empty() {
        return Err("incomplete or unrecognized calendar/contact file".into());
    }
    let notes = if r.skipped {
        vec!["An encoded or oversized calendar/contact value was not read.".to_owned()]
    } else {
        Vec::new()
    };
    Ok(Reading {
        title: if r.entries == 1 { r.title } else { None },
        event_location: event_location
            .filter(|_| !event_location_dropped())
            .filter(|_| {
                sole_event && r.entries == 1 && location_count == 1 && !r.skipped && r.chars <= max
            }),
        text: r.body,
        notes,
    })
}
fn applicable(kind: Kind, stack: &[String]) -> bool {
    match stack {
        [root] => kind == Kind::Contact && root == "VCARD",
        [root, component] => {
            kind == Kind::Calendar
                && root == "VCALENDAR"
                && matches!(
                    component.as_str(),
                    "VEVENT" | "VTODO" | "VJOURNAL" | "VFREEBUSY"
                )
        }
        _ => false,
    }
}

fn legacy_labels_dropped() -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").as_deref() == Ok("contact-legacy-phone-labels-dropped")
    }
    #[cfg(not(feature = "planted"))]
    {
        false
    }
}

fn event_location_dropped() -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").as_deref() == Ok("event-location-dropped")
    }
    #[cfg(not(feature = "planted"))]
    {
        false
    }
}
