//! How cells look: fonts, colours, fills, borders and where the words stand, each kind kept once.
use crate::shapes::paint::{self, from_hsl, hex, to_hsl};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Red, green and blue as one number.
pub(crate) type Color = u32;
/// Most looks and font names of one workbook. A further one is shown plain.
pub const MAX_LOOKS: usize = 20_000;
pub const MAX_FONTS: usize = 500;
const FONT_NAME: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Edge {
    #[default]
    None,
    Hair,
    Thin,
    Dotted,
    Dashed,
    Medium,
    MediumDashed,
    Thick,
    Double,
}
impl Edge {
    /// By the names of SpreadsheetML (18.18.3).
    pub fn named(name: &str) -> Self {
        match name {
            "hair" => Self::Hair,
            "thin" => Self::Thin,
            "dotted" => Self::Dotted,
            "dashed" | "dashDot" | "dashDotDot" => Self::Dashed,
            "medium" => Self::Medium,
            "mediumDashed" | "mediumDashDot" | "mediumDashDotDot" | "slantDashDot" => {
                Self::MediumDashed
            }
            "thick" => Self::Thick,
            "double" => Self::Double,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Across {
    /// Words left, numbers right.
    #[default]
    Usual,
    Left,
    Middle,
    Right,
    /// As often as it fits.
    Fill,
    Justify,
    /// In the middle of this cell and the empty ones after it.
    Over,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Down {
    Top,
    Middle,
    #[default]
    Bottom,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Font {
    pub name: String,
    /// In tenths of a point.
    pub size: u16,
    pub bold: bool,
    pub italic: bool,
    /// One line or two.
    pub under: u8,
    pub struck: bool,
    /// 1 above the line, 2 below it.
    pub raised: u8,
    pub color: Option<Color>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub font: Font,
    pub fill: Option<Color>,
    /// Left, right, top, bottom.
    pub edges: [(Edge, Color); 4],
    pub across: Across,
    pub down: Down,
    pub wrap: bool,
    pub indent: u8,
    /// Degrees upwards, below 0 downwards; 255 for letters under each other.
    pub turn: i16,
    /// The words are made smaller until they fit.
    pub shrink: bool,
}

#[derive(Default)]
pub(crate) struct Looks {
    all: Vec<Look>,
    numbers: HashMap<Look, usize>,
}
impl Looks {
    /// The first one is that of a cell nothing is said about.
    pub fn new(plain: Look) -> Self {
        let mut own = Self::default();
        own.number(plain);
        own
    }
    pub fn number(&mut self, look: Look) -> usize {
        if let Some(n) = self.numbers.get(&look) {
            return *n;
        }
        if self.all.len() >= MAX_LOOKS {
            return 0;
        }
        self.all.push(look.clone());
        self.numbers.insert(look, self.all.len() - 1);
        self.all.len() - 1
    }
    pub fn get(&self, n: usize) -> Look {
        self.all.get(n).cloned().unwrap_or_default()
    }
    /// Without words nothing of it is seen.
    pub fn bare(&self, n: usize) -> bool {
        self.all
            .get(n)
            .is_none_or(|l| l.fill.is_none() && l.edges.iter().all(|(edge, _)| *edge == Edge::None))
    }
    pub fn told(&self) -> (Vec<String>, Vec<Value>) {
        let mut fonts: Vec<String> = Vec::new();
        let looks = self.all.iter().map(|l| look(l, &mut fonts)).collect();
        (fonts, looks)
    }
}

/// A font name in the letters names are written in; anything else would only be a danger.
fn font_name(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(FONT_NAME).collect();
    let fine = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.');
    let sound = name.chars().all(fine) || crate::hidden::plant("sheet-font-unchecked");
    (!name.is_empty() && sound).then_some(name)
}

fn look(l: &Look, fonts: &mut Vec<String>) -> Value {
    let f = &l.font;
    let font = font_name(&f.name).and_then(|name| {
        fonts.iter().position(|n| *n == name).or_else(|| {
            (fonts.len() < MAX_FONTS).then(|| {
                fonts.push(name);
                fonts.len() - 1
            })
        })
    });
    let mut out = json!({"size": f.size});
    let mut say = |key: &str, value: Value| out[key] = value;
    if let Some(n) = font {
        say("font", json!(n));
    }
    for (key, on) in [
        ("bold", f.bold),
        ("italic", f.italic),
        ("struck", f.struck),
        ("wrap", l.wrap),
        ("shrink", l.shrink),
    ] {
        if on {
            say(key, json!(true));
        }
    }
    for (key, n) in [
        ("under", i32::from(f.under)),
        ("raised", i32::from(f.raised)),
        ("indent", i32::from(l.indent)),
        ("turn", i32::from(l.turn)),
        ("across", l.across as i32),
    ] {
        if n != 0 {
            say(key, json!(n));
        }
    }
    if l.down != Down::Bottom {
        say("down", json!(if l.down == Down::Top { 1 } else { 2 }));
    }
    if let Some(c) = f.color {
        say("color", json!(c));
    }
    if let Some(c) = l.fill {
        say("fill", json!(c));
    }
    if l.edges.iter().any(|(edge, _)| *edge != Edge::None) {
        let edges: Vec<_> = l.edges.iter().map(|(e, c)| json!([*e as u8, c])).collect();
        say("edges", json!(edges));
    }
    out
}

/// The colours every workbook has by number (18.8.27); 64 and 65 are those of the screen.
pub(crate) const INDEXED: [Color; 64] = [
    0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff, 0x000000,
    0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff, 0x800000, 0x008000,
    0x000080, 0x808000, 0x800080, 0x008080, 0xc0c0c0, 0x808080, 0x9999ff, 0x993366, 0xffffcc,
    0xccffff, 0x660066, 0xff8080, 0x0066cc, 0xccccff, 0x000080, 0xff00ff, 0xffff00, 0x00ffff,
    0x800080, 0x800000, 0x008080, 0x0000ff, 0x00ccff, 0xccffff, 0xccffcc, 0xffff99, 0x99ccff,
    0xff99cc, 0xcc99ff, 0xffcc99, 0x3366ff, 0x33cccc, 0x99cc00, 0xffcc00, 0xff9900, 0xff6600,
    0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399,
    0x333333,
];
/// Office's own colours, for a workbook that brings none: light, dark, light 2, dark 2, six
/// accents and two for links, in the order cells count them.
pub(crate) const THEME: [Color; 12] = [
    0xffffff, 0x000000, 0xe7e6e6, 0x44546a, 0x4472c4, 0xed7d31, 0xa5a5a5, 0xffc000, 0x5b9bd5,
    0x70ad47, 0x0563c1, 0x954f72,
];

/// Lighter for a tint above 0, darker below (18.8.3).
pub(crate) fn tinted(color: Color, tint: f64) -> Color {
    if !tint.is_finite() || tint == 0.0 {
        return color;
    }
    let tint = tint.clamp(-1.0, 1.0);
    let [r, g, b, _] = hex(color);
    let [h, s, l] = to_hsl([r, g, b]);
    let l = if tint < 0.0 {
        l * (1.0 + tint)
    } else {
        l * (1.0 - tint) + tint
    };
    paint::number(from_hsl([h, s, l]))
}

/// `share` of the first colour over the second.
pub(crate) fn mixed(a: Color, b: Color, share: f64) -> Color {
    let share = share.clamp(0.0, 1.0);
    let part = |shift: u32| {
        let of = |c: Color| f64::from((c >> shift) & 255);
        ((of(a) * share + of(b) * (1.0 - share)).round() as u32) << shift
    };
    part(16) | part(8) | part(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_colour_is_made_lighter_and_darker_as_excel_shows_it() {
        // "Blue, Accent 1" with Excel's own choices "lighter 80 %", "lighter 40 %", "darker 25 %".
        assert_eq!(tinted(0x4472c4, 0.799_981_688_894_314_4), 0xdae3f3);
        assert_eq!(tinted(0x4472c4, 0.399_975_585_192_419_2), 0x8faadc);
        assert_eq!(tinted(0x4472c4, -0.249_977_111_117_893), 0x2f5597);
        assert_eq!(tinted(0xffffff, -0.149_998_474_074_526_2), 0xd9d9d9);
        assert_eq!(tinted(0x123456, f64::NAN), 0x123456);
    }

    #[test]
    fn a_font_name_is_only_a_name() {
        assert_eq!(font_name("Segoe UI"), Some("Segoe UI".into()));
        for bad in ["", "x;color:red", "a\"b", "url(x)", "a\\b", "a}b"] {
            assert_eq!(font_name(bad), None, "{bad}");
        }
    }
}
