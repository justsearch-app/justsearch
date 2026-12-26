//! Character encodings (ISO 32000-1 Annex D), glyph names to Unicode (Adobe Glyph List, data),
//! standard 14 font metrics (Adobe AFM files, data).
use std::collections::HashMap;
use std::sync::OnceLock;

const PDFDOC_18: [u16; 8] = [
    0x02D8, 0x02C7, 0x02C6, 0x02D9, 0x02DD, 0x02DB, 0x02DA, 0x02DC,
];
const PDFDOC_80: [u16; 33] = [
    0x2022, 0x2020, 0x2021, 0x2026, 0x2014, 0x2013, 0x0192, 0x2044, 0x2039, 0x203A, 0x2212, 0x2030,
    0x201E, 0x201C, 0x201D, 0x2018, 0x2019, 0x201A, 0x2122, 0xFB01, 0xFB02, 0x0141, 0x0152, 0x0160,
    0x0178, 0x017D, 0x0131, 0x0142, 0x0153, 0x0161, 0x017E, 0xFFFD, 0x20AC,
];

pub fn pdfdoc(c: u8) -> char {
    let u = match c {
        0x18..=0x1F => PDFDOC_18[(c - 0x18) as usize],
        0x80..=0xA0 => PDFDOC_80[(c - 0x80) as usize],
        _ => c as u16,
    };
    char::from_u32(u as u32).unwrap_or('\u{FFFD}')
}

const WIN_80: [u16; 32] = [
    0x20AC, 0x2022, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x2022, 0x017D, 0x2022, 0x2022, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x2022, 0x017E, 0x0178,
];
const MAC_80: [u16; 128] = [
    0xC4, 0xC5, 0xC7, 0xC9, 0xD1, 0xD6, 0xDC, 0xE1, 0xE0, 0xE2, 0xE4, 0xE3, 0xE5, 0xE7, 0xE9,
    0xE8, // 80
    0xEA, 0xEB, 0xED, 0xEC, 0xEE, 0xEF, 0xF1, 0xF3, 0xF2, 0xF4, 0xF6, 0xF5, 0xFA, 0xF9, 0xFB,
    0xFC, // 90
    0x2020, 0xB0, 0xA2, 0xA3, 0xA7, 0x2022, 0xB6, 0xDF, 0xAE, 0xA9, 0x2122, 0xB4, 0xA8, 0x2260,
    0xC6, 0xD8, // A0
    0x221E, 0xB1, 0x2264, 0x2265, 0xA5, 0xB5, 0x2202, 0x2211, 0x220F, 0x3C0, 0x222B, 0xAA, 0xBA,
    0x3A9, 0xE6, 0xF8, // B0
    0xBF, 0xA1, 0xAC, 0x221A, 0x192, 0x2248, 0x2206, 0xAB, 0xBB, 0x2026, 0xA0, 0xC0, 0xC3, 0xD5,
    0x152, 0x153, // C0
    0x2013, 0x2014, 0x201C, 0x201D, 0x2018, 0x2019, 0xF7, 0x25CA, 0xFF, 0x178, 0x2044, 0x20AC,
    0x2039, 0x203A, 0xFB01, 0xFB02, // D0
    0x2021, 0xB7, 0x201A, 0x201E, 0x2030, 0xC2, 0xCA, 0xC1, 0xCB, 0xC8, 0xCD, 0xCE, 0xCF, 0xCC,
    0xD3, 0xD4, // E0
    0xF8FF, 0xD2, 0xDA, 0xDB, 0xD9, 0x131, 0x2C6, 0x2DC, 0xAF, 0x2D8, 0x2D9, 0x2DA, 0xB8, 0x2DD,
    0x2DB, 0x2C7, // F0
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Base {
    Standard,
    WinAnsi,
    MacRoman,
    Symbol,
    Zapf,
}

/// Unicode text of `code` in a base encoding.
pub fn base_char(b: Base, code: u8) -> Option<String> {
    match b {
        Base::WinAnsi => {
            let u = match code {
                0x80..=0x9F => WIN_80[(code - 0x80) as usize],
                0x7F => 0x2022,
                0..=0x1F => return None,
                _ => code as u16,
            };
            char::from_u32(u as u32).map(|c| c.to_string())
        }
        Base::MacRoman => {
            let u = match code {
                0x80..=0xFF => MAC_80[(code - 0x80) as usize],
                0..=0x1F | 0x7F => return None,
                _ => code as u16,
            };
            char::from_u32(u as u32).map(|c| c.to_string())
        }
        Base::Standard => afm("Times-Roman")?
            .by_code
            .get(&code)
            .and_then(|n| glyph_unicode(n)),
        Base::Symbol => afm("Symbol")?
            .by_code
            .get(&code)
            .and_then(|n| glyph_unicode(n)),
        Base::Zapf => afm("ZapfDingbats")?
            .by_code
            .get(&code)
            .and_then(|n| zapf_unicode(n)),
    }
}

pub fn base_by_name(n: &[u8]) -> Option<Base> {
    match n {
        b"WinAnsiEncoding" => Some(Base::WinAnsi),
        b"MacRomanEncoding" => Some(Base::MacRoman),
        b"StandardEncoding" => Some(Base::Standard),
        b"MacExpertEncoding" => Some(Base::Standard),
        _ => None,
    }
}

fn agl() -> &'static HashMap<&'static str, String> {
    static M: OnceLock<HashMap<&'static str, String>> = OnceLock::new();
    M.get_or_init(|| {
        names_map(&[
            include_str!("../data/glyphlist/additional.txt"),
            include_str!("../data/glyphlist/glyphlist.txt"),
        ])
    })
}

/// ZapfDingbats glyph names (a1..a191); meaningful only in the ZapfDingbats font.
fn zapf() -> &'static HashMap<&'static str, String> {
    static M: OnceLock<HashMap<&'static str, String>> = OnceLock::new();
    M.get_or_init(|| names_map(&[include_str!("../data/glyphlist/zapfdingbats.txt")]))
}

pub fn zapf_unicode(name: &str) -> Option<String> {
    zapf().get(name).cloned().or_else(|| glyph_unicode(name))
}

fn names_map(srcs: &[&'static str]) -> HashMap<&'static str, String> {
    {
        let mut m = HashMap::new();
        for src in srcs {
            for line in src.lines() {
                if line.starts_with('#') {
                    continue;
                }
                if let Some((n, v)) = line.split_once(';') {
                    let s: String = v
                        .split_whitespace()
                        .filter_map(|h| u32::from_str_radix(h, 16).ok().and_then(char::from_u32))
                        .collect();
                    if !s.is_empty() {
                        m.insert(n, s);
                    }
                }
            }
        }
        m
    }
}

/// Glyph name to Unicode, per the Adobe Glyph List specification's rules.
pub fn glyph_unicode(name: &str) -> Option<String> {
    if let Some(s) = agl().get(name) {
        return Some(s.clone());
    }
    let base = name.split('.').next().unwrap_or("");
    if base.is_empty() {
        return None;
    }
    if base != name {
        return glyph_unicode(base);
    }
    if base.contains('_') {
        let parts: Vec<Option<String>> = base.split('_').map(glyph_unicode).collect();
        if parts.iter().all(|p| p.is_some()) {
            return Some(parts.into_iter().flatten().collect());
        }
        return None;
    }
    if let Some(h) = base.strip_prefix("uni")
        && h.len() >= 4
        && h.len() % 4 == 0
        && h.bytes().all(|c| c.is_ascii_hexdigit())
    {
        let units: Vec<u16> = (0..h.len())
            .step_by(4)
            .filter_map(|i| u16::from_str_radix(&h[i..i + 4], 16).ok())
            .collect();
        let s = String::from_utf16_lossy(&units);
        if !s.contains('\u{FFFD}') {
            return Some(s);
        }
    }
    if let Some(h) = base.strip_prefix('u')
        && (4..=6).contains(&h.len())
        && h.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return u32::from_str_radix(h, 16)
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string());
    }
    None
}

pub struct Afm {
    pub by_code: HashMap<u8, String>,
    pub width_by_name: HashMap<String, f64>,
}

fn parse_afm(src: &str) -> Afm {
    let mut by_code = HashMap::new();
    let mut width_by_name = HashMap::new();
    for line in src.lines() {
        if !line.starts_with("C ") {
            continue;
        }
        let (mut code, mut wx, mut name) = (-1i32, 0.0, String::new());
        for part in line.split(';') {
            let mut it = part.split_whitespace();
            match (it.next(), it.next()) {
                (Some("C"), Some(v)) => code = v.parse().unwrap_or(-1),
                (Some("WX"), Some(v)) => wx = v.parse().unwrap_or(0.0),
                (Some("N"), Some(v)) => name = v.to_string(),
                _ => {}
            }
        }
        if (0..256).contains(&code) {
            by_code.insert(code as u8, name.clone());
        }
        width_by_name.insert(name, wx);
    }
    Afm {
        by_code,
        width_by_name,
    }
}

pub fn afm(name: &str) -> Option<&'static Afm> {
    static M: OnceLock<HashMap<&'static str, Afm>> = OnceLock::new();
    let m = M.get_or_init(|| {
        let mut m = HashMap::new();
        macro_rules! f {
            ($n:literal) => {
                m.insert(
                    $n,
                    parse_afm(include_str!(concat!("../data/afm/", $n, ".afm"))),
                );
            };
        }
        f!("Courier");
        f!("Courier-Bold");
        f!("Courier-Oblique");
        f!("Courier-BoldOblique");
        f!("Helvetica");
        f!("Helvetica-Bold");
        f!("Helvetica-Oblique");
        f!("Helvetica-BoldOblique");
        f!("Times-Roman");
        f!("Times-Bold");
        f!("Times-Italic");
        f!("Times-BoldItalic");
        f!("Symbol");
        f!("ZapfDingbats");
        m
    });
    m.get(name).or_else(|| m.get("Helvetica"))
}

/// The standard 14 font a base font name stands for, including common aliases.
pub fn std14(base: &str) -> Option<&'static str> {
    let n = base.to_ascii_lowercase().replace([' ', '-', ',', '_'], "");
    let bold = n.contains("bold") || n.contains("black") || n.contains("heavy");
    let it = n.contains("italic") || n.contains("oblique");
    if n.starts_with("symbol") {
        return Some("Symbol");
    }
    if n.starts_with("zapfdingbats") || n.starts_with("dingbats") {
        return Some("ZapfDingbats");
    }
    let fam = if n.starts_with("courier") {
        0
    } else if n.starts_with("helvetica") || n.starts_with("arial") {
        1
    } else if n.starts_with("times") {
        2
    } else {
        return None;
    };
    Some(match (fam, bold, it) {
        (0, false, false) => "Courier",
        (0, true, false) => "Courier-Bold",
        (0, false, true) => "Courier-Oblique",
        (0, true, true) => "Courier-BoldOblique",
        (1, false, false) => "Helvetica",
        (1, true, false) => "Helvetica-Bold",
        (1, false, true) => "Helvetica-Oblique",
        (1, true, true) => "Helvetica-BoldOblique",
        (_, false, false) => "Times-Roman",
        (_, true, false) => "Times-Bold",
        (_, false, true) => "Times-Italic",
        (_, true, true) => "Times-BoldItalic",
    })
}
