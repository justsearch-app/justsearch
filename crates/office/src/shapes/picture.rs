//! Pictures: which one, how much of it is seen, and in what tone.
use super::graphic::lost;
use super::layer::{Layer, Making};
use super::outline::outline;
use super::place::{Group, Place, at};
use super::rounded;
use super::tree::Node;
use crate::hidden::plant;
use serde_json::{Value, json};

impl Layer<'_> {
    pub fn numbered(&self, blip: &Node, making: &mut Making<'_>) -> Option<usize> {
        let id = blip.kid("blip")?.r("embed")?;
        let name = self.part.link(id)?;
        making.number(name, None)
    }

    /// The drawing a picture names, where it is kept as orders. Its own pictures get numbers.
    pub fn drawing(&self, blip: &Node, making: &mut Making<'_>) -> Option<Value> {
        let name = self.part.link(blip.kid("blip")?.r("embed")?)?;
        let drawing = making.metafiles.get(name)?.clone();
        making.strokes = making.strokes.checked_sub(drawing.weight)?;
        let mut parts = drawing.parts.clone();
        for part in &mut parts {
            if let Some(n) = part["picture"].as_u64() {
                part["picture"] = json!(making.number(name, Some(n as usize))?);
            }
        }
        // Cut away, less of it is seen in the same frame.
        let ([l, t, r, b], [x, y, w, h]) = (cut(blip), drawing.view);
        let view = [x + l * w, y + t * h, w * (1.0 - l - r), h * (1.0 - t - b)];
        parts.retain(|p| seen(p, view));
        Some(json!({"view": view.map(rounded), "parts": parts, "clips": drawing.clips}))
    }

    pub fn picture(&self, s: &Node, groups: &[Group], making: &mut Making<'_>) {
        let props = s.kid("spPr");
        let chain = self.framed_after(s);
        let Some(place) = Self::place(props, &chain)
            .map(|p| p.within(groups))
            .filter(Place::sound)
        else {
            return;
        };
        self.pictured(s, place, making);
    }

    pub fn pictured(&self, s: &Node, place: Place, making: &mut Making<'_>) {
        let props = s.kid("spPr");
        let Some(blip) = s.kid("blipFill") else {
            return;
        };
        let line = self.line(props, &[], s.kid("style"));
        let drawing = self.drawing(blip, making);
        let effects = props.and_then(|p| p.kid("effectLst"));
        let shadow = self.look.shadow(effects, s.kid("style"), place.turn);
        let n = self.numbered(blip, making);
        if drawing.is_none() && n.is_none() {
            return lost(&place, "picture", Vec::new(), making);
        }
        let outline = outline(props, place.size.0, place.size.1);
        // What shows through a picture that has clear parts.
        let under = props
            .and_then(|p| self.look.fill(p, None))
            .map_or(Value::Null, |f| self.paint(f, None, making));
        let under = Some(under).filter(|u| u.get("drawing").is_none());
        making.items.push(json!({
            "at": at(&place),
            "turn": rounded(place.turn),
            "flip": [place.flip.0, place.flip.1],
            "paths": outline.paths.iter().map(|p| json!({
                "d": p.d.iter().map(|v| rounded(*v)).collect::<Vec<_>>(),
                "fill": p.fill,
                "light": 0.0,
                "line": p.line,
            })).collect::<Vec<_>>(),
            "fill": match drawing {
                Some(_) => json!(under),
                None => json!({"picture": n, "cut": cut(blip), "clear": clear(blip), "tile": false}),
            },
            "under": under,
            "line": line,
            "drawing": drawing,
            "tone": tone(blip),
            "shadow": shadow,
        }));
    }
}

/// Words beside what is seen of a drawing are on no slide: nothing may point at them.
fn seen(part: &Value, [left, top, wide, high]: [f64; 4]) -> bool {
    let n = |k: &str| part.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (y, size) = (n("y"), n("size"));
    let long = n("long").max(size);
    let x = n("x") - long * [0.0, 0.5, 1.0][(n("anchor") as usize).min(2)];
    part.get("t").is_none()
        || n("turn") != 0.0
        || plant("slides-words-beside-a-drawing")
        || y > top && y - size < top + high && x < left + wide && x + long > left
}
/// How much of a picture is cut away: left, top, right, bottom, in shares.
pub(super) fn cut(blip: &Node) -> [f64; 4] {
    let part = |k| {
        blip.kid("srcRect")
            .and_then(|r| r.share(k))
            .unwrap_or(0.0)
            .clamp(-10.0, 0.99)
    };
    let mut cut = ["l", "t", "r", "b"].map(part);
    // A picture that fills less or more than its frame.
    if let Some(f) = blip.at(&["stretch", "fillRect"]) {
        let out = |k| f.share(k).unwrap_or(0.0).clamp(-10.0, 0.49);
        let (l, t, r, b) = (out("l"), out("t"), out("r"), out("b"));
        let (w, h) = (
            (1.0 - cut[0] - cut[2]) / (1.0 - l - r),
            (1.0 - cut[1] - cut[3]) / (1.0 - t - b),
        );
        cut = [
            cut[0] - l * w,
            cut[1] - t * h,
            cut[2] - r * w,
            cut[3] - b * h,
        ];
    }
    cut.map(|v| (v * 1e5).round() / 1e5)
}
/// Brighter or darker by a share, with more or less contrast, and in greys.
fn tone(blip: &Node) -> Value {
    let Some(own) = blip.kid("blip") else {
        return Value::Null;
    };
    let lum = own.kid("lum");
    let part = |k| lum.and_then(|l| l.share(k)).unwrap_or(0.0).clamp(-1.0, 1.0);
    let (bright, contrast) = (part("bright"), part("contrast"));
    let grey = own.kid("grayscl").is_some();
    if grey || bright != 0.0 || contrast != 0.0 {
        json!([rounded(bright), rounded(contrast), grey])
    } else {
        Value::Null
    }
}
/// How much of a picture is there, in thousandths.
pub(super) fn clear(blip: &Node) -> u32 {
    let amount = blip
        .at(&["blip", "alphaModFix"])
        .and_then(|a| a.share("amt"))
        .unwrap_or(1.0);
    (amount.clamp(0.0, 1.0) * 1000.0).round() as u32
}
