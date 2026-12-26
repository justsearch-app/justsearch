//! Pictures and shapes of a BIFF8 workbook (MS-ODRAW): one stream of nested records that is cut
//! in pieces between the records of the sheet, with the words of each shape beside it.
use super::build::Rich;
use super::graph::{Graph, Usual};
use super::look::{Across, Down, Font};
use super::shape::{Paragraph, Shape, form};
use super::things::{Corner, End, MAX_THINGS, OnSheets};
use super::{MAX_COLUMNS, MAX_ROWS, Sheet};
use crate::binary::{u16le, u32le};
use crate::hidden::plant;

use std::io::Read;

/// Groups in groups, and bytes of all drawings that are kept packed.
const DEEP: usize = 16;
const UNPACKED: usize = 48 * 1024 * 1024;
/// Pictures of one workbook.
const PICTURES: usize = 4_000;
/// Shapes of one sheet, those in groups counted as well.
const SHAPES: usize = 20_000;

/// What the records of a sheet say beside the drawing itself, each with how much of the drawing
/// had come by then: that is where the shape it belongs to ends.
#[derive(Default)]
pub(super) struct Drawn {
    pub all: Vec<u8>,
    pub kinds: Vec<(usize, u16)>,
    pub words: Vec<(usize, Text)>,
    pub charts: Vec<(usize, Graph)>,
}
pub(super) struct Text {
    pub parts: Rich,
    pub flags: u16,
}

/// One record: its kind, its number in the head, and what it holds.
struct Record<'a> {
    kind: u16,
    version: u16,
    number: u32,
    at: usize,
    data: &'a [u8],
}
/// The records one after the other; `at` is where the first one stands in the whole.
fn records(data: &[u8], mut at: usize) -> impl Iterator<Item = Record<'_>> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let head = u16le(rest, 0).ok()?;
        let kind = u16le(rest, 2).ok()?;
        let long = u32le(rest, 4).ok()? as usize;
        // One that is cut off shows what came of it.
        let data = &rest[8..rest.len().min(long.saturating_add(8))];
        let own = Record {
            kind,
            version: head & 15,
            number: u32::from(head >> 4),
            at: at + 8,
            data,
        };
        rest = &rest[8 + data.len()..];
        at += 8 + data.len();
        Some(own)
    })
}

/// The pictures of a workbook by their number from 1, each with the end its name gets.
pub(super) fn pictures(group: &[u8]) -> Vec<Option<(&'static str, &[u8])>> {
    let stores = records(group, 0).filter(|r| r.kind == 0xf000);
    let stores = stores.flat_map(|r| records(r.data, 0).filter(|r| r.kind == 0xf001));
    let all = stores.flat_map(|r| records(r.data, 0)).take(PICTURES);
    all.map(|r| {
        let own = if r.kind == 0xf007 {
            let name = usize::from(*r.data.get(33)?);
            records(r.data.get(36 + name..)?, 0).next()?
        } else {
            r
        };
        let end = match own.kind {
            0xf01a => "emf",
            0xf01b => "wmf",
            0xf01d | 0xf02a => "jpg",
            0xf01e => "png",
            0xf01f => "bmp",
            0xf029 => "tif",
            _ => return None,
        };
        // An odd number says that two marks of sixteen bytes stand before the picture.
        let marks = if own.number & 1 == 1 { 32 } else { 16 };
        Some((end, own.data.get(marks..)?))
    })
    .collect()
}

/// At most one byte more than there is room for.
fn unpacked(data: &[u8], left: usize) -> Option<Vec<u8>> {
    let mut own = Vec::new();
    let most = if plant("sheet-old-picture-unbounded") {
        u64::MAX
    } else {
        left as u64 + 1
    };
    let mut read = flate2::read::ZlibDecoder::new(data).take(most);
    read.read_to_end(&mut own).ok()?;
    Some(own)
}

/// The bytes of a picture as they would stand in a file of their own.
fn whole(end: &str, data: &[u8], left: &mut usize) -> Option<Vec<u8>> {
    let own = match end {
        "emf" | "wmf" => {
            let (packed, data) = (*data.get(32)? == 0, data.get(34..)?);
            if packed {
                unpacked(data, *left)?
            } else {
                data.to_vec()
            }
        }
        "bmp" => {
            let data = data.get(1..)?;
            let (head, bits) = (u32le(data, 0).ok()? as usize, u16le(data, 14).ok()?);
            let (packed, used) = (u32le(data, 16).ok()?, u32le(data, 32).ok()? as usize);
            let colors = match (used, bits) {
                (0, 1..=8) => 1 << bits,
                (n, _) => n.min(256),
            };
            let masks = if packed == 3 && head == 40 { 12 } else { 0 };
            let start = 14 + head.min(200) + masks + colors * 4;
            let mut own = b"BM".to_vec();
            own.extend((data.len() as u32 + 14).to_le_bytes());
            own.extend([0; 4]);
            own.extend((start as u32).to_le_bytes());
            own.extend(data);
            own
        }
        _ => data.get(1..)?.to_vec(),
    };
    *left = left.checked_sub(own.len())?;
    Some(own)
}

/// What a shape says of itself, as far as it matters here.
#[derive(Default)]
struct Said(Vec<(u16, u32)>);
impl Said {
    fn read(record: &Record<'_>) -> Self {
        let all = record.data.as_chunks::<6>().0.iter();
        let all = all.take(record.number as usize).map(|p| {
            let kind = u16::from_le_bytes([p[0], p[1]]) & 0x3fff;
            (kind, u32::from_le_bytes([p[2], p[3], p[4], p[5]]))
        });
        Self(all.collect())
    }
    fn n(&self, kind: u16) -> Option<u32> {
        self.0.iter().find(|p| p.0 == kind).map(|p| p.1)
    }
    /// One of the switches that share a number: its value counts where the upper half says so.
    fn on(&self, kind: u16, bit: u32) -> Option<bool> {
        let all = self.n(kind)?;
        (all >> 16 & bit != 0).then_some(all & bit != 0)
    }
    /// A number with sixteen places after the point.
    fn part(&self, kind: u16) -> f64 {
        self.n(kind).map_or(0.0, |n| f64::from(n as i32) / 65_536.0)
    }
}

/// Reads the shapes of one sheet onto it.
pub(super) struct Reader<'a> {
    pub drawn: &'a Drawn,
    pub pictures: &'a [Option<(&'static str, &'a [u8])>],
    pub usual: &'a Usual<'a>,
    pub things: &'a mut OnSheets,
    /// The pictures handed over already, and what the others may still take.
    pub given: &'a mut std::collections::HashSet<usize>,
    pub left: &'a mut usize,
    /// The shapes met so far.
    pub met: usize,
    /// Whether what is read now lies in a chart: places are parts of it there.
    pub chart: bool,
}
/// How many parts a chart is cut in, down and across.
const PARTS: f64 = 4_000.0;
pub(super) const LEFT: usize = UNPACKED;

/// Where a shape stands: in the cells, or in its group.
#[derive(Clone, Copy)]
enum At {
    Cells([u16; 8]),
    Group([f64; 4]),
}
struct One {
    at: Option<At>,
    shape: Option<Shape>,
}

impl<'a> Reader<'a> {
    pub fn read(mut self, sheet: &Sheet) -> Vec<(Corner, End)> {
        let mut stand = Vec::new();
        for (at, shape) in self.all() {
            let At::Cells(at) = at else { continue };
            let Some(place) = place(at, sheet) else {
                continue;
            };
            if self.lay(&shape).is_none() {
                break;
            }
            stand.push(place);
        }
        stand
    }
    /// The chart that is a sheet of its own.
    pub fn alone(mut self) -> Vec<(Corner, End)> {
        let chart = self.drawn.charts.first().map(|c| &c.1);
        let shape = chart.map_or_else(Shape::default, |c| self.charted(c));
        let shape = Shape {
            chart: shape.group.is_none(),
            ..shape
        };
        if self.lay(&shape).is_none() {
            return Vec::new();
        }
        let from = Corner {
            row: 1,
            column: 1,
            ..Corner::default()
        };
        let size = chart.and_then(Graph::size);
        let size = size.filter(|(w, h)| *w >= 1.0 && *h >= 1.0);
        let (w, h) = size.unwrap_or((720.0, 480.0));
        vec![(from, End::Size(w, h))]
    }
    fn lay(&mut self, shape: &Shape) -> Option<()> {
        let mut links = Vec::new();
        let node = shape.node(&mut links);
        self.things.lay(vec![node], links)
    }
    /// A chart, and in one group with it what was drawn into it.
    fn charted(&mut self, own: &'a Graph) -> Shape {
        let chart = Shape {
            chart: true,
            drawn: own.node(self.usual).map(|c| self.things.draw(c)),
            place: [0.0, 0.0, PARTS, PARTS],
            ..Shape::default()
        };
        if own.drawn.all.is_empty() || self.chart || plant("old-chart-drawing-lost") {
            return chart;
        }
        let around = std::mem::replace(&mut self.drawn, &own.drawn);
        self.chart = true;
        let mut all = vec![chart];
        for (at, shape) in self.all() {
            if let At::Group(place) = at {
                all.push(Shape { place, ..shape });
            }
        }
        self.chart = false;
        self.drawn = around;
        Shape {
            group: Some((all, [0.0, 0.0, PARTS, PARTS])),
            ..Shape::default()
        }
    }
    fn all(&mut self) -> Vec<(At, Shape)> {
        let mut all = Vec::new();
        let drawn = self.drawn;
        for page in records(&drawn.all, 0).filter(|r| r.kind == 0xf002) {
            for group in records(page.data, page.at).filter(|r| r.kind == 0xf003) {
                // The first one is the page all others stand on.
                for r in records(group.data, group.at).skip(1) {
                    if all.len() > MAX_THINGS {
                        break;
                    }
                    let one = self.one(&r, 0);
                    if let (Some(at), Some(shape)) = (one.at, one.shape) {
                        all.push((at, shape));
                    }
                }
            }
        }
        all
    }

    fn one(&mut self, r: &Record<'_>, deep: usize) -> One {
        let none = One {
            at: None,
            shape: None,
        };
        self.met += 1;
        if self.met > SHAPES && !plant("sheet-old-shapes-unbounded") {
            return none;
        }
        match r.kind {
            0xf004 => self.shape(r).0,
            0xf003 if deep < DEEP => {
                let mut all = records(r.data, r.at);
                let Some((mut own, measure)) = all.next().map(|r| self.shape(&r)) else {
                    return none;
                };
                let mut within = Vec::new();
                for r in all {
                    let one = self.one(&r, deep + 1);
                    if let (Some(At::Group(place)), Some(shape)) = (one.at, one.shape) {
                        within.push(Shape { place, ..shape });
                    }
                }
                if let Some(shape) = &mut own.shape {
                    *shape = Shape {
                        group: measure.map(|m| (within, m)),
                        turn: shape.turn,
                        flip: shape.flip,
                        ..Shape::default()
                    };
                }
                own
            }
            _ => none,
        }
    }

    /// One shape, and for the first one of a group the measure the others stand in.
    fn shape(&mut self, r: &Record<'_>) -> (One, Option<[f64; 4]>) {
        let (mut at, mut measure, mut said) = (None, None, Said::default());
        let (mut number, mut flags, mut kind) = (0, 0, None);
        let (mut text, mut chart) = (None, None);
        let four = |data: &[u8]| {
            let v = |n| u32le(data, n).ok().map(|v| f64::from(v as i32));
            let (l, t, r, b) = (v(0)?, v(4)?, v(8)?, v(12)?);
            Some([l, t, r - l, b - t])
        };
        for part in records(r.data, r.at) {
            let end = part.at + part.data.len();
            match part.kind {
                0xf00a if part.version == 2 => {
                    number = part.number;
                    flags = u32le(part.data, 4).unwrap_or(0);
                }
                0xf009 => measure = four(part.data),
                0xf00b => said = Said::read(&part),
                0xf00f => at = four(part.data).map(At::Group),
                0xf010 if self.chart => {
                    let own = part.data.get(2..).and_then(four);
                    let sound = |v: &[f64; 4]| v.iter().all(|v| v.abs() <= 2.0 * PARTS);
                    at = own.filter(sound).map(At::Group);
                }
                0xf010 => {
                    let mut all = [0; 8];
                    let sound = all.iter_mut().enumerate().all(|(n, v)| {
                        let own = u16le(part.data, 2 + n * 2);
                        own.map(|own| *v = own).is_ok()
                    });
                    at = sound.then_some(At::Cells(all));
                }
                0xf011 => {
                    let all = &self.drawn.kinds;
                    let known = all.binary_search_by_key(&end, |k| k.0);
                    kind = known.ok().map(|n| all[n].1);
                    let all = &self.drawn.charts;
                    let known = all.binary_search_by_key(&end, |c| c.0);
                    chart = known.ok().map(|n| &all[n].1);
                }
                0xf00d => {
                    let all = &self.drawn.words;
                    let known = all.binary_search_by_key(&end, |w| w.0);
                    text = known.ok().map(|n| &all[n].1);
                }
                _ => {}
            }
        }
        // Remarks open beside their cell, and what can be pressed or chosen is not for reading.
        let seen = flags & 8 == 0
            && said.on(0x03bf, 2) != Some(true)
            && !matches!(kind, Some(0x0b..=0x14 | 0x19)) | plant("sheet-old-remarks-shown");
        let shape = seen.then(|| match chart {
            Some(chart) if kind == Some(5) => self.charted(chart),
            _ => self.look(number, flags, kind, &said, text),
        });
        (One { at, shape }, measure)
    }

    fn look(
        &mut self,
        number: u32,
        flags: u32,
        kind: Option<u16>,
        said: &Said,
        text: Option<&Text>,
    ) -> Shape {
        let color = |n: u32| match n >> 24 {
            0x08 => (self.usual.color)(n & 0xffff),
            0 | 2 => Some((n & 0xff) << 16 | n & 0xff00 | n >> 16 & 0xff),
            _ => None,
        };
        let picture = said.n(0x0104).filter(|_| number == 75 || kind == Some(8));
        let filled = said.on(0x01bf, 0x10).unwrap_or(picture.is_none());
        let lined = said.on(0x01ff, 8).unwrap_or(picture.is_none());
        let fill = said.n(0x0181).map_or(Some(0xff_ffff), color);
        let line = said.n(0x01c0).map_or(Some(0), color).unwrap_or(0);
        let wide = f64::from(said.n(0x01cb).unwrap_or(9_525)) / 12_700.0;
        let name = form(number);
        let mut own = Shape {
            fill: fill.filter(|_| filled && name.is_some()),
            line: (lined && name.is_some()).then_some((
                line,
                wide.min(200.0),
                said.n(0x01ce).unwrap_or(0) != 0,
            )),
            form: name.map(str::to_owned),
            turn: said.part(4),
            flip: (flags & 0x40 != 0, flags & 0x80 != 0),
            chart: kind == Some(5),
            ..Shape::default()
        };
        if let Some(n) = picture {
            let cut = [0x102, 0x100, 0x103, 0x101].map(|k| said.part(k).clamp(-10.0, 10.0));
            own.picture = Some((self.given(n as usize), cut));
        }
        if let Some(text) = text {
            own.down = match text.flags >> 4 & 7 {
                2 => Down::Middle,
                3 => Down::Bottom,
                _ => Down::Top,
            };
            let across = match text.flags >> 1 & 7 {
                2 => Across::Middle,
                3 => Across::Right,
                4 => Across::Justify,
                _ => Across::Left,
            };
            own.text = paragraphs(&text.parts, across);
        }
        own
    }

    /// The name of a picture by its number, once its bytes are handed over.
    fn given(&mut self, n: usize) -> String {
        let own = n.checked_sub(1).and_then(|n| *self.pictures.get(n)?);
        let Some((end, data)) = own else {
            return String::new();
        };
        let name = format!("given/{n}.{end}");
        if self.given.insert(n)
            && let Some(bytes) = whole(end, data, self.left)
        {
            self.things.give(name.clone(), bytes);
        }
        name
    }
}

/// The words of a shape in their paragraphs.
fn paragraphs(parts: &Rich, across: Across) -> Vec<Paragraph> {
    let mut all = vec![Paragraph {
        across,
        parts: Vec::new(),
    }];
    for (words, font) in parts {
        for (n, line) in words.split(['\n', '\r']).enumerate() {
            if n > 0 {
                all.push(Paragraph {
                    across,
                    parts: Vec::new(),
                });
            }
            if let (Some(last), false) = (all.last_mut(), line.is_empty()) {
                let font = font.clone().unwrap_or_else(Font::default);
                last.parts.push((line.to_owned(), font));
            }
        }
    }
    all
}

/// The places of a shape in cells: columns are cut in 1024 parts there and rows in 256.
fn place(at: [u16; 8], sheet: &Sheet) -> Option<(Corner, End)> {
    let corner = |at: &[u16]| {
        let (column, row) = (u32::from(at[0]) + 1, u32::from(at[2]) + 1);
        let (wide, high) = sheet.cell(row, column);
        (row <= MAX_ROWS && column <= MAX_COLUMNS).then_some(Corner {
            row,
            column,
            right: f64::from(at[1].min(1024)) / 1024.0 * wide,
            down: f64::from(at[3].min(256)) / 256.0 * high,
        })
    };
    let (from, to) = at.split_at(4);
    Some((corner(from)?, End::Corner(corner(to)?)))
}

#[cfg(test)]
mod tests {
    use super::super::Book;
    use super::super::xls::tests::{book, broken_off, numbers, record};
    use super::super::xls::workbook;
    use super::*;
    use crate::Limits;
    use crate::shapes::said;
    use serde_json::{Value, json};

    fn part(kind: u16, head: u16, data: &[u8]) -> Vec<u8> {
        let long = (data.len() as u32).to_le_bytes();
        [&head.to_le_bytes()[..], &kind.to_le_bytes(), &long, data].concat()
    }
    fn all(kind: u16, parts: &[Vec<u8>]) -> Vec<u8> {
        part(kind, 15, &parts.concat())
    }
    fn longs(all: &[i32]) -> Vec<u8> {
        all.iter().flat_map(|n| n.to_le_bytes()).collect()
    }
    fn says(all: &[(u16, u32)]) -> Vec<u8> {
        let own = all
            .iter()
            .map(|p| [&p.0.to_le_bytes()[..], &p.1.to_le_bytes()].concat());
        part(
            0xf00b,
            (all.len() as u16) << 4 | 3,
            &own.collect::<Vec<_>>().concat(),
        )
    }
    fn head(form: u16, flags: i32) -> Vec<u8> {
        part(0xf00a, form << 4 | 2, &longs(&[1, flags]))
    }
    /// From the second column, a quarter into it, and the third row, to the fourth and the sixth.
    fn cells() -> Vec<u8> {
        part(0xf010, 0, &numbers(&[0, 1, 256, 2, 128, 3, 0, 5, 0]))
    }
    /// The records that end a shape on a sheet: what kind of thing it is.
    fn kind(n: u16) -> Vec<u8> {
        record(0x5d, &numbers(&[0x15, 18, n, 1, 0, 0, 0, 0, 0, 0, 0]))
    }
    fn page(shapes: &[Vec<u8>]) -> Vec<u8> {
        let mut own = vec![all(0xf004, &[head(0, 5)])];
        own.extend(shapes.iter().cloned());
        all(0xf002, &[all(0xf003, &own)])
    }
    fn dot() -> Vec<u8> {
        // A picture of one red point, without the head a file would have.
        let mut own = longs(&[40, 1, 1, 0x18_0001, 0, 4, 0, 0, 0, 0]);
        own.extend([0, 0, 255, 0]);
        own
    }
    fn told(drawing: Vec<u8>, after: Vec<Vec<u8>>, pictures: &[u8]) -> Book {
        workbook(&bytes(&drawing, after, pictures), &Limits::default()).expect("sound")
    }
    fn bytes(drawing: &[u8], after: Vec<Vec<u8>>, pictures: &[u8]) -> Vec<u8> {
        // Cut in two: the second part is told as going on.
        let (a, b) = drawing.split_at(drawing.len() / 2);
        let mut own = vec![record(0xec, a), record(0x3c, b)];
        own.extend(after);
        let mut bytes = book(&own);
        if !pictures.is_empty() {
            // Before the end of what counts for all sheets, whose places move by as much.
            let more = record(0xeb, pictures);
            let end = bytes.windows(4).position(|w| w == [10, 0, 0, 0]).unwrap();
            let tab = end - 9;
            let at = u32::from_le_bytes(bytes[tab..tab + 4].try_into().unwrap());
            bytes[tab..tab + 4].copy_from_slice(&(at + more.len() as u32).to_le_bytes());
            bytes.splice(end..end, more);
        }
        bytes
    }
    fn one(book: &mut Book, n: usize, size: (f64, f64)) -> Value {
        let things = book.things.as_mut().expect("things");
        things.sized(n - 1, size);
        things.one(n, None).expect("drawn")
    }

    #[test]
    fn a_box_of_an_old_sheet_has_its_place_its_colours_and_its_words() {
        let own = all(
            0xf004,
            &[
                head(202, 0xa00),
                says(&[(0x181, 0x00_80ff), (0x1c0, 0x0800_0008), (0x1cb, 25_400)]),
                cells(),
                part(0xf011, 0, &[]),
                part(0xf00d, 0, &[]),
            ],
        );
        let mut words = numbers(&[2 << 1 | 3 << 4, 0, 0, 0, 0, 7, 16, 0, 0]);
        words.truncate(18);
        let after = vec![
            kind(6),
            record(0x1b6, &words),
            record(0x3c, b"\0Red ink"),
            record(0x3c, &numbers(&[0, 0, 0, 0, 4, 6, 0, 0])),
        ];
        let mut book = told(page(&[own]), after, &[]);
        let (from, to) = book.sheets[0].things[0];
        assert_eq!((from.column, from.row), (2, 3));
        let (wide, high) = book.sheets[0].cell(3, 2);
        assert_eq!((from.right, from.down), (wide / 4.0, high / 2.0));
        assert!(matches!(to, End::Corner(c) if (c.column, c.row) == (4, 6)));
        let thing = one(&mut book, 1, (100.0, 40.0));
        assert_eq!(said(&thing).trim(), "Red ink");
        let item = &thing["items"][0];
        assert_eq!(item["at"], json!([0.0, 0.0, 100.0, 40.0]), "{thing}");
        let text = thing.to_string();
        // Its ground in words of the file, its edge by a number in the colours of the workbook.
        assert!(
            text.contains("[255,128,0,1000]") && text.contains("[1,2,3,1000]"),
            "{text}"
        );
        assert!(text.contains("Verdana"), "{text}");
    }

    /// A picture and an ellipse in a group, and the pictures of the workbook.
    fn grouped() -> (Vec<u8>, Vec<u8>) {
        let mut data = vec![0; 17];
        data.extend(dot());
        let own = part(0xf01f, 0x7a8 << 4, &data);
        let entry = part(0xf007, 0, &[vec![0; 36], own].concat());
        let pictures = all(0xf000, &[all(0xf001, &[entry])]);
        let place = |l, t, r, b| part(0xf00f, 0, &longs(&[l, t, r, b]));
        let group = all(
            0xf003,
            &[
                all(
                    0xf004,
                    &[
                        part(0xf009, 1, &longs(&[1_000, 1_000, 3_000, 2_000])),
                        head(0, 0x201),
                        cells(),
                    ],
                ),
                all(
                    0xf004,
                    &[
                        head(75, 0xa02),
                        says(&[(0x104, 1)]),
                        place(1_000, 1_000, 2_000, 2_000),
                    ],
                ),
                all(0xf004, &[head(3, 0xa02), place(2_000, 1_500, 3_000, 2_000)]),
            ],
        );
        (group, pictures)
    }

    #[test]
    fn a_picture_and_a_group_of_an_old_sheet_are_drawn() {
        let (group, pictures) = grouped();
        let mut book = told(page(&[group]), Vec::new(), &pictures);
        let thing = one(&mut book, 1, (80.0, 40.0));
        let places = thing["items"].as_array().unwrap().iter();
        let places: Vec<_> = places.map(|i| i["at"].clone()).collect();
        assert_eq!(
            places,
            [
                json!([0.0, 0.0, 40.0, 40.0]),
                json!([40.0, 20.0, 40.0, 20.0])
            ],
            "{thing}"
        );
        let picture = book.things.as_mut().unwrap().picture(0, None);
        let picture = picture.expect("the picture");
        // With the head it has in a file, which says where the points begin.
        assert_eq!(picture[..2], *b"BM");
        assert_eq!(picture[picture[10] as usize..], [0, 0, 255, 0]);
    }

    #[test]
    fn remarks_and_controls_of_an_old_sheet_do_not_cover_it() {
        let own = |flags| all(0xf004, &[head(202, flags), cells(), part(0xf011, 0, &[])]);
        // Each shape ends where the record of its kind comes.
        let first = page(&[own(0xa00)]);
        let kinds = [0x19, 0x14, 0x0b, 2];
        let records: Vec<_> = kinds
            .iter()
            .flat_map(|n| [record(0xec, &first), kind(*n)])
            .collect();
        let book = workbook(&book(&records), &Limits::default()).expect("sound");
        assert_eq!(book.sheets[0].things.len(), 1);
    }

    #[test]
    fn an_old_drawing_broken_off_anywhere_ends_in_an_answer() {
        let (group, pictures) = grouped();
        let whole = bytes(&page(&[group]), Vec::new(), &pictures);
        let mut drawn = 0;
        broken_off(&whole, |book| {
            for n in 1..=book.sheets.iter().map(|s| s.things.len()).sum() {
                one(book, n, (80.0, 40.0));
                let _ = book.things.as_mut().unwrap().picture(0, None);
                drawn += 1;
            }
        });
        assert!(drawn > 100, "{drawn}");
    }

    #[test]
    fn what_a_packed_old_picture_may_become_has_an_end() {
        use std::io::Write;
        let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(&vec![0; 3_000_000]).unwrap();
        let packed = packed.finish().unwrap();
        assert_eq!(unpacked(&packed, 1_000).unwrap().len(), 1_001);
        let data = [&[0; 34][..], &packed].concat();
        let mut left = 4_000_000;
        assert!(whole("emf", &data, &mut left).is_some());
        // The next one no longer fits beside it.
        assert!(whole("emf", &data, &mut left).is_none());
        assert_eq!(left, 1_000_000);
    }

    #[test]
    fn groups_full_of_shapes_have_an_end() {
        let drawn = Drawn::default();
        let mut things = OnSheets::older(Limits::default()).unwrap();
        let small = all(
            0xf004,
            &[head(1, 0), part(0xf00f, 0, &longs(&[0, 0, 1, 1]))],
        );
        let many = [
            vec![all(
                0xf004,
                &[part(0xf009, 1, &longs(&[0, 0, 9, 9])), head(0, 1), cells()],
            )],
            vec![small; SHAPES + 9],
        ];
        let group = all(0xf003, &many.concat());
        let none = Default::default();
        let mut reader = Reader {
            drawn: &drawn,
            pictures: &[],
            usual: &Usual::none(&none),
            things: &mut things,
            given: &mut Default::default(),
            left: &mut 0,
            met: 0,
            chart: false,
        };
        let record = records(&group, 0).next().unwrap();
        let own = reader.one(&record, 0).shape.unwrap();
        assert_eq!(own.group.unwrap().0.len(), SHAPES - 1);
        // Groups in groups end as well.
        let mut deep = many[0][0].clone();
        for _ in 0..40 {
            deep = all(0xf003, &[many[0][0].clone(), deep]);
        }
        let record = records(&deep, 0).next().unwrap();
        reader.one(&record, 0);
    }
}
