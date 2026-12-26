//! Just enough of TrueType/OpenType (the 'cmap' table) to recover Unicode for glyph ids.
use crate::doc::Doc;
use std::collections::HashMap;

fn u16at(d: &[u8], p: usize) -> Option<u16> {
    d.get(p..p + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}
fn u32at(d: &[u8], p: usize) -> Option<u32> {
    d.get(p..p + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn table<'a>(d: &'a [u8], tag: &[u8; 4], doc: &Doc) -> Option<&'a [u8]> {
    let n = u16at(d, 4)? as usize;
    for i in 0..n.min(512) {
        let r = 12 + 16 * i;
        if d.get(r..r + 4)? == tag {
            let off = u32at(d, r + 8)? as usize;
            let len = u32at(d, r + 12)? as usize;
            return d.get(off..off.checked_add(len)?.min(d.len()));
        }
    }
    if n > 512 {
        doc.cap("TrueType tables inspected (512)");
    }
    None
}

/// The middle of a glyph's outline above the baseline, in ems.
pub fn middle(font: &[u8], gid: u32, doc: &Doc) -> Option<f64> {
    let head = table(font, b"head", doc)?;
    let em = u16at(head, 18).filter(|&u| u > 0)?;
    let loca = table(font, b"loca", doc)?;
    let gid = gid as usize;
    let at = |i: usize| match u16at(head, 50) {
        Some(0) => u16at(loca, 2 * i).map(|v| 2 * v as usize),
        _ => u32at(loca, 4 * i).map(|v| v as usize),
    };
    let outline = table(font, b"glyf", doc)?.get(at(gid)?..at(gid + 1)?)?;
    let (low, high) = (u16at(outline, 4)? as i16, u16at(outline, 8)? as i16);
    Some((low as f64 + high as f64) / 2.0 / em as f64)
}

/// Glyph id to Unicode from a Unicode cmap subtable (platform 3 encoding 1/10, or platform 0).
pub fn gid_to_unicode(font: &[u8], doc: &Doc) -> HashMap<u32, String> {
    let mut out = HashMap::new();
    let Some(cm) = table(font, b"cmap", doc) else {
        return out;
    };
    let Some(n) = u16at(cm, 2) else { return out };
    let mut best: Option<(u8, usize)> = None;
    for i in 0..n as usize {
        let r = 4 + 8 * i;
        let (Some(pid), Some(eid), Some(off)) = (u16at(cm, r), u16at(cm, r + 2), u32at(cm, r + 4))
        else {
            break;
        };
        let rank = match (pid, eid) {
            (3, 10) => 4,
            (0, 4) | (0, 6) => 3,
            (3, 1) => 2,
            (0, _) => 1,
            _ => 0,
        };
        if rank > 0 && best.is_none_or(|b| rank > b.0) {
            best = Some((rank, off as usize));
        }
    }
    let Some((_, off)) = best else { return out };
    let Some(st) = cm.get(off..) else { return out };
    let mut put = |u: u32, g: u32| {
        if g != 0
            && let Some(c) = char::from_u32(u)
        {
            out.entry(g).or_insert_with(|| c.to_string());
        }
    };
    match u16at(st, 0) {
        Some(4) => {
            let seg = u16at(st, 6).unwrap_or(0) as usize / 2;
            let (ends, starts, deltas, ranges) = (14, 16 + 2 * seg, 16 + 4 * seg, 16 + 6 * seg);
            for s in 0..seg {
                let (Some(e), Some(b), Some(dl), Some(ro)) = (
                    u16at(st, ends + 2 * s),
                    u16at(st, starts + 2 * s),
                    u16at(st, deltas + 2 * s),
                    u16at(st, ranges + 2 * s),
                ) else {
                    break;
                };
                if b > e {
                    continue;
                }
                for c in b..=e {
                    if c == 0xFFFF {
                        break;
                    }
                    let g = if ro == 0 {
                        c.wrapping_add(dl)
                    } else {
                        let p = ranges + 2 * s + ro as usize + 2 * (c - b) as usize;
                        match u16at(st, p) {
                            Some(0) | None => 0,
                            Some(g) => g.wrapping_add(dl),
                        }
                    };
                    put(c as u32, g as u32);
                }
            }
        }
        Some(12) => {
            let n = u32at(st, 12).unwrap_or(0) as usize;
            if n > 1_000_000 {
                doc.cap("TrueType Unicode groups (1000000)");
            }
            for i in 0..n.min(1_000_000) {
                let r = 16 + 12 * i;
                let (Some(a), Some(b), Some(g)) =
                    (u32at(st, r), u32at(st, r + 4), u32at(st, r + 8))
                else {
                    break;
                };
                if b < a || b - a > 0x10FFFF {
                    continue;
                }
                for c in a..=b {
                    put(c, g + (c - a));
                }
            }
        }
        _ => {}
    }
    out
}

/// Code to glyph id from the cmap subtable (platform, encoding), formats 0, 4, 6 and 12.
pub fn cmap_lookup(font: &[u8], pid: u16, eid: u16, doc: &Doc) -> Option<HashMap<u32, u32>> {
    let cm = table(font, b"cmap", doc)?;
    let n = u16at(cm, 2)?;
    let mut off = None;
    for i in 0..n as usize {
        let r = 4 + 8 * i;
        if u16at(cm, r)? == pid && u16at(cm, r + 2)? == eid {
            off = Some(u32at(cm, r + 4)? as usize);
            break;
        }
    }
    let st = cm.get(off?..)?;
    let mut m = HashMap::new();
    match u16at(st, 0)? {
        0 => {
            for c in 0..256usize {
                if let Some(&g) = st.get(6 + c)
                    && g != 0
                {
                    m.insert(c as u32, g as u32);
                }
            }
        }
        4 => {
            let seg = u16at(st, 6)? as usize / 2;
            let (ends, starts, deltas, ranges) = (14, 16 + 2 * seg, 16 + 4 * seg, 16 + 6 * seg);
            for s in 0..seg {
                let (Some(e), Some(b), Some(dl), Some(ro)) = (
                    u16at(st, ends + 2 * s),
                    u16at(st, starts + 2 * s),
                    u16at(st, deltas + 2 * s),
                    u16at(st, ranges + 2 * s),
                ) else {
                    break;
                };
                if b > e {
                    continue;
                }
                for c in b..=e {
                    let g = if ro == 0 {
                        c.wrapping_add(dl)
                    } else {
                        match u16at(st, ranges + 2 * s + ro as usize + 2 * (c - b) as usize) {
                            Some(0) | None => 0,
                            Some(g) => g.wrapping_add(dl),
                        }
                    };
                    if g != 0 {
                        m.insert(c as u32, g as u32);
                    }
                    if c == 0xFFFF {
                        break;
                    }
                }
            }
        }
        6 => {
            let first = u16at(st, 6)? as u32;
            let cnt = u16at(st, 8)? as usize;
            for i in 0..cnt {
                if let Some(g) = u16at(st, 10 + 2 * i)
                    && g != 0
                {
                    m.insert(first + i as u32, g as u32);
                }
            }
        }
        12 => {
            let n = u32at(st, 12)? as usize;
            if n > 100_000 {
                doc.cap("TrueType code groups (100000)");
            }
            for i in 0..n.min(100_000) {
                let r = 16 + 12 * i;
                let (Some(a), Some(b), Some(g)) =
                    (u32at(st, r), u32at(st, r + 4), u32at(st, r + 8))
                else {
                    break;
                };
                if b >= a && b - a >= 0x10000 {
                    doc.cap("TrueType code range (65536)");
                }
                if b >= a && b - a < 0x10000 {
                    for c in a..=b {
                        m.insert(c, g + (c - a));
                    }
                }
            }
        }
        _ => return None,
    }
    Some(m)
}

const MAC: &str = ".notdef .null nonmarkingreturn space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight nine colon semicolon less equal greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore grave a b c d e f g h i j k l m n o p q r s t u v w x y z braceleft bar braceright asciitilde Adieresis Aring Ccedilla Eacute Ntilde Odieresis Udieresis aacute agrave acircumflex adieresis atilde aring ccedilla eacute egrave ecircumflex edieresis iacute igrave icircumflex idieresis ntilde oacute ograve ocircumflex odieresis otilde uacute ugrave ucircumflex udieresis dagger degree cent sterling section bullet paragraph germandbls registered copyright trademark acute dieresis notequal AE Oslash infinity plusminus lessequal greaterequal yen mu partialdiff summation product pi integral ordfeminine ordmasculine Omega ae oslash questiondown exclamdown logicalnot radical florin approxequal Delta guillemotleft guillemotright ellipsis nonbreakingspace Agrave Atilde Otilde OE oe endash emdash quotedblleft quotedblright quoteleft quoteright divide lozenge ydieresis Ydieresis fraction currency guilsinglleft guilsinglright fi fl daggerdbl periodcentered quotesinglbase quotedblbase perthousand Acircumflex Ecircumflex Aacute Edieresis Egrave Iacute Icircumflex Idieresis Igrave Oacute Ocircumflex apple Ograve Uacute Ucircumflex Ugrave dotlessi circumflex tilde macron breve dotaccent ring cedilla hungarumlaut ogonek caron Lslash lslash Scaron scaron Zcaron zcaron brokenbar Eth eth Yacute yacute Thorn thorn minus multiply onesuperior twosuperior threesuperior onehalf onequarter threequarters franc Gbreve gbreve Idotaccent Scedilla scedilla Cacute cacute Ccaron ccaron dcroat";

/// Glyph names from the 'post' table (format 2), by glyph id.
pub fn post_names(font: &[u8], doc: &Doc) -> Vec<String> {
    let mac: Vec<&str> = MAC.split(' ').collect();
    let Some(p) = table(font, b"post", doc) else {
        return vec![];
    };
    if u32at(p, 0) != Some(0x0002_0000) {
        return if u32at(p, 0) == Some(0x0001_0000) {
            mac.iter().map(|s| s.to_string()).collect()
        } else {
            vec![]
        };
    }
    let Some(n) = u16at(p, 32) else { return vec![] };
    let n = n as usize;
    let idx: Vec<u16> = (0..n).map(|i| u16at(p, 34 + 2 * i).unwrap_or(0)).collect();
    let mut strs = Vec::new();
    let mut q = 34 + 2 * n;
    while q < p.len() && strs.len() < 65536 {
        let l = p[q] as usize;
        let s = p
            .get(q + 1..q + 1 + l)
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_default();
        strs.push(s);
        q += 1 + l;
    }
    if q < p.len() {
        doc.cap("TrueType post strings (65536)");
    }
    idx.iter()
        .map(|&i| {
            if (i as usize) < 258 {
                mac.get(i as usize)
                    .map(|s| s.to_string())
                    .unwrap_or_default()
            } else {
                strs.get(i as usize - 258).cloned().unwrap_or_default()
            }
        })
        .collect()
}
