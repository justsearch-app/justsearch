//! OpenDocument spreadsheets as they look. The file holds every value also as it was last shown:
//! those words are taken, no formula is worked out and nothing linked is followed.
mod styles;

use super::build::{Rich, laid, worded};
use super::look::{Color, Font, Looks};
use super::odg::{Drawing, draws};
use super::rules::{self, AREAS, Area, Change, Found, Point, RULES, Rule, When};
use super::things::OnSheets;
use super::{
    Book, Cell, Cells, MAX_CHARS, MAX_COLUMNS, MAX_JOINED, MAX_NAME, MAX_ROWS, MAX_SHEETS,
    MAX_SIZES, MAX_WORDS, Room, Sheet, Size, Sort, number,
};
use crate::hidden::plant;
use crate::package::Package;
use crate::readers::{Xml, walk};
use crate::units::hash;
use crate::xml::attr;
use crate::{Error, Limits};
use quick_xml::events::BytesStart;
use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::sync::Arc;
pub(super) use styles::{Styles, areas};
use styles::{days, when};

const STYLES: usize = 70_000;
/// Rows that are only dressed and said to come again are written out this many times.
const AGAIN: u32 = 1_000;
/// A row dressed this far is dressed as a whole.
const WHOLE: u32 = 1_000;

/// How the person left each sheet, by its name.
#[derive(Default)]
struct Left {
    fixed: HashMap<String, (u32, u32)>,
    lines: HashMap<String, bool>,
    active: String,
}
impl Left {
    fn read(xml: &str, l: &Limits) -> Result<Self, Error> {
        let mut all = Self::default();
        let mut entry = String::new();
        let mut maps: Vec<String> = Vec::new();
        let (mut item, mut value) = (None, String::new());
        let mut one: HashMap<String, String> = HashMap::new();
        walk(xml, l, |e| {
            match e {
                Xml::Start("config-item-map-named", e) => {
                    maps.push(attr(e, "name").unwrap_or_default());
                }
                Xml::End("config-item-map-named") => {
                    maps.pop();
                }
                Xml::Start("config-item-map-entry", e) => {
                    one.clear();
                    entry = attr(e, "name").unwrap_or_default();
                }
                Xml::End("config-item-map-entry") => {
                    if maps.last().is_some_and(|m| m == "Tables") && all.fixed.len() < MAX_SHEETS {
                        // 2 for rows or columns that stay, 1 for a window cut in two.
                        let split = |side: &str, most: u32| {
                            let mode = one.get(&format!("{side}SplitMode"));
                            let at = one.get(&format!("{side}SplitPosition"));
                            let at = at.filter(|_| mode.is_some_and(|m| m == "2"));
                            at.and_then(|v| v.parse::<u32>().ok())
                                .map_or(0, |v| v.min(most))
                        };
                        let fixed = (
                            split("Vertical", MAX_ROWS),
                            split("Horizontal", MAX_COLUMNS),
                        );
                        all.fixed.insert(entry.clone(), fixed);
                        if let Some(lines) = one.get("ShowGrid") {
                            all.lines.insert(entry.clone(), lines == "true");
                        }
                    } else if let Some(active) = one.get("ActiveTable") {
                        all.active.clone_from(active);
                    }
                    one.clear();
                }
                Xml::Start("config-item", e) => (item, value) = (attr(e, "name"), String::new()),
                Xml::Text(t) if item.is_some() && value.len() < 1_000 => value.push_str(t),
                Xml::End("config-item") => {
                    if let Some(name) = item.take()
                        && one.len() < 200
                    {
                        one.insert(name, std::mem::take(&mut value));
                    }
                }
                _ => {}
            }
            Ok(())
        })?;
        Ok(all)
    }
}

pub(super) fn read(bytes: &[u8], l: &Limits) -> Result<Option<Book>, Error> {
    let mut pkg = Package::open(Cursor::new(bytes), l)?;
    let Some(xml) = pkg.part("content.xml")? else {
        return Ok(None);
    };
    let mut styles = Styles::default();
    if let Ok(Some(common)) = pkg.part("styles.xml") {
        let _ = styles.read(&common, l);
    }
    // The styles stand before the tables, which are read only once: they can be long.
    let end = xml.find("<office:body").unwrap_or(xml.len());
    let _ = styles.read(&xml[..end], l);
    let left = match pkg.part("settings.xml") {
        Ok(Some(xml)) => Left::read(&xml, l).unwrap_or_default(),
        _ => Left::default(),
    };
    let mut book = Book {
        looks: Looks::new(styles.cell("Default")),
        // Only a file that has any drawing is kept for it.
        things: xml
            .contains("<draw:")
            .then(|| OnSheets::open(bytes.to_vec(), l.clone()).ok())
            .flatten(),
        ..Book::default()
    };
    // Newer files also have the conditions beside the table, and there they say more.
    let beside = xml.contains("conditional-formats");
    let mut reading = Reading {
        styles,
        left,
        beside,
        ..Reading::default()
    };
    let ended = walk(&xml, l, |e| reading.see(e, &mut book));
    // A file that ends too early shows what stands before.
    if ended.is_err() {
        if reading.sheet.is_some() {
            reading.close(&mut book);
        }
        book.cut = true;
    }
    let active = &reading.left.active;
    book.first = (book.sheets.iter())
        .position(|s| s.name == *active && !s.hidden)
        .or_else(|| book.sheets.iter().position(|s| !s.hidden))
        .unwrap_or(0);
    let ways = rules::Ways {
        open: true,
        epoch: false,
        until: l.deadline,
    };
    rules::apply(&mut book, &mut reading.found, ways);
    Ok(Some(book))
}

/// Where in the table the reader stands.
#[derive(Default)]
struct Reading {
    styles: Styles,
    left: Left,
    within: Within,
    /// Elements that are none of the table's own, one in the other: their words are not the cell's.
    aside: usize,
    sheet: Option<Sheet>,
    rows: BTreeMap<u32, Cells>,
    /// The last row and column that came.
    row: u32,
    column: u32,
    again: u32,
    row_style: Option<String>,
    height: Option<u32>,
    column_styles: Vec<(u32, String)>,
    cells: Vec<Cell>,
    open: Option<Open>,
    beside: bool,
    /// The rules of each sheet that is read, and of the one that is being read.
    found: Vec<Found>,
    own: Found,
    areas: Arc<[Area]>,
    points: Vec<(Point, Color)>,
    group: u32,
    drawing: Drawing,
    /// Where the cells of each style with conditions stand.
    under: BTreeMap<String, Vec<Area>>,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Within {
    #[default]
    File,
    Book,
    Table,
    Row,
    Cell,
    Rules,
}
pub(super) struct Open {
    cell: Cell,
    again: u32,
    pub font: Font,
    /// The font in force in each part of the words that is open.
    fonts: Vec<Option<Font>>,
    pub parts: Rich,
    chars: usize,
    lines: usize,
    reading: bool,
    space: bool,
    shade: Option<Color>,
}
impl Open {
    pub fn new(font: Font) -> Self {
        Self {
            cell: Cell::default(),
            again: 1,
            font,
            fonts: Vec::new(),
            parts: Vec::new(),
            chars: 0,
            lines: 1,
            reading: true,
            space: true,
            shade: None,
        }
    }
    fn say(&mut self, text: &str) {
        let left = MAX_WORDS.saturating_sub(self.chars);
        let text: String = text.chars().take(left).collect();
        if text.is_empty() {
            return;
        }
        self.chars += text.chars().count();
        let font = self.fonts.last().cloned().flatten();
        let more = self.parts.len() < 200;
        match self.parts.last_mut() {
            Some(last) if last.1 == font || !more => last.0.push_str(&text),
            _ => self.parts.push((text, font)),
        }
    }
}

impl Reading {
    fn see(&mut self, e: Xml<'_>, book: &mut Book) -> Result<(), Error> {
        if self.aside > 0 {
            match e {
                Xml::Start(..) => self.aside += 1,
                Xml::End(_) => self.aside -= 1,
                Xml::Text(_) => {}
            }
            return Ok(());
        }
        if self.drawing.open() {
            self.aside = usize::from(self.drawing.see(e, &self.styles));
            return Ok(());
        }
        match (self.within, e) {
            (Within::Table | Within::Cell, e @ Xml::Start(name, _)) if draws(name) => {
                let cell = (self.within == Within::Cell).then_some((self.row + 1, self.column + 1));
                self.drawing.at(cell);
                self.aside = usize::from(self.drawing.see(e, &self.styles));
            }
            (Within::File, Xml::Start("spreadsheet", _)) => self.within = Within::Book,
            (Within::File, _) => {}
            (Within::Book, Xml::Start("table", e)) if book.sheets.len() < MAX_SHEETS => {
                self.open_sheet(e);
            }
            (Within::Book, Xml::End("spreadsheet")) => self.within = Within::File,
            (Within::Table, Xml::End("table")) => self.close(book),
            (Within::Table, Xml::Start("table-column", e)) => self.columns(e, book),
            (Within::Table, Xml::Start("table-row", e)) => self.open_row(e)?,
            (Within::Table, Xml::Start("conditional-formats", _)) => self.within = Within::Rules,
            (Within::Rules, Xml::End("conditional-formats")) => self.within = Within::Table,
            (Within::Rules, e) => self.rule(&e),
            (
                Within::Table,
                Xml::Start(
                    "table-columns"
                    | "table-header-columns"
                    | "table-column-group"
                    | "table-rows"
                    | "table-header-rows"
                    | "table-row-group"
                    | "shapes"
                    | "a",
                    _,
                )
                | Xml::End(_),
            ) => {}
            (Within::Row, Xml::Start("table-cell" | "covered-table-cell", e)) => {
                self.open_cell(e, book);
            }
            (Within::Row, Xml::End("table-row")) => self.close_row(book)?,
            (Within::Cell, Xml::End("table-cell" | "covered-table-cell")) => self.close_cell(book),
            (Within::Cell, e) => {
                if let Some(open) = &mut self.open {
                    self.aside = usize::from(words(&self.styles, open, e));
                }
            }
            (_, Xml::Start(..)) => self.aside = 1,
            _ => {}
        }
        Ok(())
    }

    fn open_sheet(&mut self, e: &BytesStart<'_>) {
        let name = attr(e, "name").unwrap_or_default();
        let key = ('t', attr(e, "style-name").unwrap_or_default());
        let mut sheet = Sheet {
            width: 85,
            height: 17,
            lines: self.left.lines.get(&name).copied().unwrap_or(true),
            fixed: self.left.fixed.get(&name).copied().unwrap_or_default(),
            ..Sheet::default()
        };
        if let Some(style) = self.styles.all.get(&key) {
            (sheet.hidden, sheet.tab, sheet.right) = (style.hidden, style.tab, style.right);
        }
        sheet.name = name.chars().take(MAX_NAME).collect();
        self.sheet = Some(sheet);
        self.within = Within::Table;
        (self.row, self.column) = (0, 0);
        self.column_styles.clear();
    }

    fn close(&mut self, book: &mut Book) {
        self.within = Within::Book;
        if let Some(mut sheet) = self.sheet.take() {
            laid(std::mem::take(&mut self.rows), &mut sheet, &book.looks);
            if let Some(things) = &mut book.things {
                self.drawing.lay(&mut sheet, things);
            }
            book.sheets.push(sheet);
            for (style, areas) in std::mem::take(&mut self.under) {
                self.areas = areas.into();
                self.group += 1;
                let maps = self.styles.maps(&style).map(|s| s.maps.clone());
                for (when, style, base) in maps.unwrap_or_default() {
                    self.add(&when, &style, &base);
                }
            }
            self.found.push(std::mem::take(&mut self.own));
        }
    }

    /// One condition for the areas that were named last.
    fn add(&mut self, text: &str, style: &str, base: &str) {
        let base = areas(base).first().map(|a| (a[0], a[2]));
        if let Some(when) = when(text) {
            let change = self.styles.change(style);
            self.ruled(when, base, change);
        }
    }
    fn ruled(&mut self, when: When, base: Option<(u32, u32)>, change: Change) {
        if self.own.rules.len() < RULES {
            self.own.rules.push(Rule {
                areas: self.areas.clone(),
                base,
                order: self.own.rules.len() as i64,
                // Of the conditions named together the first one that holds is taken.
                stop: false,
                group: self.group,
                when,
                change,
            });
        }
    }
    fn rule(&mut self, e: &Xml<'_>) {
        match e {
            Xml::Start("conditional-format", e) => {
                self.group += 1;
                self.areas = areas(&attr(e, "target-range-address").unwrap_or_default()).into();
            }
            Xml::Start("condition", e) => {
                let get = |key| attr(e, key).unwrap_or_default();
                let (text, style) = (get("value"), get("apply-style-name"));
                self.add(&text, &style, &get("base-cell-address"));
            }
            Xml::Start("color-scale", _) => self.points.clear(),
            Xml::Start("color-scale-entry", e) => {
                let value = attr(e, "value").unwrap_or_default();
                let plain = value.trim().parse::<f64>().ok().filter(|x| x.is_finite());
                let point = match (attr(e, "type").as_deref(), plain) {
                    (Some("minimum" | "auto-minimum"), _) => Point::Least,
                    (Some("maximum" | "auto-maximum"), _) => Point::Most,
                    (Some("percent"), Some(x)) => Point::Percent(x),
                    (Some("percentile"), Some(x)) => Point::Percentile(x),
                    (Some("number"), Some(x)) => Point::Number(x),
                    _ => Point::Formula(value),
                };
                let color = attr(e, "color").as_deref().and_then(hash);
                if let Some(color) = color.filter(|_| self.points.len() < 10) {
                    self.points.push((point, color));
                }
            }
            Xml::End("color-scale") if self.points.len() > 1 => {
                let points = std::mem::take(&mut self.points);
                self.ruled(When::Scale(points), None, Change::default());
            }
            _ => {}
        }
    }

    fn columns(&mut self, e: &BytesStart<'_>, book: &mut Book) {
        let first = self.column + 1;
        let again = number::<u32>(e, "number-columns-repeated").unwrap_or(1);
        let last = self.column.saturating_add(again).min(MAX_COLUMNS);
        let Some(sheet) = &mut self.sheet else {
            return;
        };
        if last < first || sheet.wide.len() >= MAX_SIZES {
            return;
        }
        self.column = last;
        let shut = attr(e, "visibility").is_some_and(|v| v != "visible");
        let key = ('w', attr(e, "style-name").unwrap_or_default());
        let own = self.styles.all.get(&key).and_then(|s| s.size);
        let mut look = 0;
        if let Some(style) = attr(e, "default-cell-style-name") {
            look = self.styles.look(&style, &mut book.looks);
            self.column_styles.push((last, style));
        }
        sheet.wide.push(Size {
            first,
            last,
            size: if shut { Some(0) } else { own },
            look,
        });
    }

    fn open_row(&mut self, e: &BytesStart<'_>) -> Result<(), Error> {
        self.within = Within::Row;
        self.again = number::<u32>(e, "number-rows-repeated").unwrap_or(1).max(1);
        if self.row >= MAX_ROWS {
            return Err(Error::TooLarge("sheet rows"));
        }
        let shut = attr(e, "visibility").is_some_and(|v| v != "visible");
        let key = ('h', attr(e, "style-name").unwrap_or_default());
        let own = self.styles.all.get(&key).and_then(|s| s.size);
        self.height = if shut { Some(0) } else { own };
        self.row_style = attr(e, "default-cell-style-name");
        self.column = 0;
        self.cells.clear();
        Ok(())
    }

    fn close_row(&mut self, book: &mut Book) -> Result<(), Error> {
        self.within = Within::Table;
        let first = self.row + 1;
        let last = self.row.saturating_add(self.again).min(MAX_ROWS);
        self.row = last;
        let mut look = match &self.row_style {
            Some(style) => self.styles.look(style, &mut book.looks),
            None => 0,
        };
        let mut cells = std::mem::take(&mut self.cells);
        let filled = cells.iter().any(|c| !c.words.is_empty());
        if let [one] = &cells[..]
            && !filled
            && one.column == 1
            && one.last >= WHOLE
        {
            look = one.look;
            cells.clear();
        }
        if let Some(sheet) = &mut self.sheet {
            sheet.row((first, last), self.height, look);
        }
        let end = if filled || plant("sheet-rows-again-unbounded") {
            last
        } else {
            last.min(first + AGAIN)
        };
        for number in first..=end {
            if cells.is_empty() {
                break;
            }
            let row = self.rows.entry(number).or_default();
            for cell in &cells {
                match book.room(cell) {
                    Room::Yes => row.push(cell.clone()),
                    Room::Skip => {}
                    Room::Full => return Err(Error::TooLarge("sheet cells")),
                }
            }
        }
        Ok(())
    }

    fn open_cell(&mut self, e: &BytesStart<'_>, book: &mut Book) {
        self.within = Within::Cell;
        let column = self.column + 1;
        let again = number::<u32>(e, "number-columns-repeated").unwrap_or(1);
        let own = attr(e, "style-name");
        // Without a style of its own a cell is dressed as its row, or else as its column.
        let style = own.clone().or_else(|| self.row_style.clone()).or_else(|| {
            let at = self
                .column_styles
                .partition_point(|(last, _)| *last < column);
            self.column_styles.get(at).map(|(_, style)| style.clone())
        });
        let style = style.unwrap_or_else(|| "Default".into());
        let look = self.styles.look(&style, &mut book.looks);
        if !self.beside && self.styles.maps(&style).is_some() {
            let last = self.column.saturating_add(again.max(1)).min(MAX_COLUMNS);
            let end = self.row.saturating_add(self.again).min(MAX_ROWS);
            let areas = self.under.entry(style.clone()).or_default();
            // Below the same columns of the row above: one area.
            let above = areas.iter_mut().rev().take(64);
            let mut above = above.filter(|a| [a[1], a[2], a[3]] == [self.row, column, last]);
            if let Some(area) = above.next() {
                area[1] = end;
            } else if areas.len() < 10 * AREAS {
                areas.push([self.row + 1, end, column, last]);
            }
        }
        let kind = attr(e, "value-type").unwrap_or_default();
        let value = match kind.as_str() {
            "date" => attr(e, "date-value").as_deref().and_then(days),
            "boolean" => attr(e, "boolean-value").map(|v| f64::from(u8::from(v == "true"))),
            _ => number::<f64>(e, "value").filter(|v| v.is_finite()),
        };
        let spans = |key| number::<u32>(e, key).unwrap_or(1).max(1);
        let (down, across) = (
            spans("number-rows-spanned"),
            spans("number-columns-spanned"),
        );
        if (down, across) != (1, 1)
            && let Some(sheet) = &mut self.sheet
            && sheet.joined.len() < MAX_JOINED
            && column <= MAX_COLUMNS
        {
            let row = self.row + 1;
            sheet.joined.push([
                row,
                row.saturating_add(down - 1).min(MAX_ROWS),
                column,
                column.saturating_add(across - 1).min(MAX_COLUMNS),
            ]);
        }
        self.open = Some(Open {
            cell: Cell {
                column,
                last: column,
                look,
                sort: match kind.as_str() {
                    "float" | "currency" | "percentage" | "date" | "time" => Sort::Number,
                    "boolean" => Sort::Middle,
                    _ => Sort::Text,
                },
                value,
                ..Cell::default()
            },
            again: again.max(1),
            font: book.looks.get(look).font,
            fonts: Vec::new(),
            parts: Vec::new(),
            chars: 0,
            lines: 0,
            reading: false,
            space: true,
            shade: value.and_then(|v| self.styles.shade(&style, v)),
        });
        // An empty cell without a style says nothing the row and the column don't.
        if own.is_none()
            && let Some(open) = &mut self.open
        {
            open.cell.last = 0;
        }
    }

    fn close_cell(&mut self, book: &mut Book) {
        self.within = Within::Row;
        let Some(mut open) = self.open.take() else {
            return;
        };
        let first = open.cell.column;
        let last = self.column.saturating_add(open.again).min(MAX_COLUMNS);
        self.column = last;
        let dressed = open.cell.last != 0;
        if last < first || open.parts.is_empty() && !dressed {
            return;
        }
        if open.parts.is_empty() {
            open.cell.last = last;
            let last = self.cells.last_mut();
            let joins = last
                .filter(|c| c.words.is_empty() && c.look == open.cell.look && c.last + 1 == first);
            match joins {
                Some(before) => before.last = open.cell.last,
                None => self.cells.push(open.cell),
            }
            return;
        }
        if let Some(color) = open.shade {
            let mut own = book.looks.get(open.cell.look);
            own.font.color = Some(color);
            open.cell.look = book.looks.number(own);
        }
        worded(&mut open.cell, &open.parts, "General", &mut book.looks);
        // Said to come again: a long text only as often as one workbook may hold it.
        let again = MAX_CHARS / 8 / open.chars.max(1);
        for column in (first..=last).take(again.max(1)) {
            let mut cell = open.cell.clone();
            (cell.column, cell.last) = (column, column);
            self.cells.push(cell);
        }
    }
}

/// The words of a cell or a shape: its lines, with the parts of them that are written in another
/// way. True where what the element holds is none of them.
pub(super) fn words(styles: &Styles, open: &mut Open, e: Xml<'_>) -> bool {
    match e {
        Xml::Start("p", _) if !open.reading => {
            if open.lines > 0 {
                open.say("\n");
            }
            open.lines += 1;
            (open.reading, open.space) = (true, true);
        }
        Xml::End("p") => open.reading = false,
        Xml::Start("span", e) if open.reading => {
            let mut font = open.fonts.last().cloned().flatten();
            if let Some(style) = attr(e, "style-name") {
                let said = styles.chain('s', &style);
                if !said.is_empty() {
                    let own = font.get_or_insert_with(|| open.font.clone());
                    for said in said {
                        styles.font(own, said);
                    }
                }
            }
            font = font.filter(|f| *f != open.font);
            open.fonts.push(font);
        }
        Xml::End("span") => {
            open.fonts.pop();
        }
        Xml::Start("a", _) | Xml::End(_) => {}
        Xml::Start("s", e) if open.reading => {
            let count = number::<usize>(e, "c").unwrap_or(1).min(MAX_WORDS);
            open.say(&" ".repeat(count));
            open.space = false;
        }
        Xml::Start("tab", _) if open.reading => open.say(" "),
        Xml::Start("line-break", _) if open.reading => {
            open.say("\n");
            open.space = true;
        }
        // The day, the sheet's name and other fields stand with their words inside.
        Xml::Start(name, _)
            if open.reading && !matches!(name, "annotation" | "frame" | "ruby-text" | "note") => {}
        Xml::Start(..) if plant("sheet-comment-in-its-cell") => {}
        Xml::Start(..) => return true,
        // Several spaces in the file are one; more are written as `text:s`.
        Xml::Text(t) if open.reading => {
            let mut text = String::new();
            for c in t.chars() {
                let space = matches!(c, ' ' | '\n' | '\r' | '\t');
                if !(space && open.space) {
                    text.push(if space { ' ' } else { c });
                }
                open.space = space;
            }
            open.say(&text);
        }
        Xml::Text(_) => {}
    }
    false
}
