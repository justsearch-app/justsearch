//! What a helper may say about shapes, wherever they lie: on a slide, on a sheet of paper or on the
//! cells of a workbook. Only numbers within their limits, colours, words and the names of fonts pass.
use serde::{Deserialize, Deserializer, Serialize, de::Error};

/// Parts of one drawing.
const STROKES: usize = 40_000;
/// A length, a place or an angle.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub(crate) struct N(pub(crate) f64);
impl<'de> Deserialize<'de> for N {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = f64::deserialize(d)?;
        if v.is_finite() && v.abs() <= 10_000_000.0 {
            Ok(Self(v))
        } else {
            Err(D::Error::custom("number"))
        }
    }
}
/// Red, green, blue, and how much of it is there in thousandths.
pub(crate) type Color = (u8, u8, u8, u16);
#[derive(Debug, Serialize)]
pub(crate) struct Words(pub(crate) String);
impl<'de> Deserialize<'de> for Words {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        if s.chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        {
            return Err(D::Error::custom("control character"));
        }
        Ok(Self(s))
    }
}
#[derive(Debug, Serialize)]
pub(crate) struct Font(String);
impl<'de> Deserialize<'de> for Font {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let known = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.');
        if s.chars().count() > 64 || !s.chars().all(known) {
            return Err(D::Error::custom("font"));
        }
        Ok(Self(s))
    }
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Fill {
    Plain(Plain),
    Blend(Blend),
    Picture(Picture),
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plain {
    color: Color,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Blend {
    blend: Vec<(N, Color)>,
    angle: N,
    /// Where it spreads from, as shares of its width and height.
    round: Option<(N, N)>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Picture {
    picture: u32,
    cut: [N; 4],
    clear: u16,
    tile: bool,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Item {
    at: [N; 4],
    turn: N,
    flip: (bool, bool),
    paths: Vec<Path>,
    #[serde(default)]
    fill: Option<Fill>,
    #[serde(default)]
    under: Option<Fill>,
    #[serde(default)]
    line: Option<Line>,
    #[serde(default)]
    text: Option<Text>,
    #[serde(default)]
    table: Option<Table>,
    #[serde(default)]
    missing: Option<Missing>,
    #[serde(default)]
    drawing: Option<Drawing>,
    /// Brighter or darker, more or less contrast, in greys.
    #[serde(default)]
    tone: Option<(N, N, bool)>,
    #[serde(default)]
    shadow: Option<Shadow>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Shadow {
    x: N,
    y: N,
    blur: N,
    color: Color,
}
/// Lines, areas, words and pictures in a frame of their own, from the back to the front.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Drawing {
    view: [N; 4],
    parts: Vec<Part>,
    clips: Vec<Clip>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Clip {
    d: Vec<N>,
    within: Option<usize>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
enum Part {
    Area(Area),
    Label(Box<Label>),
    Image(Image),
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Area {
    d: Vec<N>,
    fill: Option<Color>,
    even: bool,
    line: Option<Thin>,
    clip: Option<usize>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Thin {
    color: Color,
    width: N,
    dash: u8,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Label {
    t: Words,
    x: N,
    y: N,
    size: N,
    long: N,
    anchor: u8,
    turn: N,
    color: Color,
    font: Font,
    bold: bool,
    italic: bool,
    under: bool,
    struck: bool,
    clip: Option<usize>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Image {
    picture: u32,
    at: [N; 4],
    over: (bool, bool),
    /// Which part of it is shown, in shares: left, top, width, height.
    cut: [N; 4],
    mix: u8,
    clip: Option<usize>,
}
/// Something that is not drawn, with the words the file has for it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Missing {
    kind: Kind,
    words: Vec<Words>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Chart,
    Diagram,
    Picture,
    Object,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Path {
    d: Vec<N>,
    fill: bool,
    light: N,
    line: bool,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Line {
    color: Color,
    width: N,
    dash: u8,
    round: bool,
    head: [u8; 3],
    tail: [u8; 3],
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Text {
    frame: Frame,
    #[serde(rename = "box")]
    place: [N; 4],
    paragraphs: Vec<Paragraph>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Anchor {
    Top,
    Middle,
    Bottom,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Align {
    Left,
    Center,
    Right,
    Justify,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Frame {
    inset: [N; 4],
    anchor: Anchor,
    middle: bool,
    wrap: bool,
    turn: u16,
    tilt: N,
    columns: u8,
    gap: N,
    scale: N,
    tighter: N,
    fits: bool,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Paragraph {
    align: Align,
    left: N,
    first: N,
    line: Option<N>,
    before: N,
    after: N,
    back: bool,
    size: N,
    bullet: Option<Bullet>,
    runs: Vec<Run>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Bullet {
    t: Words,
    size: N,
    color: Option<Color>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Run {
    t: Words,
    size: N,
    color: Option<Color>,
    font: Font,
    bold: bool,
    italic: bool,
    under: bool,
    struck: bool,
    caps: u8,
    raise: N,
    apart: N,
    /// The line around its letters.
    #[serde(default)]
    edge: Option<Edge>,
    /// What is painted behind its letters.
    #[serde(default)]
    mark: Option<Color>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Edge {
    color: Color,
    width: N,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Table {
    wide: Vec<N>,
    rows: Vec<Row>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    high: N,
    cells: Vec<Cell>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cell {
    span: (u16, u16),
    fill: Option<Color>,
    lines: [Option<(N, Color)>; 4],
    inset: [N; 4],
    anchor: Anchor,
    turn: u16,
    paragraphs: Vec<Paragraph>,
}
/// Every sign that draws has as many numbers as it needs.
fn whole(d: &[N]) -> bool {
    let mut i = 0;
    while let Some(op) = d.get(i) {
        i += 1 + match op.0 {
            0.0 | 1.0 => 2,
            2.0 => 6,
            3.0 => 0,
            _ => return false,
        };
    }
    i == d.len()
}
impl Drawing {
    fn sound(&self) -> bool {
        let known = |c: &Option<usize>| c.is_none_or(|c| c < self.clips.len());
        self.view[2].0 > 0.0
            && self.view[3].0 > 0.0
            && self.parts.len() <= STROKES
            // A cut lies in an earlier one, so none can lie in itself.
            && self.clips.iter().enumerate().all(|(i, c)| {
                whole(&c.d) && c.within.is_none_or(|w| w < i)
            })
            && self.parts.iter().all(|p| match p {
                Part::Area(a) => {
                    whole(&a.d)
                        && known(&a.clip)
                        && a.line.as_ref().is_none_or(|l| l.dash <= 4 && l.width.0 >= 0.0)
                }
                Part::Label(l) => known(&l.clip) && l.size.0 >= 0.0 && l.long.0 >= 0.0,
                Part::Image(i) => {
                    known(&i.clip)
                        && i.at[2].0 >= 0.0
                        && i.at[3].0 >= 0.0
                        && i.cut[2].0 > 0.0
                        && i.cut[3].0 > 0.0
                }
            })
    }
    fn letters(&self) -> usize {
        let label = |p: &Part| match p {
            Part::Label(l) => l.t.0.len() + 1,
            _ => 0,
        };
        self.parts.iter().map(label).sum()
    }
}
impl Fill {
    /// The picture that fills a place so wide.
    pub(crate) fn picture(&self, wide: f64, tell: &mut dyn FnMut(u32, f64)) {
        if let Self::Picture(p) = self {
            // Cut on both sides, the whole picture is that much wider than its place.
            let cut = (1.0 - p.cut[0].0 - p.cut[2].0).clamp(0.05, 20.0);
            tell(p.picture, wide / cut);
        }
    }
}

/// Things as they may stand on a slide or a sheet of paper; `letters` grows by what they say.
pub(crate) fn sound(items: &[Item], letters: &mut usize) -> bool {
    items.iter().all(|i| {
        let mut paragraphs = |all: &[Paragraph]| {
            *letters += all.len();
            *letters += all
                .iter()
                .flat_map(|p| &p.runs)
                .map(|r| r.t.0.len() + 1)
                .sum::<usize>();
        };
        i.text.iter().for_each(|t| paragraphs(&t.paragraphs));
        let cells = i.table.iter().flat_map(|t| &t.rows).flat_map(|r| &r.cells);
        cells.for_each(|c| paragraphs(&c.paragraphs));
        *letters += i.drawing.as_ref().map_or(0, Drawing::letters);
        let beside = i.missing.iter().flat_map(|m| &m.words);
        *letters += beside.map(|n| n.0.len() + 1).sum::<usize>();
        i.paths.iter().all(|p| whole(&p.d))
            && i.drawing.as_ref().is_none_or(Drawing::sound)
            && i.at[2].0 >= 0.0
            && i.at[3].0 >= 0.0
            && i.shadow
                .as_ref()
                .is_none_or(|s| (0.0..=200.0).contains(&s.blur.0))
            && i.line
                .as_ref()
                .is_none_or(|l| l.dash <= 4 && l.width.0 >= 0.0)
            && i.table.as_ref().is_none_or(|t| {
                t.wide.len() <= 100
                    && t.rows.len() <= 500
                    && t.rows
                        .iter()
                        .flat_map(|r| &r.cells)
                        .all(|c| (1..=100).contains(&c.span.0) && (1..=100).contains(&c.span.1))
            })
    })
}
impl Item {
    /// The pictures it is filled with, and how wide the place of each is.
    pub(crate) fn fills(&self, tell: &mut dyn FnMut(u32, f64)) {
        for fill in self.fill.iter().chain(&self.under) {
            fill.picture(self.at[2].0, tell);
        }
    }
    /// The same of what is drawn in it.
    pub(crate) fn drawn(&self, tell: &mut dyn FnMut(u32, f64)) {
        let Some(d) = &self.drawing else { return };
        for part in &d.parts {
            if let Part::Image(i) = part {
                let wide = self.at[2].0 * i.at[2].0 / d.view[2].0 / i.cut[2].0.max(0.05);
                tell(i.picture, wide);
            }
        }
    }
    /// Its words, paragraph by paragraph.
    pub(crate) fn said(&self, tell: &mut dyn FnMut(&str)) {
        let cells = self
            .table
            .iter()
            .flat_map(|t| &t.rows)
            .flat_map(|r| &r.cells);
        let text = self.text.iter().flat_map(|t| &t.paragraphs);
        for p in text.chain(cells.flat_map(|c| &c.paragraphs)) {
            tell(&p.runs.iter().map(|r| r.t.0.as_str()).collect::<String>());
        }
        for m in self.missing.iter().flat_map(|m| &m.words) {
            tell(&m.0);
        }
        for part in self.drawing.iter().flat_map(|d| &d.parts) {
            if let Part::Label(l) = part {
                tell(&l.t.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn a_font_is_a_name_and_nothing_else() {
        let run = |font: &str| json!({"t":"a","size":1,"color":null,"font":font,"bold":false,"italic":false,"under":false,"struck":false,"caps":0,"raise":0,"apart":0});
        let read = |v: Value| serde_json::from_value::<Run>(v).is_ok();
        assert!(read(run("Arial Narrow")) && read(run("ＭＳ ゴシック")));
        assert!(!read(run("a\";src:url(x)")) && !read(run("a, b")) && !read(run(&"a".repeat(65))));
        let mut bad = run("Arial");
        bad["t"] = json!("a\u{1}");
        assert!(!read(bad));
    }
}
