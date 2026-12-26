//! Pictures of dots within a drawing.
use super::{Color, From, Point};

/// Which part of a picture is shown, in shares of it: left, top, width and height. `below` where
/// heights are counted from its last row.
pub fn shown(f: From<'_>, head: usize, from: Option<(Point, Point, bool)>) -> [f64; 4] {
    const ALL: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
    let size = if f.u32(head) == Some(12) {
        f.short(head + 4)
    } else {
        f.long(head + 4)
    };
    let (Some((w, h)), Some((at, long, below))) = (size, from) else {
        return ALL;
    };
    let down = h > 0.0;
    let h = h.abs();
    if w <= 0.0 || h <= 0.0 || long.0 <= 0.0 || long.1 <= 0.0 {
        return ALL;
    }
    let top = if below && down {
        h - at.1 - long.1
    } else {
        at.1
    };
    let part = [at.0 / w, top / h, long.0 / w, long.1 / h];
    let sound = part[0] >= 0.0
        && part[1] >= 0.0
        && part[0] + part[2] <= 1.001
        && part[1] + part[3] <= 1.001;
    if sound {
        part.map(|v| (v * 1e4).round() / 1e4)
    } else {
        ALL
    }
}

/// The colour a fine pattern has from where it is read.
pub fn mixed(f: From<'_>, head: usize, points: usize, mono: Option<(Color, Color)>) -> Color {
    let usual = [200; 3];
    let Some(bits) = f.u16(head + 14) else {
        return usual;
    };
    let colors = head + f.size(head).unwrap_or(40).min(1024);
    let mut sum = [0_u64; 3];
    let mut count = 0;
    let mut add = |c: Color| {
        for (s, v) in sum.iter_mut().zip(c) {
            *s += u64::from(v);
        }
        count += 1;
    };
    let wide = usize::from(bits / 8);
    match bits {
        1 => {
            let row = |on: usize| match mono {
                Some((ink, paper)) => Some(if on == 0 { ink } else { paper }),
                None => f.color(colors + on * 4).map(|c| [c[2], c[1], c[0]]),
            };
            for b in f.0.iter().skip(points).step_by(4).take(64) {
                (0..8)
                    .filter_map(|i| row(usize::from(b >> i & 1)))
                    .for_each(&mut add);
            }
        }
        8 => {
            for b in f.0.iter().skip(points).take(4096) {
                if let Some(c) = f.color(colors + usize::from(*b) * 4) {
                    add([c[2], c[1], c[0]]);
                }
            }
        }
        24 | 32 => {
            for i in 0..4096 {
                let Some(c) = f.color(points + i * wide) else {
                    break;
                };
                add([c[2], c[1], c[0]]);
            }
        }
        _ => {}
    }
    if count == 0 {
        return usual;
    }
    sum.map(|s| (s / count) as u8)
}

/// The oldest description of a picture, written as the usual one with the same colours.
pub fn renewed(f: From<'_>) -> Option<Vec<u8>> {
    let (w, h, bits) = (f.u16(4)?, f.u16(6)?, f.u16(10)?);
    let mut out = Vec::new();
    out.extend(40u32.to_le_bytes());
    out.extend(u32::from(w).to_le_bytes());
    out.extend(u32::from(h).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(bits.to_le_bytes());
    out.extend([0; 24]);
    for c in f.0.get(12..)?.as_chunks::<3>().0 {
        out.extend([c[0], c[1], c[2], 0]);
    }
    Some(out)
}

/// How long the description of a picture is, with its colours.
pub fn about(f: From<'_>, at: usize) -> Option<usize> {
    let head = f.size(at)?;
    if head == 12 {
        let bits = f.u16(at + 10)?;
        return Some(12 + if bits <= 8 { 3 << bits } else { 0 });
    }
    let (bits, kind, used) = (f.u16(at + 14)?, f.u32(at + 16)?, f.size(at + 32)?);
    let colors = if bits <= 8 && bits > 0 {
        if used == 0 || used > 256 {
            1 << bits
        } else {
            used
        }
    } else {
        used.min(256)
    };
    Some(head.min(1024) + colors * 4 + if kind == 3 && head == 40 { 12 } else { 0 })
}
