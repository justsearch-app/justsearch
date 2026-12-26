//! Colours, fills and lines of DrawingML (ECMA-376 Part 1, 20.1), resolved against a theme.
use super::tree::Node;
use crate::units;
use serde_json::{Value, json};
use std::collections::HashMap;

/// Red, green, blue and how much covers what lies under it, each 0 to 1.
pub(crate) type Color = [f64; 4];

#[derive(Default, Clone)]
pub(crate) struct Theme {
    colors: HashMap<String, Color>,
    major: Fonts,
    minor: Fonts,
    fills: Vec<Node>,
    grounds: Vec<Node>,
    lines: Vec<Node>,
    effects: Vec<Node>,
}
#[derive(Default, Clone)]
struct Fonts {
    latin: String,
    asian: String,
}
impl Theme {
    pub fn read(tree: &Node) -> Self {
        let mut theme = Self::default();
        // What a chart brings along of its own says the same without the element around it.
        let all = if &*tree.name == "themeOverride" {
            tree
        } else if let Some(all) = tree.kid("themeElements") {
            all
        } else {
            return theme;
        };
        for slot in all.kid("clrScheme").map_or(&[][..], |s| &s.kids) {
            if let Some(c) = slot.kids.first().and_then(plain) {
                theme.colors.insert(slot.name.to_string(), c);
            }
        }
        let fonts = |name| {
            let set = all.at(&["fontScheme", name]);
            let face = |kind| {
                set.and_then(|s| s.kid(kind))
                    .and_then(|f| f.a("typeface"))
                    .unwrap_or_default()
                    .to_owned()
            };
            Fonts {
                latin: face("latin"),
                asian: face("ea"),
            }
        };
        (theme.major, theme.minor) = (fonts("majorFont"), fonts("minorFont"));
        let list = |name| {
            all.at(&["fmtScheme", name])
                .map_or_else(Vec::new, |l| l.kids.clone())
        };
        theme.fills = list("fillStyleLst");
        theme.grounds = list("bgFillStyleLst");
        theme.lines = list("lnStyleLst");
        theme.effects = list("effectStyleLst");
        theme
    }
    /// This theme with what a chart says otherwise.
    pub fn with(&self, other: &Node) -> Self {
        let own = Self::read(other);
        let mut theme = self.clone();
        theme.colors.extend(own.colors);
        if !own.minor.latin.is_empty() {
            (theme.major, theme.minor) = (own.major, own.minor);
        }
        theme
    }
    /// A colour by the name of its place in the theme.
    pub fn color(&self, slot: &str) -> Option<Color> {
        self.colors.get(slot).copied()
    }
    /// The font a name stands for: `+mj-lt` is the theme's font for headings.
    pub fn font<'a>(&'a self, name: &'a str) -> &'a str {
        match name {
            "+mj-lt" | "+mj-cs" => &self.major.latin,
            "+mn-lt" | "+mn-cs" => &self.minor.latin,
            "+mj-ea" => &self.major.asian,
            "+mn-ea" => &self.minor.asian,
            name => name,
        }
    }
    /// A fill of the theme by its number: from 1001 on those for backgrounds.
    pub fn fill(&self, number: f64) -> Option<&Node> {
        let n = number as usize;
        if n > 1000 {
            self.grounds.get(n - 1001)
        } else {
            self.fills.get(n.checked_sub(1)?)
        }
    }
    pub fn effect(&self, number: f64) -> Option<&Node> {
        self.effects
            .get((number as usize).checked_sub(1)?)?
            .kid("effectLst")
    }
    pub fn line(&self, number: f64) -> Option<&Node> {
        self.lines.get((number as usize).checked_sub(1)?)
    }
}

/// What the colours of one slide are resolved with.
pub(crate) struct Look<'a> {
    pub theme: &'a Theme,
    /// Which colour of the theme stands for text, background and so on.
    pub map: &'a HashMap<String, String>,
}

/// A colour told as one number, and back.
pub(crate) fn hex(v: u32) -> Color {
    let part = |shift: u32| f64::from((v >> shift) & 255) / 255.0;
    [part(16), part(8), part(0), 1.0]
}
pub(crate) fn number(c: [f64; 3]) -> u32 {
    let part = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    part(c[0]) << 16 | part(c[1]) << 8 | part(c[2])
}
pub(crate) fn written(said: &str) -> Option<Color> {
    units::rgb(said).map(hex)
}
/// How the lines of a dash are called in a drawing.
pub(super) fn dash(name: &str) -> u8 {
    match name {
        "dot" | "sysDot" => 1,
        "dash" | "sysDash" => 2,
        "lgDash" => 3,
        "dashDot" | "sysDashDot" | "lgDashDot" | "lgDashDotDot" | "sysDashDotDot" => 4,
        _ => 0,
    }
}
/// A colour that needs no theme.
fn plain(n: &Node) -> Option<Color> {
    match &*n.name {
        "srgbClr" => written(n.a("val")?),
        "sysClr" => n.a("lastClr").and_then(written).or_else(|| {
            Some(hex(if n.a("val")? == "window" {
                0xff_ffff
            } else {
                0
            }))
        }),
        "prstClr" => units::named(n.a("val")?).map(hex),
        "scrgbClr" => {
            let part = |k| Some(curved(n.share(k)?.clamp(0.0, 1.0)));
            Some([part("r")?, part("g")?, part("b")?, 1.0])
        }
        "hslClr" => {
            let [r, g, b] = from_hsl([
                n.n("hue")? / 21_600_000.0,
                n.share("sat")?.clamp(0.0, 1.0),
                n.share("lum")?.clamp(0.0, 1.0),
            ]);
            Some([r, g, b, 1.0])
        }
        _ => None,
    }
}
/// From light as it adds up to light as it is written, and back.
fn curved(v: f64) -> f64 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}
fn straight(v: f64) -> f64 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
pub(crate) fn to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (sum, d) = (max + min, max - min);
    if d <= 0.0 {
        return [0.0, 0.0, sum / 2.0];
    }
    let s = if sum > 1.0 { d / (2.0 - sum) } else { d / sum };
    let h = if max <= r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max <= g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, s, sum / 2.0]
}
pub(crate) fn from_hsl([h, s, l]: [f64; 3]) -> [f64; 3] {
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let part = |t: f64| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [part(h + 1.0 / 3.0), part(h), part(h - 1.0 / 3.0)]
}

const CHOICES: [&str; 6] = [
    "srgbClr",
    "schemeClr",
    "sysClr",
    "prstClr",
    "scrgbClr",
    "hslClr",
];

impl Look<'_> {
    pub fn scheme(&self, name: &str) -> Option<Color> {
        let slot = self.map.get(name).map_or(name, String::as_str);
        let slot = match slot {
            "tx1" => "dk1",
            "tx2" => "dk2",
            "bg1" => "lt1",
            "bg2" => "lt2",
            slot => slot,
        };
        self.theme.color(slot)
    }
    /// The colour an element holds. `own` is the colour of the shape a theme's fill is used for.
    pub fn color(&self, holder: &Node, own: Option<Color>) -> Option<Color> {
        let n = holder.kids.iter().find(|k| CHOICES.contains(&&*k.name))?;
        let mut c = if &*n.name == "schemeClr" {
            match n.a("val")? {
                "phClr" => own?,
                name => self.scheme(name)?,
            }
        } else {
            plain(n)?
        };
        for change in &n.kids {
            changed(&mut c, change);
        }
        Some(c)
    }
}

fn changed(c: &mut Color, change: &Node) {
    let rgb = [c[0], c[1], c[2]];
    let Some(v) = change.share("val") else {
        if &*change.name == "gray" {
            let v = 0.3 * rgb[0] + 0.59 * rgb[1] + 0.11 * rgb[2];
            c[..3].fill(v);
        } else if &*change.name == "inv" {
            c[..3].iter_mut().for_each(|v| *v = 1.0 - *v);
        }
        return;
    };
    let mut hsl = |at: usize, f: &dyn Fn(f64) -> f64| {
        let mut all = to_hsl(rgb);
        all[at] = f(all[at]).clamp(0.0, 1.0);
        c[..3].copy_from_slice(&from_hsl(all));
    };
    match &*change.name {
        "lumMod" => hsl(2, &|l| l * v),
        "lumOff" => hsl(2, &|l| l + v),
        "lum" => hsl(2, &|_| v),
        "satMod" => hsl(1, &|s| s * v),
        "satOff" => hsl(1, &|s| s + v),
        "sat" => hsl(1, &|_| v),
        "alpha" => c[3] = v.clamp(0.0, 1.0),
        "alphaMod" => c[3] = (c[3] * v).clamp(0.0, 1.0),
        "alphaOff" => c[3] = (c[3] + v).clamp(0.0, 1.0),
        "shade" => c[..3]
            .iter_mut()
            .for_each(|x| *x = curved((straight(*x) * v).clamp(0.0, 1.0))),
        "tint" => c[..3]
            .iter_mut()
            .for_each(|x| *x = curved((straight(*x) * v + 1.0 - v).clamp(0.0, 1.0))),
        _ => {}
    }
}

/// As the window takes it: 0 to 255, and the cover in thousandths.
pub(crate) fn told(c: Color) -> Value {
    let part = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    json!([
        part(c[0]),
        part(c[1]),
        part(c[2]),
        (c[3].clamp(0.0, 1.0) * 1000.0).round() as u32
    ])
}

pub(crate) enum Fill<'a> {
    /// Said to be empty, which ends the search for one.
    None,
    Color(Color),
    /// Places from 0 to 1 with their colours, the direction in degrees, and whether from a middle.
    /// Its colours, the way they run, or where they spread from as shares of its width and height.
    Blend(Vec<(f64, Color)>, f64, Option<(f64, f64)>),
    Picture(&'a Node),
    /// That of the group around it.
    Group,
}

impl Look<'_> {
    /// The shadow of a shape turned by `turn` degrees, whose nearest effects are these.
    pub fn shadow(&self, near: Option<&Node>, style: Option<&Node>, turn: f64) -> Value {
        let named = style.and_then(|s| s.kid("effectRef"));
        let own = named.and_then(|r| self.color(r, None));
        let from_theme = || named.and_then(|r| self.theme.effect(r.n("idx")?));
        let Some(shadow) = near.or_else(from_theme).and_then(|e| e.kid("outerShdw")) else {
            return Value::Null;
        };
        let Some(c) = self.color(shadow, own) else {
            return Value::Null;
        };
        let part = |k| shadow.pt(k).unwrap_or(0.0).clamp(0.0, 200.0);
        let mut angle = shadow.n("dir").unwrap_or(0.0) / 60_000.0;
        // It falls where the light sends it, unless it is said to turn with its shape.
        if shadow.on("rotWithShape") == Some(false) {
            angle -= turn;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        let far = part("dist");
        let round = super::words::rounded;
        json!({"x": round(far * cos), "y": round(far * sin), "blur": round(part("blurRad")), "color": told(c)})
    }
    pub fn fill<'a>(&self, holder: &'a Node, own: Option<Color>) -> Option<Fill<'a>> {
        holder.kids.iter().find_map(|k| self.filled(k, own))
    }
    pub fn filled<'a>(&self, k: &'a Node, own: Option<Color>) -> Option<Fill<'a>> {
        Some(match &*k.name {
            "noFill" => Fill::None,
            "solidFill" => self.color(k, own).map_or(Fill::None, Fill::Color),
            "gradFill" => {
                let mut stops: Vec<_> = k
                    .kid("gsLst")?
                    .all("gs")
                    .take(64)
                    .filter_map(|g| Some((g.share("pos")?.clamp(0.0, 1.0), self.color(g, own)?)))
                    .collect();
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                let round = k.kid("path").map(|p| {
                    let r = p.kid("fillToRect");
                    let part =
                        |k: &str| r.and_then(|r| r.share(k)).unwrap_or(0.0).clamp(-10.0, 10.0);
                    let at = |a: &str, b: &str| (part(a) + 1.0 - part(b)) / 2.0;
                    if crate::hidden::plant("slides-blend-from-the-middle") {
                        (0.5, 0.5)
                    } else {
                        (at("l", "r"), at("t", "b"))
                    }
                });
                let angle = k.kid("lin").and_then(|l| l.n("ang")).unwrap_or(0.0) / 60_000.0;
                match stops.len() {
                    0 => return None,
                    1 => Fill::Color(stops.first()?.1),
                    _ => Fill::Blend(stops, angle.rem_euclid(360.0), round),
                }
            }
            // Two colours in a fine pattern, seen from where a slide is read.
            "pattFill" => {
                let part = |name| k.kid(name).and_then(|c| self.color(c, own));
                let (front, back) = (part("fgClr"), part("bgClr"));
                let share = match k.a("prst").unwrap_or_default() {
                    p if p.starts_with("pct") => {
                        p.get(3..).and_then(|n| n.parse().ok()).unwrap_or(50.0) / 100.0
                    }
                    p if p.starts_with("dk") || p.starts_with("wd") => 0.5,
                    _ => 0.25,
                };
                match (front, back) {
                    (Some(f), Some(b)) => {
                        let mix = |i: usize| f[i] * share + b[i] * (1.0 - share);
                        Fill::Color([mix(0), mix(1), mix(2), mix(3)])
                    }
                    (Some(c), _) | (_, Some(c)) => Fill::Color(c),
                    _ => Fill::None,
                }
            }
            "blipFill" => Fill::Picture(k),
            "grpFill" => Fill::Group,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_of_the_theme_is_made_lighter_and_darker_as_the_file_says() {
        let l = crate::Limits::default();
        let read = |xml: &str| Node::read(xml, &l).unwrap_or_default();
        let theme = Theme::read(&read(
            "<t><themeElements><clrScheme><dk1><sysClr val=\"windowText\" lastClr=\"000000\"/></dk1>\
             <accent1><srgbClr val=\"4472C4\"/></accent1></clrScheme></themeElements></t>",
        ));
        let map = HashMap::from([("tx1".to_owned(), "dk1".to_owned())]);
        let look = Look {
            theme: &theme,
            map: &map,
        };
        let color = |inner: &str| {
            look.color(&read(&format!("<f>{inner}</f>")), None)
                .map(told)
        };
        assert_eq!(
            color("<schemeClr val=\"tx1\"/>"),
            Some(json!([0, 0, 0, 1000]))
        );
        // The lighter kinds PowerPoint offers for this blue are 8FAADC and DAE3F3.
        assert_eq!(
            color(
                "<schemeClr val=\"accent1\"><lumMod val=\"60000\"/><lumOff val=\"40000\"/></schemeClr>"
            ),
            Some(json!([143, 170, 220, 1000]))
        );
        assert_eq!(
            color(
                "<schemeClr val=\"accent1\"><lumMod val=\"20000\"/><lumOff val=\"80000\"/></schemeClr>"
            ),
            Some(json!([218, 227, 243, 1000]))
        );
        assert_eq!(
            color("<srgbClr val=\"FF0000\"><alpha val=\"50%\"/></srgbClr>"),
            Some(json!([255, 0, 0, 500]))
        );
        assert_eq!(color("<srgbClr val=\"FF00\"/>"), None);
    }
}
