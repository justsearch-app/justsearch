//! OneNote sections (.one, MS-ONESTORE, OneNote 2007 to Microsoft 365): the text of
//! their paragraphs and titles. A paragraph's text is a property of an object, stored as
//! UTF-16 (`RichEditTextUnicode`) or in the code page of its language
//! (`TextExtendedAscii`). Each such property is taken only from a property set that parses
//! whole around it, so fonts, authors and other values of the file are never read as text.
//! Older revisions a section still holds may add a paragraph as it was before an edit.
use std::time::Instant;

pub const VERSION: &str = "1";
/// MS-ONE 2.2.39 and 2.2.40: a paragraph's text.
const UNICODE_TEXT: u32 = 0x1C00_1C22;
const EXTENDED_ASCII_TEXT: u32 = 0x1C00_3498;
/// Most properties one property set may have; real sets hold a few dozen.
const MAX_PROPERTIES: usize = 100;
const MAX_DEPTH: usize = 4;
/// The start of a hyperlink field (MS-ONE 2.2.39): its instruction precedes the shown text.
const FIELD: char = '\u{FDDF}';

/// The section's text, one paragraph or title per line, in file order, each once.
pub fn read(bytes: &[u8], max: usize, end: Instant) -> Result<(String, Vec<String>), String> {
    if !bytes.starts_with(&ONESTORE) {
        return Err("not a OneNote section".into());
    }
    let mut found: Vec<(usize, String)> = Vec::new();
    // Texts that follow each other never hold more than the file, at most three bytes for one.
    let mut room = bytes.len().saturating_mul(3);
    for (marker, id) in [
        (UNICODE_TEXT.to_le_bytes(), UNICODE_TEXT),
        (EXTENDED_ASCII_TEXT.to_le_bytes(), EXTENDED_ASCII_TEXT),
    ] {
        let mut from = 0;
        while let Some(at) = find(&bytes[from..], &marker).map(|i| from + i) {
            from = at + 1;
            if Instant::now() > end {
                return Err("time limit reached".into());
            }
            if let Some(text) = property_around(bytes, at, id) {
                if text.len() > room && !crate::containers::plant("onenote-texts-unbounded") {
                    return Err("damaged OneNote section: its texts lie inside each other".into());
                }
                room = room.saturating_sub(text.len());
                found.push((at, text));
            }
        }
    }
    found.sort_by_key(|(at, _)| *at);
    let texts: Vec<String> = found
        .into_iter()
        .map(|(_, text)| shown(&text))
        .filter(|text| !text.is_empty())
        .collect();
    let mut out = String::new();
    let mut notes = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (i, text) in texts.iter().enumerate() {
        if i % 1024 == 0 && Instant::now() > end {
            return Err("time limit reached".into());
        }
        if !seen.insert(text.as_str()) || typing_step(&texts, i) {
            continue;
        }
        if out.len() + text.len() + 1 > max {
            notes.push(format!("over chars: {max}"));
            break;
        }
        out.push_str(text);
        out.push('\n');
    }
    if out.is_empty() {
        notes.push("This OneNote section holds no text.".into());
    }
    Ok((out, notes))
}

/// A paragraph OneNote kept from before an edit that only went on typing ("Quit doing
/// horribl", beside "Quit doing horrible things"): at least `TYPING_WORDS` words, and the start
/// of a longer paragraph standing at most `TYPING_NEAR` places from it. A short paragraph that
/// begins another ("Milch" and "Milchreis kochen") is a line of its own and stays.
fn typing_step(texts: &[String], i: usize) -> bool {
    let text = &texts[i];
    if text.split_whitespace().count() < TYPING_WORDS
        || crate::containers::plant("onenote-keeps-typing-steps")
    {
        return false;
    }
    texts[i.saturating_sub(TYPING_NEAR)..texts.len().min(i + TYPING_NEAR + 1)]
        .iter()
        .any(|other| other.len() > text.len() && other.starts_with(text.as_str()))
}
const TYPING_WORDS: usize = 3;
const TYPING_NEAR: usize = 4;

/// MS-ONESTORE 2.3.1: the file type GUID of a section ({7B5C52E4-D88C-4DA7-AEB1-5378D02996D3}),
/// as stored; OneNote 2007 sections begin with it too.
const ONESTORE: [u8; 16] = [
    0xE4, 0x52, 0x5C, 0x7B, 0x8C, 0xD8, 0xA7, 0x4D, 0xAE, 0xB1, 0x53, 0x78, 0xD0, 0x29, 0x96, 0xD3,
];

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The text of property `id` whose identifier stands at `at`, when a property set that
/// starts before it lists it and parses whole (MS-ONESTORE 2.6.7).
fn property_around(bytes: &[u8], at: usize, id: u32) -> Option<String> {
    for before in 0..MAX_PROPERTIES {
        let Some(start) = at.checked_sub(4 * before + 2) else {
            break;
        };
        let count = u16::from_le_bytes([bytes[start], bytes[start + 1]]) as usize;
        if count <= before {
            continue;
        }
        // Not a set that starts here: try one that starts further back.
        let Some((_, values)) = property_set(bytes, start, 0) else {
            continue;
        };
        let value = values.into_iter().nth(before)?.1?;
        return Some(if id == UNICODE_TEXT {
            let units: Vec<u16> = value
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            char::decode_utf16(units)
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        } else {
            crate::containers::encoding::page(value, 1252)
        });
    }
    None
}

/// A property set at `start`: where it ends and each property with its bytes, when it has some.
#[allow(clippy::type_complexity)]
fn property_set(
    bytes: &[u8],
    start: usize,
    depth: usize,
) -> Option<(usize, Vec<(u32, Option<&[u8]>)>)> {
    if depth > MAX_DEPTH {
        return None;
    }
    let count = u16::from_le_bytes(bytes.get(start..start + 2)?.try_into().ok()?) as usize;
    if count == 0 || count > MAX_PROPERTIES {
        return None;
    }
    let ids = bytes.get(start + 2..start + 2 + 4 * count)?;
    let mut pos = start + 2 + 4 * count;
    let mut out = Vec::with_capacity(count);
    let u32_at = |pos: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(pos..pos + 4)?.try_into().ok()?,
        ))
    };
    for id in ids.as_chunks::<4>().0 {
        let id = u32::from_le_bytes(*id);
        let fixed = |pos: &mut usize, n: usize| -> Option<Option<&[u8]>> {
            let value = bytes.get(*pos..*pos + n)?;
            *pos += n;
            Some(Some(value))
        };
        let value = match (id >> 26) & 0x1F {
            // No data, a Boolean in the identifier, or identifiers kept in other streams.
            0x1 | 0x2 | 0x8 | 0xA | 0xC => None,
            0x3 => fixed(&mut pos, 1)?,
            0x4 => fixed(&mut pos, 2)?,
            0x5 => fixed(&mut pos, 4)?,
            0x6 => fixed(&mut pos, 8)?,
            0x7 => {
                let n = u32_at(pos)? as usize;
                pos += 4;
                fixed(&mut pos, n)?
            }
            // Arrays of identifiers: their count here, the identifiers elsewhere.
            0x9 | 0xB | 0xD => {
                u32_at(pos)?;
                pos += 4;
                None
            }
            0x10 => {
                let n = u32_at(pos)? as usize;
                pos += 4;
                if n > 0 {
                    pos += 4;
                    for _ in 0..n {
                        pos = property_set(bytes, pos, depth + 1)?.0;
                    }
                }
                None
            }
            0x11 => {
                pos = property_set(bytes, pos, depth + 1)?.0;
                None
            }
            _ => return None,
        };
        out.push((id, value));
    }
    Some((pos, out))
}

/// The text as OneNote shows it: without a hyperlink's field instruction, trailing NULs,
/// empty lines or surrounding space.
fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(FIELD) {
        out.push_str(&rest[..i]);
        rest = &rest[i + FIELD.len_utf8()..];
        // HYPERLINK "address" then the shown text.
        if let Some(after) = rest.strip_prefix("HYPERLINK \"")
            && let Some(close) = after.find('"')
        {
            rest = &after[close + 1..];
        }
    }
    out.push_str(rest);
    out.split(['\r', '\n', '\u{b}', '\0'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A property set holding a number, a paragraph's text and a nested set.
    fn set(text: &[u8], id: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(&0x1400_1C01u32.to_le_bytes()); // four bytes
        b.extend_from_slice(&id.to_le_bytes());
        b.extend_from_slice(&0x4400_0001u32.to_le_bytes()); // nested set
        b.extend_from_slice(&7u32.to_le_bytes());
        b.extend_from_slice(&(text.len() as u32).to_le_bytes());
        b.extend_from_slice(text);
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&0x0400_0002u32.to_le_bytes()); // no data
        b
    }
    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn a_section_gives_each_paragraph_once_keeps_a_shopping_list_whole_and_nothing_outside_its_text()
     {
        let mut file = ONESTORE.to_vec();
        file.extend_from_slice(b"\0\0Calibri Light\0");
        file.extend(utf16("Calibri"));
        for item in [
            "Milch",
            "Milchreis kochen",
            "Rechnung",
            "Rechnungen sortieren",
        ] {
            file.extend(set(&utf16(item), UNICODE_TEXT));
        }
        file.extend(set(&utf16("Wartung der Heiz"), UNICODE_TEXT));
        file.extend(set(
            &utf16("Wartung der Heizung im Oktober bestellen"),
            UNICODE_TEXT,
        ));
        file.extend(set(
            b"Schl\xfcssel liegt beim Nachbarn",
            EXTENDED_ASCII_TEXT,
        ));
        let link = format!("{FIELD}HYPERLINK \"https://example.org/a\"Anleitung");
        file.extend(set(&utf16(&link), UNICODE_TEXT));
        file.extend(set(
            &utf16("Wartung der Heizung im Oktober bestellen"),
            UNICODE_TEXT,
        ));
        // An identifier that is no property set's.
        file.extend_from_slice(&[0xFF, 0xFF]);
        file.extend_from_slice(&UNICODE_TEXT.to_le_bytes());
        file.extend_from_slice(&[0xFF; 8]);
        let (text, notes) = read(
            &file,
            1 << 20,
            Instant::now() + std::time::Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(
            text,
            "Milch\nMilchreis kochen\nRechnung\nRechnungen sortieren\n\
             Wartung der Heizung im Oktober bestellen\nSchlüssel liegt beim Nachbarn\nAnleitung\n"
        );
        assert!(notes.is_empty());
        assert!(read(b"not onenote", 9, Instant::now()).is_err());
    }

    #[test]
    fn texts_that_each_span_the_rest_of_a_small_file_are_refused_before_they_fill_the_memory() {
        let sets = 2_000usize;
        let mut file = ONESTORE.to_vec();
        for i in 0..sets {
            file.extend_from_slice(&1u16.to_le_bytes());
            file.extend_from_slice(&UNICODE_TEXT.to_le_bytes());
            file.extend_from_slice(&((10 * (sets - i - 1)) as u32).to_le_bytes());
        }
        let end = Instant::now() + std::time::Duration::from_secs(20);
        let refused = read(&file, 1 << 20, end).unwrap_err();
        assert!(refused.contains("inside each other"), "{refused}");
    }
}
