//! A chart as it looks, from the values saved with it: its bars, lines, slices and dots with
//! title, axes, key and labels (ECMA-376 Part 1, 21.2). It leaves here as a drawing of lines,
//! areas and words in points. Where the file leaves a place to the program, one is worked out.
mod data;
mod keys;
pub(super) mod open;
mod round;
mod scale;
mod straight;
mod trend;

use super::paint::{Color, Fill, Look, dash, told};
use super::tree::Node;
use super::words::{font_name, rounded};
use crate::hidden::plant;
use data::{Group, Kind, Pile, Series, num, on, val};
use scale::{broken, wide};
use serde_json::{Value, json};
use std::f64::consts::{PI, TAU};

/// Lines of a text take this much of its size, and letters stand this far below their middle.
const LINE: f64 = 1.2;
const DROP: f64 = 0.36;
/// Between an axis and its words, and around the whole.
const GAP: f64 = 4.0;
/// Points of a series that have a look or words of their own.
const OWN: usize = 4000;

type Point = (f64, f64);

#[derive(Clone)]
struct Ink {
    size: f64,
    color: Color,
    bold: bool,
    italic: bool,
    font: String,
    turn: Option<f64>,
}
#[derive(Clone, Copy)]
struct Stroke {
    color: Color,
    width: f64,
    dash: u8,
}
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
impl Rect {
    fn less(self, l: f64, t: f64, r: f64, b: f64) -> Self {
        Self {
            x: self.x + l,
            y: self.y + t,
            w: (self.w - l - r).max(1.0),
            h: (self.h - t - b).max(1.0),
        }
    }
    fn middle(self) -> Point {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

struct Making<'a> {
    look: &'a Look<'a>,
    size: Point,
    base: Ink,
    parts: Vec<Value>,
    letters: &'a mut usize,
    clipped: bool,
    /// Where the key stands: words that lean towards it end before it.
    key: Option<Rect>,
    weight: usize,
}

struct Label {
    lines: Vec<String>,
    ink: Ink,
    place: String,
    moved: Point,
    face: Option<Color>,
    edge: Option<Stroke>,
}
impl Label {
    fn size(&self) -> Point {
        let w = self.lines.iter().map(|l| wide(l, self.ink.size));
        let h = self.lines.len() as f64 * self.ink.size * LINE;
        (w.fold(0.0, f64::max), h)
    }
}

/// The colour in the middle of a change from one into another.
fn even(stops: &[(f64, Color)]) -> Option<Color> {
    let (a, b) = (stops.first()?.1, stops.last()?.1);
    Some([0, 1, 2, 3].map(|i| f64::midpoint(a[i], b[i])))
}

impl Making<'_> {
    /// What an area is filled with: its own colour, none, or the usual one.
    fn face(&self, props: Option<&Node>, usual: Option<Color>) -> Option<Color> {
        match props.and_then(|p| self.look.fill(p, None)) {
            Some(Fill::Color(c)) => Some(c),
            Some(Fill::Blend(stops, ..)) => even(&stops),
            Some(Fill::None) => None,
            _ => usual,
        }
    }
    fn stroke(&self, props: Option<&Node>, usual: Option<Stroke>) -> Option<Stroke> {
        let Some(ln) = props.and_then(|p| p.kid("ln")) else {
            return usual;
        };
        let color = self.face(Some(ln), usual.map(|u| u.color))?;
        let width = ln.pt("w").or(usual.map(|u| u.width));
        Some(Stroke {
            color,
            width: width.unwrap_or(0.75).clamp(0.0, 100.0),
            dash: val(ln, "prstDash").map_or(0, dash),
        })
    }
    /// The type of a text: what stands around it, then what it says itself.
    fn ink(&self, holder: Option<&Node>, base: &Ink) -> Ink {
        let body = holder.and_then(|h| h.kid("txPr").or_else(|| h.at(&["tx", "rich"])));
        let mut ink = base.clone();
        ink.turn = None;
        let Some(body) = body else { return ink };
        if let Some(about) = body.kid("bodyPr") {
            ink.turn = match about.a("vert") {
                Some("vert270") => Some(-90.0),
                Some("vert") => Some(90.0),
                // A thousand degrees leave it to the program.
                _ => about
                    .n("rot")
                    .map(|v| v / 60_000.0)
                    .filter(|v| v.abs() <= 90.0),
            };
        }
        if let Some(p) = body.kid("p") {
            self.own(&mut ink, p);
        }
        ink
    }
    fn own(&self, ink: &mut Ink, p: &Node) {
        // The type of most of its letters.
        let runs = p.kids.iter().filter(|k| matches!(&*k.name, "r" | "fld"));
        let run = runs.max_by_key(|r| super::words::letters(r).trim().chars().count());
        for props in [p.at(&["pPr", "defRPr"]), run.and_then(|r| r.kid("rPr"))]
            .into_iter()
            .flatten()
        {
            if let Some(v) = props.n("sz") {
                ink.size = (v / 100.0).clamp(1.0, 400.0);
            }
            ink.bold = props.on("b").unwrap_or(ink.bold);
            ink.italic = props.on("i").unwrap_or(ink.italic);
            if let Some(c) = self.face(Some(props), None) {
                ink.color = c;
            }
            if let Some(name) = props.kid("latin").and_then(|l| l.a("typeface")) {
                ink.font = font_name(self.look.theme.font(name));
            }
        }
    }
    /// The colour the program gives the series or the slice of this number.
    fn usual(&self, n: usize) -> Color {
        const GREY: Color = [0.5, 0.5, 0.5, 1.0];
        let c = self.look.scheme(&format!("accent{}", n % 6 + 1));
        let c = c.unwrap_or(GREY);
        // Each further round is darker, then lighter.
        let by = [0.0, -0.4, 0.4, -0.2, 0.6, -0.6][n / 6 % 6];
        let part = |v: f64| {
            if by < 0.0 {
                v * (1.0 + by)
            } else {
                v + (1.0 - v) * by
            }
        };
        [part(c[0]), part(c[1]), part(c[2]), c[3]]
    }
    fn thin(&self) -> Stroke {
        let c = self.base.color;
        let grey = |v: f64| v + (0.5 - v) * 0.95;
        Stroke {
            color: [grey(c[0]), grey(c[1]), grey(c[2]), 1.0],
            width: 0.75,
            dash: 0,
        }
    }

    fn area(&mut self, d: &[f64], face: Option<Color>, line: Option<Stroke>) {
        if d.is_empty() || face.is_none() && line.is_none() || !d.iter().all(|v| v.is_finite()) {
            return;
        }
        self.weight += d.len() + 16;
        self.parts.push(json!({
            "d": d.iter().map(|v| rounded(v.clamp(-1e5, 1e5))).collect::<Vec<_>>(),
            "fill": face.map(told),
            "even": false,
            "line": line.map(|l| json!({"color": told(l.color), "width": rounded(l.width), "dash": l.dash})),
            "clip": self.clipped.then_some(0),
        }));
    }
    fn line(&mut self, a: Point, b: Point, line: Option<Stroke>) {
        self.area(&[0.0, a.0, a.1, 1.0, b.0, b.1], None, line);
    }
    fn rect(&mut self, r: Rect, face: Option<Color>, line: Option<Stroke>) {
        let (x, y, x2, y2) = (r.x, r.y, r.x + r.w, r.y + r.h);
        let d = [0.0, x, y, 1.0, x2, y, 1.0, x2, y2, 1.0, x, y2, 3.0];
        self.area(&d, face, line);
    }
    /// One line of text with its middle at this height; 0 begins there, 1 is centred, 2 ends there.
    fn text(&mut self, text: &str, (x, y): Point, anchor: u8, ink: &Ink, turn: f64) {
        let text: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(500.min(*self.letters))
            .collect();
        *self.letters -= text.chars().count();
        if text.trim().is_empty() || !x.is_finite() || !y.is_finite() {
            return;
        }
        let (sin, cos) = turn.to_radians().sin_cos();
        let down = DROP * ink.size;
        self.weight += 16;
        self.parts.push(json!({
            "t": text.trim(),
            "x": rounded((x - sin * down).clamp(-1e5, 1e5)),
            "y": rounded((y + cos * down).clamp(-1e5, 1e5)),
            "size": rounded(ink.size),
            "long": 0.0,
            "anchor": anchor,
            "turn": rounded(turn),
            "color": told(ink.color),
            "font": ink.font,
            "bold": ink.bold,
            "italic": ink.italic,
            "under": false,
            "struck": false,
            "clip": null,
        }));
    }
    /// Lines below each other around a middle.
    fn block(&mut self, lines: &[String], (x, y): Point, anchor: u8, ink: &Ink) {
        let high = ink.size * LINE;
        let top = y - (lines.len() as f64 - 1.0) / 2.0 * high;
        for (i, l) in lines.iter().enumerate() {
            self.text(l, (x, top + i as f64 * high), anchor, ink, 0.0);
        }
    }

    /// The lines of a title, each in its own type.
    fn title(&self, node: &Node, base: &Ink, room: f64) -> Vec<(String, Ink)> {
        let near = self.ink(Some(node), base);
        let mut all = Vec::new();
        if let Some(rich) = node.at(&["tx", "rich"]) {
            for p in rich.all("p") {
                let mut ink = Ink {
                    turn: near.turn,
                    ..base.clone()
                };
                if let Some(first) = rich.at(&["lstStyle", "lvl1pPr"]) {
                    self.own(&mut ink, first);
                }
                self.own(&mut ink, p);
                for l in data::paragraph(p) {
                    all.extend(
                        broken(&l, room, ink.size)
                            .into_iter()
                            .map(|l| (l, ink.clone())),
                    );
                }
            }
        } else if let Some(tx) = node.kid("tx") {
            for l in data::lines(tx) {
                all.extend(
                    broken(&l, room, near.size)
                        .into_iter()
                        .map(|l| (l, near.clone())),
                );
            }
        }
        all.truncate(12);
        all
    }
    /// The lines of a title below each other from the top on, or beside each other when turned.
    fn titled(&mut self, lines: &[(String, Ink)], (x, y): Point, turn: f64) {
        let high: f64 = lines.iter().map(|l| l.1.size * LINE).sum();
        let (sin, cos) = turn.to_radians().sin_cos();
        let mut at = -high / 2.0;
        for (l, ink) in lines {
            let own = ink.size * LINE;
            at += own / 2.0;
            self.text(l, (x - sin * at, y + cos * at), 1, ink, turn);
            at += own / 2.0;
        }
    }
}

/// Left, top, width and height, as far as they are said.
type Given = (Option<f64>, Option<f64>, Option<f64>, Option<f64>);
/// A place the file says itself, in shares of the whole.
fn placed(node: Option<&Node>, size: Point) -> Option<Given> {
    let own = node?.at(&["layout", "manualLayout"])?;
    let edge = |k| val(own, k) == Some("edge");
    let part = |k, long: f64| num(own, k).map(|v| v.clamp(-2.0, 3.0) * long);
    let (x, y) = (part("x", size.0), part("y", size.1));
    let far = |k, mode, long, from: Option<f64>| {
        part(k, long).map(|v| {
            if edge(mode) {
                v - from.unwrap_or(0.0)
            } else {
                v
            }
        })
    };
    Some((
        x,
        y,
        far("w", "wMode", size.0, x),
        far("h", "hMode", size.1, y),
    ))
}

/// The drawing of a chart in a frame of this size, and how much there is to paint. None where a
/// kind is not known here, or no values were saved.
pub(super) fn chart(
    tree: &Node,
    look: &Look<'_>,
    size: Point,
    letters: &mut usize,
) -> Option<(Value, usize)> {
    let node = tree.kid("chart")?;
    let plot = node.kid("plotArea")?;
    let groups = data::groups(plot, on(tree, "date1904") == Some(true))?;
    let mut making = Making {
        look,
        size,
        base: Ink {
            size: 10.0,
            color: look.scheme("tx1").unwrap_or([0.0, 0.0, 0.0, 1.0]),
            bold: false,
            italic: false,
            font: font_name(look.theme.font("+mn-lt")),
            turn: None,
        },
        parts: Vec::new(),
        letters,
        clipped: false,
        key: None,
        weight: 0,
    };
    making.base = making.ink(Some(tree), &making.base);
    let whole = Rect {
        x: 0.0,
        y: 0.0,
        w: size.0,
        h: size.1,
    };
    let mut room = whole.less(GAP * 1.5, GAP * 1.5, GAP * 1.5, GAP * 1.5);
    heading(&mut making, tree, node, &groups, &mut room, size);
    let legend = node
        .kid("legend")
        .map(|l| keys::keys(&making, l, &groups, room, size));
    if let Some(l) = &legend {
        room = l.left;
        making.key = l
            .frame()
            .filter(|_| !plant("slides-chart-labels-under-the-legend"));
    }
    let mut cut = whole;
    if groups
        .iter()
        .all(|g| matches!(g.kind, Kind::Pie | Kind::Ring))
    {
        round::round(&mut making, plot, &groups, room, size);
    } else {
        cut = straight::straight(&mut making, plot, &groups, room, size)?;
    }
    if let Some(l) = legend {
        l.draw(&mut making);
    }
    let (x, y, x2, y2) = (cut.x, cut.y, cut.x + cut.w, cut.y + cut.h);
    let cut = [0.0, x, y, 1.0, x2, y, 1.0, x2, y2, 1.0, x, y2, 3.0].map(rounded);
    let weight = making.weight;
    Some((
        json!({
            "view": [0.0, 0.0, rounded(size.0), rounded(size.1)],
            "parts": making.parts,
            "clips": [{"d": cut, "within": null}],
        }),
        weight,
    ))
}

/// The title of the whole; one series alone may lend its name.
fn heading(
    making: &mut Making<'_>,
    tree: &Node,
    node: &Node,
    groups: &[Group<'_>],
    room: &mut Rect,
    size: Point,
) {
    let own = node.kid("title");
    let lent = on(node, "autoTitleDeleted") == Some(false) || own.is_some();
    let given = tree
        .at(&["txPr", "p", "pPr", "defRPr"])
        .is_some_and(|p| p.a("sz").is_some());
    let mut base = making.base.clone();
    base.size = if given { base.size * 1.2 } else { 18.0 };
    base.bold = true;
    let mut lines = own.map_or_else(Vec::new, |t| making.title(t, &base, size.0 * 0.8));
    let mut series = groups.iter().flat_map(|g| &g.series);
    if lines.is_empty()
        && lent
        && let (Some(one), None) = (series.next(), series.next())
    {
        let ink = own.map_or(base.clone(), |t| making.ink(Some(t), &base));
        let all = broken(&one.name, size.0 * 0.8, ink.size);
        lines = all.into_iter().map(|l| (l, ink.clone())).collect();
    }
    if lines.is_empty() {
        return;
    }
    let high: f64 = lines.iter().map(|l| l.1.size * LINE).sum();
    let long = lines
        .iter()
        .map(|l| wide(&l.0, l.1.size))
        .fold(0.0, f64::max);
    let mut at = (size.0 / 2.0, room.y + high / 2.0);
    if let Some((x, y, ..)) = placed(own, size) {
        // Its left upper corner, with a little air inside.
        at.0 = x.map_or(at.0, |x| x + long / 2.0 + GAP);
        at.1 = y.map_or(at.1, |y| y + high / 2.0 + GAP);
    }
    making.titled(&lines, at, 0.0);
    if own.and_then(|t| on(t, "overlay")) != Some(true) {
        *room = room.less(0.0, high + GAP * 1.5, 0.0, 0.0);
    }
}

// ---- what a series is drawn with

#[derive(Clone)]
struct Mark {
    kind: String,
    size: f64,
    face: Option<Color>,
    edge: Option<Stroke>,
}
/// Each point has a colour of its own.
fn by_point(g: &Group<'_>) -> bool {
    let varied = on(g.node, "varyColors");
    match g.kind {
        Kind::Pie | Kind::Ring => varied != Some(false),
        Kind::Bar => varied == Some(true) && g.series.len() == 1,
        _ => false,
    }
}
fn point<'a>(s: &Series<'a>, i: usize) -> Option<&'a Node> {
    s.node
        .all("dPt")
        .take(OWN)
        .find(|p| num(p, "idx") == Some(i as f64))
}
impl Making<'_> {
    /// Area and edge of a bar, a slice or an area; of the whole series for a number beyond it.
    fn dressed(&self, g: &Group<'_>, s: &Series<'_>, i: usize) -> (Option<Color>, Option<Stroke>) {
        let usual = self.usual(if by_point(g) && i < usize::MAX {
            i
        } else {
            s.index
        });
        let series = s.node.kid("spPr");
        let own = point(s, i).and_then(|p| p.kid("spPr"));
        let varied = by_point(g) && own.is_none();
        let face = self.face(
            series.filter(|_| !varied || s.node.kid("dPt").is_none()),
            Some(usual),
        );
        let face = match own {
            Some(_) => self.face(own, face),
            None => face,
        };
        let edge = self.stroke(series, None);
        (face, self.stroke(own, edge))
    }
    /// The line through the points of a series.
    fn along(&self, g: &Group<'_>, s: &Series<'_>) -> Option<Stroke> {
        if g.kind == Kind::Dots && val(g.node, "scatterStyle") == Some("marker") {
            return None;
        }
        let usual = Stroke {
            color: self.usual(s.index),
            width: 2.25,
            dash: 0,
        };
        self.stroke(s.node.kid("spPr"), Some(usual))
    }
    fn mark(&self, g: &Group<'_>, s: &Series<'_>) -> Option<Mark> {
        const KINDS: [&str; 8] = [
            "diamond", "square", "triangle", "x", "star", "circle", "plus", "dash",
        ];
        let node = s.node.kid("marker");
        let kind = node.and_then(|n| val(n, "symbol"));
        let kind = match kind {
            Some("none") => return None,
            Some(k) if k != "auto" && k != "picture" => k,
            None if node.is_none()
                && g.kind == Kind::Line
                && on(g.node, "marker") != Some(true) =>
            {
                return None;
            }
            _ => KINDS[s.index % 8],
        };
        let own = node.and_then(|n| n.kid("spPr"));
        let color = self.along(g, s).map_or(self.usual(s.index), |l| l.color);
        let open = matches!(kind, "x" | "star" | "plus");
        let edge = open.then_some(Stroke {
            color,
            width: 0.75,
            dash: 0,
        });
        Some(Mark {
            kind: kind.to_owned(),
            size: node
                .and_then(|n| num(n, "size"))
                .unwrap_or(5.0)
                .clamp(2.0, 72.0),
            face: self.face(own, Some(color)).filter(|_| !open),
            edge: self.stroke(own, edge),
        })
    }
    fn marked(&mut self, m: &Mark, (x, y): Point) {
        let r = m.size / 2.0;
        let mut d = Vec::new();
        let mut go = |all: &[Point], close: bool| {
            for (i, p) in all.iter().enumerate() {
                d.extend([f64::from(u8::from(i > 0)), x + p.0 * r, y + p.1 * r]);
            }
            if close {
                d.push(3.0);
            }
        };
        match &*m.kind {
            "square" => go(&[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)], true),
            "diamond" => go(&[(0.0, -1.2), (1.2, 0.0), (0.0, 1.2), (-1.2, 0.0)], true),
            "triangle" => go(&[(0.0, -1.0), (1.0, 1.0), (-1.0, 1.0)], true),
            "dash" => go(&[(-1.0, -0.3), (1.0, -0.3), (1.0, 0.3), (-1.0, 0.3)], true),
            "x" | "star" => {
                go(&[(-1.0, -1.0), (1.0, 1.0)], false);
                go(&[(-1.0, 1.0), (1.0, -1.0)], false);
                if m.kind == "star" {
                    go(&[(0.0, -1.0), (0.0, 1.0)], false);
                }
            }
            "plus" => {
                go(&[(-1.0, 0.0), (1.0, 0.0)], false);
                go(&[(0.0, -1.0), (0.0, 1.0)], false);
            }
            kind => {
                let r = if kind == "dot" { r * 0.6 } else { r };
                d = round::slice((x, y), 0.0, r, 0.0, TAU);
            }
        }
        self.area(&d, m.face, m.edge);
    }

    /// What is written at a point, if anything is.
    fn label(
        &self,
        g: &Group<'_>,
        s: &Series<'_>,
        i: usize,
        value: f64,
        share: f64,
    ) -> Option<Label> {
        let near = s.node.kid("dLbls").or_else(|| g.node.kid("dLbls"))?;
        let own = near
            .all("dLbl")
            .take(OWN)
            .find(|l| num(l, "idx") == Some(i as f64));
        let node = own.unwrap_or(near);
        if on(node, "delete") == Some(true) || own.is_none() && on(near, "delete") == Some(true) {
            return None;
        }
        let mut ink = self.ink(Some(near), &self.base);
        if let Some(own) = own {
            ink = self.ink(Some(own), &ink);
        }
        let numbers = own
            .and_then(|o| o.kid("numFmt"))
            .or_else(|| near.kid("numFmt"));
        let code = numbers
            .filter(|n| n.on("sourceLinked") != Some(true))
            .and_then(|n| n.a("formatCode"));
        let shown = |k| on(node, k) == Some(true);
        let as_value = || data::shown(value, code.unwrap_or(&s.code), false);
        let as_share =
            |alone: bool| data::shown(share, code.filter(|_| alone).unwrap_or("0%"), false);
        let group = || {
            s.groups
                .get(i)
                .cloned()
                .unwrap_or_else(|| (i + 1).to_string())
        };
        let lines = if let Some(tx) = own.and_then(|o| o.kid("tx")) {
            let fill = |l: String| {
                if !l.contains('[') {
                    return l;
                }
                l.replace("[VALUE]", &as_value())
                    .replace("[PERCENTAGE]", &as_share(true))
                    .replace("[CATEGORY NAME]", &group())
                    .replace("[SERIES NAME]", &s.name)
            };
            data::lines(tx).into_iter().map(fill).collect()
        } else {
            let mut all = Vec::new();
            if shown("showSerName") {
                all.push(s.name.clone());
            }
            if shown("showCatName") {
                all.push(group());
            }
            if shown("showVal") {
                all.push(as_value());
            }
            if shown("showPercent") && matches!(g.kind, Kind::Pie | Kind::Ring) {
                all.push(as_share(!shown("showVal")));
            }
            let between = node.kid("separator").or_else(|| near.kid("separator"));
            let between = between.map_or(", ", |b| b.text.as_str());
            all.join(between)
                .lines()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        if lines.iter().all(|l| l.trim().is_empty()) {
            return None;
        }
        // Long ones in several lines.
        let room = (self.size.0 / 3.0).max(ink.size * 4.0);
        let lines = lines
            .iter()
            .flat_map(|l| broken(l, room, ink.size))
            .take(20)
            .collect();
        let place = val(node, "dLblPos").or_else(|| val(near, "dLblPos"));
        let moved = own.and_then(|o| o.at(&["layout", "manualLayout"]));
        let moved = moved.map(|m| (num(m, "x").unwrap_or(0.0), num(m, "y").unwrap_or(0.0)));
        let props = own.and_then(|o| o.kid("spPr")).or_else(|| near.kid("spPr"));
        Some(Label {
            lines,
            ink,
            place: place.unwrap_or_default().to_owned(),
            moved: moved.unwrap_or_default(),
            face: self.face(props, None),
            edge: self.stroke(props, None),
        })
    }
    fn labelled(&mut self, l: &Label, (x, y): Point, size: Point) {
        let (w, h) = l.size();
        let kept = |v: f64, half: f64, long: f64| {
            v.clamp(half.min(long / 2.0), (long - half).max(long / 2.0))
        };
        let at = (
            kept(x + l.moved.0 * size.0, w / 2.0, size.0),
            kept(y + l.moved.1 * size.1, h / 2.0, size.1),
        );
        if l.face.is_some() || l.edge.is_some() {
            let r = Rect {
                x: at.0 - w / 2.0,
                y: at.1 - h / 2.0,
                w,
                h,
            };
            self.rect(r.less(-GAP, -GAP / 2.0, -GAP, -GAP / 2.0), l.face, l.edge);
        }
        match l.ink.turn.filter(|t| *t != 0.0) {
            Some(turn) if l.lines.len() == 1 => self.text(&l.lines[0], at, 1, &l.ink, turn),
            _ => self.block(&l.lines, at, 1, &l.ink),
        }
    }
}
