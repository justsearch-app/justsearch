//! What a worksheet looks like, for the window to build: its cells at their places with widths,
//! heights, colours, borders and the words Excel shows in them. Numbers, colours and words only;
//! nothing of the file's own markup, addresses, formulas or macros is in it.
mod art;
mod build;
mod formula;
mod graph;
mod list;
mod look;
mod number;
mod odg;
mod ods;
mod rules;
mod shape;
mod table;
mod things;
mod xls;
mod xlsx;

use crate::hidden::plant;
use crate::{Error, Limits};
use look::{Color, Looks};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Instant;
pub use things::MAX_THINGS;
use things::{Corner, End, OnSheets};

/// Most cells, characters and other parts of one workbook; the rest is left out and `cut` says so.
pub const MAX_VALUES: usize = 400_000;
/// Runs of empty cells that are only coloured or framed; more of them are left out silently.
pub const MAX_EMPTY: usize = 200_000;
pub const MAX_CELLS: usize = MAX_VALUES + MAX_EMPTY;
pub const MAX_CHARS: usize = 8_000_000;
pub const MAX_SHEETS: usize = 512;
pub const MAX_JOINED: usize = 20_000;
/// Rows and columns without words that are still shown as they look, beyond those with words.
const DRESSED: (u32, u32) = (500, 40);
/// Stretches of columns or rows with a size of their own, for one sheet.
pub const MAX_SIZES: usize = 60_000;
pub const MAX_ROWS: u32 = 1_048_576;
pub const MAX_COLUMNS: u32 = 16_384;
/// Characters one cell can hold (Excel's own limit), of a sheet's name, and of one part of the
/// answer; most parts of one workbook.
pub const MAX_WORDS: usize = 32_767;
pub const MAX_NAME: usize = 200;
const PIECE: usize = 200_000;
pub const MAX_PIECES: usize = 400;
/// Widest column and highest row in pixels; Excel's own limits are 255 letters and 409 points.
pub const MAX_SIZE: u32 = 2_000;

/// How a cell's words sit when nothing else is said, and what happens when they do not fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Text,
    /// A number with a form of its own: "###" where it does not fit.
    Number,
    /// A number without one: shown with fewer places where it does not fit.
    General,
    /// TRUE, FALSE and errors stand in the middle.
    Middle,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Cell {
    pub column: u32,
    /// The last column of a run of empty cells that look the same; `column` for all others.
    pub last: u32,
    pub look: usize,
    pub sort: Sort,
    /// Words with the look of each part; empty for a cell that is only coloured or framed.
    pub words: Vec<(String, usize)>,
    /// What stands at the left edge while the words stand at the right one, as in "€      5.00".
    pub before: String,
    pub value: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    pub number: u32,
    pub cells: Vec<Cell>,
}

/// A stretch of rows or columns, from 1. Without a size it has the usual one, or for a row the
/// one its words need.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Size {
    pub first: u32,
    pub last: u32,
    pub size: Option<u32>,
    pub look: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sheet {
    pub name: String,
    pub hidden: bool,
    pub tab: Option<Color>,
    /// Usual width of a column and height of a row, in pixels.
    pub width: u32,
    pub height: u32,
    pub wide: Vec<Size>,
    pub high: Vec<Size>,
    /// Rows and columns that stay in sight.
    pub fixed: (u32, u32),
    /// First and last row, first and last column of cells that are one.
    pub joined: Vec<[u32; 4]>,
    pub lines: bool,
    /// Column A stands at the right.
    pub right: bool,
    /// It has no cells: a chart that is a sheet of its own.
    pub bare: bool,
    /// The first and the last of the rows that are left out before later ones.
    pub gap: Option<(u32, u32)>,
    pub rows: Vec<Row>,
    /// What lies on its cells, in the order it is laid down.
    pub things: Vec<(Corner, End)>,
}

impl Sheet {
    /// How high the rows from the first to the last of `rows` are, and how those look that have no cells.
    fn row(&mut self, (first, last): (u32, u32), size: Option<u32>, look: usize) {
        if (size.is_some() || look != 0) && self.high.len() < MAX_SIZES {
            self.high.push(Size {
                first,
                last,
                size,
                look,
            });
        }
    }
    /// The last row and column worth scrolling to. Files dress whole columns down to the last
    /// possible row: beyond the words only a little of that is shown.
    fn reach(&self) -> (u32, u32) {
        let (mut rows, mut columns) = (0, 0);
        for row in &self.rows {
            let filled = row.cells.iter().any(|c| !c.words.is_empty());
            if filled || rows == 0 || row.number < rows + DRESSED.0 {
                rows = row.number;
            }
            for c in &row.cells {
                let last = c.last.min(c.column + DRESSED.1);
                columns = columns.max(if c.words.is_empty() { last } else { c.column });
            }
        }
        (rows, columns)
    }
    /// Width and height of a cell in points.
    fn cell(&self, row: u32, column: u32) -> (f64, f64) {
        let own = |sizes: &[Size], usual, n| {
            let at = sizes.partition_point(|z| z.last < n);
            let own = sizes.get(at).filter(|z| z.first <= n);
            f64::from(own.and_then(|z| z.size).unwrap_or(usual)) / PIXEL
        };
        (
            own(&self.wide, self.width, column),
            own(&self.high, self.height, row),
        )
    }
    fn places(&self) -> Places {
        Places {
            columns: Measure::new(&self.wide, self.width),
            rows: Measure::new(&self.high, self.height),
        }
    }
}

/// Where the rows and columns of a sheet begin.
struct Places {
    columns: Measure,
    rows: Measure,
}
impl Places {
    fn of(&self, c: &Corner) -> (f64, f64) {
        (
            self.columns.far(c.column, c.right * PIXEL),
            self.rows.far(c.row, c.down * PIXEL),
        )
    }
    /// Width and height of a thing in pixels.
    fn extent(&self, (from, end): &(Corner, End)) -> (f64, f64) {
        match end {
            End::Size(w, h) => (w * PIXEL, h * PIXEL),
            End::Corner(to) => {
                let (a, b) = (self.of(from), self.of(to));
                ((b.0 - a.0).max(0.0), (b.1 - a.1).max(0.0))
            }
        }
    }
    /// The last row and column a thing lies on.
    fn under(&self, (from, end): &(Corner, End)) -> (u32, u32) {
        match end {
            End::Corner(to) => (to.row, to.column),
            End::Size(w, h) => {
                let (x, y) = self.of(from);
                let last = |all: &Measure, far, most| all.at(far - 0.01, most).0;
                (
                    last(&self.rows, y + h * PIXEL, MAX_ROWS).max(from.row),
                    last(&self.columns, x + w * PIXEL, MAX_COLUMNS).max(from.column),
                )
            }
        }
    }
}

/// How far from the first row or column each place is, in pixels, found by halving.
struct Measure {
    usual: f64,
    /// First and last of each stretch with a size of its own, how far away it begins, its size.
    all: Vec<(u32, u32, f64, f64)>,
}
impl Measure {
    fn new(sizes: &[Size], usual: u32) -> Self {
        let usual = f64::from(usual);
        let (mut next, mut far) = (1, 0.0);
        let mut all = Vec::with_capacity(sizes.len());
        for z in sizes.iter().filter(|z| z.first <= z.last) {
            let size = z.size.map_or(usual, f64::from);
            far += f64::from(z.first.saturating_sub(next)) * usual;
            all.push((z.first, z.last, far, size));
            far += f64::from(z.last - z.first + 1) * size;
            next = z.last + 1;
        }
        Self { usual, all }
    }
    /// A place in a cell, which ends where the cell does.
    fn far(&self, n: u32, into: f64) -> f64 {
        let at = self.all.partition_point(|z| z.0 <= n);
        let Some((first, last, far, size)) = at.checked_sub(1).map(|at| self.all[at]) else {
            return f64::from(n - 1) * self.usual + into.min(self.usual);
        };
        if n <= last {
            return far + f64::from(n - first) * size + into.min(size);
        }
        let end = far + f64::from(last - first + 1) * size;
        end + f64::from(n - last - 1) * self.usual + into.min(self.usual)
    }
    /// The cell at a place, and how far into it that is.
    fn at(&self, far: f64, most: u32) -> (u32, f64) {
        let far = far.max(0.0);
        let own = self.all.partition_point(|z| z.2 <= far);
        let (first, begin, size) = match own.checked_sub(1).map(|at| self.all[at]) {
            None => (1, 0.0, self.usual),
            Some((first, last, begin, size)) => {
                let end = begin + f64::from(last - first + 1) * size;
                if far < end {
                    (first, begin, size)
                } else {
                    (last + 1, end, self.usual)
                }
            }
        };
        let count = ((far - begin) / size.max(1.0)).floor();
        let n = first.saturating_add(count as u32).min(most);
        let into = far - begin - f64::from(n.saturating_sub(first)) * size;
        (n, into.clamp(0.0, size))
    }
}

/// Joined cells by the row that is looked at, so that thousands of them are found by halving:
/// at one row they stand beside each other. `[first row, last row, first column, last column]`.
#[derive(Default)]
pub(crate) struct Joined(BTreeMap<u32, [u32; 4]>);
impl Joined {
    /// Takes the next one from above, unless it would lie over one that is there.
    fn add(&mut self, one: [u32; 4]) -> bool {
        while let Some((&left, before)) = self.0.range(..=one[3]).next_back()
            && before[3] >= one[2]
        {
            if before[1] >= one[0] {
                return false;
            }
            self.0.remove(&left);
        }
        self.0.insert(one[2], one);
        true
    }
    pub fn at(&self, row: u32, column: u32) -> Option<&[u32; 4]> {
        let (_, one) = self.0.range(..=column).next_back()?;
        (one[3] >= column && (one[0]..=one[1]).contains(&row)).then_some(one)
    }
}
/// Joined cells from above, and of those that lie over each other only the first: Excel calls
/// such a file damaged, and nobody could say what stands where.
pub fn apart(joined: &mut Vec<[u32; 4]>) {
    joined.sort_unstable();
    let mut all = Joined::default();
    joined.retain(|one| all.add(*one));
}

/// Pixels of a point.
const PIXEL: f64 = 96.0 / 72.0;

/// An attribute as a number.
fn number<T: std::str::FromStr>(e: &quick_xml::events::BytesStart<'_>, key: &str) -> Option<T> {
    crate::xml::attr(e, key)?.trim().parse().ok()
}

#[derive(Default)]
pub(crate) struct Book {
    pub sheets: Vec<Sheet>,
    /// The sheet the file opens with.
    pub first: usize,
    pub looks: Looks,
    pub cut: bool,
    pub things: Option<OnSheets>,
    cells: usize,
    empty: usize,
    chars: usize,
}
impl Book {
    /// Whether another cell finds room. An empty one that does not is only left out.
    fn room(&mut self, cell: &Cell) -> Room {
        if cell.words.is_empty() {
            self.empty += 1;
            return if self.empty > MAX_EMPTY {
                Room::Skip
            } else {
                Room::Yes
            };
        }
        let chars: usize = cell.words.iter().map(|w| w.0.len()).sum();
        let over = self.cells >= MAX_VALUES || self.chars.saturating_add(chars) > MAX_CHARS;
        if over && !plant("sheet-values-unbounded") {
            self.cut = true;
            return Room::Full;
        }
        self.cells += 1;
        self.chars += chars;
        Room::Yes
    }
}
#[derive(PartialEq)]
enum Room {
    Yes,
    Skip,
    Full,
}

/// A workbook as the window asks for it: what it is made of, and its cells in parts.
pub struct Told {
    pub about: Value,
    /// Each as JSON: `[[sheet, row, cells], ...]`.
    pub pieces: Vec<String>,
    things: Option<OnSheets>,
}
impl Told {
    /// What lies on the cells, by its number from 1: in the form of a slide as large as its place.
    pub fn thing(&mut self, number: usize, until: Option<Instant>) -> Result<Value, Error> {
        let things = self.things.as_mut();
        let things = things.ok_or(Error::TooLarge("thing number"))?;
        things.one(number, until)
    }
    /// The bytes of a picture that a thing named by this number.
    pub fn picture(&mut self, number: usize, until: Option<Instant>) -> Result<Vec<u8>, Error> {
        let things = self.things.as_mut();
        let things = things.ok_or(Error::TooLarge("picture number"))?;
        things.picture(number, until)
    }
}

/// Takes a workbook apart. With `until` it ends in time with what it has.
pub fn read(bytes: &[u8], limits: &Limits, until: Option<Instant>) -> Result<Told, Error> {
    let limits = Limits {
        deadline: until.filter(|_| !plant("sheet-time-ignored")),
        ..limits.clone()
    };
    let _shown = crate::format::Chosen::enter(true);
    let book = if bytes.starts_with(b"PK") {
        // Only an OpenDocument file has its contents under this name.
        match ods::read(bytes, &limits)? {
            Some(book) => book,
            None => xlsx::read(bytes, &limits)?,
        }
    } else if bytes.starts_with(crate::cfb::MAGIC) {
        xls::read(bytes, &limits)?
    } else {
        return Err(Error::NotDocx("not a workbook".into()));
    };
    if book.sheets.is_empty() {
        return Err(Error::Xml("no sheets".into()));
    }
    Ok(told(book))
}

/// A list of values between commas, semicolons, tabs or bars as one sheet without a name. Of one
/// that is too long the beginning, and what lies around row `near`.
pub fn list(text: &str, near: Option<u32>, until: Option<Instant>) -> Told {
    told(list::read(text, near, until))
}

fn told(mut book: Book) -> Told {
    let mut number = 0;
    let mut sheets = Vec::with_capacity(book.sheets.len());
    if !plant("sheet-usual-size-unbounded") {
        // Of a size that no window could show the largest possible is left.
        for one in &mut book.sheets {
            (one.width, one.height) = (one.width.min(MAX_SIZE), one.height.min(MAX_SIZE));
        }
    }
    for one in &book.sheets {
        let places = one.places();
        let mut about = sheet(one, &places);
        let mut things = Vec::with_capacity(one.things.len());
        for thing in &one.things {
            let (wide, high) = places.extent(thing);
            if let Some(own) = &mut book.things {
                own.sized(number, (wide / PIXEL, high / PIXEL));
            }
            number += 1;
            things.push(stands(number, thing));
        }
        about["things"] = things.into();
        sheets.push(about);
    }
    let mut pieces = Vec::new();
    let (mut piece, mut size, mut cut) = (Vec::new(), 0, book.cut);
    // The sheet the person sees first comes first.
    let mut order: Vec<usize> = (0..book.sheets.len()).collect();
    order.sort_by_key(|n| *n != book.first);
    let mut end = |piece: &mut Vec<Value>| {
        pieces.push(Value::Array(std::mem::take(piece)).to_string());
        pieces.len() >= MAX_PIECES
    };
    'all: for n in order {
        for row in std::mem::take(&mut book.sheets[n].rows) {
            size += 12;
            let cells: Vec<_> = row.cells.iter().map(|c| cell(c, &mut size)).collect();
            piece.push(json!([n, row.number, cells]));
            if size >= PIECE {
                size = 0;
                if end(&mut piece) {
                    cut = true;
                    break 'all;
                }
            }
        }
    }
    if !piece.is_empty() {
        end(&mut piece);
    }
    let (fonts, looks) = book.looks.told();
    Told {
        about: json!({"pieces": pieces.len(), "cut": cut, "first": book.first,
            "fonts": fonts, "looks": looks, "sheets": sheets}),
        pieces,
        things: book.things,
    }
}

/// Its number, then row and column with how far into them in pixels, of its first corner and of
/// its last one. A thing that has a size instead of a last corner names row and column 0 there.
fn stands(number: usize, (from, end): &(Corner, End)) -> Value {
    let px = |points: f64| (points * PIXEL * 100.0).round() / 100.0;
    let to = match end {
        End::Corner(to) => (to.row, px(to.down), to.column, px(to.right)),
        End::Size(w, h) => (0, px(*h), 0, px(*w)),
    };
    let from = (from.row, px(from.down), from.column, px(from.right));
    json!([
        number, from.0, from.1, from.2, from.3, to.0, to.1, to.2, to.3
    ])
}

/// Words as a page can show them: signs that steer a printer or a terminal say nothing there.
fn seen(text: &str) -> std::borrow::Cow<'_, str> {
    let steers = |c: char| c.is_control() && !matches!(c, '\n' | '\t');
    if !text.contains(steers) || plant("sheet-control-signs-kept") {
        return text.into();
    }
    text.chars().filter(|c| !steers(*c)).collect()
}

/// `[column, look, last]` for empty cells, else `[column, look, sort, words, before]`.
fn cell(c: &Cell, size: &mut usize) -> Value {
    if c.words.is_empty() {
        *size += 10;
        return json!([c.column, c.look, c.last]);
    }
    let sort = match c.sort {
        Sort::Text => "t",
        Sort::Number => "n",
        Sort::General => "g",
        Sort::Middle => "m",
    };
    *size += 16 + c.before.len();
    *size += c.words.iter().map(|w| 6 + w.0.len()).sum::<usize>();
    let words = match &c.words[..] {
        [(text, look)] if *look == c.look => json!(seen(text)),
        parts => parts
            .iter()
            .map(|(t, look)| json!([seen(t), look]))
            .collect(),
    };
    if c.before.is_empty() {
        json!([c.column, c.look, sort, words])
    } else {
        json!([c.column, c.look, sort, words, seen(&c.before)])
    }
}

fn sheet(s: &Sheet, places: &Places) -> Value {
    let sizes = |all: &[Size]| -> Value {
        all.iter()
            .map(|z| json!([z.first, z.last, z.size, z.look]))
            .collect()
    };
    let (mut rows, mut columns) = s.reach();
    for thing in &s.things {
        let (row, column) = places.under(thing);
        (rows, columns) = (rows.max(row), columns.max(column));
    }
    json!({
        "name": seen(&s.name).replace(['\n', '\t'], " "), "hidden": s.hidden, "tab": s.tab, "width": s.width, "height": s.height,
        "wide": sizes(&s.wide), "high": sizes(&s.high), "fixed": [s.fixed.0, s.fixed.1],
        "joined": s.joined, "lines": s.lines, "right": s.right, "bare": s.bare,
        "gap": s.gap,
        "rows": rows, "columns": columns,
    })
}

fn pixels(points: f64) -> u32 {
    (points * 96.0 / 72.0)
        .round()
        .clamp(0.0, f64::from(MAX_SIZE)) as u32
}

/// The cells of one row as they come. An empty one that looks like the one before it makes that
/// one longer: files can hold millions of them.
#[derive(Default)]
struct Cells {
    all: Vec<Cell>,
    mixed: bool,
}
/// Puts a cell into its row. `false` where the book holds as much as it may.
fn put(rows: &mut BTreeMap<u32, Cells>, row: u32, cell: Cell, book: &mut Book) -> bool {
    let row = rows.entry(row).or_default();
    if !row.joins(&cell) {
        match book.room(&cell) {
            Room::Yes => row.push(cell),
            Room::Skip => {}
            Room::Full => return false,
        }
    }
    true
}
impl Cells {
    /// False when it joined the one before.
    fn joins(&mut self, cell: &Cell) -> bool {
        let Some(last) = self.all.last_mut() else {
            return false;
        };
        let runs = !plant("sheet-empty-cells-apart")
            && cell.words.is_empty()
            && last.words.is_empty()
            && last.look == cell.look
            && last.last + 1 == cell.column;
        if runs {
            last.last = cell.last;
        }
        runs
    }
    fn push(&mut self, cell: Cell) {
        self.mixed |= self.all.last().is_some_and(|c| c.last >= cell.column);
        self.all.push(cell);
    }
    /// In order, each place once, and without those that show nothing. `row` is the look of the
    /// whole row, `dressed` are the columns with a look that is seen without words.
    fn finish(mut self, looks: &Looks, row: usize, dressed: &[Size]) -> Vec<Cell> {
        if self.mixed {
            self.all.sort_by_key(|c| c.column);
            // Of two at the same place the later one counts.
            self.all.reverse();
            self.all.dedup_by(|a, b| a.column == b.column);
            self.all.reverse();
            let mut end = 0;
            self.all.retain(|c| {
                let fits = c.column > end;
                if fits {
                    end = c.last;
                }
                fits
            });
        }
        let nothing = |c: &Cell| {
            if !c.words.is_empty() {
                return false;
            }
            if row != 0 {
                return c.look == row || looks.bare(c.look) && looks.bare(row);
            }
            let mut below = dressed
                .iter()
                .filter(|z| z.first <= c.last && c.column <= z.last);
            if looks.bare(c.look) {
                return below.next().is_none();
            }
            below.any(|z| z.look == c.look && z.first <= c.column && c.last <= z.last)
        };
        self.all.retain(|c| !nothing(c));
        self.all
    }
}
