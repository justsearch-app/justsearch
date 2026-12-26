//! Slices and rings.
use super::*;

/// The outline between two circles from one angle to the next, clockwise from the top.
pub fn slice(c: Point, inner: f64, outer: f64, from: f64, to: f64) -> Vec<f64> {
    let at = |r: f64, a: f64| (c.0 + r * a.sin(), c.1 - r * a.cos());
    let whole = to - from >= TAU - 1e-9;
    let mut d = Vec::new();
    let mut bow = |r: f64, a: f64, b: f64, begins: bool| {
        let (x, y) = at(r, a);
        d.extend([if begins { 0.0 } else { 1.0 }, x, y]);
        let n = ((b - a).abs() / (PI / 4.0)).ceil().clamp(1.0, 16.0);
        let one = (b - a) / n;
        let k = 4.0 / 3.0 * (one / 4.0).tan() * r;
        for i in 0..n as u32 {
            let (p, q) = (a + one * f64::from(i), a + one * f64::from(i + 1));
            let ((x0, y0), (x1, y1)) = (at(r, p), at(r, q));
            d.extend([
                2.0,
                x0 + k * p.cos(),
                y0 + k * p.sin(),
                x1 - k * q.cos(),
                y1 - k * q.sin(),
                x1,
                y1,
            ]);
        }
    };
    bow(outer, from, to, true);
    if inner > 0.0 {
        bow(inner, to, from, whole);
    }
    if inner <= 0.0 && !whole {
        d.extend([1.0, c.0, c.1]);
    }
    d.push(3.0);
    d
}

pub fn round(making: &mut Making<'_>, plot: &Node, groups: &[Group<'_>], room: Rect, size: Point) {
    let own = placed(Some(plot), size);
    let mut area = room;
    if let Some((Some(x), Some(y), Some(w), Some(h))) = own {
        area = Rect {
            x,
            y,
            w: w.max(1.0),
            h: h.max(1.0),
        };
    }
    let mut labels = Vec::new();
    for g in groups {
        let rings = g.series.len().max(1) as f64;
        let hole = match g.kind {
            Kind::Ring => num(g.node, "holeSize").unwrap_or(50.0).clamp(1.0, 90.0) / 100.0,
            _ => 0.0,
        };
        let c = area.middle();
        let mut r = area.w.min(area.h) / 2.0;
        let first = num(g.node, "firstSliceAng").unwrap_or(0.0).to_radians();
        // Only said for a chart of an OpenDocument file: its slices can follow each other to the left.
        let way = if on(g.node, "leftwards") == Some(true) {
            -TAU
        } else {
            TAU
        };
        let sums: Vec<f64> = g
            .series
            .iter()
            .map(|s| s.values.iter().flatten().map(|v| v.abs()).sum())
            .collect();
        if g.kind == Kind::Pie && own.is_none() {
            // Words outside need room around it.
            let s = g.series.first();
            let out = s.into_iter().flat_map(|s| {
                let sum = sums[0].max(1e-300);
                let all = s.values.iter().enumerate();
                all.filter_map(move |(i, v)| Some((i, (*v)?.abs(), sum)))
                    .filter_map(|(i, v, sum)| {
                        let l = making.label(g, s, i, v, v / sum)?;
                        let inside = fits(&l, v / sum, r);
                        (l.place == "outEnd" || !inside && matches!(&*l.place, "" | "bestFit"))
                            .then(|| l.size())
                    })
                    .collect::<Vec<_>>()
            });
            let most = out.fold((0.0, 0.0), |a: Point, b| (a.0.max(b.0), a.1.max(b.1)));
            if most.1 > 0.0 {
                let wide = area.w / 2.0 - most.0 - GAP;
                r = wide.min(area.h / 2.0 - most.1 - GAP).max(r * 0.5);
            }
        }
        for (n, s) in g.series.iter().enumerate() {
            let sum = sums[n];
            if sum <= 0.0 {
                continue;
            }
            let far = num(s.node, "explosion").unwrap_or(0.0);
            let wide = r * (1.0 - hole) / rings;
            let inner = if hole > 0.0 {
                r * hole + wide * n as f64
            } else {
                0.0
            };
            let outer = if hole > 0.0 { inner + wide } else { r };
            let mut from = first;
            for (i, v) in s.values.iter().enumerate() {
                let v = v.unwrap_or(0.0).abs();
                let share = v / sum;
                let to = from + share * way;
                let middle = f64::midpoint(from, to);
                let own = point(s, i).and_then(|p| num(p, "explosion")).unwrap_or(far);
                let away =
                    own.clamp(0.0, 400.0) / 100.0 * r / (1.0 + own.clamp(0.0, 400.0) / 100.0);
                let near = outer - if hole > 0.0 { 0.0 } else { away };
                let c = (c.0 + away * middle.sin(), c.1 - away * middle.cos());
                if share > 0.0 {
                    let (face, edge) = making.dressed(g, s, i);
                    making.area(
                        &slice(c, inner, near, from.min(to), from.max(to)),
                        face,
                        edge,
                    );
                    if let Some(l) = making.label(g, s, i, v, share) {
                        let (w, h) = l.size();
                        let (sin, cos) = middle.sin_cos();
                        // How far the frame of the words reaches towards the middle.
                        let reach = (w / 2.0 * sin.abs()).hypot(h / 2.0 * cos.abs()) + GAP;
                        let at = match &*l.place {
                            _ if hole > 0.0 => f64::midpoint(inner, near),
                            "ctr" => near * 0.55,
                            "inEnd" => near - reach,
                            "" | "bestFit" if inside(&l, share, near, reach, (sin, cos), size) => {
                                (near - reach).max(near * 0.55)
                            }
                            _ => near + reach,
                        };
                        labels.push((l, (c.0 + at * sin, c.1 - at * cos)));
                    }
                }
                from = to;
            }
        }
    }
    for (l, at) in labels {
        making.labelled(&l, at, size);
    }
}
/// The program put the words into their slice, not beside it. Where somebody moved them since, that
/// is told by where they came to lie.
fn inside(l: &Label, share: f64, r: f64, reach: f64, (sin, cos): Point, size: Point) -> bool {
    let (x, y) = (l.moved.0 * size.0, l.moved.1 * size.1);
    if x.hypot(y) < r * 0.1 {
        return fits(l, share, r);
    }
    let away = |from: f64| (x + (from - r * 0.6) * sin).hypot(y - (from - r * 0.6) * cos);
    away(r - reach) <= away(r + reach)
}
/// The words have room in their slice.
fn fits(l: &Label, share: f64, r: f64) -> bool {
    let (w, h) = l.size();
    let bow = share * TAU * r * 0.62;
    w < r * 0.75 && (bow > w.max(h) || bow > h * 1.3 && w < r * 0.45)
}
