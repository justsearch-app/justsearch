//! Drawings as Word wrote them before 2010, and still writes watermarks and the pictures of
//! embedded files: VML (ECMA-376 Part 4, 14). They are told as the shapes of today and then read
//! like those.
use super::board::Shown;
use super::flow::{Around, Walk};
use super::thing::{made, part, placed_by};
use crate::shapes::font_name;
use crate::shapes::paint::written;
use crate::shapes::rounded;
use crate::shapes::tree::Node;
use crate::units;
use serde_json::{Value, json};
use std::collections::HashMap;

const DEEP: usize = 12;

/// A length of a style or an attribute, in points; without a unit it is in the points of a screen.
pub(super) fn length(said: &str) -> Option<f64> {
    units::length(said, Some(0.75))
}
fn color(said: &str) -> Option<String> {
    let said = said.split_whitespace().next()?;
    let own = match said {
        "windowText" => Some(0),
        "window" => Some(0xff_ffff),
        said => units::hash(said).or_else(|| units::named(said)),
    };
    // Of three digits each stands for two.
    let short = said.strip_prefix('#').filter(|s| s.len() == 3);
    let own = own.or_else(|| units::rgb(&short?.chars().flat_map(|c| [c, c]).collect::<String>()));
    own.map(|c| format!("{c:06X}"))
}
fn no(said: Option<&str>) -> bool {
    matches!(said, Some("f" | "false" | "0" | "off"))
}

/// What a shape is by its number, where it says no more.
fn known(kind: &str) -> &'static str {
    match kind {
        "2" => "roundRect",
        "3" => "ellipse",
        "4" => "diamond",
        "5" => "triangle",
        "6" => "rtTriangle",
        "7" => "parallelogram",
        "8" => "trapezoid",
        "9" => "hexagon",
        "11" => "plus",
        "12" => "star5",
        "13" => "rightArrow",
        "15" => "homePlate",
        "16" => "cube",
        "20" | "32" => "line",
        "22" => "can",
        "55" => "chevron",
        "56" => "pentagon",
        "61" => "wedgeRectCallout",
        "62" => "wedgeRoundRectCallout",
        "63" => "wedgeEllipseCallout",
        "66" => "leftArrow",
        "67" => "downArrow",
        "68" => "upArrow",
        "69" => "leftRightArrow",
        "70" => "upDownArrow",
        "87" => "leftBrace",
        "88" => "rightBrace",
        "85" => "leftBracket",
        "86" => "rightBracket",
        _ => "rect",
    }
}

fn solid(hex: &str, clear: Option<f64>) -> Node {
    let mut c = Node::made("srgbClr", Vec::new()).with("val", hex);
    if let Some(a) = clear {
        let a = format!("{:.0}", a.clamp(0.0, 1.0) * 100_000.0);
        c.kids = vec![Node::made("alpha", Vec::new()).with("val", &a)];
    }
    Node::made("solidFill", vec![c])
}
/// A share, written as such, with a percent sign, or as so many 65536ths.
fn share(said: Option<&str>) -> Option<f64> {
    let said = said?.trim();
    let v = if let Some(v) = said.strip_suffix('f') {
        v.parse::<f64>().ok()? / 65_536.0
    } else if let Some(v) = said.strip_suffix('%') {
        v.parse::<f64>().ok()? / 100.0
    } else {
        said.parse::<f64>().ok()?
    };
    v.is_finite().then_some(v)
}

struct Reading<'n> {
    types: HashMap<&'n str, &'n Node>,
    /// Words drawn as a picture of themselves, with their place.
    letters: Vec<Value>,
}

fn frame(x: f64, y: f64, w: f64, h: f64, style: &str) -> Node {
    let turn = part(style, "rotation").map_or(0.0, |r| {
        let v = r.trim_end_matches("fd").trim_end_matches("deg");
        let v = v.parse::<f64>().unwrap_or(0.0);
        if r.ends_with("fd") { v / 65_536.0 } else { v }
    });
    let flip = part(style, "flip").unwrap_or_default();
    let is = |c| if flip.contains(c) { "1" } else { "0" };
    Node::made(
        "xfrm",
        vec![
            Node::made("off", Vec::new())
                .with("x", &Node::long(x))
                .with("y", &Node::long(y)),
            Node::made("ext", Vec::new())
                .with("cx", &Node::long(w))
                .with("cy", &Node::long(h)),
        ],
    )
    .with("rot", &format!("{:.0}", turn % 360.0 * 60_000.0))
    .with("flipH", is('x'))
    .with("flipV", is('y'))
}
fn pair(said: Option<&str>) -> Option<(f64, f64)> {
    let (x, y) = said?.split_once(',')?;
    let one = |v: &str| {
        v.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && v.abs() < 1e7)
    };
    Some((one(x).unwrap_or(0.0), one(y).unwrap_or(0.0)))
}

impl<'n> Reading<'n> {
    fn types(&mut self, n: &'n Node, deep: usize) {
        for k in &n.kids {
            if &*k.name == "shapetype"
                && let Some(id) = k.a("id")
            {
                self.types.insert(id, k);
            } else if deep < DEEP {
                self.types(k, deep + 1);
            }
        }
    }

    /// One shape as one of today. In a group its measures are those of the group.
    fn shape(&mut self, n: &Node, inside: bool, deep: usize) -> Option<(Node, (f64, f64))> {
        let style = n.a("style").unwrap_or_default();
        let measure = |k: &str| {
            let said = part(style, k)?;
            if inside {
                said.trim_end_matches("pt")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && v.abs() < 1e7)
            } else {
                length(said)
            }
        };
        let (mut x, mut y) = if inside {
            (
                measure("left").unwrap_or(0.0),
                measure("top").unwrap_or(0.0),
            )
        } else {
            (0.0, 0.0)
        };
        let (mut w, mut h) = (
            measure("width").unwrap_or(0.0).abs(),
            measure("height").unwrap_or(0.0).abs(),
        );
        let mut mirrored = String::new();
        if &*n.name == "line" {
            let ends = |k| {
                let (a, b) = n.a(k)?.split_once(',')?;
                if inside {
                    pair(n.a(k))
                } else {
                    Some((length(a)?, length(b)?))
                }
            };
            let (a, b) = (ends("from")?, ends("to")?);
            (x, y, w, h) = (
                a.0.min(b.0),
                a.1.min(b.1),
                (a.0 - b.0).abs(),
                (a.1 - b.1).abs(),
            );
            if (b.0 < a.0) != (b.1 < a.1) {
                mirrored = "flip:y".into();
            }
        }
        if &*n.name == "group" {
            if deep >= DEEP {
                return None;
            }
            let from = pair(n.a("coordorigin")).unwrap_or((0.0, 0.0));
            let size = pair(n.a("coordsize")).unwrap_or((1000.0, 1000.0));
            let mut own = frame(x, y, w, h, style);
            own.kids.push(
                Node::made("chOff", Vec::new())
                    .with("x", &Node::long(from.0))
                    .with("y", &Node::long(from.1)),
            );
            own.kids.push(
                Node::made("chExt", Vec::new())
                    .with("cx", &Node::long(size.0.max(1.0)))
                    .with("cy", &Node::long(size.1.max(1.0))),
            );
            let mut kids = vec![Node::made("grpSpPr", vec![own])];
            for k in n.kids.iter().take(2000) {
                kids.extend(self.shape(k, true, deep + 1).map(|s| s.0));
            }
            return Some((Node::made("wgp", kids), (w, h)));
        }
        if !matches!(
            &*n.name,
            "shape" | "rect" | "roundrect" | "oval" | "line" | "image"
        ) {
            return None;
        }
        if n.r("hr") == Some("t") {
            // A line across the page.
            let hex = n.a("fillcolor").and_then(color).unwrap_or("A0A0A0".into());
            let props = vec![
                frame(
                    0.0,
                    0.0,
                    if w > 0.0 { w } else { 468.0 },
                    h.clamp(0.75, 20.0),
                    "",
                ),
                Node::made("prstGeom", Vec::new()).with("prst", "rect"),
                solid(&hex, None),
            ];
            let size = (if w > 0.0 { w } else { 468.0 }, h.clamp(0.75, 20.0));
            return Some((Node::made("wsp", vec![Node::made("spPr", props)]), size));
        }
        let kind = n.a("type").map(|t| t.trim_start_matches('#'));
        let behind = kind.and_then(|k| self.types.get(k).copied());
        let number = n
            .r("spt")
            .or_else(|| behind?.r("spt"))
            .unwrap_or_else(|| kind.and_then(|k| k.rsplit_once("_t")).map_or("1", |k| k.1));
        let shape = match &*n.name {
            "oval" => "ellipse",
            "roundrect" => "roundRect",
            "line" => "line",
            "rect" | "image" => "rect",
            _ => known(number),
        };
        let place = frame(
            x,
            y,
            w,
            h,
            if mirrored.is_empty() {
                style
            } else {
                &mirrored
            },
        );
        let mut props = vec![
            place,
            Node::made("prstGeom", Vec::new()).with("prst", shape),
        ];
        let picture = n.kid("imagedata");
        let own_picture =
            picture.and_then(|p| p.r("id").or_else(|| p.r("pict")).or_else(|| p.r("relid")));
        let said = |k: &str| n.a(k).or_else(|| behind?.a(k));
        let edge = n.kid("stroke");
        let edged = !no(said("stroked"))
            && !no(edge.and_then(|e| e.a("on")))
            && (own_picture.is_none()
                || said("stroked").is_some()
                || said("strokecolor").is_some());
        let words = n.kid("textpath").and_then(|t| t.a("string"));
        if let Some(words) = words.filter(|w| !w.trim().is_empty()) {
            self.word_art(n, words, (w, h));
            return Some((Node::made("wsp", Vec::new()), (w, h)));
        }
        if let Some(id) = own_picture {
            let p = picture?;
            let cut = |k| {
                let v = share(p.a(k)).unwrap_or(0.0).clamp(-5.0, 0.95);
                format!("{:.0}", v * 100_000.0)
            };
            let blip = vec![
                Node::made("blip", Vec::new()).with("r:embed", id),
                Node::made("srcRect", Vec::new())
                    .with("l", &cut("cropleft"))
                    .with("t", &cut("croptop"))
                    .with("r", &cut("cropright"))
                    .with("b", &cut("cropbottom")),
            ];
            if edged {
                props.push(self.edge(n, edge));
            }
            let pic = vec![Node::made("blipFill", blip), Node::made("spPr", props)];
            return Some((Node::made("pic", pic), (w, h)));
        }
        let fill = n.kid("fill");
        if !no(said("filled")) && !no(fill.and_then(|f| f.a("on"))) && shape != "line" {
            let hex = said("fillcolor").and_then(color).unwrap_or("FFFFFF".into());
            props.push(solid(&hex, share(fill.and_then(|f| f.a("opacity")))));
        }
        if edged {
            props.push(self.edge(n, edge));
        }
        let mut kids = vec![Node::made("spPr", props)];
        if let Some(text) = n.kid("textbox") {
            let inset = text.a("inset").unwrap_or_default();
            let mut room = inset.split(',').map(length);
            let usual = [7.2, 3.6, 7.2, 3.6];
            let mut body = Node::made("bodyPr", Vec::new());
            for (k, usual) in ["lIns", "tIns", "rIns", "bIns"].iter().zip(usual) {
                let v = room.next().flatten().unwrap_or(usual);
                body = body.with(k, &Node::long(v.clamp(0.0, 400.0)));
            }
            let anchor = part(style, "v-text-anchor").unwrap_or("top");
            body = body.with(
                "anchor",
                match anchor {
                    "middle" => "ctr",
                    "bottom" => "b",
                    _ => "t",
                },
            );
            kids.push(Node::made("txbx", text.kids.clone()));
            kids.push(body);
        }
        Some((Node::made("wsp", kids), (w, h)))
    }

    fn edge(&self, n: &Node, edge: Option<&Node>) -> Node {
        let hex = n
            .a("strokecolor")
            .or_else(|| edge?.a("color"))
            .and_then(color)
            .unwrap_or("000000".into());
        let wide = n
            .a("strokeweight")
            .or_else(|| edge?.a("weight"))
            .and_then(length)
            .unwrap_or(0.75);
        let mut kids = vec![solid(&hex, None)];
        if let Some(dash) = edge.and_then(|e| e.a("dashstyle")) {
            let dash = match dash {
                "solid" => "solid",
                "dot" | "1 1" => "sysDot",
                "longdash" => "lgDash",
                d if d.contains("dot") => "dashDot",
                _ => "dash",
            };
            kids.push(Node::made("prstDash", Vec::new()).with("val", dash));
        }
        for (own, name) in [("startarrow", "headEnd"), ("endarrow", "tailEnd")] {
            if let Some(kind) = edge.and_then(|e| e.a(own)) {
                let kind = match kind {
                    "block" => "triangle",
                    "classic" => "stealth",
                    "open" => "arrow",
                    k @ ("diamond" | "oval") => k,
                    _ => "none",
                };
                kids.push(Node::made(name, Vec::new()).with("type", kind));
            }
        }
        Node::made("ln", kids).with("w", &Node::long(wide.clamp(0.0, 200.0)))
    }

    /// Words as large as their frame, as a watermark across a page.
    fn word_art(&mut self, n: &Node, words: &str, (w, h): (f64, f64)) {
        let style = n
            .kid("textpath")
            .and_then(|t| t.a("style"))
            .unwrap_or_default();
        let font = part(style, "font-family").unwrap_or("Arial");
        let hex = n.a("fillcolor").and_then(color).unwrap_or("C0C0C0".into());
        let clear = share(n.kid("fill").and_then(|f| f.a("opacity"))).unwrap_or(1.0);
        let mut c = written(&hex).unwrap_or([0.75, 0.75, 0.75, 1.0]);
        c[3] = clear.clamp(0.0, 1.0);
        let turn = part(n.a("style").unwrap_or_default(), "rotation")
            .and_then(|r| r.parse::<f64>().ok())
            .unwrap_or(0.0);
        let text: String = words
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        self.letters.push(json!({
            "at": [0.0, 0.0, rounded(w), rounded(h)], "turn": rounded(turn % 360.0),
            "flip": [false, false], "paths": [],
            "drawing": {
                "view": [0.0, 0.0, rounded(w.max(1.0)), rounded(h.max(1.0))],
                "clips": [],
                "parts": [{
                    "t": text, "x": 0.0, "y": rounded(h * 0.82), "size": rounded(h * 1.05), "long": rounded(w),
                    "anchor": 0, "turn": 0.0, "color": crate::shapes::paint::told(c),
                    "font": font_name(font.trim_matches(['"', '\''])),
                    "bold": part(style, "font-weight") == Some("bold"),
                    "italic": part(style, "font-style") == Some("italic"),
                    "under": false, "struck": false, "clip": null,
                }],
            },
        }));
    }
}

pub(super) fn things(walk: &mut Walk<'_, '_>, n: &Node, around: &Around) -> Vec<Value> {
    let mut reading = Reading {
        types: HashMap::new(),
        letters: Vec::new(),
    };
    reading.types(n, 0);
    let mut all = Vec::new();
    for k in n.kids.iter().take(200) {
        let Some((shape, size)) = reading.shape(k, false, 0) else {
            continue;
        };
        if size.0 > 6000.0 || size.1 > 6000.0 || size.0 <= 0.0 && size.1 <= 0.0 {
            continue;
        }
        let letters = std::mem::take(&mut reading.letters);
        let shown = if letters.is_empty() {
            let data = Node::made("graphicData", vec![shape]);
            walk.board.graphic(&data, size)
        } else {
            Shown {
                items: letters,
                written: Vec::new(),
            }
        };
        let style = k.a("style").unwrap_or_default();
        let place = if &*k.name == "line" {
            line_at(k, style)
        } else {
            placed_by(style, k)
        };
        all.push(made(walk, size, shown, place, around));
    }
    all
}

/// A line says itself where it begins.
fn line_at(n: &Node, style: &str) -> Option<Value> {
    let mut place = placed_by(style, n)?;
    let end = |k: &str| {
        let (x, y) = n.a(k)?.split_once(',')?;
        Some((length(x)?, length(y)?))
    };
    let (a, b) = (end("from")?, end("to")?);
    place["x"]["by"] = json!(rounded(a.0.min(b.0)));
    place["y"]["by"] = json!(rounded(a.1.min(b.1)));
    Some(place)
}
