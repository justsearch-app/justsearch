//! Apple Pages, Numbers and Keynote files of 2013 and later: a zip of `Index/*.iwa` archives, each a
//! run of Snappy-compressed chunks holding protobuf objects. The text is taken from two kinds
//! of object only: text storages (`TSWP.StorageArchive`, the body, text boxes, shapes and
//! notes) and the strings of tables (`TST.TableDataList`). Styles, templates and everything
//! else in the file stay unread. Files of iWork '09 hold no such archives and are refused.
use std::io::{Read, Seek};

use crate::package::Package;
use crate::xml::past;
use crate::{Document, Error, Limits};

pub const VERSION: &str = "1";
/// `TSWP.StorageArchive` and its subclass for text of shapes and notes.
const TEXT_STORAGES: [u64; 2] = [2001, 2005];
/// `TST.TableDataList`: the strings a table's cells hold.
const TABLE_STRINGS: u64 = 6005;
/// Object replacement (a picture or table standing in the text) and attachment marks.
const STAND_INS: [char; 2] = ['\u{FFFC}', '\u{FFFF}'];

/// `app` names the file in messages ("pages", "numbers", "keynote").
pub fn read<R: Read + Seek>(input: R, l: &Limits, app: &'static str) -> Result<Document, Error> {
    let bad = |why: String| Error::Office(app, why);
    let mut pkg = Package::open(input, l)?;
    // iWork keeps a password's hint and check beside archives it encrypts.
    if !pkg
        .names_where(|n| n.ends_with(".iwpv2") || n.ends_with(".iwph"))
        .is_empty()
    {
        return Err(bad("password-protected".into()));
    }
    let mut parts = pkg.names_where(|n| {
        let lower = n.to_ascii_lowercase();
        // What stands on the layouts of a presentation ("Title Text") is on none of its slides.
        let layout = app == "keynote"
            && (lower.starts_with("index/masterslide") || lower.starts_with("index/templateslide"))
            && !crate::hidden::plant("keynote-reads-layouts");
        lower.starts_with("index/") && lower.ends_with(".iwa") && !layout
    });
    if parts.is_empty() {
        return Err(bad(
            if ["index.xml", "index.xml.gz", "index.apxl", "index.apxl.gz"]
                .iter()
                .any(|old| pkg.has(old))
            {
                "an iWork '09 file; only files of 2013 and later are read".into()
            } else {
                "no Index archives".into()
            },
        ));
    }
    // The document's own text first, then its tables, then the rest in name order.
    parts.sort_by_key(|n| {
        let lower = n.to_ascii_lowercase();
        (
            lower != "index/document.iwa",
            !lower.starts_with("index/tables/"),
            // Slide-2 before Slide-10.
            number(&lower),
            lower,
        )
    });
    let mut text = String::new();
    let mut chars = 0;
    let mut truncated = false;
    let mut warnings = Vec::new();
    let mut unpacked = 0;
    'parts: for part in parts {
        past(l.deadline)?;
        let Some(packed) = pkg.part_bytes(&part)? else {
            continue;
        };
        let data = match unpack(&packed, l.max_part_bytes) {
            Ok(data) => data,
            Err(why) => {
                warnings.push(format!("{part}: {why}"));
                continue;
            }
        };
        unpacked += 1;
        let mut found = Vec::new();
        if let Err(why) = objects(&data, &mut found) {
            warnings.push(format!("{part}: {why}"));
        }
        for piece in found {
            chars += piece.chars().count() + 1;
            if chars > l.max_chars {
                truncated = true;
                break 'parts;
            }
            text.push_str(&piece);
            text.push('\n');
        }
    }
    // Not one archive could be unpacked: a damaged file, not one without text.
    if unpacked == 0 && !crate::hidden::plant("iwork-damage-quiet") {
        return Err(bad(format!(
            "its archives could not be unpacked ({})",
            warnings.first().map_or("", String::as_str)
        )));
    }
    Ok(Document {
        text,
        truncated,
        chars_cut: truncated,
        warnings,
        ..Document::default()
    })
}

/// The number at the end of a part's name, 0 without one.
fn number(name: &str) -> u64 {
    let stem = name.strip_suffix(".iwa").unwrap_or(name);
    let digits = stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    stem[digits..].parse().unwrap_or(0)
}

/// An archive's chunks, each `00`, a 3-byte length and Snappy data, unpacked one after another.
fn unpack(bytes: &[u8], max: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let head = bytes.get(at..at + 4).ok_or("cut chunk header")?;
        if head[0] != 0 {
            return Err("not an iWork archive".into());
        }
        let len = u32::from_le_bytes([head[1], head[2], head[3], 0]) as usize;
        let chunk = bytes.get(at + 4..at + 4 + len).ok_or("cut chunk")?;
        snappy(chunk, &mut out, max)?;
        at += 4 + len;
    }
    Ok(out)
}

/// Snappy's raw format: the unpacked length, then literals and copies of earlier output.
fn snappy(bytes: &[u8], out: &mut Vec<u8>, max: u64) -> Result<(), String> {
    let (len, mut at) = varint(bytes, 0).ok_or("cut length")?;
    let start = out.len();
    if start as u64 + len > max {
        return Err("larger than an unpacked part may be".into());
    }
    let end = start + len as usize;
    while at < bytes.len() {
        let tag = bytes[at];
        at += 1;
        if tag & 3 == 0 {
            let mut n = (tag >> 2) as usize;
            if n >= 60 {
                let width = n - 59;
                let raw = bytes.get(at..at + width).ok_or("cut literal length")?;
                n = raw.iter().rev().fold(0usize, |v, b| (v << 8) | *b as usize);
                at += width;
            }
            let literal = bytes.get(at..at + n + 1).ok_or("cut literal")?;
            if out.len() + literal.len() > end {
                return Err("longer than it says".into());
            }
            out.extend_from_slice(literal);
            at += n + 1;
        } else {
            let (n, offset) = match tag & 3 {
                1 => {
                    let low = *bytes.get(at).ok_or("cut copy")? as usize;
                    at += 1;
                    (
                        ((tag >> 2) & 7) as usize + 4,
                        ((tag as usize >> 5) << 8) | low,
                    )
                }
                2 => {
                    let raw = bytes.get(at..at + 2).ok_or("cut copy")?;
                    at += 2;
                    (
                        (tag >> 2) as usize + 1,
                        u16::from_le_bytes([raw[0], raw[1]]) as usize,
                    )
                }
                _ => {
                    let raw = bytes.get(at..at + 4).ok_or("cut copy")?;
                    at += 4;
                    (
                        (tag >> 2) as usize + 1,
                        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize,
                    )
                }
            };
            if offset == 0 || offset > out.len() - start || out.len() + n > end {
                return Err("bad copy".into());
            }
            for _ in 0..n {
                out.push(out[out.len() - offset]);
            }
        }
    }
    if out.len() != end {
        return Err("shorter than it says".into());
    }
    Ok(())
}

fn varint(bytes: &[u8], mut at: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *bytes.get(at)?;
        at += 1;
        value |= u64::from(b & 0x7F) << shift;
        if b < 0x80 {
            return Some((value, at));
        }
    }
    None
}

/// The fields of one protobuf message: number, wire type, and the value (a number, or the bytes
/// of a length-delimited field). Fixed-width values are skipped.
fn fields(bytes: &[u8]) -> impl Iterator<Item = Result<(u64, u64, Field<'_>), String>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        if at >= bytes.len() {
            return None;
        }
        let step = || -> Result<(u64, u64, Field<'_>, usize), String> {
            let (key, mut next) = varint(bytes, at).ok_or("cut key")?;
            let value = match key & 7 {
                0 => {
                    let (v, n) = varint(bytes, next).ok_or("cut number")?;
                    next = n;
                    Field::Number(v)
                }
                1 => {
                    next += 8;
                    Field::Other
                }
                5 => {
                    next += 4;
                    Field::Other
                }
                2 => {
                    let (len, n) = varint(bytes, next).ok_or("cut length")?;
                    let value = usize::try_from(len)
                        .ok()
                        .and_then(|len| bytes.get(n..n.checked_add(len)?))
                        .ok_or("cut field")?;
                    next = n + value.len();
                    Field::Bytes(value)
                }
                w => return Err(format!("wire type {w}")),
            };
            if next > bytes.len() {
                return Err("cut field".into());
            }
            Ok((key >> 3, key & 7, value, next))
        };
        Some(match step() {
            Ok((number, wire, value, next)) => {
                at = next;
                Ok((number, wire, value))
            }
            Err(why) => {
                at = bytes.len();
                Err(why)
            }
        })
    })
}

enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Other,
}

/// The text of each text storage and the strings of each table in an unpacked archive: a run
/// of `ArchiveInfo` (length-prefixed), each followed by the objects its `MessageInfo`s size.
fn objects(data: &[u8], found: &mut Vec<String>) -> Result<(), String> {
    let mut at = 0;
    while at < data.len() {
        let (len, next) = varint(data, at).ok_or("cut object header")?;
        let info = usize::try_from(len)
            .ok()
            .and_then(|len| data.get(next..next.checked_add(len)?))
            .ok_or("cut object header")?;
        at = next + info.len();
        let mut messages = Vec::new();
        for field in fields(info) {
            if let (2, _, Field::Bytes(message)) = field? {
                let (mut kind, mut size) = (0, 0);
                for field in fields(message) {
                    match field? {
                        (1, _, Field::Number(v)) => kind = v,
                        (3, _, Field::Number(v)) => size = v,
                        _ => {}
                    }
                }
                messages.push((kind, size));
            }
        }
        for (kind, size) in messages {
            let body = usize::try_from(size)
                .ok()
                .and_then(|size| data.get(at..at.checked_add(size)?))
                .ok_or("cut object")?;
            at += body.len();
            if TEXT_STORAGES.contains(&kind) {
                for field in fields(body) {
                    if let (3, 2, Field::Bytes(text)) = field? {
                        push(found, &String::from_utf8_lossy(text));
                    }
                }
            } else if kind == TABLE_STRINGS && !crate::hidden::plant("iwork-table-strings-unread") {
                // Entries (field 3) are kept by key; a string entry holds its text in field 3.
                let mut strings = Vec::new();
                for field in fields(body) {
                    if let (3, 2, Field::Bytes(entry)) = field? {
                        let (mut key, mut text) = (0, None);
                        for field in fields(entry) {
                            match field? {
                                (1, _, Field::Number(v)) => key = v,
                                (3, 2, Field::Bytes(s)) => text = Some(s),
                                _ => {}
                            }
                        }
                        if let Some(text) = text {
                            strings.push((key, String::from_utf8_lossy(text).into_owned()));
                        }
                    }
                }
                strings.sort_by_key(|(key, _)| *key);
                for (_, s) in strings {
                    push(found, &s);
                }
            }
        }
    }
    Ok(())
}

/// A piece of text as shown: without stand-ins for pictures and tables, its paragraph and
/// line breaks as line ends, without empty lines.
fn push(found: &mut Vec<String>, text: &str) {
    let lines: Vec<&str> = text
        .split(['\n', '\r', '\u{2028}', '\u{2029}', '\u{b}'])
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || STAND_INS.contains(&c)))
        .filter(|l| !l.is_empty())
        .collect();
    if !lines.is_empty() {
        found.push(lines.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn key(number: u64, wire: u64) -> Vec<u8> {
        varint_bytes((number << 3) | wire)
    }
    fn varint_bytes(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let b = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return out;
            }
            out.push(b | 0x80);
        }
    }
    fn bytes_field(number: u64, value: &[u8]) -> Vec<u8> {
        let mut out = key(number, 2);
        out.extend(varint_bytes(value.len() as u64));
        out.extend_from_slice(value);
        out
    }
    fn number_field(number: u64, value: u64) -> Vec<u8> {
        let mut out = key(number, 0);
        out.extend(varint_bytes(value));
        out
    }
    /// One object of `kind` with `body`, as an archive holds it.
    fn object(kind: u64, body: &[u8]) -> Vec<u8> {
        let mut message = number_field(1, kind);
        message.extend(number_field(3, body.len() as u64));
        let mut info = number_field(1, 7);
        info.extend(bytes_field(2, &message));
        let mut out = varint_bytes(info.len() as u64);
        out.extend(info);
        out.extend_from_slice(body);
        out
    }
    /// Snappy with one literal and one copy of its first four bytes.
    fn chunk(data: &[u8]) -> Vec<u8> {
        let mut s = varint_bytes(data.len() as u64 + 4);
        assert!(data.len() <= 60 && data.len() >= 4);
        s.push(((data.len() - 1) as u8) << 2);
        s.extend_from_slice(data);
        s.push(1); // a copy of 4 bytes from less than 256 back
        s.push(data.len() as u8);
        let mut out = vec![0];
        out.extend_from_slice(&(s.len() as u32).to_le_bytes()[..3]);
        out.extend(s);
        out
    }
    fn archive(objects: &[u8]) -> Vec<u8> {
        // Larger than one literal: stored as a literal chunk with its own long length.
        let mut s = varint_bytes(objects.len() as u64);
        let n = objects.len() - 1;
        s.push(61 << 2);
        s.extend_from_slice(&(n as u16).to_le_bytes());
        s.extend_from_slice(objects);
        let mut out = vec![0];
        out.extend_from_slice(&(s.len() as u32).to_le_bytes()[..3]);
        out.extend(s);
        out
    }

    #[test]
    fn snappy_copies_earlier_output_and_refuses_a_copy_from_before_it() {
        let mut out = Vec::new();
        let c = chunk(b"Haus");
        snappy(&c[4..], &mut out, 1 << 20).unwrap();
        assert_eq!(out, b"HausHaus");
        let mut bad = c[4..].to_vec();
        let last = bad.len() - 1;
        bad[last] = 9;
        assert!(snappy(&bad, &mut Vec::new(), 1 << 20).is_err());
        assert!(snappy(&c[4..], &mut Vec::new(), 4).is_err());
    }

    #[test]
    fn a_pages_file_gives_its_text_storages_and_table_strings_and_nothing_else() {
        let mut body = bytes_field(
            3,
            "Elternbrief\u{2029}Klassenfahrt nach Borkum\u{fffc}\nim Mai".as_bytes(),
        );
        body.extend(number_field(5, 1));
        let mut doc = object(2001, &body);
        doc.extend(object(3016, &bytes_field(3, b"Stilname Fliesstext")));
        let mut list = number_field(1, 1);
        for (k, s) in [(2u64, "Busgeld 45 EUR"), (1, "Kosten")] {
            let mut entry = number_field(1, k);
            entry.extend(number_field(2, 1));
            entry.extend(bytes_field(3, s.as_bytes()));
            list.extend(bytes_field(3, &entry));
        }
        let table = object(6005, &list);
        let mut file = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        file.start_file("Index/Tables/DataList.iwa", opts).unwrap();
        file.write_all(&archive(&table)).unwrap();
        file.start_file("Index/Document.iwa", opts).unwrap();
        file.write_all(&archive(&doc)).unwrap();
        let bytes = file.finish().unwrap().into_inner();
        let d = read(std::io::Cursor::new(bytes), &Limits::default(), "pages").unwrap();
        assert_eq!(
            d.text,
            "Elternbrief\nKlassenfahrt nach Borkum\nim Mai\nKosten\nBusgeld 45 EUR\n"
        );
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        // An iWork '09 file is refused with its reason.
        let mut old = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        old.start_file("index.xml", opts).unwrap();
        old.write_all(b"<sl:document/>").unwrap();
        let old = old.finish().unwrap().into_inner();
        let e = read(std::io::Cursor::new(old), &Limits::default(), "pages").unwrap_err();
        assert!(e.to_string().contains("'09"), "{e}");
        // A presentation: its slides in their order, nothing of its layouts.
        let mut deck = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (part, text) in [
            ("Index/MasterSlide-2.iwa", "Title Text"),
            ("Index/TemplateSlide.iwa", "Body Level One"),
            ("Index/Slide-10.iwa", "Danke"),
            ("Index/Slide-2.iwa", "Zahlen"),
            ("Index/Slide.iwa", "Willkommen"),
        ] {
            deck.start_file(part, opts).unwrap();
            let storage = object(2001, &bytes_field(3, text.as_bytes()));
            deck.write_all(&archive(&storage)).unwrap();
        }
        let deck = deck.finish().unwrap().into_inner();
        let d = read(std::io::Cursor::new(deck), &Limits::default(), "keynote").unwrap();
        assert_eq!(d.text, "Willkommen\nZahlen\nDanke\n");
        // Archives that do not unpack make a damaged file, not one without text.
        let mut broken = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        broken.start_file("Index/Document.iwa", opts).unwrap();
        broken
            .write_all(&[0, 9, 0, 0, 200, 1, 2, 3, 4, 5, 6, 7, 8])
            .unwrap();
        let broken = broken.finish().unwrap().into_inner();
        let e = read(std::io::Cursor::new(broken), &Limits::default(), "numbers").unwrap_err();
        assert!(e.to_string().contains("could not be unpacked"), "{e}");
    }
}
