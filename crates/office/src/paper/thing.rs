//! What stands on a page beside its text or in a line of it: pictures, shapes, charts, boxes and
//! tables with a place of their own (ECMA-376 Part 1, 20.4 and 17.3.1.11).
use super::board::Shown;
use super::flow::{Around, Walk, some_long};
use super::look::{Ink, long, val, word};
use super::old;
use crate::hidden::plant;
use crate::shapes::rounded;
use crate::shapes::tree::Node;
use serde_json::{Value, json};

/// The largest a thing may be, and how far from its place, in points.
const LARGE: f64 = 6000.0;
/// How far up or down in the order in which things lie on each other.
const HIGHEST: f64 = 4_294_967_295.0;

fn kept(v: f64) -> f64 {
    rounded(v.clamp(-LARGE, LARGE))
}

pub(super) fn things(walk: &mut Walk<'_, '_>, n: &Node, around: &Around) -> Vec<Value> {
    if around.deep > 12 {
        walk.common.cut = true;
        return Vec::new();
    }
    if &*n.name == "drawing" {
        let all = n
            .kids
            .iter()
            .filter(|k| matches!(&*k.name, "inline" | "anchor"));
        return all.filter_map(|k| drawing(walk, k, around)).collect();
    }
    old::things(walk, n, around)
}

fn drawing(walk: &mut Walk<'_, '_>, n: &Node, around: &Around) -> Option<Value> {
    if n.kid("docPr").and_then(|d| d.on("hidden")) == Some(true) || n.on("hidden") == Some(true) {
        return None;
    }
    let extent = n.kid("extent")?;
    let size = (extent.pt("cx")?, extent.pt("cy")?);
    if !(0.0..=LARGE).contains(&size.0) || !(0.0..=LARGE).contains(&size.1) {
        return None;
    }
    let shown = walk.board.graphic(n.at(&["graphic", "graphicData"])?, size);
    let place = (&*n.name == "anchor").then(|| anchored(n));
    Some(made(walk, size, shown, place, around))
}

/// The colour of whatever is drawn where the words of a shape stand.
fn ground(items: &[Value], [x, y, w, h]: [f64; 4]) -> Ink {
    let middle = (x + w / 2.0, y + h / 2.0);
    items.iter().rev().find_map(|i| {
        let at = |k: usize| i["at"][k].as_f64().unwrap_or(0.0);
        let on = middle.0 >= at(0)
            && middle.0 <= at(0) + at(2)
            && middle.1 >= at(1)
            && middle.1 <= at(1) + at(3);
        let color = i["fill"]["color"].as_array().filter(|_| on)?;
        let part = |k: usize| color.get(k)?.as_f64();
        Some([
            part(0)? / 255.0,
            part(1)? / 255.0,
            part(2)? / 255.0,
            part(3)? / 1000.0,
        ])
    })
}

/// A thing with the words that are written in it.
pub(super) fn made(
    walk: &mut Walk<'_, '_>,
    size: (f64, f64),
    shown: Shown,
    place: Option<Value>,
    around: &Around,
) -> Value {
    let inner = Around {
        deep: around.deep + 1,
        ..Around::default()
    };
    let boxes: Vec<_> = shown
        .written
        .into_iter()
        .map(|w| {
            let inner = Around {
                ground: ground(&shown.items, w.at),
                ..inner.clone()
            };
            let blocks = walk.blocks(&w.body.kids, &inner);
            json!({
                "at": w.at.map(kept), "turn": rounded(w.turn), "frame": w.frame, "blocks": blocks,
            })
        })
        .collect();
    json!({
        "size": [rounded(size.0), rounded(size.1)],
        "items": shown.items,
        "boxes": boxes,
        "place": place,
    })
}

fn from_x(said: &str) -> &'static str {
    match said {
        "page" => "page",
        "margin" | "insideMargin" | "outsideMargin" => "margin",
        "leftMargin" => "before",
        "rightMargin" => "behind",
        "character" => "sign",
        _ => "column",
    }
}
fn from_y(said: &str) -> &'static str {
    match said {
        "page" => "page",
        "margin" => "margin",
        "topMargin" => "before",
        "bottomMargin" => "behind",
        _ => "text",
    }
}
fn side(said: Option<&str>) -> u8 {
    match said {
        Some("left" | "top" | "inside") => 1,
        Some("center") => 2,
        Some("right" | "bottom" | "outside") => 3,
        _ => 0,
    }
}

fn anchored(n: &Node) -> Value {
    let along = |name: &str, down: bool| {
        // A share of the page may stand beside the length it came to when it was saved.
        let own = n.kid(name).or_else(|| {
            n.all("AlternateContent")
                .flat_map(|a| &a.kids)
                .find_map(|k| k.kid(name))
        });
        let from = own.and_then(|o| o.a("relativeFrom")).unwrap_or_default();
        let by = own
            .and_then(|o| o.kid("posOffset"))
            .and_then(|o| o.text.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            / 12_700.0;
        let to = own.and_then(|o| o.kid("align")).map(|a| a.text.trim());
        json!({
            "from": if down { from_y(from) } else { from_x(from) },
            "to": side(to),
            "by": kept(by),
        })
    };
    let wrap = n.kids.iter().find(|k| k.name.starts_with("wrap"));
    let kind = match wrap.map(|w| &*w.name) {
        Some("wrapSquare" | "wrapTight" | "wrapThrough") => 1,
        Some("wrapTopAndBottom") => 2,
        _ => 0,
    };
    let away = ["distT", "distR", "distB", "distL"].map(|k| {
        let own = wrap.and_then(|w| w.pt(k)).or_else(|| n.pt(k));
        rounded(own.unwrap_or(0.0).clamp(0.0, 400.0))
    });
    json!({
        "x": along("positionH", false),
        "y": along("positionV", true),
        "wrap": if plant("paper-words-under-pictures") { 0 } else { kind },
        "side": match wrap.and_then(|w| w.a("wrapText")) { Some("left") => 1, Some("right") => 2, _ => 0 },
        "under": n.on("behindDoc") == Some(true) && kind == 0,
        "z": n.n("relativeHeight").unwrap_or(0.0).clamp(-HIGHEST, HIGHEST),
        "away": away,
    })
}

/// A frame around paragraphs is only one where it says where it stands or how wide it is.
pub(super) fn frame(n: &Node) -> bool {
    [
        "x", "y", "xAlign", "yAlign", "w", "dropCap", "hAnchor", "vAnchor",
    ]
    .iter()
    .any(|k| word(n, k).is_some())
}

fn standing(
    n: &Node,
    (x, y): (&str, &str),
    (to_x, to_y): (&str, &str),
    (from_x, from_y): (&str, &str),
    away: [f64; 4],
) -> Value {
    let along = |by: &str, to: &str| (side(word(n, to)), long(n, by).unwrap_or(0.0));
    let (h, v) = (along(x, to_x), along(y, to_y));
    let from = |said: &str, down: bool| match (said, down) {
        ("page", _) => "page",
        ("margin", _) => "margin",
        // At the top or the bottom of what, if not of the page: nothing in the text is meant.
        (_, true) if v.0 > 0 => "margin",
        (_, true) => "text",
        _ => "column",
    };
    json!({
        "x": {"from": from(from_x.trim(), false), "to": h.0, "by": kept(h.1)},
        "y": {"from": from(from_y.trim(), true), "to": v.0, "by": kept(v.1)},
        "wrap": 1,
        "side": 0,
        "under": false,
        "z": 0,
        "away": away.map(rounded),
    })
}

fn boxed(size: (f64, f64), place: Value, blocks: Vec<Value>) -> Value {
    json!({
        "size": [kept(size.0), kept(size.1)],
        "items": [],
        "boxes": [{
            "at": [0.0, 0.0, kept(size.0), kept(size.1)], "turn": 0.0, "frame": null, "blocks": blocks,
        }],
        "place": place,
    })
}

/// Paragraphs in a frame of old kind. A width or height of 0 is as much as they need.
pub(super) fn framed(n: &Node, blocks: Vec<Value>) -> Value {
    let size = (
        some_long(n, "w").unwrap_or(0.0),
        some_long(n, "h").unwrap_or(0.0),
    );
    let (h, v) = (
        long(n, "hSpace").unwrap_or(0.0).clamp(0.0, 400.0),
        long(n, "vSpace").unwrap_or(0.0).clamp(0.0, 400.0),
    );
    let mut place = standing(
        n,
        ("x", "y"),
        ("xAlign", "yAlign"),
        (
            word(n, "hAnchor").unwrap_or_default(),
            word(n, "vAnchor").unwrap_or_default(),
        ),
        [v, h, v, h],
    );
    if word(n, "dropCap").is_some_and(|d| d != "none") {
        // A large first letter stands in the text and pushes its lines aside.
        place["y"] = json!({"from": "text", "to": 0, "by": 0.0});
        place["wrap"] = json!(3);
    } else if word(n, "wrap") == Some("notBeside") {
        place["wrap"] = json!(2);
    }
    boxed(size, place, blocks)
}

/// A table with a place of its own.
pub(super) fn floating(n: &Node, wide: f64, table: Value) -> Value {
    let away = [
        "topFromText",
        "rightFromText",
        "bottomFromText",
        "leftFromText",
    ]
    .map(|k| long(n, k).unwrap_or(0.0).clamp(0.0, 400.0));
    // Unlike a frame, a table that says nothing stands from the margin.
    let lost = plant("paper-table-anchor-lost");
    let from = (
        word(n, "horzAnchor").filter(|_| !lost).unwrap_or_default(),
        word(n, "vertAnchor").filter(|_| !lost).unwrap_or("margin"),
    );
    let place = standing(
        n,
        ("tblpX", "tblpY"),
        ("tblpXSpec", "tblpYSpec"),
        from,
        away,
    );
    boxed((wide, 0.0), place, vec![table])
}

/// A number of a style written as in a web page: `width:12pt`.
pub(super) fn part<'a>(style: &'a str, key: &str) -> Option<&'a str> {
    style.split(';').find_map(|p| {
        let (k, v) = p.split_once(':')?;
        (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim())
    })
}
pub(super) fn placed_by(style: &str, n: &Node) -> Option<Value> {
    if part(style, "position") != Some("absolute") {
        return None;
    }
    let wrap = n.kid("wrap").and_then(|w| w.a("type").or_else(|| val(w)));
    let along = |by: &str, to: &str, from: &str, down: bool| {
        let said = part(style, from).unwrap_or(if down { "text" } else { "column" });
        let said = match said {
            "left-margin-area" => "leftMargin",
            "right-margin-area" => "rightMargin",
            "top-margin-area" => "topMargin",
            "bottom-margin-area" => "bottomMargin",
            "char" => "character",
            said => said,
        };
        json!({
            "from": if down { from_y(said) } else { from_x(said) },
            "to": side(part(style, to)),
            "by": kept(part(style, by).and_then(old::length).unwrap_or(0.0)),
        })
    };
    let kind = match wrap {
        Some("square" | "tight" | "through") => 1,
        Some("topAndBottom") => 2,
        _ => 0,
    };
    let deep = part(style, "z-index").and_then(|z| z.parse::<f64>().ok());
    let away = |k: &str| {
        let own = part(style, k).and_then(old::length).unwrap_or(9.0);
        rounded(own.clamp(0.0, 400.0))
    };
    Some(json!({
        "x": along("margin-left", "mso-position-horizontal", "mso-position-horizontal-relative", false),
        "y": along("margin-top", "mso-position-vertical", "mso-position-vertical-relative", true),
        "wrap": kind,
        "side": 0,
        "under": kind == 0 && deep.is_some_and(|z| z < 0.0),
        "z": deep.filter(|z| z.is_finite()).unwrap_or(0.0).clamp(-HIGHEST, HIGHEST),
        "away": if kind == 1 {
            [0.0, away("mso-wrap-distance-right"), 0.0, away("mso-wrap-distance-left")]
        } else {
            [0.0; 4]
        },
    }))
}
