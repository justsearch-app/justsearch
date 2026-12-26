//! Bars, lines, areas and dots between axes.
mod axis;
mod points;

use super::scale::{Fixed, Scale};
use super::*;
use crate::hidden::plant;
use axis::{Axis, cut, lines_of, named, reach, side};
use points::piles;

/// Everything that stands between axes. Gives back the frame that cuts lines off.
pub fn straight(
    making: &mut Making<'_>,
    plot: &Node,
    groups: &[Group<'_>],
    room: Rect,
    size: Point,
) -> Option<Rect> {
    let lying = groups
        .iter()
        .any(|g| g.kind == Kind::Bar && val(g.node, "barDir") == Some("bar"));
    let nodes: Vec<&Node> = plot
        .kids
        .iter()
        .filter(|k| k.name.ends_with("Ax"))
        .collect();
    let mut axes: Vec<Axis<'_>> = Vec::new();
    let mut pairs = Vec::new();
    for g in groups {
        let own: Vec<&Node> = nodes
            .iter()
            .copied()
            .filter(|n| val(n, "axId").is_some_and(|id| g.axes.contains(&id)))
            .collect();
        let flat = |n: &&Node| matches!(val(n, "axPos"), Some("b" | "t"));
        let dots = matches!(g.kind, Kind::Dots | Kind::Bubbles);
        let along = own
            .iter()
            .copied()
            .find(|n| if dots { flat(n) } else { &*n.name != "valAx" });
        let along = along.or_else(|| own.first().copied())?;
        let value = own
            .iter()
            .copied()
            .find(|n| !std::ptr::eq(*n, along) && &*n.name == "valAx")?;
        let across = val(value, "crossBetween") != Some("midCat") || g.kind == Kind::Bar;
        let put = |node: &'_ Node, up: bool| {
            axes.iter()
                .position(|a| std::ptr::eq(a.node, node))
                .ok_or((node_place(&nodes, node), up))
        };
        let (x, y) = (put(along, lying), put(value, !lying));
        let mut make = |found: Result<usize, (Option<usize>, bool)>| match found {
            Ok(i) => Some(i),
            Err((place, up)) => {
                axes.push(making.axis(nodes[place?], up, size));
                Some(axes.len() - 1)
            }
        };
        let (x, y) = (make(x)?, make(y)?);
        if !dots {
            let count = g.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
            let said = g.series.iter().find(|s| !s.groups.is_empty());
            let names = axes[x].names.get_or_insert_with(Vec::new);
            if names.len() < count || names.is_empty() {
                *names = (0..count.max(1))
                    .map(|i| {
                        said.and_then(|s| s.groups.get(i).cloned())
                            .unwrap_or_else(|| {
                                if said.is_some() {
                                    String::new()
                                } else {
                                    (i + 1).to_string()
                                }
                            })
                    })
                    .collect();
            }
            axes[x].between |= across;
        }
        for (axis, own) in [(x, true), (y, false)] {
            let a = &mut axes[axis];
            if own && !dots {
                continue;
            }
            for s in &g.series {
                let code = if own { &s.across_code } else { &s.code };
                if a.code.is_empty() {
                    a.code = code.clone();
                }
            }
            if !own && g.pile == Pile::Shares && a.code != "0%" && a.fixed.power.is_none() {
                a.code = val_code(a.node).unwrap_or("0%").to_owned();
            }
            if let Some((low, high)) = range(g, own) {
                let (l, h) = a.range.unwrap_or((low, high));
                a.range = Some((l.min(low), h.max(high)));
            }
        }
        pairs.push((x, y));
    }

    // The frame, by what the words around it need; twice, as the steps depend on its size.
    let own = placed(Some(plot), size);
    let inner = own.is_some()
        && val(plot.at(&["layout", "manualLayout"])?, "layoutTarget") == Some("inner");
    let outer = match own {
        Some((Some(x), Some(y), Some(w), Some(h))) => Rect {
            x,
            y,
            w: w.max(1.0),
            h: h.max(1.0),
        },
        _ => room,
    };
    let mut frame = if inner {
        outer
    } else {
        outer.less(20.0, 5.0, 5.0, 15.0)
    };
    for _ in 0..3 {
        for a in axes.iter_mut().filter(|a| a.names.is_none()) {
            let (low, high) = a.range.unwrap_or((0.0, 1.0));
            let most = if a.up {
                // More than ten steps are not chosen, however much room there is.
                (frame.h / (a.ink.size * 1.45)).min(10.0)
            } else {
                let far = low.abs().max(high.abs());
                (frame.w / (wide(&a.said(far), a.ink.size) + a.ink.size).max(a.ink.size * 2.0))
                    .min(10.0)
            };
            a.scale = Scale::chosen(low, high, a.fixed, most.floor());
        }
        if inner {
            break;
        }
        let mut need = [0.0_f64; 4];
        let mut leans = 0.0_f64;
        for (i, a) in axes.iter().enumerate() {
            let other = across(&pairs, i).and_then(|o| axes.get(o));
            let side = side(a, other);
            need[side] += reach(a, frame, size);
            if side == 0 && !a.gone && !a.title.is_empty() {
                // A title somebody placed stays clear of the words beside it.
                let high: f64 = a.title.iter().map(|t| t.1.size * LINE).sum();
                let from = placed(a.node.kid("title"), size).and_then(|p| p.0);
                need[0] += from.map_or(0.0, |x| (x + GAP - outer.x).clamp(0.0, high));
            }
            if !a.up
                && let Some(names) = a.names.as_ref().filter(|_| a.shown())
            {
                // A leaning name reaches out to the left below the frame.
                let how = named(a, frame.w, size);
                let first = how
                    .lines
                    .first()
                    .and_then(|l| l.first())
                    .map_or(0.0, |l| wide(l, a.ink.size));
                let lean = first * how.turn.to_radians().cos() - frame.w * a.slot() / 2.0;
                if how.turn < 0.0 && !names.is_empty() {
                    leans = lean.min(size.0 / 5.0);
                }
                // One that lies flat reaches as far to the right of its place.
                let last = names.len().saturating_sub(1) / how.every * how.every;
                if let Some(lines) = how.lines.get(last).filter(|_| how.turn == 0.0) {
                    let long = lines
                        .iter()
                        .map(|l| wide(l, a.ink.size))
                        .fold(0.0, f64::max);
                    let over = long / 2.0 - frame.w * (1.0 - a.group(last));
                    if !plant("slides-chart-last-label-cut") {
                        need[2] = need[2].max(over.min(size.0 / 5.0));
                    }
                }
            }
            // Words at the ends of an axis reach over the frame.
            if a.up && a.shown() && a.names.is_none() {
                need[1] = need[1].max(a.ink.size * 0.6);
                need[3] = need[3].max(a.ink.size * 0.6);
            }
        }
        for a in axes
            .iter()
            .filter(|a| !a.up && a.names.is_none() && a.shown())
        {
            need[2] = need[2].max(wide(&a.said(a.scale.to), a.ink.size) / 2.0);
        }
        need[0] = need[0].max(leans);
        // Dense words never take more than most of the room.
        let all = (need[0] + need[2]).max(1.0);
        let by = (outer.w * 0.75 / all).min(1.0);
        let tall = (outer.h * 0.75 / (need[1] + need[3]).max(1.0)).min(1.0);
        frame = outer.less(need[0] * by, need[1] * tall, need[2] * by, need[3] * tall);
    }

    let props = plot.kid("spPr");
    let (face, edge) = (making.face(props, None), making.stroke(props, None));
    making.rect(frame, face, edge);
    for a in axes
        .iter()
        .filter(|a| a.node.kid("majorGridlines").is_some())
    {
        let own = a.node.at(&["majorGridlines", "spPr"]);
        let line = making.stroke(own, Some(making.thin()));
        for share in lines_of(a) {
            making.cross(a, share, frame, line);
        }
    }
    let mut labels = Vec::new();
    let order = |k: Kind| match k {
        Kind::Area => 0,
        Kind::Bar => 1,
        Kind::Line => 2,
        _ => 3,
    };
    let mut sorted: Vec<_> = groups.iter().zip(&pairs).collect();
    sorted.sort_by_key(|(g, _)| order(g.kind));
    making.clipped = true;
    for (g, (x, y)) in sorted {
        let (x, y) = (&axes[*x], &axes[*y]);
        match g.kind {
            Kind::Bar => making.bars(g, x, y, frame, &mut labels),
            Kind::Dots | Kind::Bubbles => making.dots(g, x, y, frame, &mut labels),
            _ => making.lines(g, x, y, frame, &mut labels),
        }
    }
    making.clipped = false;
    for (i, a) in axes.iter().enumerate() {
        let other = across(&pairs, i).and_then(|o| axes.get(o));
        making.ruler(a, other, frame, size);
    }
    for (l, at) in labels {
        making.labelled(&l, at, size);
    }
    // Marks at the edge stand out a little.
    Some(frame.less(-6.0, -6.0, -6.0, -6.0))
}
fn node_place(all: &[&Node], node: &Node) -> Option<usize> {
    all.iter().position(|n| std::ptr::eq(*n, node))
}
fn val_code(node: &Node) -> Option<&str> {
    let own = node.kid("numFmt")?;
    let code = own.a("formatCode").filter(|c| !c.is_empty())?;
    (own.on("sourceLinked") != Some(true)).then_some(code)
}
/// The axis that crosses this one.
fn across(pairs: &[(usize, usize)], i: usize) -> Option<usize> {
    let of = |(x, y): &(usize, usize)| {
        if *x == i {
            Some(*y)
        } else {
            (*y == i).then_some(*x)
        }
    };
    pairs.iter().find_map(of)
}
/// The least and the greatest value a group shows along one of its axes.
fn range(g: &Group<'_>, along: bool) -> Option<(f64, f64)> {
    let of = |s: &Series<'_>| -> Vec<f64> {
        if along {
            if s.across.iter().any(Option::is_some) {
                s.across.iter().flatten().copied().collect()
            } else {
                vec![1.0, s.values.len() as f64]
            }
        } else {
            s.values.iter().flatten().copied().collect()
        }
    };
    let ends = |all: &mut dyn Iterator<Item = f64>| {
        all.fold(None, |a: Option<(f64, f64)>, v| {
            Some(a.map_or((v, v), |(l, h)| (l.min(v), h.max(v))))
        })
    };
    if along || g.pile == Pile::Beside {
        return ends(&mut g.series.iter().flat_map(of));
    }
    let piles = piles(g);
    let mut all = piles.iter().flatten().flat_map(|(a, b)| [*a, *b]);
    ends(&mut all)
}
impl Making<'_> {
    fn axis<'a>(&self, node: &'a Node, up: bool, size: Point) -> Axis<'a> {
        let scaling = node.kid("scaling");
        let own = |k| scaling.and_then(|s| num(s, k)).filter(|v| v.abs() < 1e15);
        let units = match node.kid("dispUnits") {
            Some(u) => num(u, "custUnit").unwrap_or(match val(u, "builtInUnit") {
                Some("hundreds") => 1e2,
                Some("thousands") => 1e3,
                Some("tenThousands") => 1e4,
                Some("hundredThousands") => 1e5,
                Some("millions") => 1e6,
                Some("tenMillions") => 1e7,
                Some("hundredMillions") => 1e8,
                Some("billions") => 1e9,
                Some("trillions") => 1e12,
                _ => 1.0,
            }),
            None => 1.0,
        };
        let mut base = self.base.clone();
        base.bold = true;
        let long = if up { size.1 } else { size.0 };
        let mut title = node
            .kid("title")
            .map_or_else(Vec::new, |t| self.title(t, &base, long * 0.7));
        if title.is_empty()
            && units > 1.0
            && node.at(&["dispUnits", "dispUnitsLbl"]).is_some()
            && let Some(name) = node.kid("dispUnits").and_then(|u| val(u, "builtInUnit"))
        {
            title.push((name[..1].to_uppercase() + &name[1..], base.clone()));
        }
        Axis {
            node,
            up,
            names: None,
            between: false,
            turned: scaling.and_then(|s| val(s, "orientation")) == Some("maxMin"),
            gone: on(node, "delete") == Some(true),
            scale: Scale {
                from: 0.0,
                to: 1.0,
                step: 0.2,
                power: None,
            },
            fixed: Fixed {
                from: own("min"),
                to: own("max"),
                step: num(node, "majorUnit"),
                power: own("logBase"),
            },
            range: None,
            code: val_code(node).unwrap_or_default().to_owned(),
            units: if units > 0.0 { units } else { 1.0 },
            ink: self.ink(Some(node), &self.base),
            title,
        }
    }
    /// A line across the frame at a share of an axis.
    fn cross(&mut self, a: &Axis<'_>, share: f64, r: Rect, line: Option<Stroke>) {
        if !(-0.001..=1.001).contains(&share) {
            return;
        }
        let v = a.at(share, r);
        if a.up {
            self.line((r.x, v), (r.x + r.w, v), line);
        } else {
            self.line((v, r.y), (v, r.y + r.h), line);
        }
    }
    /// The axis itself: its line, small marks, words and title.
    fn ruler(&mut self, a: &Axis<'_>, other: Option<&Axis<'_>>, r: Rect, size: Point) {
        if a.gone {
            return;
        }
        let place = other.map_or(0.0, |o| o.at(o.crossed(a), r));
        let place = if other.is_none() {
            if a.up { r.x } else { r.y + r.h }
        } else {
            place
        };
        let line = self.stroke(a.node.kid("spPr"), Some(self.thin()));
        if a.up {
            self.line((place, r.y), (place, r.y + r.h), line);
        } else {
            self.line((r.x, place), (r.x + r.w, place), line);
        }
        let side = side(a, other);
        // Away from the frame: to the left and up are less.
        let out = if side < 2 { -1.0 } else { 1.0 };
        let kind = val(a.node, "majorTickMark").unwrap_or("out");
        let (from, to) = match kind {
            "none" => (0.0, 0.0),
            "in" => (0.0, -GAP),
            "cross" => (GAP, -GAP),
            _ => (0.0, GAP),
        };
        if from != to && line.is_some() {
            for share in lines_of(a) {
                let v = a.at(share, r);
                let (p, q) = (place + from * out, place + to * out);
                if a.up {
                    self.line((p, v), (q, v), line);
                } else {
                    self.line((v, p), (v, q), line);
                }
            }
        }
        let edge = [r.x, r.y, r.x + r.w, r.y + r.h][side];
        let next = matches!(val(a.node, "tickLblPos"), None | Some("nextTo"));
        let base = if next { place } else { edge } + out * (GAP * 1.2);
        let mut far = 0.0;
        if a.shown() {
            far = self.along_axis(a, base, out, r, size);
        }
        if a.title.is_empty() {
            return;
        }
        let high: f64 = a.title.iter().map(|t| t.1.size * LINE).sum();
        let long = a
            .title
            .iter()
            .map(|t| wide(&t.0, t.1.size))
            .fold(0.0, f64::max);
        let reached = base + out * far;
        // Not over the words of a frame that lies further out.
        let reached = if out < 0.0 {
            reached.min(edge)
        } else {
            reached.max(edge)
        };
        let at = reached + out * (GAP / 2.0 + high / 2.0);
        let (cx, cy) = r.middle();
        let turn = a.title.first().and_then(|t| t.1.turn);
        let turn = turn.unwrap_or(if a.up { -90.0 } else { 0.0 });
        let mut at = if a.up { (at, cy) } else { (cx, at) };
        if let Some((x, y, ..)) = placed(a.node.kid("title"), size) {
            let (w, h) = if turn == 0.0 {
                (long, high)
            } else {
                (high, long)
            };
            at = (
                x.map_or(at.0, |x| x + w / 2.0 + GAP),
                y.map_or(at.1, |y| y + h / 2.0 + GAP),
            );
        }
        self.titled(&a.title, at, turn);
    }
    /// The words along an axis; gives back how far they reach.
    fn along_axis(&mut self, a: &Axis<'_>, base: f64, out: f64, r: Rect, size: Point) -> f64 {
        let anchor = if out < 0.0 { 2 } else { 0 };
        let ink = &a.ink;
        // Words that would leave the picture move into it.
        let kept = |t: &str| {
            let long = wide(t, ink.size);
            if out < 0.0 {
                base.max(long + 1.0)
            } else {
                base.min(size.0 - long - 1.0)
            }
        };
        let Some(names) = &a.names else {
            let mut far = 0.0_f64;
            for v in a.scale.marks() {
                let at = a.at(a.scale.share(v), r);
                let said = a.said(v);
                if a.up {
                    far = far.max(wide(&said, ink.size));
                    self.text(&said, (kept(&said), at), anchor, ink, 0.0);
                } else {
                    far = ink.size * LINE;
                    self.text(&said, (at, base + out * far / 2.0), 1, ink, 0.0);
                }
            }
            return far;
        };
        let how = named(a, if a.up { r.h } else { r.w }, size);
        for i in (0..names.len()).step_by(how.every) {
            let at = a.at(a.group(i), r);
            let lines = &how.lines[i];
            let high = lines.len() as f64 * ink.size * LINE;
            if a.up {
                let own = lines.iter().map(|l| kept(l));
                let base = if out < 0.0 {
                    own.fold(base, f64::max)
                } else {
                    own.fold(base, f64::min)
                };
                self.block(lines, (base, at), anchor, ink);
            } else if how.turn == 0.0 {
                self.block(lines, (at, base + out * high / 2.0), 1, ink);
            } else {
                // It ends at the axis where it rises towards it, and begins there where it falls.
                let anchor = if (how.turn < 0.0) == (out > 0.0) {
                    2
                } else {
                    0
                };
                let (sin, cos) = how.turn.to_radians().sin_cos();
                let down = out * ink.size * 0.5 * cos;
                for l in lines {
                    // As much of it as has room above the key and in the picture, from its beginning.
                    let long = wide(l.trim(), ink.size) * cos;
                    let from = if anchor == 2 { at - long } else { at };
                    let under = self.key.filter(|k| {
                        k.y > base && from < k.x + k.w && from + long + ink.size * sin.abs() > k.x
                    });
                    let left = if out > 0.0 {
                        under.map_or(size.1, |k| k.y) - base
                    } else {
                        base
                    };
                    let left = (left - ink.size * cos.abs()) / sin.abs().max(0.1);
                    let left = if plant("slides-chart-labels-past-the-edge") {
                        f64::MAX
                    } else {
                        left
                    };
                    let l = cut(l.trim(), left.max(ink.size * 3.0), ink.size);
                    self.text(&l, (at, base + down), anchor, ink, how.turn);
                }
            }
        }
        how.far
    }
}
