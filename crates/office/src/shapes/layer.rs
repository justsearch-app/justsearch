//! One part that is drawn, shape by shape, and what comes of it.
use super::ground::behind;
use super::outline::outline;
use super::paint::{Fill, Look, dash, told as color};
use super::picture::{clear, cut};
use super::place::{Group, Place, at};
use super::placeholder::{followed, kind_of, placeholder};
use super::store::{Part, Source, Store};
use super::tree::Node;
use super::words::{self, Styles};
use super::{LETTERS, STROKES, rounded, told};
use crate::hidden::plant;
use crate::metafile::Metafile;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::rc::Rc;

/// Most different pictures of one file.
const PICTURES: usize = 4000;
/// Shapes of one slide, and how deep groups may stand in each other.
const SHAPES: usize = 3000;
const DEEP: usize = 24;

/// One part of a slide that is drawn: the slide itself, its layout or its master.
pub(crate) struct Layer<'a> {
    pub part: &'a Part,
    pub look: Look<'a>,
    /// The parts its placeholders take after, nearest first.
    pub behind: Vec<&'a Part>,
    /// The styles of the master for titles, texts and the rest.
    pub styles: Option<&'a Node>,
    pub defaults: Option<&'a Node>,
    pub tables: Option<&'a Node>,
    pub number: usize,
}
/// Words in a shape: where they stand in it, and what holds them.
pub(crate) struct Written {
    pub at: [f64; 4],
    pub turn: f64,
    pub frame: Value,
    pub body: Node,
}
pub(crate) struct Making<'a> {
    pub items: Vec<Value>,
    /// Words in shapes that are a document of their own.
    pub written: Vec<Written>,
    /// Something on it was left out for a limit.
    pub cut: bool,
    /// What shapes say that are switched off, and how many letters more of it there may be.
    pub unseen: Vec<String>,
    pub unsaid: usize,
    pub letters: usize,
    pub pictures: &'a mut Vec<Source>,
    pub metafiles: HashMap<String, Rc<Metafile>>,
    pub strokes: usize,
    /// Drawings and charts of the slide, loaded before its shapes are made.
    pub drawings: HashMap<String, Rc<Part>>,
    /// The ground of the slide and its size: some shapes are a window to it.
    pub ground: (Value, (f64, f64)),
}

impl<'a> Making<'a> {
    pub fn new(
        store: &'a mut Store,
        metafiles: HashMap<String, Rc<Metafile>>,
        drawings: HashMap<String, Rc<Part>>,
    ) -> Self {
        Self {
            items: Vec::new(),
            written: Vec::new(),
            cut: false,
            unseen: Vec::new(),
            unsaid: 0,
            letters: LETTERS,
            pictures: &mut store.pictures,
            metafiles,
            strokes: STROKES,
            drawings,
            ground: (Value::Null, (0.0, 0.0)),
        }
    }
    /// What the view asks for a picture with.
    pub fn number(&mut self, part: &str, inner: Option<usize>) -> Option<usize> {
        let same = |p: &Source| p.0 == part && p.1 == inner;
        if let Some(n) = self.pictures.iter().position(same) {
            return Some(n);
        }
        (self.pictures.len() < PICTURES).then(|| {
            self.pictures.push((part.to_owned(), inner));
            self.pictures.len() - 1
        })
    }
}

impl<'a> Layer<'a> {
    pub fn all(&self, shapes: &'a [Node], under: bool, making: &mut Making<'_>) {
        self.shapes(shapes, under, &[], None, making);
    }

    pub fn shapes(
        &self,
        shapes: &'a [Node],
        under: bool,
        groups: &[Group],
        group_fill: Option<&Value>,
        making: &mut Making<'_>,
    ) {
        for s in shapes {
            if making.items.len() >= SHAPES && !plant("slides-crowd-unbounded") {
                making.cut = true;
                return;
            }
            let about = s.kids.iter().find(|k| k.name.starts_with("nv"));
            if about
                .and_then(|a| a.kid("cNvPr"))
                .and_then(|c| c.on("hidden"))
                == Some(true)
            {
                // It is found by its words, so the view has to have them.
                if !under && !plant("slides-hidden-shape-lost") {
                    inside(s, 0, &mut making.unsaid, &mut making.unseen);
                }
                continue;
            }
            // The places a layout keeps free are not part of the slide.
            if under && placeholder(s).is_some() {
                continue;
            }
            match &*s.name {
                "sp" | "cxnSp" | "wsp" => {
                    // One that stands nowhere says something all the same.
                    let stands = self.shape(s, groups, group_fill, making);
                    if !stands && !under && !plant("slides-nowhere-unsaid") {
                        inside(s, 0, &mut making.unsaid, &mut making.unseen);
                    }
                }
                "pic" => self.picture(s, groups, making),
                "graphicFrame" => self.framed(s, groups, making),
                "grpSp" | "wgp" if groups.len() < DEEP || plant("slides-groups-unbounded") => {
                    let props = s.kid("grpSpPr");
                    let mut all = groups.to_vec();
                    if let Some(x) = props.and_then(|p| p.kid("xfrm"))
                        && let Some(own) = Place::read(x)
                    {
                        let part =
                            |name, a, b| x.kid(name).and_then(|n| Some((n.pt(a)?, n.pt(b)?)));
                        let from = part("chOff", "x", "y").unwrap_or((
                            own.middle.0 - own.size.0 / 2.0,
                            own.middle.1 - own.size.1 / 2.0,
                        ));
                        let size = part("chExt", "cx", "cy").unwrap_or(own.size);
                        let share = |a: f64, b: f64| if b > 0.0 { a / b } else { 1.0 };
                        all.push(Group {
                            own,
                            from,
                            scale: (share(own.size.0, size.0), share(own.size.1, size.1)),
                        });
                    }
                    let fill = props
                        .and_then(|p| self.look.fill(p, None))
                        .map(|f| self.paint(f, group_fill, making));
                    self.shapes(&s.kids, under, &all, fill.as_ref().or(group_fill), making);
                }
                "grpSp" | "wgp" => making.cut = true,
                // The one way that is left of what is told in several.
                "AlternateContent" if !plant("slides-second-way-lost") => {
                    for way in &s.kids {
                        self.shapes(&way.kids, under, groups, group_fill, making);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn paint(&self, fill: Fill<'_>, group: Option<&Value>, making: &mut Making<'_>) -> Value {
        match fill {
            Fill::None => Value::Null,
            Fill::Color(c) => json!({"color": color(c)}),
            Fill::Blend(stops, angle, round) => json!({
                "blend": stops.iter().map(|(at, c)| json!([rounded(*at * 100.0), color(*c)])).collect::<Vec<_>>(),
                "angle": rounded(angle),
                "round": round.map(|(x, y)| [rounded(x), rounded(y)]),
            }),
            Fill::Picture(blip) => {
                if let Some(drawing) = self.drawing(blip, making) {
                    return json!({ "drawing": drawing });
                }
                let Some(n) = self.numbered(blip, making) else {
                    return Value::Null;
                };
                json!({"picture": n, "cut": cut(blip), "clear": clear(blip), "tile": blip.kid("tile").is_some()})
            }
            Fill::Group => group.cloned().unwrap_or(Value::Null),
        }
    }

    /// The line around a shape or along a connector.
    pub fn line(&self, props: Option<&Node>, chain: &[&Node], style: Option<&Node>) -> Value {
        let named = style.and_then(|s| s.kid("lnRef"));
        let from_theme = named.and_then(|r| self.look.theme.line(r.n("idx")?));
        let own = named.and_then(|r| self.look.color(r, None));
        let near: Vec<&Node> = props
            .into_iter()
            .chain(chain.iter().filter_map(|s| s.kid("spPr")))
            .filter_map(|p| p.kid("ln"))
            .collect();
        let fill = near
            .iter()
            .find_map(|l| self.look.fill(l, None))
            .or_else(|| from_theme.and_then(|l| self.look.fill(l, own)));
        let shade = match fill {
            Some(Fill::Color(c)) => c,
            Some(Fill::Blend(stops, ..)) => match stops.first() {
                Some(s) => s.1,
                None => return Value::Null,
            },
            _ => return Value::Null,
        };
        let all = || near.iter().copied().chain(from_theme);
        let width = all()
            .find_map(|l| l.pt("w"))
            .unwrap_or(0.75)
            .clamp(0.0, 1600.0);
        let style = all()
            .find_map(|l| l.kid("prstDash"))
            .and_then(|d| d.a("val"))
            .unwrap_or("solid");
        let end = |name: &str| {
            let end = all().find_map(|l| l.kid(name));
            let kind = match end.and_then(|e| e.a("type")).unwrap_or("none") {
                "triangle" => 1,
                "stealth" => 2,
                "arrow" => 3,
                "diamond" => 4,
                "oval" => 5,
                _ => 0,
            };
            let size = |k| match end.and_then(|e| e.a(k)) {
                Some("sm") => 2,
                Some("lg") => 5,
                _ => 3,
            };
            json!([kind, size("w"), size("len")])
        };
        json!({
            "color": color(shade),
            "width": rounded(width),
            "dash": dash(style),
            "round": all().any(|l| l.a("cap") == Some("rnd")),
            "head": end("headEnd"),
            "tail": end("tailEnd"),
        })
    }

    pub fn place(own: Option<&Node>, chain: &[&Node]) -> Option<Place> {
        own.into_iter()
            .chain(chain.iter().filter_map(|s| s.kid("spPr")))
            .find_map(|p| Place::read(p.kid("xfrm")?))
    }

    pub fn shape(
        &self,
        s: &'a Node,
        groups: &[Group],
        group_fill: Option<&Value>,
        making: &mut Making<'_>,
    ) -> bool {
        let props = s.kid("spPr");
        let ph = placeholder(s);
        let mut chain: Vec<&'a Node> = Vec::new();
        if let Some(ph) = ph {
            // A layout's place says of what kind it is where the slide's only has a number.
            let mut seeks = ph;
            for (i, part) in self.behind.iter().enumerate() {
                let master = i + 1 == self.behind.len();
                if let Some(found) = followed(seeks, part, master) {
                    chain.push(found);
                    seeks = placeholder(found).unwrap_or(seeks);
                }
            }
        }
        let Some(place) = Self::place(props, &chain) else {
            return false;
        };
        let place = place.within(groups);
        if !place.sound() {
            return false;
        }
        let style = s.kid("style");
        let filled = props
            .into_iter()
            .chain(chain.iter().filter_map(|s| s.kid("spPr")))
            .find_map(|p| self.look.fill(p, None));
        let filled = filled.or_else(|| {
            let named = style?.kid("fillRef")?;
            let fill = self
                .look
                .theme
                .fill(named.n("idx").filter(|n| *n >= 1.0)?)?;
            self.look.filled(fill, self.look.color(named, None))
        });
        let connector = &*s.name == "cxnSp";
        let mut fill = if s.on("useBgFill") == Some(true)
            && !crate::hidden::plant("slides-window-in-a-shape-painted-over")
        {
            behind(&making.ground, &place)
        } else {
            filled.map_or(Value::Null, |f| self.paint(f, group_fill, making))
        };
        let drawing = drawn(&mut fill);
        let effects = props
            .into_iter()
            .chain(chain.iter().filter_map(|s| s.kid("spPr")))
            .find_map(|p| p.kid("effectLst"));
        let shadow = self.look.shadow(effects, style, place.turn);
        let line = self.line(props, &chain, style);
        let from = props
            .filter(|p| p.kid("prstGeom").is_some() || p.kid("custGeom").is_some())
            .or_else(|| {
                chain
                    .iter()
                    .filter_map(|s| s.kid("spPr"))
                    .find(|p| p.kid("prstGeom").is_some() || p.kid("custGeom").is_some())
            });
        let outline = outline(from, place.size.0, place.size.1);
        let bodies: Vec<_> = std::iter::once(s)
            .chain(chain.iter().copied())
            .filter_map(|s| s.kid("txBody"))
            .collect();
        let text = s.kid("txBody").filter(|b| !words::plain(b)).map(|body| {
            let named = style.and_then(|s| s.kid("fontRef"));
            let kind = chain.last().and_then(|s| placeholder(s)).or(ph).map(kind_of);
            let style_of = |name| self.styles.and_then(|s| s.kid(name));
            let mut lists: Vec<&Node> = bodies.iter().filter_map(|b| b.kid("lstStyle")).collect();
            let own = lists.len();
            match kind {
                Some("title" | "ctrTitle") => lists.extend(style_of("titleStyle")),
                None | Some("dt" | "ftr" | "sldNum" | "hdr") => {}
                Some(_) => lists.extend(style_of("bodyStyle")),
            }
            // Titles and lists take nothing from what a deck says of its loose texts.
            if lists.len() == own || crate::hidden::plant("slides-list-as-loose-text") {
                lists.extend(self.defaults);
                lists.extend(style_of("otherStyle"));
            }
            let link = |id: &str| self.part.links.iter().any(|r| r.id == id) || !id.is_empty();
            let font = named.and_then(|n| match n.a("idx")? {
                "major" => Some("+mj-lt".to_owned()),
                "minor" => Some("+mn-lt".to_owned()),
                _ => None,
            });
            let styles = Styles {
                lists,
                own,
                color: named.and_then(|n| self.look.color(n, None)),
                bold: None,
                font: font.filter(|_| ph.is_none()),
                look: &self.look,
                number: self.number,
                links: &link,
            };
            let paragraphs = words::paragraphs(body, &styles, &mut making.letters);
            json!({"frame": words::frame(&bodies), "box": outline.text.map(rounded), "paragraphs": paragraphs})
        });
        written(s, &place, outline.text, making);
        // In a diagram the words can stand in a place of their own.
        let beside = s
            .kid("txXfrm")
            .and_then(Place::read)
            .filter(|_| text.is_some() && !crate::hidden::plant("slides-words-turned-with-shape"))
            .map(|mut p| {
                p.turn += place.turn;
                p.within(groups)
            })
            .filter(Place::sound);
        let (text, beside) = match (text, beside) {
            (Some(mut t), Some(p)) => {
                t["box"] = json!([0.0, 0.0, rounded(p.size.0), rounded(p.size.1)]);
                let own = json!({
                    "at": at(&p), "turn": rounded(p.turn), "flip": [false, false], "paths": [],
                    "fill": null, "line": null, "text": t,
                });
                (None, Some(own))
            }
            (text, _) => (text, None),
        };
        if fill.is_null() && line.is_null() && text.is_none() && drawing.is_null() {
            making.items.extend(beside);
            return true;
        }
        // A frame only holds its text; one line there and back is no face to fill.
        let paths = if fill.is_null() && line.is_null() {
            Vec::new()
        } else {
            outline.paths
        };
        making.items.push(json!({
            "at": at(&place),
            "turn": rounded(place.turn),
            "flip": [place.flip.0, place.flip.1],
            "paths": paths.iter().map(|p| json!({
                "d": p.d.iter().map(|v| rounded(*v)).collect::<Vec<_>>(),
                "fill": p.fill && !connector,
                "light": p.light,
                "line": p.line,
            })).collect::<Vec<_>>(),
            "fill": fill,
            "line": line,
            "text": text,
            "drawing": drawing,
            "shadow": shadow,
        }));
        making.items.extend(beside);
        true
    }
}

/// Takes a drawing out of what a shape is filled with.
pub(crate) fn drawn(fill: &mut Value) -> Value {
    let drawing = fill.get_mut("drawing").map_or(Value::Null, Value::take);
    if !drawing.is_null() {
        *fill = Value::Null;
    }
    drawing
}
/// The paragraphs of a shape and of all it holds.
fn inside(node: &Node, deep: usize, left: &mut usize, all: &mut Vec<String>) {
    for kid in &node.kids {
        if &*kid.name == "p" {
            told(&words::letters(kid), left, all);
        } else if deep < 40 {
            inside(kid, deep + 1, left, all);
        }
    }
}
/// Keeps the words of a shape for the page it stands on.
fn written(shape: &Node, place: &Place, inner: [f64; 4], making: &mut Making<'_>) {
    let Some(body) = shape.at(&["txbx", "txbxContent"]) else {
        return;
    };
    if plant("paper-shapes-wordless") {
        return;
    }
    let [l, t, r, b] = inner;
    let whole = at(place);
    making.written.push(Written {
        // The room for words lies in the shape, and turns with it about its middle.
        at: [whole[0] + l, whole[1] + t, r - l, b - t],
        turn: place.turn,
        frame: words::frame(&[shape]),
        body: body.clone(),
    });
}
