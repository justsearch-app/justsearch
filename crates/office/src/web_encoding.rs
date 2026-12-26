//! Web charset choice is independent of token/text parsing. Office's historical decoder stays put.
use crate::{
    Error, Limits,
    charsets::{self, Set},
    web_entities::c1,
    web_tokens::{Token, Tokens},
};
fn plant(_name: &str) -> bool {
    #[cfg(feature = "planted")]
    return std::env::var("JSR_PLANT").as_deref() == Ok(_name);
    #[cfg(not(feature = "planted"))]
    false
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    SingleByte(i64),
    Named(Set),
}
/// Which declared character sets a page is read in, besides Unicode and windows-1252.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Known {
    /// None: a page inside another file, and the pages of a book, read as they always have.
    Unicode,
    /// The code pages: the body of an Outlook message.
    Pages,
    /// Every set that mails and text files are read in: a page that is a file of its own.
    All,
}
fn label(s: &str, known: Known) -> Result<Charset, Error> {
    match s.trim().to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => Ok(Charset::Utf8),
        "utf-16" | "utf-16le" => Ok(Charset::Utf16Le),
        "utf-16be" => Ok(Charset::Utf16Be),
        "windows-1252" | "cp1252" | "iso-8859-1" | "latin1" | "us-ascii" => {
            Ok(Charset::Windows1252)
        }
        name if known == Known::Pages
            && let Some(page) = name
                .strip_prefix("windows-")
                .or_else(|| name.strip_prefix("cp"))
                .and_then(|n| n.parse().ok())
                .filter(|&page| crate::rtf_encoding::decode(page, 128).is_some()) =>
        {
            Ok(Charset::SingleByte(page))
        }
        name if known == Known::All
            && let Some(set) = declared(name) =>
        {
            Ok(Charset::Named(set))
        }
        _ => Err(Error::Office(
            "html",
            format!("unsupported charset {}", s.trim()),
        )),
    }
}
fn declared(name: &str) -> Option<Set> {
    if plant("web-older-charsets-refused") {
        return None;
    }
    match name {
        "ibm866" | "cp866" => Some(Set::Table(&charsets::DOS_866, 0x80, 866)),
        _ => charsets::named(name, true),
    }
}
fn bom(b: &[u8]) -> Option<(Charset, usize)> {
    if b.starts_with(b"\xef\xbb\xbf") {
        Some((Charset::Utf8, 3))
    } else if b.starts_with(b"\xff\xfe") {
        Some((Charset::Utf16Le, 2))
    } else if b.starts_with(b"\xfe\xff") {
        Some((Charset::Utf16Be, 2))
    } else {
        None
    }
}
/// The character set of a page that is a file of its own. One that names an older set and is
/// whole UTF-8 all the same was saved anew by a program that left the name standing.
pub fn choose_charset(bytes: &[u8]) -> Result<Charset, Error> {
    let charset = sniff_charset(bytes, Known::All)?;
    if matches!(charset, Charset::Named(_))
        && !bytes.is_ascii()
        && std::str::from_utf8(bytes).is_ok()
        && !plant("web-old-name-believed")
    {
        return Ok(Charset::Utf8);
    }
    Ok(charset)
}

/// BOM, then the first declaration wholly inside 1024 bytes, then UTF-8 validity/CP1252.
pub(crate) fn sniff_charset(bytes: &[u8], known: Known) -> Result<Charset, Error> {
    if let Some((c, _)) = bom(bytes) {
        return Ok(c);
    }
    let prescan = bytes
        .iter()
        .take(1024)
        .map(|&b| if b.is_ascii() { b as char } else { '\u{fffd}' })
        .collect::<String>();
    if let Some(rest) = prescan.trim_start().strip_prefix("<?xml")
        && let Some(end) = rest.find("?>")
    {
        let decl = format!("<xml {}>", &rest[..end]);
        let mut t = Tokens::new(&decl);
        if let Some(Token::Tag(t)) = t.next(&Limits::default())?
            && let Some(enc) = t.get("encoding")
        {
            return label(enc, known);
        }
    }
    let mut tokens = Tokens::new(&prescan);
    while let Some(t) = tokens.next(&Limits::default())? {
        if let Token::Tag(t) = t
            && !t.end
            && t.name == "meta"
        {
            if let Some(c) = t.get("charset") {
                return label(c, known);
            }
            if t.get("http-equiv")
                .is_some_and(|s| s.trim().eq_ignore_ascii_case("content-type"))
                && let Some(s) = t.get("content")
            {
                for part in s.split(';').skip(1) {
                    if let Some((k, v)) = part.split_once('=')
                        && k.trim().eq_ignore_ascii_case("charset")
                    {
                        return label(v.trim().trim_matches(['\'', '"']), known);
                    }
                }
            }
        }
    }
    Ok(if std::str::from_utf8(bytes).is_ok() {
        Charset::Utf8
    } else {
        Charset::Windows1252
    })
}
/// Decode with an explicitly supplied charset. A BOM still takes precedence. Odd UTF-16 and
/// invalid scalars are replaced, rather than inheriting the Office reader's odd-byte behavior.
pub fn decode(bytes: &[u8], charset: Charset) -> (String, bool) {
    let (charset, skip) = bom(bytes).unwrap_or((charset, 0));
    let bytes = &bytes[skip..];
    match charset {
        Charset::Utf8 => match std::str::from_utf8(bytes) {
            Ok(s) => (s.to_owned(), false),
            Err(_) => (String::from_utf8_lossy(bytes).into_owned(), true),
        },
        Charset::Windows1252 => (
            bytes
                .iter()
                .map(|&b| char::from_u32(c1(b as u32)).unwrap_or('\u{fffd}'))
                .collect(),
            false,
        ),
        Charset::SingleByte(page) => (
            bytes
                .iter()
                .map(|&b| crate::rtf_encoding::decode(page, b).unwrap_or('\u{fffd}'))
                .collect(),
            false,
        ),
        Charset::Named(set) => (set.text(bytes), false),
        Charset::Utf16Le | Charset::Utf16Be => {
            let units = bytes.as_chunks::<2>().0.iter().map(|b| {
                if charset == Charset::Utf16Le {
                    u16::from_le_bytes([b[0], b[1]])
                } else {
                    u16::from_be_bytes([b[0], b[1]])
                }
            });
            let mut bad = false;
            let mut text = char::decode_utf16(units)
                .map(|c| {
                    c.unwrap_or_else(|_| {
                        bad = true;
                        '\u{fffd}'
                    })
                })
                .collect::<String>();
            if !bytes.len().is_multiple_of(2) {
                text.push('\u{fffd}');
                bad = true;
            }
            (text, bad)
        }
    }
}
