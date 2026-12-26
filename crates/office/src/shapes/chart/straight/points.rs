//! What stands between the axes: bars, lines, areas and dots, with their words.
use super::axis::Axis;
use crate::hidden::plant;
use crate::shapes::chart::round::slice;
use crate::shapes::chart::*;

impl Making<'_> {
    pub fn bars(
        &mut self,
        g: &Group<'_>,
        x: &Axis<'_>,
        y: &Axis<'_>,
        r: Rect,
        labels: &mut Vec<(Label, Point)>,
    ) {
        let piled = g.pile != Pile::Beside;
        let piles = if piled { piles(g) } else { Vec::new() };
        let gap = num(g.node, "gapWidth").unwrap_or(150.0).clamp(0.0, 500.0) / 100.0;
        let over = num(g.node, "overlap").unwrap_or(0.0).clamp(-100.0, 100.0) / 100.0;
        let many = if piled {
            1.0
        } else {
            g.series.len().max(1) as f64
        };
        let bar = x.slot() / (many - (many - 1.0) * over + gap);
        let floor = y.crossed(x);
        for s in g.series.iter().filter(|_| !piled) {
            self.trends(s, &counted(s), &|p| placed_at(x, y, p, r));
        }
        for (n, s) in g.series.iter().enumerate() {
            let place = if piled { 0.0 } else { n as f64 };
            for (i, v) in s.values.iter().enumerate() {
                let Some(v) = *v else { continue };
                let from =
                    x.group(i) - x.slot() / 2.0 + gap * bar / 2.0 + place * bar * (1.0 - over);
                let (low, high) = if piled { piles[n][i] } else { (f64::NAN, v) };
                let start = if low.is_nan() || low == 0.0 {
                    floor
                } else {
                    y.scale.share(low)
                };
                let (start, end) = (
                    start.clamp(0.0, 1.0),
                    y.scale.share(high).clamp(
                        0.0,
                        if plant("slides-chart-bars-cut") {
                            0.4
                        } else {
                            1.0
                        },
                    ),
                );
                let (a, b) = (x.at(from, r), x.at(from + bar, r));
                let (p, q) = (y.at(start, r), y.at(end, r));
                let (side, long) = ((a.min(b), (b - a).abs()), (p.min(q), (q - p).abs()));
                let own = if x.up {
                    Rect {
                        x: long.0,
                        y: side.0,
                        w: long.1,
                        h: side.1,
                    }
                } else {
                    Rect {
                        x: side.0,
                        y: long.0,
                        w: side.1,
                        h: long.1,
                    }
                };
                let (face, edge) = self.dressed(g, s, i);
                if long.1 > 0.0 {
                    self.rect(own, face, edge);
                }
                let Some(l) = self.label(g, s, i, v, 0.0) else {
                    continue;
                };
                let (w, h) = l.size();
                let half = if x.up {
                    w / 2.0 + GAP * 0.75
                } else {
                    h / 2.0 + GAP * 0.6
                };
                // Towards the end of the bar.
                let out = if q == p {
                    if x.up { 1.0 } else { -1.0 }
                } else {
                    (q - p).signum()
                };
                let out = if q == p && v < 0.0 { -out } else { out };
                let at = match (&*l.place, piled) {
                    ("outEnd", _) | ("", false) => q + out * half,
                    ("inEnd", _) => q - out * half,
                    ("inBase", _) => p + out * half,
                    _ => f64::midpoint(p, q),
                };
                let middle = side.0 + side.1 / 2.0;
                labels.push((l, if x.up { (at, middle) } else { (middle, at) }));
            }
        }
    }

    /// Lines through the groups, and areas below them.
    pub fn lines(
        &mut self,
        g: &Group<'_>,
        x: &Axis<'_>,
        y: &Axis<'_>,
        r: Rect,
        labels: &mut Vec<(Label, Point)>,
    ) {
        let piled = g.pile != Pile::Beside;
        let piles = if piled { piles(g) } else { Vec::new() };
        let floor = y.at(y.crossed(x), r);
        // The upper areas of a pile lie on the lower ones; side by side the first lies behind.
        for (n, s) in g.series.iter().enumerate() {
            let at = |i: usize, v: f64| {
                let (a, b) = (x.at(x.group(i), r), y.at(y.scale.share(v), r));
                if x.up { (b, a) } else { (a, b) }
            };
            let mut runs: Vec<Vec<(usize, Point)>> = vec![Vec::new()];
            for (i, v) in s.values.iter().enumerate() {
                let v = if piled { Some(piles[n][i].1) } else { *v };
                match v {
                    Some(v) => {
                        if let Some(run) = runs.last_mut() {
                            run.push((i, at(i, v)));
                        }
                    }
                    None if g.kind == Kind::Area => {
                        if let Some(run) = runs.last_mut() {
                            run.push((i, at(i, 0.0)));
                        }
                    }
                    None => runs.push(Vec::new()),
                }
            }
            if g.kind == Kind::Area {
                let (face, edge) = self.dressed(g, s, usize::MAX);
                for run in runs.iter().filter(|r| r.len() > 1) {
                    let mut d = way(&run.iter().map(|p| p.1).collect::<Vec<_>>(), false);
                    for (i, p) in run.iter().rev() {
                        let below = if piled {
                            at(*i, piles[n][*i].0)
                        } else {
                            (p.0, floor)
                        };
                        d.extend([1.0, below.0, below.1]);
                    }
                    d.push(3.0);
                    self.area(&d, face, edge);
                }
            } else {
                let line = self.along(g, s);
                let smooth = on(s.node, "smooth") == Some(true);
                for run in &runs {
                    let points: Vec<_> = run.iter().map(|p| p.1).collect();
                    if points.len() > 1 {
                        self.area(&way(&points, smooth), None, line);
                    }
                }
                self.marks(g, s, runs.iter().flatten().copied());
                self.trends(s, &counted(s), &|p| placed_at(x, y, p, r));
            }
            for (i, p) in runs.into_iter().flatten() {
                let Some(v) = s.values.get(i).copied().flatten() else {
                    continue;
                };
                if let Some(l) = self.label(g, s, i, v, 0.0) {
                    let at = if g.kind == Kind::Area {
                        let below = if piled { at(i, piles[n][i].0).1 } else { floor };
                        (p.0, f64::midpoint(p.1, below))
                    } else {
                        beside(&l, p)
                    };
                    labels.push((l, at));
                }
            }
        }
    }

    fn marks(&mut self, g: &Group<'_>, s: &Series<'_>, all: impl Iterator<Item = (usize, Point)>) {
        let usual = self.mark(g, s);
        for (i, p) in all {
            let own = point(s, i).and_then(|d| d.kid("marker"));
            let mark = match own {
                Some(n) if val(n, "symbol") == Some("none") => None,
                Some(n) => usual.clone().map(|m| Mark {
                    kind: val(n, "symbol")
                        .filter(|k| *k != "auto")
                        .map_or(m.kind, str::to_owned),
                    size: num(n, "size").unwrap_or(m.size).clamp(2.0, 72.0),
                    face: self.face(n.kid("spPr"), m.face),
                    edge: self.stroke(n.kid("spPr"), m.edge),
                }),
                None => usual.clone(),
            };
            if let Some(m) = mark {
                self.marked(&m, p);
            }
        }
    }

    pub fn dots(
        &mut self,
        g: &Group<'_>,
        x: &Axis<'_>,
        y: &Axis<'_>,
        r: Rect,
        labels: &mut Vec<(Label, Point)>,
    ) {
        let largest = g.series.iter().flat_map(|s| s.sizes.iter().flatten());
        let largest = largest.fold(0.0_f64, |a, v| a.max(v.abs())).max(1e-300);
        let by = num(g.node, "bubbleScale")
            .unwrap_or(100.0)
            .clamp(0.0, 300.0)
            / 100.0;
        for s in &g.series {
            let counted = !s.across.iter().any(Option::is_some);
            let values = |i: usize| {
                let across = if counted {
                    (i + 1) as f64
                } else {
                    (*s.across.get(i)?)?
                };
                Some((across, (*s.values.get(i)?)?))
            };
            let at = |p: Point| (x.at(x.scale.share(p.0), r), y.at(y.scale.share(p.1), r));
            let all: Vec<(usize, Point)> = (0..s.values.len())
                .filter_map(|i| Some((i, at(values(i)?))))
                .collect();
            if g.kind == Kind::Bubbles {
                for (i, p) in &all {
                    let share = s.sizes.get(*i).copied().flatten().unwrap_or(0.0).abs() / largest;
                    let size = (r.w.min(r.h) / 8.0) * by * share.sqrt();
                    let (face, edge) = self.dressed(g, s, *i);
                    self.area(&slice(*p, 0.0, size, 0.0, TAU), face, edge);
                }
            } else {
                let points: Vec<_> = all.iter().map(|p| p.1).collect();
                let smooth = on(s.node, "smooth") == Some(true);
                let line = self.along(g, s);
                if points.len() > 1 {
                    self.area(&way(&points, smooth), None, line);
                }
                self.marks(g, s, all.iter().copied());
            }
            let points: Vec<_> = (0..s.values.len()).filter_map(values).collect();
            self.trends(s, &points, &at);
            for (i, p) in all {
                let v = s.values.get(i).copied().flatten().unwrap_or(0.0);
                if let Some(l) = self.label(g, s, i, v, 0.0) {
                    let at = beside(&l, p);
                    labels.push((l, at));
                }
            }
        }
    }

    /// The lines that show where the points of a series go. `at` places a point of values.
    fn trends(&mut self, s: &Series<'_>, all: &[Point], at: &dyn Fn(Point) -> Point) {
        for node in s.node.all("trendline") {
            let usual = Stroke {
                color: self.base.color,
                width: 1.0,
                dash: 0,
            };
            let line = self.stroke(node.kid("spPr"), Some(usual));
            let way_: Vec<Point> = trend::trend(node, all).into_iter().map(at).collect();
            if way_.len() > 1 && way_.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
                self.area(&way(&way_, false), None, line);
            }
        }
    }
}

/// From where to where each value of a pile goes, for each series and group.
pub fn piles(g: &Group<'_>) -> Vec<Vec<(f64, f64)>> {
    let count = g.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let value = |s: &Series<'_>, i: usize| s.values.get(i).copied().flatten().unwrap_or(0.0);
    let mut out = vec![Vec::with_capacity(count); g.series.len()];
    for i in 0..count {
        let whole: f64 = g.series.iter().map(|s| value(s, i).abs()).sum();
        let by = if g.pile == Pile::Shares && whole > 0.0 {
            whole
        } else {
            1.0
        };
        let (mut up, mut down) = (0.0, 0.0);
        for (n, s) in g.series.iter().enumerate() {
            let v = value(s, i) / by;
            // Bars below nothing are piled downwards; lines are added up as they are.
            let from: &mut f64 = if v < 0.0 && g.kind == Kind::Bar {
                &mut down
            } else {
                &mut up
            };
            out[n].push((*from, *from + v));
            *from += v;
        }
    }
    out
}

/// The values of a series with the numbers of their groups, from 1.
fn counted(s: &Series<'_>) -> Vec<Point> {
    let all = s.values.iter().enumerate();
    all.filter_map(|(i, v)| Some(((i + 1) as f64, (*v)?)))
        .collect()
}

fn placed_at(x: &Axis<'_>, y: &Axis<'_>, p: Point, r: Rect) -> Point {
    let first = x.group(0);
    let along = x.at(first + (p.0 - 1.0) * x.slot(), r);
    let v = y.at(y.scale.share(p.1), r);
    if x.up { (v, along) } else { (along, v) }
}

/// Where the words of a point on a line stand.
fn beside(l: &Label, (x, y): Point) -> Point {
    let (w, h) = l.size();
    match &*l.place {
        "t" => (x, y - h / 2.0 - GAP),
        "b" => (x, y + h / 2.0 + GAP),
        "l" => (x - w / 2.0 - GAP * 1.5, y),
        "ctr" => (x, y),
        _ => (x + w / 2.0 + GAP * 1.5, y),
    }
}

/// A line through points, straight or bent softly.
fn way(all: &[Point], smooth: bool) -> Vec<f64> {
    let mut d = Vec::new();
    for (i, p) in all.iter().enumerate() {
        if i == 0 {
            d.extend([0.0, p.0, p.1]);
        } else if smooth {
            let a = all[i - 1];
            let before = all[i.saturating_sub(2)];
            let after = all[(i + 1).min(all.len() - 1)];
            let six = |v: f64| v / 6.0;
            d.extend([
                2.0,
                a.0 + six(p.0 - before.0),
                a.1 + six(p.1 - before.1),
                p.0 - six(after.0 - a.0),
                p.1 - six(after.1 - a.1),
                p.0,
                p.1,
            ]);
        } else {
            d.extend([1.0, p.0, p.1]);
        }
    }
    d
}
