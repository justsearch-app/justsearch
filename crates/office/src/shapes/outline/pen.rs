//! What an outline is drawn with, and the simple forms most others are made of.

/// Most numbers one outline may hold.
const MOST: usize = 60_000;
pub const FULL: f64 = 360.0;

/// One path: 0 x y starts, 1 x y goes straight, 2 with three points bends, 3 closes.
#[derive(Default, Clone, Debug, PartialEq)]
pub(crate) struct Path {
    pub d: Vec<f64>,
    pub fill: bool,
    /// How much lighter (above 0) or darker than the shape this face of it is.
    pub light: f64,
    pub line: bool,
    at: (f64, f64),
    from: (f64, f64),
}
impl Path {
    pub fn new() -> Self {
        Self {
            fill: true,
            line: true,
            ..Self::default()
        }
    }
    pub fn open() -> Self {
        Self {
            line: true,
            ..Self::default()
        }
    }
    pub fn put(&mut self, op: f64, points: &[(f64, f64)]) {
        if self.d.len() < MOST {
            self.d.push(op);
            self.d.extend(points.iter().flat_map(|p| [p.0, p.1]));
        }
        if let Some(p) = points.last() {
            self.at = *p;
        }
    }
    pub fn m(mut self, x: f64, y: f64) -> Self {
        self.put(0.0, &[(x, y)]);
        self.from = (x, y);
        self
    }
    pub fn l(mut self, x: f64, y: f64) -> Self {
        self.put(1.0, &[(x, y)]);
        self
    }
    pub fn c(mut self, a: (f64, f64), b: (f64, f64), to: (f64, f64)) -> Self {
        self.put(2.0, &[a, b, to]);
        self
    }
    pub fn q(self, a: (f64, f64), to: (f64, f64)) -> Self {
        let from = self.at;
        let near = |p: (f64, f64)| (p.0 + (a.0 - p.0) * 2.0 / 3.0, p.1 + (a.1 - p.1) * 2.0 / 3.0);
        self.c(near(from), near(to), to)
    }
    pub fn z(mut self) -> Self {
        self.put(3.0, &[]);
        self.at = self.from;
        self
    }
    /// Part of an ellipse from where the pen is, by its half axes, where it starts on it and
    /// how far it goes, in degrees as seen.
    pub fn arc(mut self, w: f64, h: f64, start: f64, sweep: f64) -> Self {
        // An angle as seen is another one along the ellipse where it is not a circle.
        let along = |deg: f64| {
            let turns = (deg / FULL).floor() * FULL;
            let a = (deg - turns).to_radians();
            let t = (w * a.sin()).atan2(h * a.cos()).to_degrees();
            turns + if t < 0.0 { t + FULL } else { t }
        };
        let sweep = sweep.clamp(-FULL, FULL);
        let a = along(start);
        let b = if sweep.abs() >= FULL {
            a + sweep
        } else {
            along(start + sweep)
        };
        let parts = ((b - a).abs() / 90.0 - 1e-9).ceil().clamp(1.0, 8.0);
        let step = ((b - a) / parts).to_radians();
        let middle = (
            self.at.0 - w * a.to_radians().cos(),
            self.at.1 - h * a.to_radians().sin(),
        );
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        for i in 0..parts as u32 {
            let t = a.to_radians() + step * f64::from(i);
            let u = t + step;
            let on = |t: f64, k: f64| {
                (
                    middle.0 + w * (t.cos() - k * t.sin()),
                    middle.1 + h * (t.sin() + k * t.cos()),
                )
            };
            self = self.c(on(t, k), on(u, -k), on(u, 0.0));
        }
        self
    }
    pub fn light(mut self, by: f64) -> Self {
        self.light = by;
        self
    }
    pub fn unlined(mut self) -> Self {
        self.line = false;
        self
    }
}

pub fn boxed(l: f64, t: f64, r: f64, b: f64) -> Path {
    Path::new().m(l, t).l(r, t).l(r, b).l(l, b).z()
}
pub fn many(points: &[(f64, f64)]) -> Path {
    let mut path = Path::new();
    for (i, &(x, y)) in points.iter().enumerate() {
        path = if i == 0 { path.m(x, y) } else { path.l(x, y) };
    }
    path.z()
}
pub fn round(l: f64, t: f64, r: f64, b: f64, corners: [f64; 4]) -> Path {
    let [lt, rt, rb, lb] = corners;
    Path::new()
        .m(l, t + lt)
        .arc(lt, lt, 180.0, 90.0)
        .l(r - rt, t)
        .arc(rt, rt, 270.0, 90.0)
        .l(r, b - rb)
        .arc(rb, rb, 0.0, 90.0)
        .l(l + lb, b)
        .arc(lb, lb, 90.0, 90.0)
        .z()
}
pub fn snipped(w: f64, h: f64, [lt, rt, rb, lb]: [f64; 4]) -> Path {
    many(&[
        (0.0, lt),
        (lt, 0.0),
        (w - rt, 0.0),
        (w, rt),
        (w, h - rb),
        (w - rb, h),
        (lb, h),
        (0.0, h - lb),
    ])
}
pub fn oval(l: f64, t: f64, w: f64, h: f64) -> Path {
    Path::new()
        .m(l, t + h / 2.0)
        .arc(w / 2.0, h / 2.0, 180.0, FULL)
        .z()
}
pub fn star(w: f64, h: f64, points: usize, inner: f64) -> Path {
    let all: Vec<_> = (0..points * 2)
        .map(|i| {
            let a = (i as f64 * 180.0 / points as f64 - 90.0).to_radians();
            let r = if i % 2 == 0 { 0.5 } else { inner };
            (w / 2.0 + w * r * a.cos(), h / 2.0 + h * r * a.sin())
        })
        .collect();
    // A star of five points stands on two of them, at the foot of its frame.
    let low = all.iter().fold(0.0, |m: f64, p| m.max(p.1)).max(1e-9);
    let (left, right) = all
        .iter()
        .fold((w, 0.0), |(l, r): (f64, f64), p| (l.min(p.0), r.max(p.0)));
    let wide = (right - left).max(1e-9);
    let fit: Vec<_> = all
        .iter()
        .map(|p| ((p.0 - left) * w / wide, p.1 * h / low))
        .collect();
    many(&fit)
}
pub fn star_even(w: f64, h: f64, points: usize) -> Path {
    let inner = 0.5 * (180.0 / points as f64).to_radians().cos();
    star(w, h, points, inner)
}
/// The same points mirrored or turned: what is said of an arrow to the right holds for all four.
pub fn turned(points: &[(f64, f64)], to: char, w: f64, h: f64) -> Vec<(f64, f64)> {
    points
        .iter()
        .map(|&(x, y)| match to {
            'l' => (w - x, y),
            'd' => (y, x),
            'u' => (y, h - x),
            _ => (x, y),
        })
        .collect()
}
pub fn mirrored(mut p: Path, w: f64) -> Path {
    points(&mut p.d, &mut |x, y| (w - x, y));
    p
}
/// The same outline walked the other way, so that it leaves a hole in the one around it.
pub fn reversed(d: &[f64]) -> Vec<f64> {
    let mut ends = Vec::new();
    let mut i = 0;
    while let Some(&op) = d.get(i) {
        let n = count(op);
        if let Some(p) = d.get(i + 1..i + 1 + n) {
            ends.push((op, p.to_vec()));
        }
        i += 1 + n;
    }
    ends.retain(|(op, _)| *op < 3.0);
    let mut out = Vec::new();
    let mut next: Option<(f64, Vec<f64>)> = None;
    for (op, p) in ends.into_iter().rev() {
        let end = p[p.len() - 2..].to_vec();
        match next.take() {
            None => {
                out.push(0.0);
                out.extend(&end);
            }
            Some((2.0, q)) => {
                out.extend([2.0, q[2], q[3], q[0], q[1], end[0], end[1]]);
            }
            Some(_) => {
                out.push(1.0);
                out.extend(&end);
            }
        }
        next = Some((op, p));
    }
    out.push(3.0);
    out
}
fn count(op: f64) -> usize {
    match op as u32 {
        0 | 1 => 2,
        2 => 6,
        _ => 0,
    }
}
/// Every point of an outline moved.
fn points(d: &mut [f64], to: &mut dyn FnMut(f64, f64) -> (f64, f64)) {
    let mut i = 0;
    while let Some(&op) = d.get(i) {
        let n = count(op);
        if let Some(all) = d.get_mut(i + 1..i + 1 + n) {
            for p in all.as_chunks_mut::<2>().0 {
                (p[0], p[1]) = to(p[0], p[1]);
            }
        }
        i += 1 + n;
    }
}
