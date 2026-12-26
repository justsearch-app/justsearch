//! Text drawn inside pictures and drawings the document places: EMF and WMF vector pictures
//! ([MS-EMF] 2.3.5.7/2.3.5.8, [MS-WMF] 2.3.3.5/2.3.3.20), SmartArt data (ECMA-376 Part 1, 21.4)
//! and chart caches (21.2). All binary parsing is bounds-checked; a damaged picture yields
//! whatever text was read before the damage.

use crate::xml::{Clock, attr, push_ref, xml_err};
use crate::{Error, Limits};
use quick_xml::NsReader;
use quick_xml::events::Event;

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    let s = b.get(i..i.checked_add(2)?)?;
    Some(u16::from_le_bytes([*s.first()?, *s.get(1)?]))
}
fn i16_at(b: &[u8], i: usize) -> Option<i16> {
    u16_at(b, i).map(|v| v as i16)
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    let s: [u8; 4] = b.get(i..i.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(s))
}
fn i32_at(b: &[u8], i: usize) -> Option<i32> {
    u32_at(b, i).map(|v| v as i32)
}

/// Lines of text: a new line when the baseline moves, a space when there is a gap on a line.
struct Lines {
    out: String,
    last_y: Option<i32>,
    end_x: Option<i32>,
    max: usize,
}

impl Lines {
    fn new(max: usize) -> Self {
        Lines {
            out: String::new(),
            last_y: None,
            end_x: None,
            max,
        }
    }
    fn add(&mut self, x: i32, y: i32, width: Option<i32>, text: &str) {
        let text = text.trim_end_matches('\0');
        if text.trim().is_empty() || self.out.len() > self.max {
            return;
        }
        match self.last_y {
            Some(ly) if (ly - y).abs() <= 2 => {
                // Same line: glyph advances tell where the last run ended; without them, a space.
                let gap = match self.end_x {
                    Some(ex) => x > ex + 1,
                    None => true,
                };
                if gap && !self.out.ends_with(' ') && !text.starts_with(' ') {
                    self.out.push(' ');
                }
            }
            Some(_) => self.out.push('\n'),
            None => {}
        }
        self.out.push_str(text);
        self.last_y = Some(y);
        self.end_x = width.map(|w| x + w);
    }
}

/// Text of EMR_EXTTEXTOUTW (84) and EMR_EXTTEXTOUTA (83) records.
pub fn emf_text(b: &[u8], limits: &Limits) -> String {
    let mut lines = Lines::new(limits.max_chars);
    let mut pos = 0usize;
    if u32_at(b, 0) != Some(1) {
        return String::new(); // not an EMF: the first record is always EMR_HEADER
    }
    while let (Some(kind), Some(size)) = (u32_at(b, pos), u32_at(b, pos + 4)) {
        let size = size as usize;
        if size < 8 || pos.checked_add(size).is_none_or(|end| end > b.len()) {
            break;
        }
        let rec = &b[pos..pos + size];
        if (kind == 84 || kind == 83)
            && let (Some(x), Some(y), Some(chars), Some(off), Some(off_dx)) = (
                i32_at(rec, 36),
                i32_at(rec, 40),
                u32_at(rec, 44),
                u32_at(rec, 48),
                u32_at(rec, 72),
            )
        {
            let (chars, off, off_dx) = (chars as usize, off as usize, off_dx as usize);
            let unit = if kind == 84 { 2 } else { 1 };
            if let Some(raw) = chars
                .checked_mul(unit)
                .and_then(|n| off.checked_add(n))
                .and_then(|end| rec.get(off..end))
            {
                let text = if kind == 84 {
                    char::decode_utf16(
                        raw.as_chunks::<2>()
                            .0
                            .iter()
                            .map(|c| u16::from_le_bytes([c[0], c[1]])),
                    )
                    .map(|r| r.unwrap_or('\u{FFFD}'))
                    .collect()
                } else {
                    cp1252(raw)
                };
                let width = (0..chars)
                    .map(|i| i32_at(rec, off_dx + 4 * i))
                    .try_fold(0i32, |acc, d| d.map(|d| acc.saturating_add(d)));
                lines.add(x, y, width.filter(|_| off_dx > 0), &text);
            }
        }
        if kind == 14 {
            break; // EMR_EOF
        }
        pos += size;
    }
    lines.out
}

/// Text of META_TEXTOUT (0x0521) and META_EXTTEXTOUT (0x0A32) records.
pub fn wmf_text(b: &[u8], limits: &Limits) -> String {
    let mut lines = Lines::new(limits.max_chars);
    let mut pos = 0usize;
    if u32_at(b, 0) == Some(0x9AC6_CDD7) {
        pos = 22; // placeable header
    }
    // META_HEADER: HeaderSize (in 16-bit words) at offset 2.
    match u16_at(b, pos + 2) {
        Some(9) => pos += 18,
        _ => return String::new(),
    }
    while let (Some(words), Some(func)) = (u32_at(b, pos), u16_at(b, pos + 4)) {
        let size = (words as usize).saturating_mul(2);
        if size < 6 || pos.checked_add(size).is_none_or(|end| end > b.len()) {
            break;
        }
        let rec = &b[pos..pos + size];
        match func {
            0x0521 => {
                if let Some(len) = i16_at(rec, 6).filter(|&l| l > 0).map(|l| l as usize) {
                    let padded = len + (len & 1);
                    if let (Some(raw), Some(y), Some(x)) = (
                        rec.get(8..8 + len),
                        i16_at(rec, 8 + padded),
                        i16_at(rec, 10 + padded),
                    ) {
                        lines.add(x as i32, y as i32, None, &cp1252(raw));
                    }
                }
            }
            0x0A32 => {
                if let (Some(y), Some(x), Some(len), Some(opts)) = (
                    i16_at(rec, 6),
                    i16_at(rec, 8),
                    i16_at(rec, 10),
                    u16_at(rec, 12),
                ) {
                    let start = if opts & 0x0006 != 0 { 22 } else { 14 };
                    if len > 0
                        && let Some(raw) = rec.get(start..start + len as usize)
                    {
                        lines.add(x as i32, y as i32, None, &cp1252(raw));
                    }
                }
            }
            0x0000 => break, // META_EOF
            _ => {}
        }
        pos += size;
    }
    lines.out
}

/// Windows-1252, the usual code page of 8-bit text in Windows pictures.
fn cp1252(raw: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    raw.iter()
        .map(|&c| match c {
            0x80..=0x9F => HIGH[(c - 0x80) as usize],
            _ => c as char,
        })
        .collect()
}

/// SmartArt: the text of each content point (`dgm:pt` without a type, or type "node"), one per line.
pub fn diagram_text(xml: &str, limits: &Limits) -> Result<String, Error> {
    let mut reader = NsReader::from_str(xml);
    let mut lines: Vec<String> = Vec::new();
    let (mut in_node, mut in_t, mut depth) = (false, false, 0usize);
    let mut cur = String::new();
    let mut clock = Clock::new(limits);
    loop {
        clock.tick()?;
        match reader.read_event().map_err(xml_err)? {
            Event::Start(e) => {
                depth += 1;
                if depth > limits.max_depth {
                    return Err(Error::TooLarge("xml depth"));
                }
                match e.local_name().as_ref() {
                    "pt" => {
                        in_node = attr(&e, "type").as_deref().is_none_or(|t| t == "node");
                        cur.clear();
                    }
                    "t" => in_t = in_node,
                    _ => {}
                }
            }
            Event::Empty(e) if in_node && e.local_name().as_ref() == "br" => cur.push(' '),
            Event::Text(t) if in_t => cur.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if in_t => push_ref(&mut cur, &r),
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                match e.local_name().as_ref() {
                    "p" if in_t => cur.push(' '),
                    "t" => in_t = false,
                    "pt" => {
                        let line = cur.split_whitespace().collect::<Vec<_>>().join(" ");
                        if in_node && !line.is_empty() {
                            lines.push(line);
                        }
                        in_node = false;
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(lines.join("\n"))
}

/// A chart: its title and text, then each series' name, categories and cached values.
pub fn chart_text(xml: &str, limits: &Limits) -> Result<String, Error> {
    let mut reader = NsReader::from_str(xml);
    let mut lines: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut text = String::new();
    let (mut depth, mut in_v, mut in_t) = (0usize, false, false);
    let mut clock = Clock::new(limits);
    loop {
        clock.tick()?;
        match reader.read_event().map_err(xml_err)? {
            Event::Start(e) => {
                depth += 1;
                if depth > limits.max_depth {
                    return Err(Error::TooLarge("xml depth"));
                }
                match e.local_name().as_ref() {
                    "v" => in_v = true,
                    "t" => in_t = true,
                    _ => {}
                }
                text.clear();
            }
            Event::Text(t) if in_v || in_t => text.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if in_v || in_t => push_ref(&mut text, &r),
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                match e.local_name().as_ref() {
                    "v" | "t" => {
                        let t = text.trim();
                        if !t.is_empty() {
                            cur.push(t.to_string());
                        }
                        in_v = false;
                        in_t = false;
                    }
                    // One line per title, series name, category list and value list.
                    "title" | "tx" | "cat" | "val" | "xVal" | "yVal" if !cur.is_empty() => {
                        lines.push(std::mem::take(&mut cur).join(" "));
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !cur.is_empty() {
        lines.push(cur.join(" "));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emf_record(kind: u32, body: &[u8]) -> Vec<u8> {
        let mut r = kind.to_le_bytes().to_vec();
        r.extend(((body.len() + 8) as u32).to_le_bytes());
        r.extend(body);
        r
    }

    #[test]
    fn emf_exttextoutw() {
        let text: Vec<u8> = "Hi".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let mut body = vec![0u8; 68]; // up to offDx and the string
        body[28..32].copy_from_slice(&10i32.to_le_bytes()); // x (record offset 36)
        body[32..36].copy_from_slice(&20i32.to_le_bytes()); // y
        body[36..40].copy_from_slice(&2u32.to_le_bytes()); // chars
        body[40..44].copy_from_slice(&76u32.to_le_bytes()); // offString from record start
        body.extend(&text);
        let mut emf = emf_record(1, &[0u8; 80]);
        emf.extend(emf_record(84, &body));
        emf.extend(emf_record(14, &[0u8; 12]));
        assert_eq!(emf_text(&emf, &Limits::default()), "Hi");
    }

    #[test]
    fn damaged_pictures_do_not_panic() {
        let limits = Limits::default();
        for n in 0..200usize {
            let junk: Vec<u8> = (0..n).map(|i| (i * 37 % 251) as u8).collect();
            emf_text(&junk, &limits);
            wmf_text(&junk, &limits);
            let mut e = 1u32.to_le_bytes().to_vec();
            e.extend(&junk);
            emf_text(&e, &limits);
        }
    }
}
