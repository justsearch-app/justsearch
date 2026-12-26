//! The axes of a chart: what stands at them, how it is turned, and how much room it takes.
use crate::shapes::chart::scale::{Fixed, Scale};
use crate::shapes::chart::*;

/// An axis with what stands along it.
pub struct Axis<'a> {
    pub node: &'a Node,
    /// Goes from the bottom to the top.
    pub up: bool,
    /// Groups side by side, by their names; else values.
    pub names: Option<Vec<String>>,
    /// The groups have room on both sides of their middle.
    pub between: bool,
    pub turned: bool,
    pub gone: bool,
    pub scale: Scale,
    pub fixed: Fixed,
    pub range: Option<(f64, f64)>,
    pub code: String,
    pub units: f64,
    pub ink: Ink,
    pub title: Vec<(String, Ink)>,
}

impl Axis<'_> {
    pub fn shown(&self) -> bool {
        !self.gone && val(self.node, "tickLblPos") != Some("none")
    }
    /// Where a share of it lies.
    pub fn at(&self, share: f64, r: Rect) -> f64 {
        let share = if self.turned { 1.0 - share } else { share };
        if self.up {
            r.y + r.h * (1.0 - share)
        } else {
            r.x + r.w * share
        }
    }
    fn count(&self) -> f64 {
        self.names.as_ref().map_or(1, Vec::len).max(1) as f64
    }
    /// The share where the middle of a group lies.
    pub fn group(&self, i: usize) -> f64 {
        if self.between || self.count() < 2.0 {
            (i as f64 + 0.5) / self.count()
        } else {
            i as f64 / (self.count() - 1.0)
        }
    }
    /// How much of it one group has.
    pub fn slot(&self) -> f64 {
        if self.between {
            1.0 / self.count()
        } else {
            1.0 / (self.count() - 1.0).max(1.0)
        }
    }
    pub fn said(&self, v: f64) -> String {
        data::shown(v / self.units, &self.code, false)
    }
    /// Where the other axis crosses it, as a share.
    pub fn crossed(&self, by: &Self) -> f64 {
        let own = num(by.node, "crossesAt");
        let named = val(by.node, "crosses").unwrap_or("autoZero");
        if self.names.is_some() {
            return match (named, own) {
                ("max", _) => 1.0,
                (_, Some(n)) => ((n - 1.0) * self.slot()).clamp(0.0, 1.0),
                _ => 0.0,
            };
        }
        let v = match (named, own) {
            ("max", _) => return 1.0,
            ("min", _) => return 0.0,
            (_, Some(v)) => v,
            _ if self.scale.power.is_some() => return 0.0,
            _ => 0.0,
        };
        self.scale.share(v).clamp(0.0, 1.0)
    }
}

/// How the names of the groups stand below an axis.
pub struct Named {
    pub turn: f64,
    pub every: usize,
    pub lines: Vec<Vec<String>>,
    /// How far they reach away from the axis.
    pub far: f64,
}

pub fn cut(text: &str, room: f64, size: f64) -> String {
    if wide(text, size) <= room {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        if wide(&out, size) + size > room {
            break;
        }
        out.push(c);
    }
    out.trim_end().to_owned() + "…"
}

pub fn named(a: &Axis<'_>, long: f64, size: Point) -> Named {
    let names = a.names.as_deref().unwrap_or_default();
    let ink = &a.ink;
    let own = num(a.node, "tickLblSkip")
        .filter(|v| *v >= 1.0)
        .map(|v| v as usize);
    let slot = long * a.slot();
    let every = own.unwrap_or(1);
    let some = || names.iter().step_by(every);
    if a.up {
        let most = size.0 * 0.4;
        let every =
            own.unwrap_or_else(|| (ink.size * 1.1 / slot.max(0.01)).ceil().max(1.0) as usize);
        let lines: Vec<_> = names.iter().map(|n| broken(n, most, ink.size)).collect();
        let far = lines
            .iter()
            .step_by(every)
            .flatten()
            .map(|l| wide(l, ink.size));
        let far = far.fold(0.0, f64::max).min(most);
        return Named {
            turn: 0.0,
            every,
            lines,
            far,
        };
    }
    let room = slot * every as f64;
    let most = size.1 * 0.4;
    let longest = some().map(|n| wide(n, ink.size)).fold(0.0, f64::max);
    if ink.turn.is_none_or(|t| t == 0.0) {
        let lines: Vec<_> = names
            .iter()
            .map(|n| broken(n, room * 0.96, ink.size))
            .collect();
        let words = lines
            .iter()
            .step_by(every)
            .flatten()
            .map(|l| wide(l, ink.size));
        let word = words.fold(0.0, f64::max);
        let rows = lines.iter().step_by(every).map(Vec::len).max().unwrap_or(0);
        let far = rows as f64 * ink.size * LINE;
        if word <= room && far <= most {
            return Named {
                turn: 0.0,
                every,
                lines,
                far,
            };
        }
        if ink.turn.is_some() || own.is_some() {
            // Told to lie flat: as many as have room, each in one line.
            let more = if own.is_some() {
                1
            } else {
                ((longest + ink.size) / room).ceil().max(1.0) as usize
            };
            let lines = names.iter().map(|n| vec![n.clone()]).collect();
            return Named {
                turn: 0.0,
                every: every * more,
                lines,
                far: ink.size * LINE,
            };
        }
    }
    let turn = ink
        .turn
        .unwrap_or(if room >= ink.size * 1.7 { -45.0 } else { -90.0 });
    let every = own.unwrap_or_else(|| (ink.size * 1.1 / slot.max(0.01)).ceil().max(1.0) as usize);
    let (sin, cos) = turn.to_radians().sin_cos();
    let allowed = (most / sin.abs().max(0.1)).min(size.0);
    let lines: Vec<_> = names
        .iter()
        .map(|n| vec![cut(n, allowed, ink.size)])
        .collect();
    let longest = lines
        .iter()
        .step_by(every)
        .flatten()
        .map(|l| wide(l, ink.size));
    let far = longest.fold(0.0, f64::max) * sin.abs() + ink.size * cos.abs();
    Named {
        turn,
        every,
        lines,
        far,
    }
}

/// On which side of the frame its words stand: left, top, right or bottom.
pub fn side(a: &Axis<'_>, other: Option<&Axis<'_>>) -> usize {
    let turned = other.is_some_and(|o| o.turned);
    let far = match val(a.node, "tickLblPos") {
        Some("low") => turned,
        Some("high") => !turned,
        _ => other.is_some_and(|o| {
            (o.crossed(a) >= 0.999) != turned && (o.crossed(a) >= 0.999 || o.crossed(a) <= 0.001)
        }),
    };
    match (a.up, far) {
        (true, false) => 0,
        (true, true) => 2,
        (false, true) => 1,
        (false, false) => 3,
    }
}

/// How far the words of an axis reach away from the frame.
pub fn reach(a: &Axis<'_>, frame: Rect, size: Point) -> f64 {
    if a.gone {
        return 0.0;
    }
    let title: f64 = a.title.iter().map(|t| t.1.size * LINE).sum();
    let title = if title > 0.0 { title + GAP } else { 0.0 };
    if !a.shown() {
        return title;
    }
    let words = if a.names.is_some() {
        named(a, if a.up { frame.h } else { frame.w }, size).far
    } else if a.up {
        let all = a
            .scale
            .marks()
            .into_iter()
            .map(|v| wide(&a.said(v), a.ink.size));
        all.fold(0.0, f64::max)
    } else {
        a.ink.size * LINE
    };
    words + GAP * 1.5 + title
}

/// Where the lines across an axis stand, as shares of it.
pub fn lines_of(a: &Axis<'_>) -> Vec<f64> {
    if a.names.is_none() {
        return a
            .scale
            .marks()
            .into_iter()
            .map(|v| a.scale.share(v))
            .collect();
    }
    let every = num(a.node, "tickMarkSkip")
        .filter(|v| *v >= 1.0)
        .unwrap_or(1.0) as usize;
    let last = a.count() as usize + usize::from(a.between);
    (0..last)
        .step_by(every)
        .map(|i| i as f64 * a.slot())
        .collect()
}
