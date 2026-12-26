//! A picture, text box or shape on the cells of an older workbook or an OpenDocument sheet, told
//! in the words Excel uses today, so that all of them are drawn by one hand.
use super::look::{Across, Color, Down, Font};
use crate::package::Rel;
use crate::shapes::tree::Node;

#[derive(Clone, Default)]
pub(super) struct Shape {
    /// The name of its outline; without one it is not drawn, only its words are.
    pub form: Option<String>,
    pub fill: Option<Color>,
    /// Colour, points, dashed.
    pub line: Option<(Color, f64, bool)>,
    pub turn: f64,
    pub flip: (bool, bool),
    /// The part that holds its picture, and what share is cut off: left, top, right, bottom.
    pub picture: Option<(String, [f64; 4])>,
    /// A chart or something of another program; its place says so where it can't be drawn.
    pub chart: bool,
    /// The part that describes the chart.
    pub drawn: Option<String>,
    pub text: Vec<Paragraph>,
    pub down: Down,
    /// In a group: left, top, width and height in the measure of the group.
    pub place: [f64; 4],
    /// What lies in it, and the measure of its places.
    pub group: Option<(Vec<Shape>, [f64; 4])>,
}
#[derive(Clone, Default)]
pub(super) struct Paragraph {
    pub across: Across,
    pub parts: Vec<(String, Font)>,
}

fn made(name: &str, kids: Vec<Node>) -> Node {
    Node::made(name, kids)
}
pub(super) fn ink(c: Color) -> Node {
    Node::val("srgbClr", &format!("{c:06X}"))
}
pub(super) fn solid(c: Color) -> Node {
    made("solidFill", vec![ink(c)])
}
fn frame(pair: [&str; 2], [x, y, w, h]: [f64; 4]) -> [Node; 2] {
    let at = made(pair[0], Vec::new()).with("x", &Node::long(x));
    let size = made(pair[1], Vec::new()).with("cx", &Node::long(w));
    [
        at.with("y", &Node::long(y)),
        size.with("cy", &Node::long(h)),
    ]
}

impl Shape {
    /// `links` gets the parts it names.
    pub fn node(&self, links: &mut Vec<Rel>) -> Node {
        let mut place = made("xfrm", frame(["off", "ext"], self.place).into());
        if self.turn != 0.0 {
            place = place.with("rot", &(self.turn * 60_000.0).round().to_string());
        }
        for (on, key) in [(self.flip.0, "flipH"), (self.flip.1, "flipV")] {
            if on {
                place = place.with(key, "1");
            }
        }
        if self.chart {
            let id = format!("p{}", links.len());
            let chart = made("chart", Vec::new()).with("r:id", &id);
            links.extend(self.drawn.iter().map(|part| Rel {
                id: id.clone(),
                kind: "/chart".into(),
                target: part.clone(),
            }));
            let data = made("graphicData", vec![chart]);
            return made("graphicFrame", vec![place, made("graphic", vec![data])]);
        }
        if let Some((all, measure)) = &self.group {
            place.kids.extend(frame(["chOff", "chExt"], *measure));
            let mut kids = vec![made("grpSpPr", vec![place])];
            kids.extend(all.iter().map(|s| s.node(links)));
            return made("grpSp", kids);
        }
        let mut about = vec![place];
        if let Some(form) = &self.form {
            about.push(made("prstGeom", Vec::new()).with("prst", form));
        }
        about.push(self.fill.map_or_else(|| made("noFill", Vec::new()), solid));
        about.push(match self.line {
            Some((own, wide, dashed)) => {
                let mut kids = vec![solid(own)];
                if dashed {
                    kids.push(made("prstDash", Vec::new()).with("val", "dash"));
                }
                made("ln", kids).with("w", &Node::long(wide))
            }
            None => made("ln", vec![made("noFill", Vec::new())]),
        });
        let about = made("spPr", about);
        if let Some((part, cut)) = &self.picture {
            let id = format!("p{}", links.len());
            let share = |v: f64| (v * 100_000.0).round().to_string();
            let sides = ["l", "t", "r", "b"].into_iter().zip(cut);
            let sides = sides.fold(made("srcRect", Vec::new()), |n, (key, v)| {
                n.with(key, &share(*v))
            });
            let blip = made("blip", Vec::new()).with("r:embed", &id);
            links.push(Rel {
                id,
                kind: "/image".into(),
                target: part.clone(),
            });
            let fill = made("blipFill", vec![blip, sides, made("stretch", Vec::new())]);
            return made("pic", vec![fill, about]);
        }
        let mut kids = vec![about];
        if self.text.iter().any(|p| !p.parts.is_empty()) {
            let anchor = match self.down {
                Down::Top => "t",
                Down::Middle => "ctr",
                Down::Bottom => "b",
            };
            let mut body = vec![made("bodyPr", Vec::new()).with("anchor", anchor)];
            body.extend(self.text.iter().map(Paragraph::node));
            kids.push(made("txBody", body));
        }
        made("sp", kids)
    }
}

impl Paragraph {
    fn node(&self) -> Node {
        let side = match self.across {
            Across::Middle | Across::Over => "ctr",
            Across::Right => "r",
            Across::Justify => "just",
            _ => "l",
        };
        let mut kids = vec![made("pPr", Vec::new()).with("algn", side)];
        for (words, font) in &self.parts {
            for (n, line) in words.split('\n').enumerate() {
                if n > 0 {
                    kids.push(made("br", Vec::new()));
                }
                let mut text = made("t", Vec::new());
                text.text = line.to_owned();
                kids.push(made("r", vec![letters(font), text]));
            }
        }
        made("p", kids)
    }
}

fn letters(font: &Font) -> Node {
    let size = if font.size == 0 { 100 } else { font.size };
    let mut own = made("rPr", vec![solid(font.color.unwrap_or(0))])
        .with("sz", &(u32::from(size) * 10).to_string());
    let more = [
        (font.bold, "b", "1"),
        (font.italic, "i", "1"),
        (font.under == 1, "u", "sng"),
        (font.under == 2, "u", "dbl"),
        (font.struck, "strike", "sngStrike"),
        (font.raised == 1, "baseline", "30000"),
        (font.raised == 2, "baseline", "-25000"),
    ];
    for (_, key, value) in more.into_iter().filter(|m| m.0) {
        own = own.with(key, value);
    }
    if !font.name.is_empty() {
        own.kids
            .push(made("latin", Vec::new()).with("typeface", &font.name));
    }
    own
}

/// The name of an outline by the number Office gave it when its files were not yet written in
/// words (MS-ODRAW 2.4.24).
pub(super) fn form(number: u32) -> Option<&'static str> {
    Some(match number {
        1 | 75 | 202 => "rect",
        2 => "roundRect",
        3 => "ellipse",
        4 => "diamond",
        5 => "triangle",
        6 => "rtTriangle",
        7 => "parallelogram",
        8 => "trapezoid",
        9 => "hexagon",
        10 => "octagon",
        11 => "plus",
        12 => "star5",
        13 => "rightArrow",
        15 => "homePlate",
        16 => "cube",
        19 => "arc",
        20 => "line",
        21 => "plaque",
        22 => "can",
        23 => "donut",
        32 => "straightConnector1",
        33 => "bentConnector2",
        34 => "bentConnector3",
        35 => "bentConnector4",
        36 => "bentConnector5",
        37 => "curvedConnector2",
        38 => "curvedConnector3",
        39 => "curvedConnector4",
        40 => "curvedConnector5",
        55 => "chevron",
        56 => "pentagon",
        57 => "noSmoking",
        61 => "wedgeRectCallout",
        62 => "wedgeRoundRectCallout",
        63 => "wedgeEllipseCallout",
        65 => "foldedCorner",
        66 => "leftArrow",
        67 => "downArrow",
        68 => "upArrow",
        69 => "leftRightArrow",
        70 => "upDownArrow",
        71 => "irregularSeal1",
        72 => "irregularSeal2",
        73 => "lightningBolt",
        74 => "heart",
        84 => "bevel",
        85 => "leftBracket",
        86 => "rightBracket",
        87 => "leftBrace",
        88 => "rightBrace",
        96 => "smileyFace",
        106 => "cloudCallout",
        109 => "flowChartProcess",
        110 => "flowChartDecision",
        111 => "flowChartInputOutput",
        112 => "flowChartPredefinedProcess",
        114 => "flowChartDocument",
        116 => "flowChartTerminator",
        120 => "flowChartConnector",
        176 => "flowChartAlternateProcess",
        183 => "sun",
        184 => "moon",
        185 => "bracketPair",
        186 => "bracePair",
        _ => return None,
    })
}
