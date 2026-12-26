//! What the styles of a workbook say of its cells.
use super::{STYLES, on, real};
use crate::readers::{Xml, walk};
use crate::shapes::paint::{self, Theme};
use crate::shapes::tree::Node;
use crate::sheet::look::{Across, Color, Down, Edge, Font, Look, Looks, THEME, mixed, tinted};
use crate::sheet::number;
use crate::sheet::rules::Change;
use crate::sheet::table::{self, Piece, Style};
use crate::xml::attr;
use crate::{Error, Limits, format};
use quick_xml::events::BytesStart;
use std::collections::HashMap;
use std::sync::Arc;

/// The colours a workbook counts by number.
pub struct Colors {
    pub theme: Vec<Color>,
    pub indexed: Vec<Color>,
}

impl Colors {
    pub fn of(&self, e: &BytesStart<'_>) -> Option<Color> {
        let color = if let Some(rgb) = attr(e, "rgb") {
            let rgb = rgb.trim();
            let last = rgb.len().checked_sub(6)?;
            u32::from_str_radix(rgb.get(last..)?, 16).ok()?
        } else if let Some(n) = number::<usize>(e, "theme") {
            *self.theme.get(n)?
        } else {
            *self.indexed.get(number::<usize>(e, "indexed")?)?
        };
        Some(tinted(color, real(e, "tint").unwrap_or(0.0)))
    }
}

/// The colours of a theme in the order cells count them.
pub fn theme(xml: &str, l: &Limits) -> Result<Vec<Color>, Error> {
    const SLOTS: [&str; 12] = [
        "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    let own = Theme::read(&Node::read(xml, l)?);
    let color = |(slot, usual)| {
        own.color(slot)
            .map_or(usual, |[r, g, b, _]| paint::number([r, g, b]))
    };
    Ok(SLOTS.into_iter().zip(THEME).map(color).collect())
}

/// What `styles.xml` says, by the numbers cells use.
pub struct Styles {
    pub colors: Colors,
    /// The number of the look, and the code for numbers, of each cell format.
    pub forms: Vec<(usize, Arc<str>)>,
    pub looks: Looks,
    pub font: Font,
    /// What rules and tables change, by number, and the table styles the file brings.
    pub changes: Vec<Change>,
    pub tables: HashMap<String, Style>,
}

#[derive(Default)]
pub struct Named {
    pub codes: HashMap<u32, Arc<str>>,
    pub fonts: Vec<Font>,
    fills: Vec<Option<Color>>,
    borders: Vec<[(Edge, Color); 4]>,
    pub forms: Vec<(Look, u32)>,
    pub changes: Vec<Change>,
    pub tables: HashMap<String, Style>,
}

/// Reads what a rule or a part of a table changes.
#[derive(Default)]
pub struct Changing {
    pub change: Change,
    section: &'static str,
    side: Option<usize>,
    front: Option<Color>,
    back: Option<Color>,
    pattern: Option<String>,
}

impl Changing {
    pub fn see(&mut self, e: &Xml<'_>, colors: &Colors) {
        let change = &mut self.change;
        match e {
            Xml::Start("font", _) => self.section = "font",
            Xml::Start("fill", _) => self.section = "fill",
            Xml::Start("border", _) => self.section = "border",
            Xml::Start("numFmt", e) => {
                let code = attr(e, "formatCode").filter(|c| format::limit(c).is_none());
                change.code = code.map(Into::into);
            }
            Xml::Start(name, e) if self.section == "font" => {
                let mut font = Font::default();
                font_part(&mut font, name, e, colors);
                match *name {
                    "b" => change.bold = Some(font.bold),
                    "i" => change.italic = Some(font.italic),
                    "strike" => change.struck = Some(font.struck),
                    "u" => change.under = Some(font.under),
                    "color" => change.color = font.color,
                    _ => {}
                }
            }
            Xml::Start("patternFill", e) if self.section == "fill" => {
                self.pattern = attr(e, "patternType");
            }
            Xml::Start("fgColor", e) if self.section == "fill" => self.front = colors.of(e),
            Xml::Start("bgColor", e) if self.section == "fill" => self.back = colors.of(e),
            Xml::End("fill") => {
                // Here the plain colour is that of the ground, not that of the pattern.
                let filling = Filling {
                    front: self.front,
                    back: self.back,
                    ..Filling::default()
                };
                change.fill = match self.pattern.as_deref() {
                    None | Some("solid") => self.back.or(self.front).map(Some),
                    Some(pattern) => Some(
                        Filling {
                            pattern: pattern.to_owned(),
                            ..filling
                        }
                        .color(),
                    ),
                };
            }
            Xml::Start("color", e) if self.section == "border" => {
                if let Some(Some(edge)) = self.side.map(|n| &mut change.edges[n]) {
                    edge.1 = colors.of(e).unwrap_or(0);
                }
            }
            Xml::Start(name, e) if self.section == "border" => {
                self.side = match *name {
                    "vertical" => Some(4),
                    "horizontal" => Some(5),
                    name => SIDES.iter().find(|s| s.0 == name).map(|s| s.1),
                };
                if let (Some(n), Some(style)) = (self.side, attr(e, "style")) {
                    change.edges[n] = Some((Edge::named(&style), 0));
                }
            }
            Xml::End("font" | "border") => self.section = "",
            _ => {}
        }
    }
}

pub const SIDES: [(&str, usize); 6] = [
    ("left", 0),
    ("start", 0),
    ("right", 1),
    ("end", 1),
    ("top", 2),
    ("bottom", 3),
];
/// How much of the pattern's own colour covers its ground (18.18.55).
pub fn cover(pattern: &str) -> f64 {
    match pattern {
        "solid" => 1.0,
        "darkGray" => 0.75,
        "mediumGray" | "darkGrid" | "darkTrellis" => 0.5,
        "darkHorizontal" | "darkVertical" | "darkDown" | "darkUp" => 0.5,
        "gray125" => 0.125,
        "gray0625" => 0.0625,
        _ => 0.25,
    }
}

pub fn font_part(font: &mut Font, name: &str, e: &BytesStart<'_>, colors: &Colors) {
    let yes = || on(e, "val").unwrap_or(true);
    match name {
        "b" => font.bold = yes(),
        "i" => font.italic = yes(),
        "strike" => font.struck = yes(),
        "u" => {
            font.under = match attr(e, "val").as_deref() {
                Some("none") => 0,
                Some("double" | "doubleAccounting") => 2,
                _ => 1,
            }
        }
        "vertAlign" => {
            font.raised = match attr(e, "val").as_deref() {
                Some("superscript") => 1,
                Some("subscript") => 2,
                _ => 0,
            }
        }
        "sz" => {
            if let Some(size) = real(e, "val") {
                font.size = (size.clamp(1.0, 409.0) * 10.0).round() as u16;
            }
        }
        "color" => font.color = colors.of(e),
        "name" | "rFont" => font.name = attr(e, "val").unwrap_or_default(),
        _ => {}
    }
}

#[derive(Default)]
pub struct Filling {
    pattern: String,
    front: Option<Color>,
    back: Option<Color>,
    stops: Vec<Color>,
}

impl Filling {
    fn color(&self) -> Option<Color> {
        if let (Some(a), Some(b)) = (self.stops.first(), self.stops.last()) {
            return Some(mixed(*a, *b, 0.5));
        }
        match self.pattern.as_str() {
            "" | "none" => None,
            // The colour of the pattern is black, that of its ground white, unless said.
            "solid" => Some(self.front.unwrap_or(0xff_ffff)),
            pattern => Some(mixed(
                self.front.unwrap_or(0),
                self.back.unwrap_or(0xff_ffff),
                cover(pattern),
            )),
        }
    }
}

pub fn aligned(look: &mut Look, e: &BytesStart<'_>) {
    look.across = match attr(e, "horizontal").as_deref() {
        Some("left") => Across::Left,
        Some("center") => Across::Middle,
        Some("right") => Across::Right,
        Some("fill") => Across::Fill,
        Some("justify" | "distributed") => Across::Justify,
        Some("centerContinuous") => Across::Over,
        _ => Across::Usual,
    };
    look.down = match attr(e, "vertical").as_deref() {
        Some("top" | "justify") => Down::Top,
        Some("center" | "distributed") => Down::Middle,
        _ => Down::Bottom,
    };
    look.wrap = on(e, "wrapText").unwrap_or(false) || look.across == Across::Justify;
    look.shrink = on(e, "shrinkToFit").unwrap_or(false);
    look.indent = number::<u32>(e, "indent").unwrap_or(0).min(250) as u8;
    look.turn = match number::<i16>(e, "textRotation").unwrap_or(0) {
        turn @ 0..=90 => turn,
        turn @ 91..=180 => 90 - turn,
        255 => 255,
        _ => 0,
    };
}

pub fn named(xml: &str, colors: &mut Colors, l: &Limits) -> Result<Named, Error> {
    let mut all = Named::default();
    // The workbook's own numbered colours stand at the end of the part.
    if xml.contains("indexedColors") {
        let (mut within, mut n) = (false, 0);
        walk(xml, l, |e| {
            match e {
                Xml::Start("indexedColors", _) => within = true,
                Xml::End("indexedColors") => within = false,
                Xml::Start("rgbColor", e) if within => {
                    let color = attr(e, "rgb").and_then(|v| {
                        u32::from_str_radix(v.get(v.len().checked_sub(6)?..)?, 16).ok()
                    });
                    if let (Some(c), Some(own)) = (color, colors.indexed.get_mut(n)) {
                        *own = c;
                    }
                    n += 1;
                }
                _ => {}
            }
            Ok(())
        })?;
    }
    let colors = &*colors;
    let mut section = String::new();
    let (mut font, mut fill) = (Font::default(), Filling::default());
    let mut edges = <[(Edge, Color); 4]>::default();
    let mut side = None;
    let mut form = (Look::default(), 0u32, [0usize; 3]);
    let mut change: Option<Changing> = None;
    let mut style = (String::new(), Style::new());
    walk(xml, l, |e| {
        if let Some(own) = &mut change {
            if matches!(e, Xml::End("dxf")) {
                all.changes.extend(change.take().map(|c| c.change));
            } else {
                own.see(&e, colors);
            }
            return Ok(());
        }
        match e {
            Xml::Start(
                name @ ("numFmts" | "fonts" | "fills" | "borders" | "cellStyleXfs" | "cellXfs"
                | "cellStyles" | "dxfs" | "tableStyles"),
                _,
            ) => section = name.to_owned(),
            Xml::Start("dxf", _) if section == "dxfs" && all.changes.len() < STYLES => {
                change = Some(Changing::default());
            }
            Xml::Start("tableStyle", e) => {
                style = (attr(e, "name").unwrap_or_default(), Style::new());
            }
            Xml::Start("tableStyleElement", e) => {
                let piece = attr(e, "type").as_deref().and_then(Piece::named);
                let own = number::<usize>(e, "dxfId").and_then(|n| all.changes.get(n));
                if let (Some(piece), Some(own)) = (piece, own) {
                    let size = number(e, "size").unwrap_or(1);
                    style.1.insert(piece, (own.clone(), size));
                }
            }
            Xml::End("tableStyle") if all.tables.len() < table::STYLES => {
                let (name, own) = std::mem::take(&mut style);
                all.tables.insert(name, own);
            }
            Xml::Start("numFmt", e) if section == "numFmts" => {
                let code = attr(e, "formatCode").unwrap_or_default();
                if let Some(id) = number::<u32>(e, "numFmtId")
                    && format::limit(&code).is_none()
                    && all.codes.len() < STYLES
                {
                    all.codes.insert(id, code.into());
                }
            }
            Xml::Start("font", _) if section == "fonts" => font = Font::default(),
            Xml::End("font") if section == "fonts" && all.fonts.len() < STYLES => {
                all.fonts.push(std::mem::take(&mut font));
            }
            Xml::Start(name, e) if section == "fonts" => font_part(&mut font, name, e, colors),
            Xml::Start("fill", _) if section == "fills" => fill = Filling::default(),
            Xml::Start("patternFill", e) if section == "fills" => {
                fill.pattern = attr(e, "patternType").unwrap_or_default();
            }
            Xml::Start("fgColor", e) if section == "fills" => fill.front = colors.of(e),
            Xml::Start("bgColor", e) if section == "fills" => fill.back = colors.of(e),
            Xml::Start("color", e) if section == "fills" => {
                if let Some(c) = colors.of(e).filter(|_| fill.stops.len() < 100) {
                    fill.stops.push(c);
                }
            }
            Xml::End("fill") if section == "fills" && all.fills.len() < STYLES => {
                all.fills.push(fill.color());
            }
            Xml::Start("border", _) if section == "borders" => edges = Default::default(),
            Xml::Start("color", e) if section == "borders" => {
                if let Some(n) = side {
                    let own: &mut (Edge, Color) = &mut edges[n];
                    own.1 = colors.of(e).unwrap_or(0);
                }
            }
            Xml::End("border") if section == "borders" && all.borders.len() < STYLES => {
                all.borders.push(edges);
            }
            Xml::Start(name, e) if section == "borders" => {
                side = SIDES.iter().find(|s| s.0 == name).map(|s| s.1);
                if let Some(n) = side {
                    edges[n] = (Edge::named(&attr(e, "style").unwrap_or_default()), 0);
                }
            }
            Xml::Start("xf", e) if section == "cellXfs" => {
                let n = |key| number::<usize>(e, key).unwrap_or(0);
                form = (
                    Look::default(),
                    number(e, "numFmtId").unwrap_or(0),
                    [n("fontId"), n("fillId"), n("borderId")],
                );
            }
            Xml::Start("alignment", e) if section == "cellXfs" => aligned(&mut form.0, e),
            Xml::End("xf") if section == "cellXfs" && all.forms.len() < STYLES => {
                let (mut look, code, [font, fill, border]) = std::mem::take(&mut form);
                look.font = all.fonts.get(font).cloned().unwrap_or_default();
                look.fill = all.fills.get(fill).copied().flatten();
                look.edges = all.borders.get(border).copied().unwrap_or_default();
                all.forms.push((look, code));
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(all)
}
