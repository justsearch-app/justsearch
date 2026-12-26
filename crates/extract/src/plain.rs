//! Plain text files (.txt, .md): decoding only. JSON and JSON lines are plain text too, with
//! the escapes of their strings read.

/// 3: a text file read on its own may be UTF-16 without a mark or Cyrillic (Windows-1251,
/// KOI8-R/U, DOS 866, ISO-8859-5). Embedded text files keep reading 2.
pub const VERSION: &str = "3";
/// 4: an electronic invoice (XRechnung, UBL or CII) read on its own reads like an invoice.
pub const TEXT_VERSION: &str = "4";
pub const JSON_VERSION: &str = "2";

/// JSON text with the escapes inside its strings read, so that `M\u00fcller` and the words
/// around `\n` are found. Nothing is parsed or refused: line breaks and other control characters
/// become spaces (a JSON line stays one line), and what is no JSON escape stays as it is. A
/// string ends with its line, so a stray quote or a path in a comment spoils nothing after it.
pub fn unescape_json(text: &str) -> String {
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("json-escapes-kept") {
        return text.to_owned();
    }
    let anywhere = cfg!(feature = "planted")
        && std::env::var("JSR_PLANT").as_deref() == Ok("json-escapes-anywhere");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut inside = false;
    while let Some(at) = rest.find(['"', '\\', '\n', '\r']) {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        let (mark, after) = after.split_at(1);
        rest = after;
        if mark != "\\" {
            inside = mark == "\"" && !inside;
            out.push_str(mark);
            continue;
        }
        let (read, length) = match after.as_bytes().first() {
            _ if !inside && !anywhere => (None, 0),
            Some(b'n' | b'r' | b't' | b'b' | b'f') => (Some(' '), 1),
            Some(&c @ (b'"' | b'\\' | b'/')) => (Some(char::from(c)), 1),
            Some(b'u') => escaped_char(after),
            _ => (None, 0),
        };
        match read {
            Some(c) if c.is_control() => out.push(' '),
            Some(c) => out.push(c),
            None => out.push('\\'),
        }
        rest = after.get(length..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

/// The character of `uXXXX`, or of a surrogate pair `uXXXX\uXXXX`, at the start of `s` and the
/// bytes it takes.
fn escaped_char(s: &str) -> (Option<char>, usize) {
    let unit = |at: usize| {
        let digits = s.get(at..at + 4)?;
        digits
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
            .then(|| u16::from_str_radix(digits, 16).ok())?
    };
    let Some(first) = unit(1) else {
        return (None, 0);
    };
    if let Some(c) = char::from_u32(u32::from(first)) {
        return (Some(c), 5);
    }
    let second = s.get(5..7).filter(|s| *s == "\\u").and_then(|_| unit(7));
    match second.and_then(|second| char::decode_utf16([first, second]).next()) {
        Some(Ok(c)) => (Some(c), 11),
        _ => (None, 0),
    }
}

/// Decodes plain text: UTF-8 (BOM optional), UTF-16 with BOM, else Windows-1252. `None` when
/// the first 8 KiB hold a NUL byte (binary) and there is no UTF-16 BOM.
pub fn decode(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Some(utf16(rest, true));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Some(utf16(rest, false));
    }
    let head = bytes.get(..bytes.len().min(8192)).unwrap_or(bytes);
    if head.contains(&0) {
        return None;
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(body) {
        Ok(s) => Some(s.to_string()),
        Err(_) => Some(body.iter().map(|&b| cp1252(b)).collect()),
    }
}

/// Decodes a text file read on its own: as [`decode`], and also UTF-16 without a byte-order
/// mark and Cyrillic single-byte text (Windows-1251, KOI8-R/U, DOS 866, ISO-8859-5) when the
/// bytes clearly say so. Anything less clear reads exactly as [`decode`] reads it.
pub fn decode_guessed(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return decode(bytes);
    }
    let head = bytes.get(..bytes.len().min(8192)).unwrap_or(bytes);
    if head.contains(&0) {
        return unmarked_utf16(bytes);
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if std::str::from_utf8(body).is_err()
        && let Some(page) = cyrillic(body)
    {
        return Some(body.iter().map(|&b| page.char(b)).collect());
    }
    decode(bytes)
}

/// UTF-16 without a mark: the zero bytes of spaces, line ends and Latin letters fall on one
/// side of the pairs. Every unit must decode to text: no control character but tab, line
/// and page breaks, no lone surrogate and no noncharacter. Binary data fails that at once.
fn unmarked_utf16(bytes: &[u8]) -> Option<String> {
    if !bytes.len().is_multiple_of(2) || bytes.len() < 4 {
        return None;
    }
    let head = &bytes[..bytes.len().min(8192)];
    let zeros = |side: usize| {
        head.iter()
            .skip(side)
            .step_by(2)
            .filter(|&&b| b == 0)
            .count()
    };
    let (even, odd) = (zeros(0), zeros(1));
    // At least one unit in twenty, as spaces and line ends give even Cyrillic or CJK text;
    // a stray zero in ASCII or eight-bit text is not enough.
    let le = odd > even;
    let (ours, theirs) = if le { (odd, even) } else { (even, odd) };
    if ours < 2 || ours * 20 < head.len() / 2 || ours < 4 * theirs {
        return None;
    }
    let units = bytes.as_chunks::<2>().0.iter().map(|&pair| {
        if le {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });
    let text = char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()?;
    let text_like = |c: char| {
        !(c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0c'))
            && !matches!(c, '\u{FFFE}' | '\u{FFFF}' | '\u{FFFD}')
    };
    text.chars().all(text_like).then_some(text)
}

/// A Cyrillic single-byte code page.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Windows1251,
    Koi8R,
    Koi8U,
    Dos866,
    Iso8859_5,
}
impl Page {
    fn char(self, b: u8) -> char {
        use jsr_office::charsets::{DOS_866, ISO_8859_5, KOI8_R, KOI8_U};
        match (self, b) {
            (_, 0..=0x7F) => char::from(b),
            (Self::Windows1251, _) => {
                jsr_office::rtf_encoding::decode(1251, b).unwrap_or('\u{FFFD}')
            }
            (Self::Koi8R, _) => KOI8_R[usize::from(b - 0x80)],
            (Self::Koi8U, _) => KOI8_U[usize::from(b - 0x80)],
            (Self::Dos866, _) => DOS_866[usize::from(b - 0x80)],
            (Self::Iso8859_5, 0xA0..) => ISO_8859_5[usize::from(b - 0xA0)],
            (Self::Iso8859_5, _) => char::from(b),
        }
    }
}

/// Russian letter frequencies (per mille, ё with е), for а to я.
const RUSSIAN: [f64; 32] = [
    80.1, 15.9, 45.4, 17.0, 29.8, 84.9, 9.4, 16.5, 73.5, 12.1, 34.9, 44.0, 32.1, 67.0, 109.7, 28.1,
    47.3, 54.7, 62.6, 26.2, 2.6, 9.7, 4.8, 14.4, 7.3, 3.6, 0.4, 19.0, 17.4, 3.2, 6.4, 20.1,
];

/// The Cyrillic page whose reading looks like Cyrillic words, or none. Most words with a
/// byte above ASCII must be made only of such bytes (in Western text an accent sits among
/// ASCII letters), and the letters read through the page must be mostly lower case, match
/// the frequencies of Russian (close for Ukrainian, Belarusian and Bulgarian), keep lower
/// case inside words and seldom read a sign between two letters.
fn cyrillic(body: &[u8]) -> Option<Page> {
    let (mut marked, mut whole) = (0usize, 0usize);
    for word in body.split(|&b| !(b.is_ascii_alphabetic() || b >= 0x80)) {
        if word.len() >= 2 && word.iter().any(|&b| b >= 0x80) {
            marked += 1;
            whole += usize::from(word.iter().all(|&b| b >= 0x80));
        }
    }
    if whole < 3 || whole * 2 < marked {
        return None;
    }
    let mut best = (0.0, None);
    // On a tie (Russian text holds none of KOI8-U's Ukrainian letters) the earlier page wins.
    for page in [
        Page::Windows1251,
        Page::Koi8R,
        Page::Koi8U,
        Page::Dos866,
        Page::Iso8859_5,
    ] {
        let (mut counts, mut high, mut letters, mut lower, mut wrong_case) =
            ([0f64; 32], 0usize, 0usize, 0usize, 0usize);
        let mut previous_lower = false;
        // A sign read inside a word (between two letters) is another script's letter.
        let (mut after_letter, mut sign_in_word, mut broken) = (false, false, 0usize);
        for &b in body {
            let c = page.char(b);
            if b >= 0x80 {
                high += 1;
            }
            if c.is_alphabetic() {
                broken += usize::from(sign_in_word);
                (after_letter, sign_in_word) = (true, false);
            } else if b >= 0x80 && after_letter && !matches!(c, '’' | 'ʼ' | '\u{AD}') {
                sign_in_word = true;
            } else {
                (after_letter, sign_in_word) = (false, false);
            }
            let Some(folded) = fold(c) else {
                previous_lower = c.is_lowercase();
                continue;
            };
            if b >= 0x80 {
                letters += 1;
                lower += usize::from(c.is_lowercase());
                counts[folded] += 1.0;
                if c.is_uppercase() && previous_lower {
                    wrong_case += 1;
                }
            }
            previous_lower = c.is_lowercase();
        }
        // Running text is mostly lower case; another script read through the wrong page
        // mostly is not (Greek through KOI8-R reads as capitals).
        #[cfg(feature = "planted")]
        if std::env::var("JSR_PLANT").as_deref() == Ok("cyrillic-sign-in-word-ignored") {
            broken = 0;
        }
        if letters == 0 || lower * 2 < letters || broken * 50 > letters {
            continue;
        }
        let dot: f64 = counts.iter().zip(RUSSIAN).map(|(a, b)| a * b).sum();
        let norm = |v: &mut dyn Iterator<Item = f64>| v.map(|x| x * x).sum::<f64>().sqrt();
        let cosine = dot / (norm(&mut counts.iter().copied()) * norm(&mut RUSSIAN.iter().copied()));
        let score =
            cosine * (letters as f64 / high as f64) * (1.0 - wrong_case as f64 / letters as f64);
        if score > best.0 {
            best = (score, Some(page));
        }
    }
    (best.0 >= 0.6).then_some(best.1).flatten()
}

/// The place of a Cyrillic letter among а to я, other Slavic letters with their nearest.
fn fold(c: char) -> Option<usize> {
    let c = c.to_lowercase().next()?;
    let base = match c {
        'а'..='я' => c,
        'ё' | 'є' => 'е',
        'і' | 'ї' => 'и',
        'ґ' | 'ѓ' => 'г',
        'ў' => 'у',
        'ј' => 'й',
        'љ' => 'л',
        'њ' => 'н',
        'ћ' | 'ќ' => 'ч',
        'џ' => 'ц',
        'ђ' => 'д',
        'ѕ' => 'з',
        _ => return None,
    };
    Some(base as usize - 'а' as usize)
}

/// No extension is weaker evidence than .txt: require valid Unicode throughout and
/// avoid publishing the textual armouring of binary objects as if it were a note.
pub(crate) fn unlabelled(bytes: &[u8]) -> Option<String> {
    let s = if let Some((raw, le)) = bytes
        .strip_prefix(&[0xff, 0xfe])
        .map(|b| (b, true))
        .or_else(|| bytes.strip_prefix(&[0xfe, 0xff]).map(|b| (b, false)))
    {
        let (pairs, tail) = raw.as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        char::decode_utf16(pairs.iter().map(|b| {
            if le {
                u16::from_le_bytes(*b)
            } else {
                u16::from_be_bytes(*b)
            }
        }))
        .collect::<Result<String, _>>()
        .ok()?
    } else {
        std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
            .ok()?
            .to_owned()
    };
    if s.chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0c'))
    {
        return None;
    }
    if s.trim_start()
        .lines()
        .next()
        .is_some_and(|l| l.starts_with("-----BEGIN ") && l.trim_end().ends_with("-----"))
    {
        return None;
    }
    Some(s)
}

fn utf16(b: &[u8], le: bool) -> String {
    let units = b.as_chunks::<2>().0.iter().map(|c| {
        let pair = [
            c.first().copied().unwrap_or(0),
            c.get(1).copied().unwrap_or(0),
        ];
        if le {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });
    char::decode_utf16(units)
        .map(|r| r.unwrap_or('\u{FFFD}'))
        .collect()
}

fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH
            .get(usize::from(b - 0x80))
            .copied()
            .unwrap_or('\u{FFFD}'),
        _ => char::from(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        assert_eq!(
            decode(b"\xEF\xBB\xBFgr\xC3\xBC\xC3\x9F").as_deref(),
            Some("grüß")
        );
        assert_eq!(decode(b"gr\xFC\xDF \x80").as_deref(), Some("grüß €"));
        assert_eq!(
            decode(&[0xFF, 0xFE, b'h', 0, b'i', 0]).as_deref(),
            Some("hi")
        );
        assert_eq!(
            decode(&[0xFE, 0xFF, 0, b'h', 0, b'i']).as_deref(),
            Some("hi")
        );
        assert_eq!(decode(b"a\r\nb").as_deref(), Some("a\r\nb"));
        assert_eq!(decode(b""), Some(String::new()));
    }

    #[test]
    fn json_is_plain_text_with_its_escapes_read() {
        for (json, read) in [
            (r#"{"a": 1}"#, r#"{"a": 1}"#),
            (r#""M\u00fcller \u00C4""#, r#""Müller Ä""#),
            (r#""one\ntwo\r\nthree\tfour""#, r#""one two  three four""#),
            (r#""q\" b\\ s\/""#, r#""q" b\ s/""#),
            (r#""C:\\new\\u00fc""#, r#""C:\new\u00fc""#),
            (r#""\uD83D\uDE00""#, "\"\u{1F600}\""),
            (r#""a\u0000b\u0007c""#, r#""a b c""#),
            // No JSON escape: kept as written.
            (
                r#""\uD800" "\uD800\u0041" "\uDC00""#,
                r#""\uD800" "\uD800A" "\uDC00""#,
            ),
            (r#""\x20 \u12" \u+123 \uäöü"#, r#""\x20 \u12" \u+123 \uäöü"#),
            // Outside a string, as in a comment, nothing is an escape.
            (r"// see C:\new\text", r"// see C:\new\text"),
            (
                "// 3\" C:\\new\n\"a\\tb\" C:\\tmp",
                "// 3\" C: ew\n\"a b\" C:\\tmp",
            ),
            (
                "\"cut\rC:\\new\r\"M\\u00fc\"",
                "\"cut\rC:\\new\r\"M\u{fc}\"",
            ),
            ("\\", "\\"),
            ("\\u", "\\u"),
            ("\"\\", "\"\\"),
            ("\"\\u", "\"\\u"),
            ("", ""),
        ] {
            assert_eq!(unescape_json(json), read, "{json}");
        }
    }

    /// Writes `text` in a single-byte page (ASCII stays).
    fn encode(text: &str, char_of: impl Fn(u8) -> char) -> Vec<u8> {
        text.chars()
            .map(|c| {
                (0..=255u8)
                    .find(|&b| char_of(b) == c)
                    .unwrap_or_else(|| panic!("{c} not in page"))
            })
            .collect()
    }

    #[test]
    fn unmarked_utf16_and_cyrillic_pages_are_read_only_when_clear() {
        let russian = "Уважаемый Иван Петрович, отопление в квартире не работает уже неделю.\n";
        for page in [
            Page::Windows1251,
            Page::Koi8R,
            Page::Dos866,
            Page::Iso8859_5,
        ] {
            let bytes = encode(russian, |b| page.char(b));
            assert_eq!(decode_guessed(&bytes).as_deref(), Some(russian), "{page:?}");
        }
        let ukrainian = "Шановний пане директоре, прошу надати мені щорічну відпустку.";
        for page in [Page::Windows1251, Page::Koi8U] {
            let bytes = encode(ukrainian, |b| page.char(b));
            assert_eq!(
                decode_guessed(&bytes).as_deref(),
                Some(ukrainian),
                "{page:?}"
            );
        }
        for text in [russian, "Grüße aus Köln,\r\nJürgen\r\n"] {
            let units: Vec<u16> = text.encode_utf16().collect();
            let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
            let be: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
            assert_eq!(decode_guessed(&le).as_deref(), Some(text));
            assert_eq!(decode_guessed(&be).as_deref(), Some(text));
            assert_eq!(decode(&le), None);
        }
        // Not clear enough, or not Cyrillic: read exactly as `decode` reads it.
        let page = |p: i64| move |b: u8| jsr_office::rtf_encoding::decode(p, b).unwrap_or('?');
        for bytes in [
            encode(
                "Sehr geehrte Damen und Herren, mit freundlichen Grüßen aus Köln, Jürgen Weiß",
                page(1252),
            ),
            encode(
                "À propos de la facture reçue : où est-elle ? Ça a été réglé.",
                page(1252),
            ),
            encode(
                "Szanowni Państwo, w załączeniu przesyłam fakturę za październik.",
                page(1250),
            ),
            encode(
                "Αγαπητέ κύριε, σας στέλνω το τιμολόγιο του μήνα.",
                page(1253),
            ),
            // Greek capitals read through KOI8-R as lower-case Russian-like words.
            encode(
                "ΑΓΑΠΗΤΈ ΚΎΡΙΕ ΠΑΠΑΔΌΠΟΥΛΕ, ΣΑΣ ΣΤΈΛΝΩ ΤΟ ΤΙΜΟΛΌΓΙΟ ΓΙΑ ΤΟΝ ΜΉΝΑ ΟΚΤΏΒΡΙΟ. \
                 ΠΑΡΑΚΑΛΏ ΕΠΙΒΕΒΑΙΏΣΤΕ ΤΗΝ ΠΑΡΑΛΑΒΉ.\nΠΡΑΚΤΙΚΆ ΤΗΣ ΣΥΝΈΛΕΥΣΗΣ ΤΩΝ ΕΝΟΙΚΙΑΣΤΏΝ. \
                 ΠΑΡΌΝΤΕΣ ΉΤΑΝ Ο ΠΡΌΕΔΡΟΣ, Ο ΤΑΜΊΑΣ ΚΑΙ ΟΚΤΏ ΙΔΙΟΚΤΉΤΕΣ.\nΑΓΟΡΆΣΤΕ ΨΩΜΊ, ΓΆΛΑ ΚΑΙ ΑΥΓΆ.",
                page(1253),
            ),
            encode("Привет мир", page(1251)),
            b"{\\rtf1\\ansi plain ASCII with one stray \0 byte and nothing more}".to_vec(),
            b"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x00\x3e\x00".to_vec(),
        ] {
            assert_eq!(decode_guessed(&bytes), decode(&bytes), "{bytes:?}");
        }
    }

    #[test]
    fn binary_is_refused() {
        assert_eq!(decode(b"\x7fELF\x02\x01\x00\x00"), None);
    }
}
