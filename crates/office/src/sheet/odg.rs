//! Pictures and shapes of an OpenDocument sheet: gathered while its table is read, laid on the
//! cells once those have their widths and heights.
use super::look::{Across, Color, Down, Font};
use super::ods::{Open, Styles, words};
use super::shape::{Paragraph, Shape, form};
use super::things::{Corner, End, MAX_THINGS, OnSheets};
use super::{MAX_COLUMNS, MAX_ROWS, PIXEL, Places, Sheet};
use crate::hidden::plant;
use crate::readers::Xml;
use crate::units::{hash, length};
use crate::xml::attr;
use quick_xml::events::BytesStart;

/// Groups in groups, shapes of a workbook with those in groups, and paragraphs of one of them.
const DEEP: usize = 16;
const SHAPES: usize = 20_000;
const LINES: usize = 2_000;

/// What a style says of the shapes that wear it.
#[derive(Clone, Default)]
pub(super) struct Dress {
    pub filled: Option<bool>,
    pub fill: Option<Color>,
    pub lined: Option<bool>,
    pub dashed: bool,
    pub line: Option<Color>,
    /// Points.
    pub wide: Option<f64>,
    pub down: Option<Down>,
    /// What is cut off a picture, in points: top, right, bottom, left.
    pub cut: Option<[f64; 4]>,
}
impl Dress {
    pub fn read(e: &BytesStart<'_>) -> Self {
        let get = |key: &str| attr(e, key);
        let color = |key| get(key).as_deref().and_then(hash);
        Self {
            filled: get("fill").map(|v| v != "none"),
            fill: color("fill-color"),
            lined: get("stroke").map(|v| v != "none"),
            dashed: get("stroke").is_some_and(|v| v == "dash"),
            line: color("stroke-color"),
            wide: get("stroke-width").as_deref().and_then(points),
            down: get("textarea-vertical-align").map(|v| match v.as_str() {
                "middle" => Down::Middle,
                "bottom" => Down::Bottom,
                _ => Down::Top,
            }),
            cut: get("clip").and_then(|v| {
                let own = v.strip_prefix("rect(")?.strip_suffix(')')?;
                let mut sides = own.split([',', ' ']).filter(|s| !s.is_empty()).map(points);
                let mut next = || sides.next().flatten();
                Some([next()?, next()?, next()?, next()?])
            }),
        }
    }
    /// What this one leaves open the other one says.
    pub fn over(mut self, under: &Self) -> Self {
        self.dashed |= self.lined.is_none() && under.dashed;
        self.filled = self.filled.or(under.filled);
        self.fill = self.fill.or(under.fill);
        self.lined = self.lined.or(under.lined);
        self.line = self.line.or(under.line);
        self.wide = self.wide.or(under.wide);
        self.down = self.down.or(under.down);
        self.cut = self.cut.or(under.cut);
        self
    }
}

fn points(text: &str) -> Option<f64> {
    length(text, None)
}

/// Whether an element is something that lies on the cells.
pub(super) fn draws(name: &str) -> bool {
    matches!(
        name,
        "frame"
            | "rect"
            | "custom-shape"
            | "g"
            | "line"
            | "connector"
            | "measure"
            | "ellipse"
            | "circle"
            | "caption"
    )
}

/// A thing that waits for the sizes of the cells: the one it begins in, if it hangs on one, and
/// where it ends if not by its size.
struct Waiting {
    cell: Option<(u32, u32)>,
    end: Option<Corner>,
    shape: Shape,
}

/// One element that is open.
enum Level {
    Shape(Box<One>),
    /// One that only holds others.
    Pass,
}
struct One {
    shape: Shape,
    group: Option<Vec<Shape>>,
    end: Option<Corner>,
    font: Font,
    across: Across,
    cut: Option<[f64; 4]>,
}

#[derive(Default)]
pub(super) struct Drawing {
    levels: Vec<Level>,
    text: Option<(Open, Across)>,
    cell: Option<(u32, u32)>,
    waiting: Vec<Waiting>,
    met: usize,
    /// The things of the whole workbook.
    laid: usize,
}

impl Drawing {
    pub fn open(&self) -> bool {
        !self.levels.is_empty()
    }
    /// The next one hangs on this cell, or on the sheet itself.
    pub fn at(&mut self, cell: Option<(u32, u32)>) {
        self.cell = cell;
    }

    /// Takes one part of a drawing. True where what the element holds says nothing here.
    pub fn see(&mut self, e: Xml<'_>, styles: &Styles) -> bool {
        if let Some((open, _)) = &mut self.text {
            if !matches!(e, Xml::End("p" | "h")) {
                return words(styles, open, e);
            }
            self.said();
            return false;
        }
        let (name, e) = match e {
            Xml::Start(name, e) => (name, e),
            Xml::End(_) => {
                if let Some(Level::Shape(one)) = self.levels.pop() {
                    self.close(*one);
                }
                return false;
            }
            Xml::Text(_) => return false,
        };
        if draws(name) {
            self.met += 1;
            let many = self.met > SHAPES && !plant("sheet-open-shapes-unbounded");
            if many || self.levels.len() >= DEEP {
                return true;
            }
            self.levels
                .push(Level::Shape(Box::new(one(name, e, styles))));
            return false;
        }
        let Some(Level::Shape(one)) = self.levels.iter_mut().rev().find(|l| {
            // What stands in a list or a text box belongs to the shape around it.
            matches!(l, Level::Shape(_))
        }) else {
            return true;
        };
        match name {
            "p" | "h" if one.shape.text.len() < LINES => {
                let mut font = one.font.clone();
                let own = attr(e, "style-name").unwrap_or_default();
                let across = styles.paragraph(&own, &mut font).unwrap_or(one.across);
                self.text = Some((Open::new(font), across));
                return false;
            }
            "text-box" | "list" | "list-item" | "list-header" | "a" => {}
            "image" => {
                let part = attr(e, "href").as_deref().and_then(inside);
                let known = |p: &str| {
                    let end = p.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
                    end.is_some_and(|e| {
                        matches!(&*e, "png" | "jpg" | "jpeg" | "gif" | "bmp" | "emf" | "wmf")
                    })
                };
                // The same picture in several forms: one that can be shown.
                let before = one.shape.picture.as_ref().map(|p| known(&p.0));
                if let Some(part) = part
                    && !one.shape.chart
                    && (before.is_none() || before == Some(false) && known(&part))
                {
                    one.shape.picture = Some((part, [0.0; 4]));
                }
            }
            "object" | "object-ole" => {
                one.shape.chart = true;
                one.shape.picture = None;
                let part = attr(e, "href").as_deref().and_then(inside);
                one.shape.drawn = part
                    .filter(|_| name == "object")
                    .map(|p| format!("{}/content.xml", p.trim_end_matches('/')));
                return true;
            }
            "enhanced-geometry" => {
                let kind = attr(e, "type").unwrap_or_default();
                one.shape.form = shaped(&kind);
                let yes = |key| attr(e, key).is_some_and(|v| v == "true");
                one.shape.flip = (yes("mirror-horizontal"), yes("mirror-vertical"));
                return true;
            }
            _ => return true,
        }
        self.levels.push(Level::Pass);
        false
    }

    /// The end of a paragraph.
    fn said(&mut self) {
        let Some((open, across)) = self.text.take() else {
            return;
        };
        let one = self.levels.iter_mut().rev().find_map(|l| match l {
            Level::Shape(one) => Some(one),
            Level::Pass => None,
        });
        if let Some(one) = one {
            let parts = open.parts.into_iter();
            let parts = parts.map(|(text, font)| (text, font.unwrap_or_else(|| open.font.clone())));
            one.shape.text.push(Paragraph {
                across,
                parts: parts.collect(),
            });
        }
    }

    fn close(&mut self, one: One) {
        let mut shape = one.shape;
        if let Some(within) = one.group {
            let Some(place) = around(&within) else {
                return;
            };
            shape.place = place;
            shape.group = Some((within, place));
        }
        if let Some((_, cut)) = &mut shape.picture
            && let Some([top, right, bottom, left]) = one.cut
        {
            // Told as lengths of the picture's own size: known once it is laid.
            *cut = [left, top, right, bottom];
        }
        let said = shape.text.iter().any(|p| !p.parts.is_empty());
        let seen = said
            || shape.chart
            || shape.picture.is_some()
            || shape.group.is_some()
            || shape.form.is_some() && (shape.fill.is_some() || shape.line.is_some());
        if !seen {
            return;
        }
        let holder = self.levels.iter_mut().rev().find_map(|l| match l {
            Level::Shape(one) => Some(one),
            Level::Pass => None,
        });
        if let Some(holder) = holder {
            if let Some(group) = &mut holder.group {
                group.push(shape);
            }
        } else if self.laid + self.waiting.len() <= MAX_THINGS {
            self.waiting.push(Waiting {
                cell: self.cell,
                end: one.end,
                shape,
            });
        }
    }

    /// Lays all that waited on its sheet, whose cells have their sizes now.
    pub fn lay(&mut self, sheet: &mut Sheet, things: &mut OnSheets) {
        let Places { columns, rows } = sheet.places();
        for mut one in std::mem::take(&mut self.waiting) {
            natural(&mut one.shape, things);
            let [x, y, w, h] = one.shape.place;
            // One that lies on its side takes the place that is seen of it.
            let lying = (45.0..135.0).contains(&one.shape.turn.rem_euclid(180.0));
            let (wide, high) = if lying { (h, w) } else { (w, h) };
            let cell = one.cell.filter(|_| !plant("sheet-thing-left-of-its-cell"));
            let (row, column) = cell.unwrap_or((1, 1));
            let x = (x + (w - wide) / 2.0) * PIXEL + columns.far(column, 0.0);
            let y = (y + (h - high) / 2.0) * PIXEL + rows.far(row, 0.0);
            let ((column, right), (row, down)) = (columns.at(x, MAX_COLUMNS), rows.at(y, MAX_ROWS));
            let from = Corner {
                row,
                column,
                down: down / PIXEL,
                right: right / PIXEL,
            };
            let end = one.end.filter(|_| one.shape.turn == 0.0);
            let end = end.filter(|to| to.row >= row && to.column >= column);
            let mut links = Vec::new();
            let node = one.shape.node(&mut links);
            if things.lay(vec![node], links).is_none() {
                return;
            }
            self.laid += 1;
            let end = end.map_or(End::Size(wide, high), End::Corner);
            sheet.things.push((from, end));
        }
    }
}

/// What is cut off the pictures of a shape, from lengths to shares.
fn natural(shape: &mut Shape, things: &mut OnSheets) {
    if let Some((part, cut)) = &mut shape.picture
        && cut.iter().any(|c| *c != 0.0)
    {
        let size = things.natural(part);
        *cut = size.map_or([0.0; 4], |(w, h)| {
            let [l, t, r, b] = *cut;
            let own = [l / w, t / h, r / w, b / h];
            let sound = own[0] + own[2] < 1.0 && own[1] + own[3] < 1.0;
            if sound && own.iter().all(|c| c.abs() < 10.0) {
                own
            } else {
                [0.0; 4]
            }
        });
    }
    if let Some((within, _)) = &mut shape.group {
        within.iter_mut().for_each(|s| natural(s, things));
    }
}

/// The place that holds all shapes of a group.
fn around(all: &[Shape]) -> Option<[f64; 4]> {
    let mut own: Option<[f64; 4]> = None;
    for s in all {
        let [x, y, w, h] = s.place;
        let [l, t, r, b] = own.unwrap_or([x, y, x + w, y + h]);
        own = Some([l.min(x), t.min(y), r.max(x + w), b.max(y + h)]);
    }
    own.map(|[l, t, r, b]| [l, t, r - l, b - t])
}

/// A shape as its own element and its style tell it.
fn one(name: &str, e: &BytesStart<'_>, styles: &Styles) -> One {
    let long = |key: &str| {
        let own = attr(e, key).as_deref().and_then(points)?;
        Some(own.clamp(-1e5, 1e5))
    };
    let at = |key| long(key).unwrap_or(0.0);
    let style = attr(e, "style-name").unwrap_or_default();
    let (dress, mut font, mut across) = styles.dress(&style);
    if let Some(own) = attr(e, "text-style-name") {
        across = styles.paragraph(&own, &mut font).or(across);
    }
    let mut shape = Shape {
        down: dress.down.unwrap_or_default(),
        ..Shape::default()
    };
    shape.place = match name {
        "line" | "connector" | "measure" => {
            let (a, b, c, d) = (at("x1"), at("y1"), at("x2"), at("y2"));
            shape.flip = (c < a, d < b);
            [a.min(c), b.min(d), (c - a).abs(), (d - b).abs()]
        }
        "circle" | "ellipse" if long("width").is_none() => {
            let across = long("rx").or(long("r")).unwrap_or(0.0).max(0.0);
            let down = long("ry").or(long("r")).unwrap_or(0.0).max(0.0);
            let (x, y) = (at("cx") - across, at("cy") - down);
            [x, y, 2.0 * across, 2.0 * down]
        }
        _ => [
            at("x"),
            at("y"),
            at("width").max(0.0),
            at("height").max(0.0),
        ],
    };
    if let Some(turned) = attr(e, "transform") {
        turn(&mut shape, &turned);
    }
    shape.form = match name {
        "line" | "connector" | "measure" => Some("line".into()),
        "circle" | "ellipse" => Some("ellipse".into()),
        "rect" if at("corner-radius") > 0.0 => Some("roundRect".into()),
        "rect" | "frame" | "caption" => Some("rect".into()),
        _ => None,
    };
    // A picture or a text box has a ground and a frame only where its style says so.
    let usual = name != "frame";
    if dress.filled.unwrap_or(usual) && name != "line" {
        shape.fill = Some(dress.fill.unwrap_or(0x72_9fcf));
    }
    if dress.lined.unwrap_or(usual) {
        let wide = dress.wide.unwrap_or(0.0).clamp(0.5, 200.0);
        shape.line = Some((dress.line.unwrap_or(0), wide, dress.dashed));
    }
    let end = || {
        let area = attr(e, "end-cell-address")?;
        let area = super::ods::areas(&area).first().copied()?;
        Some(Corner {
            row: area[0],
            column: area[2],
            down: long("end-y")?.max(0.0),
            right: long("end-x")?.max(0.0),
        })
    };
    One {
        end: end(),
        group: (name == "g").then(Vec::new),
        font,
        across: across.unwrap_or_default(),
        cut: dress.cut,
        shape,
    }
}

/// `rotate (a) translate (x y)`: turned about the origin, against the clock, and then moved.
fn turn(shape: &mut Shape, text: &str) {
    let (mut angle, mut moved) = (0.0f64, (0.0, 0.0));
    for part in text.split(')').take(8) {
        let Some((name, own)) = part.split_once('(') else {
            continue;
        };
        let mut own = own.split([' ', ',']).filter(|s| !s.is_empty());
        match name.trim() {
            "rotate" => {
                let own = own.next().and_then(|a| a.parse::<f64>().ok());
                angle = own.filter(|a| a.abs() < 100.0).unwrap_or(0.0);
            }
            "translate" => {
                let mut next = || own.next().and_then(points).unwrap_or(0.0);
                moved = (next().clamp(-1e5, 1e5), next().clamp(-1e5, 1e5));
            }
            _ => {}
        }
    }
    let [x, y, w, h] = shape.place;
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    let (sin, cos) = angle.sin_cos();
    let middle = (x * cos + y * sin + moved.0, y * cos - x * sin + moved.1);
    shape.place = [middle.0 - w / 2.0, middle.1 - h / 2.0, w, h];
    let turn = (-angle.to_degrees()).rem_euclid(360.0);
    shape.turn = if turn < 0.05 || turn > 359.95 {
        0.0
    } else {
        turn
    };
}

/// A picture that lies in the file itself.
fn inside(href: &str) -> Option<String> {
    let own = href.strip_prefix("./").unwrap_or(href);
    let sound = !own.is_empty()
        && !own.starts_with(['/', '#'])
        && !own.contains([':', '\\'])
        && !own.split('/').any(|p| p == "..");
    (sound || plant("sheet-open-picture-outside")).then(|| own.to_owned())
}

/// The name of an outline by the one OpenDocument files give it.
fn shaped(kind: &str) -> Option<String> {
    if let Some(own) = kind.strip_prefix("ooxml-") {
        let sound = own.len() < 40 && own.chars().all(|c| c.is_ascii_alphanumeric());
        return (sound && own != "non-primitive").then(|| own.to_owned());
    }
    if let Some(number) = kind.strip_prefix("mso-spt") {
        return form(number.parse().ok()?).map(str::to_owned);
    }
    let own = match kind {
        "rectangle" => "rect",
        "round-rectangle" => "roundRect",
        "ellipse" | "diamond" | "parallelogram" | "hexagon" | "octagon" | "chevron" | "can"
        | "cube" | "sun" | "moon" | "heart" | "cloud" => kind,
        "isosceles-triangle" => "triangle",
        "right-triangle" => "rtTriangle",
        "cross" => "plus",
        "star5" => "star5",
        "right-arrow" => "rightArrow",
        "left-arrow" => "leftArrow",
        "up-arrow" => "upArrow",
        "down-arrow" => "downArrow",
        "left-right-arrow" => "leftRightArrow",
        "up-down-arrow" => "upDownArrow",
        "pentagon-right" => "homePlate",
        "paper" => "foldedCorner",
        "ring" => "donut",
        "smiley" => "smileyFace",
        "lightning" => "lightningBolt",
        "forbidden" => "noSmoking",
        "left-bracket" => "leftBracket",
        "right-bracket" => "rightBracket",
        "left-brace" => "leftBrace",
        "right-brace" => "rightBrace",
        "rectangular-callout" => "wedgeRectCallout",
        "round-rectangular-callout" => "wedgeRoundRectCallout",
        "round-callout" => "wedgeEllipseCallout",
        "cloud-callout" => "cloudCallout",
        "flowchart-process" => "flowChartProcess",
        "flowchart-decision" => "flowChartDecision",
        "flowchart-terminator" => "flowChartTerminator",
        "flowchart-document" => "flowChartDocument",
        "flowchart-connector" => "flowChartConnector",
        "flowchart-data" => "flowChartInputOutput",
        _ => return None,
    };
    Some(own.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Limits;
    use crate::readers::walk;

    /// What waits after this much of a drawing.
    fn seen(xml: &str) -> Drawing {
        let mut drawing = Drawing::default();
        let (styles, mut aside) = (Styles::default(), 0);
        let ended = walk(xml, &Limits::default(), |e| {
            match e {
                Xml::Start(..) if aside > 0 => aside += 1,
                Xml::End(_) if aside > 0 => aside -= 1,
                _ if aside > 0 => {}
                e @ Xml::Start(name, _) if drawing.open() || draws(name) => {
                    aside = usize::from(drawing.see(e, &styles));
                }
                e if drawing.open() => aside = usize::from(drawing.see(e, &styles)),
                _ => {}
            }
            Ok(())
        });
        ended.expect("sound");
        drawing
    }

    #[test]
    fn shapes_in_groups_have_an_end_and_so_have_groups_in_groups() {
        let one = r#"<draw:rect svg:width="1cm" svg:height="1cm"/>"#;
        let drawing = seen(&format!(
            "<x><draw:g>{}</draw:g></x>",
            one.repeat(SHAPES + 9)
        ));
        let (within, _) = drawing.waiting[0].shape.group.as_ref().expect("a group");
        assert_eq!(within.len(), SHAPES - 1);
        let deep = format!(
            "<x>{}{one}{}</x>",
            "<draw:g>".repeat(40),
            "</draw:g>".repeat(40)
        );
        assert!(seen(&deep).waiting.is_empty());
    }

    #[test]
    fn only_pictures_within_the_file_are_asked_for() {
        assert_eq!(
            inside("./Pictures/a.png").as_deref(),
            Some("Pictures/a.png")
        );
        for other in [
            "https://a.b/c.png",
            "../c.png",
            "/etc/c.png",
            "a/../../c",
            "",
            "c:\\d.png",
        ] {
            assert!(inside(other).is_none(), "{other}");
        }
    }

    #[test]
    fn a_turned_shape_stands_around_the_middle_it_is_turned_about() {
        let mut shape = Shape {
            place: [0.0, 0.0, 40.0, 10.0],
            ..Shape::default()
        };
        // A quarter against the clock, then down by its width: it stands upright from the corner.
        turn(&mut shape, "rotate (1.5707963267949) translate (0pt 40pt)");
        let close = |a: f64, b: f64| (a - b).abs() < 0.001;
        let [x, y, w, h] = shape.place;
        assert!(
            close(shape.turn, 270.0) && close(x, -15.0) && close(y, 15.0),
            "{x} {y}"
        );
        assert_eq!((w, h), (40.0, 10.0));
        // Told oddly, it stands where it can.
        turn(&mut shape, "rotate (1e300) translate (x) skewX )(");
        assert_eq!(shape.turn, 0.0);
    }

    #[test]
    fn what_is_cut_off_a_picture_is_a_share_of_its_own_size() {
        let mut things = OnSheets::older(Limits::default()).expect("things");
        // 400 by 200 dots, 5669 of them a metre: 144 an inch.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        for n in [400u32, 200, 0x0802_0000, 0, 9] {
            png.extend(n.to_be_bytes());
        }
        png.truncate(33);
        png.extend(b"\0\0\0\x09pHYs");
        png.extend([0, 0, 0x16, 0x25, 0, 0, 0x16, 0x25, 1, 0, 0, 0, 0]);
        things.give("a.png".into(), png);
        let mut picture = |cut| {
            let mut shape = Shape {
                picture: Some(("a.png".into(), cut)),
                ..Shape::default()
            };
            natural(&mut shape, &mut things);
            shape.picture.unwrap().1.map(|v| (v * 100.0).round())
        };
        assert_eq!(picture([50.0, 0.0, 20.0, 10.0]), [25.0, 0.0, 10.0, 10.0]);
        // More than there is: nothing is cut off.
        assert_eq!(picture([150.0, 0.0, 90.0, 0.0]), [0.0; 4]);
        let jpeg = [
            &[0xff, 0xd8, 0xff, 0xc0, 0, 17, 8, 0, 96, 0, 192][..],
            &[0; 9],
        ]
        .concat();
        things.give("b.jpg".into(), jpeg);
        assert_eq!(things.natural("b.jpg"), Some((144.0, 72.0)));
        assert_eq!(things.natural("c.jpg"), None);
    }
}
