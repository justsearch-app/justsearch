//! What a style, a list level or the text itself says about letters and paragraphs (ECMA-376
//! Part 1, 17.3 and 17.7), and what holds in the end where several of them speak.
use crate::hidden::plant;
use crate::shapes::paint::{Color, Look, told, written};
use crate::shapes::tree::Node;
use crate::shapes::{font_name, rounded};
use crate::units;
use serde_json::{Value, json};

/// The value of an element that only carries one.
pub(super) fn val(n: &Node) -> Option<&str> {
    word(n, "val")
}
/// An attribute as Word writes them, with a prefix.
pub(super) fn word<'a>(n: &'a Node, key: &str) -> Option<&'a str> {
    n.r(key).or_else(|| n.a(key))
}
pub(super) fn child<'a>(n: &'a Node, name: &str) -> Option<&'a str> {
    val(n.kid(name)?)
}
pub(super) fn on(n: &Node) -> bool {
    !matches!(val(n), Some("0" | "false" | "off" | "none"))
}
pub(super) fn switch(n: &Node, name: &str) -> Option<bool> {
    n.kid(name).map(on)
}
/// A length in points: twentieths where no unit stands with it.
pub(super) fn length(said: &str) -> Option<f64> {
    units::length(said, Some(0.05))
}
pub(super) fn long(n: &Node, key: &str) -> Option<f64> {
    length(word(n, key)?)
}

/// `None` stands for the colour the page itself asks for: black, or white on something dark.
pub(super) type Ink = Option<Color>;

fn slot(name: &str) -> &str {
    match name {
        "text1" => "tx1",
        "text2" => "tx2",
        "background1" => "bg1",
        "background2" => "bg2",
        "dark1" => "dk1",
        "dark2" => "dk2",
        "light1" => "lt1",
        "light2" => "lt2",
        "hyperlink" => "hlink",
        "followedHyperlink" => "folHlink",
        name => name,
    }
}
/// A colour written beside the name it has in the theme: what is written is what Word showed last.
pub(super) fn colored(n: &Node, key: &str, theme: &str, look: &Look<'_>) -> Ink {
    word(n, key)
        .and_then(written)
        .or_else(|| look.scheme(slot(word(n, theme)?)))
}
/// What lies under the letters: a colour, or a pattern of two as the shade they give together.
pub(super) fn shade(n: &Node, look: &Look<'_>) -> Ink {
    let kind = val(n).unwrap_or("clear");
    if kind == "nil" {
        return None;
    }
    let under = colored(n, "fill", "themeFill", look);
    let part = match kind {
        "clear" => 0.0,
        "solid" => 1.0,
        kind => kind
            .strip_prefix("pct")
            .and_then(|p| p.parse::<f64>().ok())
            .map_or(0.3, |p| (p / 100.0).clamp(0.0, 1.0)),
    };
    if part <= 0.0 {
        return under;
    }
    let over = colored(n, "color", "themeColor", look).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let under = under.unwrap_or([1.0; 4]);
    let mix = |i: usize| over[i] * part + under[i] * (1.0 - part);
    Some([mix(0), mix(1), mix(2), 1.0])
}
pub(super) fn dark(c: Color) -> bool {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2] < 0.25
}

macro_rules! either {
    ($a:expr, $b:expr, $kind:ident { $($f:ident),* $(,)? }) => {
        $kind { $($f: $a.$f.clone().or_else(|| $b.$f.clone())),* }
    };
}

/// What is said about letters; what is not said stays open.
#[derive(Clone, Default, Debug)]
pub(super) struct Run {
    pub font: Option<String>,
    pub far: Option<String>,
    pub other: Option<String>,
    pub size: Option<f64>,
    pub other_size: Option<f64>,
    pub color: Option<Ink>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub other_bold: Option<bool>,
    pub other_italic: Option<bool>,
    pub caps: Option<bool>,
    pub small: Option<bool>,
    pub struck: Option<bool>,
    pub hidden: Option<bool>,
    pub under: Option<u8>,
    pub raise: Option<i8>,
    pub lift: Option<f64>,
    pub apart: Option<f64>,
    pub mark: Option<Ink>,
    pub back: Option<bool>,
}
impl Run {
    pub fn read(n: Option<&Node>, look: &Look<'_>) -> Self {
        let Some(n) = n else {
            return Self::default();
        };
        let fonts = n.kid("rFonts");
        let font = |theme: &str, own: &str| {
            let f = fonts?;
            let named = word(f, theme).map(|t| {
                let major = t.starts_with("major");
                let name = match (major, theme) {
                    (true, "eastAsiaTheme") => "+mj-ea",
                    (true, _) => "+mj-lt",
                    (false, "eastAsiaTheme") => "+mn-ea",
                    (false, _) => "+mn-lt",
                };
                look.theme.font(name)
            });
            named
                .filter(|f| !f.is_empty())
                .or_else(|| word(f, own))
                .map(font_name)
                .filter(|f| !f.is_empty())
        };
        let size = |k| Some((child(n, k)?.trim().parse::<f64>().ok()? / 2.0).clamp(1.0, 1638.0));
        let mark = n
            .kid("highlight")
            .map(|h| val(h).and_then(highlight))
            .or_else(|| n.kid("shd").map(|s| shade(s, look)));
        Self {
            font: font("asciiTheme", "ascii").or_else(|| font("hAnsiTheme", "hAnsi")),
            far: font("eastAsiaTheme", "eastAsia"),
            other: font("cstheme", "cs"),
            size: size("sz"),
            other_size: size("szCs"),
            color: n
                .kid("color")
                .map(|c| colored(c, "val", "themeColor", look)),
            bold: switch(n, "b"),
            italic: switch(n, "i"),
            other_bold: switch(n, "bCs"),
            other_italic: switch(n, "iCs"),
            caps: switch(n, "caps"),
            small: switch(n, "smallCaps"),
            struck: switch(n, "strike").or_else(|| switch(n, "dstrike")),
            hidden: switch(n, "vanish"),
            under: n.kid("u").map(|u| match val(u).unwrap_or("single") {
                "none" => 0,
                "double" | "wavyDouble" => 2,
                "dotted" | "dottedHeavy" => 3,
                k if k.starts_with("dash") || k.starts_with("dot") => 4,
                k if k.starts_with("wav") => 5,
                _ => 1,
            }),
            raise: child(n, "vertAlign").map(|v| match v {
                "superscript" => 1,
                "subscript" => -1,
                _ => 0,
            }),
            lift: child(n, "position")
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map(|v| (v / 2.0).clamp(-500.0, 500.0)),
            apart: n
                .kid("spacing")
                .and_then(|s| long(s, "val"))
                .map(|v| v.clamp(-100.0, 500.0)),
            mark,
            back: switch(n, "rtl"),
        }
    }
    /// This, and where it says nothing, what lies below it.
    pub fn over(&self, b: &Self) -> Self {
        let a = self;
        either!(
            a,
            b,
            Self {
                font,
                far,
                other,
                size,
                other_size,
                color,
                bold,
                italic,
                other_bold,
                other_italic,
                caps,
                small,
                struck,
                hidden,
                under,
                raise,
                lift,
                apart,
                mark,
                back,
            }
        )
    }
    /// The style of the letters above that of the paragraph: where both make letters bold, they
    /// are plain again (17.7.3).
    pub fn crossed(&self, b: &Self) -> Self {
        let both = |a: Option<bool>, b: Option<bool>| match (a, b) {
            (Some(a), Some(b)) => Some(a != b),
            (a, b) => a.or(b),
        };
        let mut all = self.over(b);
        all.bold = both(self.bold, b.bold);
        all.italic = both(self.italic, b.italic);
        all.caps = both(self.caps, b.caps);
        all.small = both(self.small, b.small);
        all.struck = both(self.struck, b.struck);
        all.hidden = both(self.hidden, b.hidden);
        all
    }
    /// As the window takes it. `ground` is the colour the letters stand on.
    pub fn told(&self, ground: Ink) -> Value {
        let other = self.back == Some(true);
        let size = if other {
            self.other_size.or(self.size)
        } else {
            self.size
        }
        .unwrap_or(10.0);
        let pick = |a: Option<bool>, b: Option<bool>| (if other { b } else { a }).unwrap_or(false);
        let mark = self.mark.flatten();
        let color = self.color.flatten().or_else(|| {
            let white = mark.or(ground).is_some_and(dark) && !plant("paper-black-on-black");
            white.then_some([1.0; 4])
        });
        let raise = self.raise.unwrap_or(0);
        let (size, lift) = match raise {
            1 => (size * 0.65, size * 0.35),
            -1 => (size * 0.65, -size * 0.15),
            _ => (size, 0.0),
        };
        let lift = lift + self.lift.unwrap_or(0.0);
        let latin = self
            .font
            .clone()
            .unwrap_or_else(|| "Times New Roman".into());
        let (font, far) = if other {
            (self.other.clone().unwrap_or_else(|| latin.clone()), latin)
        } else {
            (latin, self.far.clone().unwrap_or_default())
        };
        json!({
            "font": font,
            "far": far,
            "size": rounded(size),
            "color": color.map(told),
            "bold": pick(self.bold, self.other_bold),
            "italic": pick(self.italic, self.other_italic),
            "under": self.under.unwrap_or(0),
            "struck": self.struck.unwrap_or(false),
            "caps": if self.caps == Some(true) { 2 } else { u8::from(self.small == Some(true)) },
            "raise": rounded(lift),
            "apart": rounded(self.apart.unwrap_or(0.0)),
            "mark": mark.map(told),
            "back": other,
        })
    }
}
fn highlight(name: &str) -> Ink {
    written(match name {
        "black" => "000000",
        "blue" => "0000FF",
        "cyan" => "00FFFF",
        "green" => "00FF00",
        "magenta" => "FF00FF",
        "red" => "FF0000",
        "yellow" => "FFFF00",
        "white" => "FFFFFF",
        "darkBlue" => "000080",
        "darkCyan" => "008080",
        "darkGreen" => "008000",
        "darkMagenta" => "800080",
        "darkRed" => "800000",
        "darkYellow" => "808000",
        "darkGray" => "808080",
        "lightGray" => "C0C0C0",
        _ => return None,
    })
}

/// One edge: how wide, of what kind (1 a line, 2 dots, 3 dashes, 4 two lines), its colour and how
/// far it stands from what it is around. `None` where the file says there is none.
pub(super) type Edge = Option<(f64, u8, Ink, f64)>;

pub(super) fn edge(n: &Node, look: &Look<'_>) -> Edge {
    let kind = match val(n).unwrap_or("none") {
        "nil" | "none" => return None,
        "dotted" => 2,
        k if k.starts_with("dash") || k.starts_with("dot") => 3,
        "double" | "triple" => 4,
        k if k.starts_with("thin") || k.starts_with("thick") && k.contains("Gap") => 4,
        _ => 1,
    };
    let size = word(n, "sz").and_then(|v| v.trim().parse::<f64>().ok());
    let wide = (size.unwrap_or(4.0) / 8.0).clamp(0.25, 12.0);
    // Two lines and the room between them.
    let wide = if kind == 4 {
        (wide * 3.0).max(2.25)
    } else {
        wide
    };
    let apart = word(n, "space").and_then(|v| v.trim().parse::<f64>().ok());
    Some((
        wide,
        kind,
        colored(n, "color", "themeColor", look),
        apart.unwrap_or(0.0).clamp(0.0, 31.0),
    ))
}
pub(super) fn edge_told(e: Edge) -> Value {
    e.map_or(Value::Null, |(wide, kind, color, apart)| {
        json!([
            rounded(wide),
            kind,
            told(color.unwrap_or([0.0, 0.0, 0.0, 1.0])),
            rounded(apart)
        ])
    })
}

/// How high a line is: so many times its letters, exactly so much, or at least so much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Line {
    Times(f64),
    Exact(f64),
    Least(f64),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tab {
    pub at: f64,
    /// 0 left, 1 middle, 2 right, 3 at the decimal point, 4 a line.
    pub kind: u8,
    /// 0 nothing, 1 dots, 2 dashes, 3 a line, 4 dots half way up.
    pub lead: u8,
}
/// What is said about a paragraph.
#[derive(Clone, Default, Debug)]
pub(super) struct Para {
    pub align: Option<u8>,
    pub left: Option<f64>,
    pub right: Option<f64>,
    pub first: Option<f64>,
    pub before: Option<f64>,
    pub after: Option<f64>,
    pub line: Option<Line>,
    pub close: Option<bool>,
    pub next: Option<bool>,
    pub whole: Option<bool>,
    pub page: Option<bool>,
    pub lone: Option<bool>,
    pub fill: Option<Ink>,
    /// Above, right, below, left, and between two that look alike.
    pub edges: [Option<Edge>; 5],
    pub back: Option<bool>,
    pub list: Option<String>,
    pub level: Option<u8>,
    /// Stops, and those taken away again.
    pub tabs: Vec<Tab>,
    pub no_tabs: Vec<f64>,
}
/// The space a web page has around a paragraph.
const AUTO: f64 = 14.0;
impl Para {
    pub fn read(n: Option<&Node>, look: &Look<'_>) -> Self {
        let Some(n) = n else {
            return Self::default();
        };
        let ind = n.kid("ind");
        let side = |a: &str, b: &str| ind.and_then(|i| long(i, a).or_else(|| long(i, b)));
        let first = ind.and_then(|i| {
            long(i, "hanging")
                .map(|v| -v)
                .or_else(|| long(i, "firstLine"))
        });
        let space = n.kid("spacing");
        let gap = |auto: &str, own: &str| {
            let s = space?;
            if word(s, auto).is_some_and(|v| matches!(v, "1" | "true" | "on")) {
                return Some(AUTO);
            }
            long(s, own).map(|v| v.clamp(0.0, 1600.0))
        };
        let line = space.and_then(|s| {
            let v = long(s, "line")?.clamp(0.0, 1600.0);
            Some(match word(s, "lineRule") {
                Some("exact") => Line::Exact(v.max(0.5)),
                Some("atLeast") => Line::Least(v),
                _ => Line::Times((v / 12.0).max(0.05)),
            })
        });
        let edges = n.kid("pBdr").map_or_else(Default::default, |b| {
            ["top", "right", "bottom", "left", "between"].map(|k| b.kid(k).map(|e| edge(e, look)))
        });
        let mut tabs = Vec::new();
        let mut no_tabs = Vec::new();
        for t in n
            .kid("tabs")
            .into_iter()
            .flat_map(|t| t.all("tab"))
            .take(64)
        {
            let Some(at) = long(t, "pos") else { continue };
            let kind = match val(t).unwrap_or("left") {
                "clear" => {
                    no_tabs.push(at);
                    continue;
                }
                "center" => 1,
                "right" | "end" => 2,
                "decimal" => 3,
                "bar" => 4,
                _ => 0,
            };
            let lead = match word(t, "leader").unwrap_or("none") {
                "dot" => 1,
                "hyphen" => 2,
                "underscore" | "heavy" => 3,
                "middleDot" => 4,
                _ => 0,
            };
            tabs.push(Tab { at, kind, lead });
        }
        let list = n.kid("numPr");
        Self {
            align: child(n, "jc").map(|v| match v {
                "center" => 1,
                "right" | "end" => 2,
                "both" | "distribute" | "lowKashida" | "mediumKashida" | "highKashida"
                | "thaiDistribute" => 3,
                _ => 0,
            }),
            left: side("left", "start"),
            right: side("right", "end"),
            first,
            before: gap("beforeAutospacing", "before"),
            after: gap("afterAutospacing", "after"),
            line,
            close: switch(n, "contextualSpacing"),
            next: switch(n, "keepNext"),
            whole: switch(n, "keepLines"),
            page: switch(n, "pageBreakBefore"),
            lone: switch(n, "widowControl"),
            fill: n.kid("shd").map(|s| shade(s, look)),
            edges,
            back: switch(n, "bidi"),
            list: list.and_then(|l| child(l, "numId")).map(str::to_owned),
            level: list
                .and_then(|l| child(l, "ilvl"))
                .and_then(|v| v.trim().parse::<u8>().ok())
                .map(|v| v.min(8)),
            tabs,
            no_tabs,
        }
    }
    pub fn over(&self, b: &Self) -> Self {
        let a = self;
        let mut tabs = a.tabs.clone();
        for t in &b.tabs {
            let same = |at: f64| (at - t.at).abs() < 0.5;
            if !a.tabs.iter().any(|o| same(o.at)) && !a.no_tabs.iter().any(|o| same(*o)) {
                tabs.push(t.clone());
            }
        }
        tabs.truncate(64);
        let mut no_tabs = a.no_tabs.clone();
        no_tabs.extend(&b.no_tabs);
        no_tabs.truncate(128);
        let mut edges = a.edges;
        for (own, below) in edges.iter_mut().zip(b.edges) {
            *own = own.or(below);
        }
        Self {
            align: a.align.or(b.align),
            left: a.left.or(b.left),
            right: a.right.or(b.right),
            first: a.first.or(b.first),
            before: a.before.or(b.before),
            after: a.after.or(b.after),
            line: a.line.or(b.line),
            close: a.close.or(b.close),
            next: a.next.or(b.next),
            whole: a.whole.or(b.whole),
            page: a.page.or(b.page),
            lone: a.lone.or(b.lone),
            fill: a.fill.or(b.fill),
            edges,
            back: a.back.or(b.back),
            list: a.list.clone().or_else(|| b.list.clone()),
            level: a.level.or(b.level),
            tabs,
            no_tabs,
        }
    }
    /// `style` is a number for the style, so that alike paragraphs can be told.
    pub fn told(&self, style: usize) -> Value {
        let yes = |v: Option<bool>| v.unwrap_or(false);
        let mut tabs = self.tabs.clone();
        tabs.sort_by(|a, b| a.at.total_cmp(&b.at));
        let tabs: Vec<_> = tabs
            .iter()
            .map(|t| json!([rounded(t.at), t.kind, t.lead]))
            .collect();
        let line = match self.line {
            None => (0, 1.0),
            Some(Line::Times(v)) => (0, v),
            Some(Line::Exact(v)) => (1, v),
            Some(Line::Least(v)) => (2, v),
        };
        let kept = |v: Option<f64>| rounded(v.unwrap_or(0.0).clamp(-2000.0, 4000.0));
        json!({
            "align": self.align.unwrap_or(0),
            "left": kept(self.left),
            "right": kept(self.right),
            "first": kept(self.first),
            "before": kept(self.before),
            "after": kept(self.after),
            "line": [line.0, (line.1 * 1000.0).round() / 1000.0],
            "close": yes(self.close),
            "next": yes(self.next),
            "whole": yes(self.whole),
            "page": yes(self.page),
            "lone": self.lone == Some(false),
            "fill": self.fill.flatten().map(told),
            "edges": self.edges.map(|e| edge_told(e.flatten())),
            "back": yes(self.back),
            "tabs": tabs,
            "style": style,
        })
    }
}
