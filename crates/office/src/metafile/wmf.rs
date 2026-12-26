//! The old format of Windows metafiles.
use super::play::{Font, Play, Tool, brush, pen, round};
use super::{From, ORDERS, Point, about, mixed, shown, some, western};
use crate::Error;
use serde_json::{Value, json};
use std::time::Instant;

/// The old format: words of two bytes, their order turned round, and heights before widths.
pub fn wmf(
    f: From<'_>,
    base: usize,
    size: Option<(Point, Point)>,
    play: &mut Play,
    until: Option<Instant>,
) -> Result<Option<()>, Error> {
    play.now.unit = None;
    let mut window: Option<(Point, Point)> = None;
    let mut at = f.u16(2).map_or(18, |n| usize::from(n) * 2);
    for turn in 0..ORDERS {
        if turn % 512 == 0 {
            crate::xml::past(until)?;
        }
        let (Some(words), Some(kind)) = (f.size(at), f.u16(at + 4)) else {
            break;
        };
        if kind == 0 || words < 3 || words > f.0.len() || !play.room() {
            break;
        }
        let Some(own) = f.cut(at, words * 2) else {
            break;
        };
        let own = From(own);
        // The frame of the drawing is the window it begins with; later ones lie in it.
        if matches!(kind, 0x020B | 0x020C)
            && let Some((x, y)) = own.short(6).map(|(y, x)| (x, y))
        {
            let known = window.get_or_insert(play.now.window);
            if kind == 0x020B {
                play.now.window.0 = (x, y);
                if play.out.parts.is_empty() {
                    known.0 = (x, y);
                }
            } else {
                play.now.window.1 = (x, y);
                if play.out.parts.is_empty() {
                    known.1 = (x, y);
                }
            }
            play.now.port = *known;
        } else {
            let _ = old(kind, own, base + at, play);
        }
        at += words * 2;
    }
    let (l, long) = match (window, size) {
        (Some(w), _) if w.1.0 != 0.0 && w.1.1 != 0.0 && w.1 != (1.0, 1.0) => w,
        (_, Some((l, r))) => (l, (r.0 - l.0, r.1 - l.1)),
        _ => return Ok(None),
    };
    // Heights that grow upwards are turned over with the whole drawing.
    if long.0 < 0.0 || long.1 < 0.0 {
        let over =
            |v: f64, from: f64, long: f64| if long < 0.0 { round(2.0 * from - v) } else { v };
        turned_over(play, &|x| over(x, l.0, long.0), &|y| over(y, l.1, long.1));
    }
    play.out.view = [l.0, l.1, long.0.abs(), long.1.abs()].map(round);
    Ok(Some(()))
}

pub fn turned_over(play: &mut Play, x: &dyn Fn(f64) -> f64, y: &dyn Fn(f64) -> f64) {
    for part in play.out.parts.iter_mut().chain(&mut play.out.clips) {
        if let Some(d) = part.get_mut("d").and_then(Value::as_array_mut) {
            let mut i = 0;
            while let Some(op) = d.get(i).and_then(Value::as_f64) {
                let n = match op as u8 {
                    2 => 3,
                    3 => 0,
                    _ => 1,
                };
                for k in 0..n {
                    for (at, to) in [(i + 1 + k * 2, x), (i + 2 + k * 2, y)] {
                        if let Some(v) = d.get_mut(at) {
                            *v = json!(to(v.as_f64().unwrap_or(0.0)));
                        }
                    }
                }
                i += 1 + n * 2;
            }
        } else if part.get("t").is_some() {
            let of = |k: &str| part[k].as_f64().unwrap_or(0.0);
            // Letters stand upright all the same: below their top, not above it.
            let size = of("size");
            let (px, py) = (x(of("x")), y(of("y") - 0.91 * size) + 0.91 * size);
            part["x"] = json!(round(px));
            part["y"] = json!(round(py));
            part["turn"] = json!(0.0);
        } else if let Some([l, t, w, h]) = part["at"].as_array().map(Vec::as_slice).and_then(|a| {
            let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
            <[f64; 4]>::try_from(v).ok()
        }) {
            let (a, b, c, d) = (x(l), x(l + w), y(t), y(t + h));
            part["at"] = json!([a.min(b), c.min(d), w, h]);
            let over = |i: usize| part["over"][i].as_bool().unwrap_or(false);
            part["over"] = json!([over(0) != (b < a), over(1) != (d < c)]);
        }
    }
}

pub fn old(kind: u16, f: From<'_>, at: usize, play: &mut Play) -> Option<()> {
    // Two numbers of an order, the later one first.
    let back = |at| f.short(at).map(|(y, x)| (x, y));
    match kind {
        0x001E => play.save(),
        0x0127 => play.restore(f.i16(6)?),
        0x0102 => play.now.opaque = f.u16(6)? == 2,
        0x0106 => play.now.winding = f.u16(6)? == 2,
        0x012E => play.now.align = u32::from(f.u16(6)?),
        0x0209 => play.now.ink = f.color(6)?,
        0x0201 => play.now.paper = f.color(6)?,
        0x012D => play.choose(usize::from(f.u16(6)?)),
        0x01F0 => play.keep(usize::from(f.u16(6)?), Tool::None),
        0x02FA => play.keep_next(pen(u32::from(f.u16(6)?), f.i16(8)?, f.color(12)?)),
        0x02FC => play.keep_next(brush(u32::from(f.u16(6)?), f.color(8)?)),
        0x0142 => {
            let color = mixed(f, 10, 10 + about(f, 10)?, None);
            play.keep_next(Tool::Brush(Some(color)));
        }
        0x01F9 => play.keep_next(Tool::Brush(Some([200; 3]))),
        0x00F7 | 0x06FF => play.keep_next(Tool::Pen(play.now.pen)),
        0x02FB => {
            let name = f.0.get(24..)?;
            let name = name.split(|b| *b == 0).next().unwrap_or_default();
            let on = |k: usize| f.0.get(k).is_some_and(|v| *v != 0);
            play.keep_next(Tool::Font(Box::new(Font {
                name: western(name),
                high: f.i16(6)?,
                turn: f.i16(10)? / 10.0,
                bold: f.i16(14)? >= 600.0,
                italic: on(16),
                under: on(17),
                struck: on(18),
                signs: f.0.get(19) == Some(&2),
            })));
        }
        0x0214 => play.now.at = back(6)?,
        0x0213 => {
            let to = back(6)?;
            let mut d = Vec::new();
            play.trace(&mut d, &[play.now.at, to], false, false);
            play.now.at = to;
            play.figure(d, false, true);
        }
        0x0324 | 0x0325 => {
            let points = some(f, usize::from(f.u16(6)?), 8, true);
            play.many(&[points.len()], &points, kind == 0x0324);
        }
        0x0538 => {
            let groups = usize::from(f.u16(6)?);
            let counts: Vec<usize> = (0..groups)
                .map_while(|i| f.u16(8 + i * 2))
                .map(usize::from)
                .collect();
            let points = some(f, counts.iter().sum(), 8 + groups * 2, true);
            play.many(&counts, &points, true);
        }
        0x041B => {
            let d = play.rect(back(10)?, back(6)?);
            play.figure(d, true, true);
        }
        0x0418 => play.rounded(back(10)?, back(6)?, (f64::INFINITY, f64::INFINITY)),
        0x061C => play.rounded(back(14)?, back(10)?, back(6)?),
        0x0817 | 0x0830 | 0x081A => {
            let kind = match kind {
                0x0817 => 0,
                0x0830 => 1,
                _ => 2,
            };
            play.arc(back(18)?, back(14)?, back(10)?, back(6)?, kind);
        }
        0x0416 => {
            let d = play.rect(back(10)?, back(6)?);
            play.clip(&d, true);
        }
        0x012C => play.now.clip = play.now.firm,
        0x061D => {
            let (rop, size, to) = (f.u32(6)?, back(10)?, back(14)?);
            play.block(to, (to.0 + size.0, to.1 + size.1), rop);
        }
        0x0521 => {
            let n = usize::from(f.u16(6)?);
            let text = f.cut(8, n)?;
            let text = western(text);
            play.words(&text, back(8 + n.next_multiple_of(2))?, None, None, 0);
        }
        0x0A32 => {
            let (n, options) = (usize::from(f.u16(10)?), u32::from(f.u16(12)?));
            let shown = options & 6 != 0;
            let box_ = shown.then(|| Some((f.short(14)?, f.short(18)?))).flatten();
            let from = if shown { 22 } else { 14 };
            let text = f.cut(from, n)?;
            let text = western(text);
            let steps = from + n.next_multiple_of(2);
            let all: Vec<f64> = (0..n).map_while(|i| f.i16(steps + i * 2)).collect();
            let long = (all.len() == n && n > 0).then(|| all.iter().sum());
            play.words(&text, back(6)?, long, box_, options);
        }
        0x0B41 | 0x0F43 | 0x0940 => {
            let new = kind == 0x0F43;
            let skip = if new { 2 } else { 0 };
            let (size, to, head) = if kind == 0x0940 {
                (back(14)?, back(18)?, 22)
            } else {
                (back(18 + skip)?, back(22 + skip)?, 26 + skip)
            };
            // The part of it that is shown: where it begins, and how large it is.
            let from = if kind == 0x0940 {
                None
            } else {
                Some((back(14 + skip)?, back(10 + skip)?, new))
            };
            let len = about(f, head)?;
            let end = f.0.len();
            f.cut(head, len)?;
            let to = (to, (to.0 + size.0, to.1 + size.1));
            play.picture(
                at + head..at + head + len,
                at + head + len..at + end,
                to,
                (f.u32(6)?, shown(f, head, from)),
            );
        }
        _ => {}
    }
    Some(())
}
