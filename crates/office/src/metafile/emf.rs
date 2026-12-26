//! The enhanced format of Windows metafiles.
use super::play::{Font, Play, Tool, Turn, brush, pen, round, shade};
use super::{From, LETTERS, ORDERS, Point, about, mixed, shown, some, western};
use crate::Error;
use crate::hidden::plant;
use serde_json::json;
use std::time::Instant;

pub fn emf(f: From<'_>, play: &mut Play, until: Option<Instant>) -> Result<Option<()>, Error> {
    let head = (|| {
        let (l, r) = (f.long(24)?, f.long(32)?);
        let (dots, mm) = (f.long(72)?, f.long(80)?);
        let per = (
            dots.0 / mm.0.max(1.0) / 100.0,
            dots.1 / mm.1.max(1.0) / 100.0,
        );
        let mut view = [
            l.0 * per.0,
            l.1 * per.1,
            (r.0 - l.0) * per.0,
            (r.1 - l.1) * per.1,
        ];
        if view[2] <= 0.0 || view[3] <= 0.0 {
            let (l, r) = (f.long(8)?, f.long(16)?);
            view = [l.0, l.1, r.0 - l.0 + 1.0, r.1 - l.1 + 1.0];
        }
        Some((view.map(round), (per.0 * 100.0, per.1 * 100.0)))
    })();
    let Some((view, per_mm)) = head else {
        return Ok(None);
    };
    play.out.view = view;
    let mut at = 0;
    // Groups open since the one that is left out, itself included.
    let mut inner = 0;
    for turn in 0..ORDERS {
        if turn % 512 == 0 {
            crate::xml::past(until)?;
        }
        let (Some(kind), Some(size)) = (f.u32(at), f.size(at + 4)) else {
            break;
        };
        if kind == 14 || size < 8 || !play.room() {
            break;
        }
        let Some(own) = f.cut(at, size) else { break };
        // A drawing inside this one, most of it outside the frame, is what somebody cut away.
        let own = From(own);
        match group(own) {
            Some(Some((l, r))) if inner == 0 => {
                let t = play.turn();
                let (l, r) = (t.of(l), t.of(r));
                let share = |a: f64, b: f64, from: f64, long: f64| {
                    let (a, b) = (a.min(b), a.max(b));
                    (b.min(from + long) - a.max(from)).max(0.0) / (b - a).max(1.0)
                };
                let seen = share(l.0, r.0, view[0], view[2]) * share(l.1, r.1, view[1], view[3]);
                inner = usize::from(seen < 0.5 && !plant("metafile-cut-shown"));
            }
            Some(Some(_)) => inner += 1,
            Some(None) => inner = inner.saturating_sub(1),
            // One order that can't be read is left out alone.
            None if inner == 0 || !paints(kind) => {
                let _ = order(kind, own, at, play, per_mm);
            }
            None => {}
        }
        at += size;
    }
    Ok(Some(()))
}

/// Where a group of orders begins, with its corners, or ends.
pub fn group(f: From<'_>) -> Option<Option<(Point, Point)>> {
    if f.u32(0)? != 70 || f.cut(12, 4)? != b"GDIC" {
        return None;
    }
    match f.u32(16)? {
        2 => Some(Some((f.long(20)?, f.long(28)?))),
        3 => Some(None),
        _ => None,
    }
}

/// What leaves something to see; the rest changes how the next orders are read.
pub fn paints(kind: u32) -> bool {
    matches!(kind, 2..=8 | 15 | 41..=56 | 62..=64 | 70..=74 | 76..=81 | 83..=92 | 96 | 97 | 108 | 114..=118)
}

pub fn order(kind: u32, f: From<'_>, at: usize, play: &mut Play, per_mm: Point) -> Option<()> {
    match kind {
        2..=6 | 85..=89 => {
            let short = kind >= 85;
            let points = some(f, f.size(24)?, 28, short);
            let last = points.last().copied();
            let mut d = Vec::new();
            match if short { kind - 83 } else { kind } {
                2 => play.trace(&mut d, &points, true, false),
                3 => {
                    play.trace(&mut d, &points, false, false);
                    d.push(3.0);
                    play.figure(d, true, true);
                    return Some(());
                }
                4 => play.trace(&mut d, &points, false, false),
                n => {
                    if play.path.is_none() {
                        let from = play.now.at;
                        play.trace(&mut d, &[from], false, false);
                    }
                    play.trace(&mut d, &points, n == 5, true);
                    play.now.at = last?;
                }
            }
            play.figure(d, false, true);
        }
        7 | 8 | 90 | 91 => {
            let short = kind >= 90;
            let (groups, count) = (f.size(24)?.min(f.0.len() / 4), f.size(28)?);
            let counts: Vec<usize> = (0..groups).map_while(|i| f.size(32 + i * 4)).collect();
            let points = some(f, count, 32 + groups * 4, short);
            play.many(&counts, &points, matches!(kind, 8 | 91));
        }
        9 => play.now.window.1 = f.long(8)?,
        10 => play.now.window.0 = f.long(8)?,
        11 => play.now.port.1 = f.long(8)?,
        12 => play.now.port.0 = f.long(8)?,
        17 => {
            let mm = |v: f64| Some((per_mm.0 * v, -per_mm.1 * v));
            play.now.unit = match f.u32(8)? {
                2 => mm(0.1),
                3 => mm(0.01),
                4 => mm(0.254),
                5 => mm(0.0254),
                6 => mm(25.4 / 1440.0),
                7 | 8 => None,
                _ => Some((1.0, 1.0)),
            };
        }
        18 => play.now.opaque = f.u32(8)? == 2,
        19 => play.now.winding = f.u32(8)? == 2,
        20 => play.now.masks = f.u32(8)? == 9,
        22 => play.now.align = f.u32(8)?,
        24 => play.now.ink = f.color(8)?,
        25 => play.now.paper = f.color(8)?,
        27 => {
            play.now.at = f.long(8)?;
            if play.path.is_some() {
                let mut d = Vec::new();
                play.trace(&mut d, &[play.now.at], false, false);
                play.figure(d, false, false);
            }
        }
        28 => play.now.firm = play.now.clip,
        30 => {
            let d = play.rect(f.long(8)?, f.long(16)?);
            play.clip(&d, true);
        }
        31 => {
            let by = |a, b| Some(f.i32(a)? / f.i32(b).filter(|v| *v != 0.0)?);
            let by = (by(8, 12)?, by(16, 20)?);
            let e = &mut play.now.port.1;
            *e = (e.0 * by.0, e.1 * by.1);
        }
        32 => {
            let by = |a, b| Some(f.i32(a)? / f.i32(b).filter(|v| *v != 0.0)?);
            let by = (by(8, 12)?, by(16, 20)?);
            let e = &mut play.now.window.1;
            *e = (e.0 * by.0, e.1 * by.1);
        }
        33 => play.save(),
        34 => play.restore(f.i32(8)?),
        35 => play.now.world = Turn::read(f, 8)?,
        36 => {
            let own = Turn::read(f, 8);
            play.now.world = match f.u32(32)? {
                1 => Turn::NONE,
                2 => own?.then(play.now.world),
                3 => play.now.world.then(own?),
                4 => own?,
                _ => return None,
            };
        }
        37 => play.choose(f.size(8)?),
        38 => {
            let tool = pen(f.u32(12)?, f.i32(16)?, f.color(24)?);
            play.keep(f.size(8)?, tool);
        }
        39 => play.keep(f.size(8)?, brush(f.u32(12)?, f.color(16)?)),
        40 => play.keep(f.size(8)?, Tool::None),
        93 | 94 => {
            let mono = (kind == 93).then_some((play.now.ink, play.now.paper));
            let color = mixed(f, f.size(16)?, f.size(24)?, mono);
            play.keep(f.size(8)?, Tool::Brush(Some(color)));
        }
        95 => {
            let style = f.u32(28)?;
            play.keep(f.size(8)?, pen(style, f.size(32)? as f64, f.color(40)?));
        }
        82 => {
            let name: Vec<u16> = (0..32).map_while(|i| f.u16(40 + i * 2)).collect();
            let name = String::from_utf16_lossy(&name);
            let font = Font {
                name: name.split('\0').next().unwrap_or_default().into(),
                high: f.i32(12)?,
                turn: f.i32(20)? / 10.0,
                bold: f.i32(28)? >= 600.0,
                italic: f.cut(32, 1)? != [0],
                under: f.cut(33, 1)? != [0],
                struck: f.cut(34, 1)? != [0],
                signs: f.cut(35, 1)? == [2],
            };
            play.keep(f.size(8)?, Tool::Font(Box::new(font)));
        }
        42 => {
            let (l, r) = (f.long(8)?, f.long(16)?);
            play.rounded(l, r, (f64::INFINITY, f64::INFINITY));
        }
        43 => {
            let d = play.rect(f.long(8)?, f.long(16)?);
            play.figure(d, true, true);
        }
        44 => play.rounded(f.long(8)?, f.long(16)?, f.long(24)?),
        45..=47 => {
            let kind = [0, 1, 2][(kind - 45) as usize];
            play.arc(f.long(8)?, f.long(16)?, f.long(24)?, f.long(32)?, kind);
        }
        54 => {
            let to = f.long(8)?;
            let mut d = Vec::new();
            if play.path.is_none() {
                play.trace(&mut d, &[play.now.at], false, false);
            }
            play.trace(&mut d, &[to], false, true);
            play.now.at = to;
            play.figure(d, false, true);
        }
        59 => play.path = Some(Vec::new()),
        60 => play.done = play.path.take()?,
        61 => play.path.as_mut()?.push(3.0),
        62..=64 => {
            let d = std::mem::take(&mut play.done);
            play.paint(&d, kind != 64, kind != 62);
        }
        67 => {
            let d = std::mem::take(&mut play.done);
            play.clip(&d, f.u32(8)? == 1);
        }
        68 => {
            play.path = None;
            play.done.clear();
        }
        75 => {
            let (size, mode) = (f.size(8)?, f.u32(12)?);
            if size == 0 {
                play.now.clip = play.now.firm;
                return Some(());
            }
            let count = f.size(16 + 8)?.min(5000);
            let mut d = Vec::new();
            // A region is told in points of the device.
            for i in 0..count {
                let (l, r) = (f.long(48 + i * 16)?, f.long(56 + i * 16)?);
                d.extend([
                    0.0, l.0, l.1, 1.0, r.0, l.1, 1.0, r.0, r.1, 1.0, l.0, r.1, 3.0,
                ]);
            }
            play.clip(&d, mode == 1);
        }
        76 | 77 | 114 | 116 => {
            let to = f.long(24)?;
            let size = f.long(32)?;
            let to = (to, (to.0 + size.0, to.1 + size.1));
            let rop = if kind == 114 || kind == 116 {
                0x00CC_0020
            } else {
                f.u32(40)?
            };
            let (a, b) = (84, 92);
            let (head, points) = ((f.size(a)?, f.size(a + 4)?), (f.size(b)?, f.size(b + 4)?));
            if points.1 == 0 {
                play.block(to.0, to.1, rop);
            } else if rop != 0x00AA_0029 {
                let from = if kind == 76 {
                    None
                } else {
                    Some((f.long(44)?, f.long(100)?, false))
                };
                inside(f, at, head, points, to, (rop, from), play)?;
            }
        }
        80 | 81 => {
            let to = f.long(24)?;
            let (head, points) = ((f.size(48)?, f.size(52)?), (f.size(56)?, f.size(60)?));
            let (size, rop) = if kind == 81 {
                (f.long(72)?, f.u32(68)?)
            } else {
                (f.long(40)?, 0x00CC_0020)
            };
            let from = if kind == 81 {
                Some((f.long(32)?, f.long(40)?, true))
            } else {
                None
            };
            inside(
                f,
                at,
                head,
                points,
                (to, (to.0 + size.0, to.1 + size.1)),
                (rop, from),
                play,
            )?;
        }
        83 | 84 => {
            let (count, from, options) = (f.size(44)?.min(LETTERS), f.size(48)?, f.u32(52)?);
            // Numbers of shapes in a font say no letters.
            if options & 0x10 != 0 {
                return None;
            }
            let text = if kind == 84 {
                let units: Vec<u16> = (0..count).map_while(|i| f.u16(from + i * 2)).collect();
                String::from_utf16_lossy(&units)
            } else {
                let bytes = f.cut(from, count)?;
                western(bytes)
            };
            let steps = f.size(72)?;
            let each = if options & 0x2000 != 0 { 8 } else { 4 };
            let long = (steps > 0).then(|| {
                (0..count)
                    .map_while(|i| f.i32(steps + i * each))
                    .sum::<f64>()
            });
            play.words(
                &text,
                f.long(36)?,
                long,
                Some((f.long(56)?, f.long(64)?)),
                options,
            );
        }
        118 => gradient(f, play)?,
        _ => {}
    }
    Some(())
}

pub fn inside(
    f: From<'_>,
    at: usize,
    head: (usize, usize),
    points: (usize, usize),
    to: (Point, Point),
    (rop, from): (u32, Option<(Point, Point, bool)>),
    play: &mut Play,
) -> Option<()> {
    f.cut(head.0, head.1)?;
    f.cut(points.0, points.1)?;
    let len = about(f, head.0)?.min(head.1);
    play.picture(
        at + head.0..at + head.0 + len,
        at + points.0..at + points.0 + points.1,
        to,
        (rop, shown(f, head.0, from)),
    );
    Some(())
}

/// Boxes that go from one colour into another, in a few steps; triangles in their middle colour.
pub fn gradient(f: From<'_>, play: &mut Play) -> Option<()> {
    let (corners, count, mode) = (f.size(24)?, f.size(28)?, f.u32(32)?);
    let corner = |i: usize| {
        let at = 36 + i.checked_mul(16)?;
        let c = |k| Some((f.u16(at + k)? >> 8) as u8);
        (i < corners).then_some(())?;
        Some((f.long(at)?, [c(8)?, c(10)?, c(12)?]))
    };
    let from = 36 + corners.checked_mul(16)?;
    for n in 0..count.min(2000) {
        if mode == 2 {
            let i = |k: usize| f.size(from + n * 12 + k * 4);
            let all = [corner(i(0)?)?, corner(i(1)?)?, corner(i(2)?)?];
            let mut d = Vec::new();
            play.trace(&mut d, &all.map(|c| c.0), false, false);
            d.push(3.0);
            let middle =
                [0, 1, 2].map(|k| (all.iter().map(|c| u16::from(c.1[k])).sum::<u16>() / 3) as u8);
            play.push(json!({"d": d, "fill": shade(middle), "even": false, "line": null}));
            continue;
        }
        let (a, b) = (
            corner(f.size(from + n * 8)?)?,
            corner(f.size(from + n * 8 + 4)?)?,
        );
        for s in 0..16 {
            let (p, q) = (f64::from(s) / 16.0, f64::from(s + 1) / 16.0);
            let mid = [0, 1, 2].map(|k| {
                (f64::from(a.1[k]) + (f64::from(b.1[k]) - f64::from(a.1[k])) * (p + q) / 2.0) as u8
            });
            let (w, h) = (b.0.0 - a.0.0, b.0.1 - a.0.1);
            let d = if mode == 0 {
                play.rect((a.0.0 + w * p, a.0.1), (a.0.0 + w * q, b.0.1))
            } else {
                play.rect((a.0.0, a.0.1 + h * p), (b.0.0, a.0.1 + h * q))
            };
            play.push(json!({"d": d, "fill": shade(mid), "even": false, "line": null}));
        }
    }
    Some(())
}
