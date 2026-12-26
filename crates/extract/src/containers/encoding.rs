//! MIME encodings, independent of reader routing. All byte production is bounded by the caller.
use std::borrow::Cow;

pub fn clean(s: &str) -> String {
    s.split(|c: char| c.is_control() || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .enumerate()
        .flat_map(|(i, word)| (i > 0).then_some(' ').into_iter().chain(word.chars()))
        .take(512)
        .collect()
}
pub fn page(bytes: &[u8], code: i64) -> String {
    page_chars(bytes, code).collect()
}
pub fn page_chars(bytes: &[u8], code: i64) -> impl Iterator<Item = char> + '_ {
    bytes
        .iter()
        .map(move |&b| jsr_office::rtf_encoding::decode(code, b).unwrap_or('\u{fffd}'))
}
thread_local! {
    /// Whether this thread reads a top-level mail or mailbox: only that knows the ISO and KOI8
    /// character sets beyond Latin-1 (`More`), so an embedded mail reads as before.
    static MORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While alive, `text` knows the character sets of a top-level mail or mailbox, as `on` says.
pub struct More(bool);
impl More {
    pub fn enter(on: bool) -> Self {
        let on = on || super::plant("charsets-embedded");
        More(MORE.with(|m| m.replace(on)))
    }
}
impl Drop for More {
    fn drop(&mut self) {
        MORE.with(|m| m.set(self.0));
    }
}

pub fn text(bytes: &[u8], label: Option<&str>) -> (String, Option<String>) {
    if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        return (String::from_utf8_lossy(rest).into_owned(), None);
    }
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        return (crate::plain::decode(bytes).unwrap_or_default(), None);
    }
    let l = label.unwrap_or("").trim().to_ascii_lowercase();
    if matches!(l.as_str(), "utf-8" | "utf8") {
        return (String::from_utf8_lossy(bytes).into_owned(), None);
    }
    if let Some(set) = jsr_office::charsets::named(&l, MORE.with(|m| m.get())) {
        return (set.text(bytes), None);
    }
    let decoded = std::str::from_utf8(bytes)
        .map(str::to_owned)
        .unwrap_or_else(|_| page(bytes, 1252));
    (
        decoded,
        label.map(|label| format!("charset {label}: using UTF-8 when valid, else windows-1252")),
    )
}
fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}
fn b64(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}
/// The returned bool distinguishes a broken base64 tail; cap+1 permits detecting overflow.
pub fn transfer<'a>(bytes: &'a [u8], encoding: &str, cap: usize) -> (Cow<'a, [u8]>, bool) {
    match encoding.trim().to_ascii_lowercase().as_str() {
        "base64" => {
            let mut out = Vec::new();
            let mut bits = 0u32;
            let mut n = 0;
            for &b in bytes {
                if let Some(v) = b64(b) {
                    bits = (bits << 6) | u32::from(v);
                    n += 6;
                    if n >= 8 {
                        n -= 8;
                        out.push((bits >> n) as u8);
                        if out.len() > cap {
                            break;
                        }
                    }
                }
            }
            (Cow::Owned(out), n == 6)
        }
        "quoted-printable" => {
            let mut out = Vec::new();
            let mut i = 0;
            while i < bytes.len() && out.len() <= cap {
                if bytes[i] == b'=' {
                    if bytes.get(i + 1) == Some(&b'\n') {
                        i += 2;
                        continue;
                    }
                    if bytes.get(i + 1..i + 3) == Some(b"\r\n") {
                        i += 3;
                        continue;
                    }
                    if let (Some(a), Some(b)) = (
                        bytes.get(i + 1).and_then(|b| hex(*b)),
                        bytes.get(i + 2).and_then(|b| hex(*b)),
                    ) {
                        out.push(a * 16 + b);
                        i += 3;
                        continue;
                    }
                }
                out.push(bytes[i]);
                i += 1;
            }
            (Cow::Owned(out), false)
        }
        _ => (
            Cow::Borrowed(&bytes[..bytes.len().min(cap.saturating_add(1))]),
            false,
        ),
    }
}
fn percent(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(a), Some(b)) = (
                bytes.get(i + 1).and_then(|b| hex(*b)),
                bytes.get(i + 2).and_then(|b| hex(*b)),
            )
        {
            out.push(a * 16 + b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}
/// RFC 2047 words, with whitespace between adjacent encoded words suppressed.
pub fn words(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    let mut was_word = false;
    while let Some(start) = rest.find("=?") {
        let plain = &rest[..start];
        let candidate = &rest[start + 2..];
        let Some((label, tail)) = candidate.split_once('?') else {
            break;
        };
        let Some((mode, tail)) = tail.split_once('?') else {
            break;
        };
        let Some(end) = tail.find("?=") else {
            break;
        };
        if !matches!(mode.to_ascii_lowercase().as_str(), "b" | "q") {
            out.push_str(&rest[..start + 2]);
            rest = candidate;
            was_word = false;
            continue;
        }
        if !(was_word && plain.chars().all(char::is_whitespace)) {
            out.push_str(plain);
        }
        let data = tail[..end].replace(
            '_',
            if mode.eq_ignore_ascii_case("q") {
                " "
            } else {
                "_"
            },
        );
        let (bytes, _) = transfer(
            data.as_bytes(),
            if mode.eq_ignore_ascii_case("b") {
                "base64"
            } else {
                "quoted-printable"
            },
            data.len(),
        );
        out.push_str(&text(&bytes, Some(label)).0);
        rest = &tail[end + 2..];
        was_word = true;
    }
    out.push_str(rest);
    out
}
/// Split parameter fields without splitting quoted semicolons; backslash quotes are unescaped.
pub fn parameters(s: &str) -> (String, Vec<(String, String)>) {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quote = false;
    let mut escape = false;
    for c in s.chars() {
        if escape {
            field.push(c);
            escape = false;
            continue;
        }
        if c == '\\' && quote {
            escape = true;
            continue;
        }
        if c == '"' {
            quote = !quote;
            continue;
        }
        if c == ';' && !quote {
            fields.push(std::mem::take(&mut field));
        } else {
            field.push(c);
        }
    }
    fields.push(field);
    let ty = fields
        .first()
        .map_or("", String::as_str)
        .trim()
        .to_ascii_lowercase();
    let params = fields
        .iter()
        .skip(1)
        .filter_map(|s| s.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    (ty, params)
}
pub fn parameter(params: &[(String, String)], name: &str) -> Option<String> {
    let get = |key: &str| {
        params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let mut bytes = Vec::new();
    let mut label = None;
    let mut extended = false;
    for n in 0..params.len() {
        let enc = format!("{name}*{n}*");
        let raw = format!("{name}*{n}");
        let (mut v, encoded) = if let Some(v) = get(&enc) {
            (v, true)
        } else if let Some(v) = get(&raw) {
            (v, false)
        } else {
            break;
        };
        extended = true;
        if n == 0
            && encoded
            && let Some((c, tail)) = v.split_once('\'')
            && let Some((_, data)) = tail.split_once('\'')
        {
            label = Some(c);
            v = data;
        }
        bytes.extend(if encoded {
            percent(v.as_bytes())
        } else {
            v.as_bytes().to_vec()
        });
    }
    if extended {
        return Some(words(&text(&bytes, label).0));
    }
    if let Some(v) = get(&format!("{name}*")) {
        if let Some((c, tail)) = v.split_once('\'')
            && let Some((_, data)) = tail.split_once('\'')
        {
            return Some(words(&text(&percent(data.as_bytes()), Some(c)).0));
        }
        return Some(words(&text(&percent(v.as_bytes()), None).0));
    }
    get(name).map(words)
}
