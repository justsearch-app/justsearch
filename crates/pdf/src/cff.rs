//! Just enough of CFF (Adobe Technical Note 5176) to read a font's built-in encoding: code to glyph name.
use std::collections::HashMap;

const STD: &str = ".notdef space exclam quotedbl numbersign dollar percent ampersand quoteright parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight nine colon semicolon less equal greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore quoteleft a b c d e f g h i j k l m n o p q r s t u v w x y z braceleft bar braceright asciitilde exclamdown cent sterling fraction yen florin section currency quotesingle quotedblleft guillemotleft guilsinglleft guilsinglright fi fl endash dagger daggerdbl periodcentered paragraph bullet quotesinglbase quotedblbase quotedblright guillemotright ellipsis perthousand questiondown grave acute circumflex tilde macron breve dotaccent dieresis ring cedilla hungarumlaut ogonek caron emdash AE ordfeminine Lslash Oslash OE ordmasculine ae dotlessi lslash oslash oe germandbls onesuperior logicalnot mu trademark Eth onehalf plusminus Thorn onequarter divide brokenbar degree thorn threequarters twosuperior registered minus eth multiply threesuperior copyright Aacute Acircumflex Adieresis Agrave Aring Atilde Ccedilla Eacute Ecircumflex Edieresis Egrave Iacute Icircumflex Idieresis Igrave Ntilde Oacute Ocircumflex Odieresis Ograve Otilde Scaron Uacute Ucircumflex Udieresis Ugrave Yacute Ydieresis Zcaron aacute acircumflex adieresis agrave aring atilde ccedilla eacute ecircumflex edieresis egrave iacute icircumflex idieresis igrave ntilde oacute ocircumflex odieresis ograve otilde scaron uacute ucircumflex udieresis ugrave yacute ydieresis zcaron";

fn u16at(d: &[u8], p: usize) -> Option<usize> {
    d.get(p..p + 2)
        .map(|b| (b[0] as usize) << 8 | b[1] as usize)
}
fn offn(d: &[u8], p: usize, n: usize) -> Option<usize> {
    d.get(p..p + n)
        .map(|b| b.iter().fold(0usize, |a, &x| a << 8 | x as usize))
}

/// An INDEX at `p`: its items and the position after it.
fn index(d: &[u8], p: usize) -> Option<(Vec<&[u8]>, usize)> {
    let count = u16at(d, p)?;
    if count == 0 {
        return Some((vec![], p + 2));
    }
    let os = *d.get(p + 2)? as usize;
    if !(1..=4).contains(&os) {
        return None;
    }
    let base = p + 3 + (count + 1) * os - 1;
    let mut items = Vec::with_capacity(count);
    let mut prev = offn(d, p + 3, os)?;
    for i in 1..=count {
        let o = offn(d, p + 3 + i * os, os)?;
        items.push(d.get(base + prev..base + o)?);
        prev = o;
    }
    Some((items, base + prev))
}

/// Top DICT operators to their (integer) operands.
fn dict(d: &[u8]) -> HashMap<u16, Vec<i64>> {
    let mut m = HashMap::new();
    let mut ops: Vec<i64> = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let b = d[i] as i64;
        match b {
            0..=21 => {
                let op = if b == 12 {
                    i += 1;
                    1200 + *d.get(i).unwrap_or(&0) as u16
                } else {
                    b as u16
                };
                m.insert(op, std::mem::take(&mut ops));
                i += 1;
            }
            28 => {
                ops.push(i16::from_be_bytes([
                    *d.get(i + 1).unwrap_or(&0),
                    *d.get(i + 2).unwrap_or(&0),
                ]) as i64);
                i += 3;
            }
            29 => {
                let v = d
                    .get(i + 1..i + 5)
                    .map(|x| i32::from_be_bytes([x[0], x[1], x[2], x[3]]))
                    .unwrap_or(0);
                ops.push(v as i64);
                i += 5;
            }
            30 => {
                i += 1;
                while i < d.len() {
                    let x = d[i];
                    i += 1;
                    if x & 0x0F == 0x0F || x >> 4 == 0x0F {
                        break;
                    }
                }
                ops.push(0);
            }
            32..=246 => {
                ops.push(b - 139);
                i += 1;
            }
            247..=250 => {
                ops.push((b - 247) * 256 + *d.get(i + 1).unwrap_or(&0) as i64 + 108);
                i += 2;
            }
            251..=254 => {
                ops.push(-(b - 251) * 256 - *d.get(i + 1).unwrap_or(&0) as i64 - 108);
                i += 2;
            }
            _ => i += 1,
        }
    }
    m
}

/// Code to glyph name from a CFF font's built-in encoding; None for standard encoding, CID fonts or damage.
pub fn encoding(d: &[u8]) -> Option<HashMap<u8, String>> {
    let hdr = *d.get(2)? as usize;
    let (_, p) = index(d, hdr)?;
    let (tops, p) = index(d, p)?;
    let (strings, _) = index(d, p)?;
    let top = dict(tops.first()?);
    if top.contains_key(&1230) {
        return None; // CID-keyed
    }
    let enc_off = top.get(&16).and_then(|v| v.first()).copied().unwrap_or(0);
    if enc_off <= 1 {
        return None;
    }
    let cs_off = top.get(&17).and_then(|v| v.first()).copied()? as usize;
    let (cs, _) = index(d, cs_off)?;
    let n = cs.len();
    let std: Vec<&str> = STD.split(' ').collect();
    let sid_name = |sid: usize| -> Option<String> {
        if sid < std.len() {
            Some(std[sid].to_string())
        } else if sid >= 391 {
            strings
                .get(sid - 391)
                .map(|s| String::from_utf8_lossy(s).to_string())
        } else {
            None
        }
    };
    // charset: glyph id to SID
    let charset_off = top.get(&15).and_then(|v| v.first()).copied().unwrap_or(0) as usize;
    let mut sids = vec![0usize; n];
    if charset_off == 0 {
        for (g, s) in sids.iter_mut().enumerate() {
            *s = g;
        }
    } else if charset_off > 2 {
        let f = *d.get(charset_off)?;
        let mut g = 1;
        let mut q = charset_off + 1;
        while g < n {
            match f {
                0 => {
                    sids[g] = u16at(d, q)?;
                    q += 2;
                    g += 1;
                }
                1 | 2 => {
                    let first = u16at(d, q)?;
                    let left = if f == 1 {
                        *d.get(q + 2)? as usize
                    } else {
                        u16at(d, q + 2)?
                    };
                    q += if f == 1 { 3 } else { 4 };
                    for k in 0..=left {
                        if g >= n {
                            break;
                        }
                        sids[g] = first + k;
                        g += 1;
                    }
                }
                _ => return None,
            }
        }
    }
    let mut m = HashMap::new();
    let p = enc_off as usize;
    let f = *d.get(p)?;
    match f & 0x7F {
        0 => {
            let nc = *d.get(p + 1)? as usize;
            for i in 0..nc {
                let c = *d.get(p + 2 + i)?;
                if let Some(name) = sids.get(i + 1).and_then(|&s| sid_name(s)) {
                    m.insert(c, name);
                }
            }
        }
        1 => {
            let nr = *d.get(p + 1)? as usize;
            let mut g = 1;
            for r in 0..nr {
                let first = *d.get(p + 2 + 2 * r)? as usize;
                let left = *d.get(p + 3 + 2 * r)? as usize;
                for k in 0..=left {
                    if first + k < 256
                        && let Some(name) = sids.get(g).and_then(|&s| sid_name(s))
                    {
                        m.insert((first + k) as u8, name);
                    }
                    g += 1;
                }
            }
        }
        _ => return None,
    }
    if f & 0x80 != 0 {
        let q = p
            + 2
            + if f & 0x7F == 0 {
                *d.get(p + 1)? as usize
            } else {
                2 * *d.get(p + 1)? as usize
            };
        let ns = *d.get(q)? as usize;
        for i in 0..ns {
            let c = *d.get(q + 1 + 3 * i)?;
            if let Some(name) = sid_name(u16at(d, q + 2 + 3 * i)?) {
                m.insert(c, name);
            }
        }
    }
    Some(m)
}
