//! SpreadsheetML (ECMA-376 Part 1, 18) as it looks. Only saved values are shown; no formula is
//! worked out, and links to other files are never followed.
mod conditions;
mod styles;

use super::build::{Rich, digit, laid, valued, wide, worded};
use super::look::{Font, INDEXED, Looks, THEME};
use super::number;
use super::rules::{self, Area};
use super::table::{self, TABLES, Table};
use super::things::{End, OnSheets};
use super::{
    Book, Cell, Cells, MAX_COLUMNS, MAX_JOINED, MAX_NAME, MAX_ROWS, MAX_SHEETS, MAX_SIZES,
    MAX_WORDS, Sheet, Size, Sort, pixels, put,
};
use crate::package::Package;
use crate::readers::{self, Xml, walk};
use crate::xlsx::{column, decode};
use crate::xml::attr;
use crate::{Error, Limits, format};
use conditions::Gathered;
use quick_xml::events::BytesStart;
use std::collections::BTreeMap;
use std::io::Cursor;
use styles::{Colors, Styles, font_part, named, theme};

/// Most formats, fonts, fills and borders a file may name.
const STYLES: usize = 70_000;
const STRINGS: usize = 2_000_000;

fn real(e: &BytesStart<'_>, key: &str) -> Option<f64> {
    number::<f64>(e, key).filter(|v| v.is_finite())
}
fn on(e: &BytesStart<'_>, key: &str) -> Option<bool> {
    attr(e, key).map(|v| matches!(v.trim(), "1" | "true" | "on"))
}

/// Words with the font of each part, where the parts differ from the cell around them.
/// Collects the words of one string: a shared one, or one written into its cell.
#[derive(Default)]
struct Words {
    parts: Rich,
    text: String,
    font: Option<Font>,
    reading: bool,
    sound: bool,
    look: bool,
    left: usize,
}
impl Words {
    fn begin(&mut self) {
        *self = Self {
            left: MAX_WORDS,
            ..Self::default()
        };
    }
    fn see(&mut self, e: &Xml<'_>, colors: &Colors, plain: &Font) {
        match e {
            Xml::Start("r", _) => self.font = None,
            Xml::Start("rPr", _) => {
                (self.look, self.font) = (true, Some(plain.clone()));
            }
            Xml::End("rPr") => self.look = false,
            Xml::Start(name, e) if self.look => {
                if let Some(font) = &mut self.font {
                    font_part(font, name, e, colors);
                }
            }
            // How it is spoken stands beside the words, not among them.
            Xml::Start("rPh", _) => self.sound = true,
            Xml::End("rPh") => self.sound = false,
            Xml::Start("t", _) => (self.reading, self.text) = (true, String::new()),
            Xml::Text(t) if self.reading && !self.sound => {
                let more: String = t.chars().take(self.left).collect();
                self.left -= more.chars().count();
                self.text.push_str(&more);
            }
            Xml::End("t") => {
                self.reading = false;
                let text = decode(&std::mem::take(&mut self.text));
                if !text.is_empty() && !self.sound {
                    let more = self.parts.len() < 200;
                    match self.parts.last_mut() {
                        Some(last) if last.1 == self.font || !more => last.0.push_str(&text),
                        _ => self.parts.push((text, self.font.clone())),
                    }
                }
            }
            _ => {}
        }
    }
}

fn shared(xml: &str, colors: &Colors, plain: &Font, l: &Limits) -> Result<Vec<Rich>, Error> {
    let mut all = Vec::new();
    let mut words = Words::default();
    walk(xml, l, |e| {
        match &e {
            Xml::Start("si", _) => words.begin(),
            Xml::End("si") if all.len() < STRINGS => all.push(std::mem::take(&mut words.parts)),
            e => words.see(e, colors, plain),
        }
        Ok(())
    })?;
    Ok(all)
}

/// "B7" or "B7:D9" as first row, last row, first column, last column.
pub(super) fn area(reference: &str) -> Option<Area> {
    let place = |s: &str| {
        let s = s.replace('$', "");
        let row: u32 = s
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .parse()
            .ok()?;
        let column = u32::try_from(column(&s)).ok()?;
        ((1..=MAX_ROWS).contains(&row) && (1..=MAX_COLUMNS).contains(&column))
            .then_some((row, column))
    };
    let (first, last) = reference.split_once(':').unwrap_or((reference, reference));
    let ((top, left), (bottom, right)) = (place(first)?, place(last)?);
    (top <= bottom && left <= right).then_some([top, bottom, left, right])
}

/// What a value cell says while it is read.
#[derive(Default)]
struct Open {
    column: u32,
    kind: String,
    form: usize,
    value: String,
}

pub(super) fn read(bytes: &[u8], l: &Limits) -> Result<Book, Error> {
    let mut pkg = Package::open(Cursor::new(bytes), l)?;
    let main = pkg.main("xl/workbook.xml")?;
    let xml = need(&mut pkg, &main)?;
    let links = pkg.rels(&main)?;
    let mut names = Vec::new();
    let (mut epoch, mut active) = (false, None);
    walk(&xml, l, |e| {
        match e {
            Xml::Start("sheet", e) if names.len() < MAX_SHEETS => {
                let hidden = attr(e, "state").is_some_and(|s| s != "visible");
                names.push((
                    attr(e, "name").unwrap_or_default(),
                    readers::rel_id(e),
                    hidden,
                ));
            }
            Xml::Start("workbookPr", e) => epoch = on(e, "date1904").unwrap_or(false),
            Xml::Start("workbookView", e) if active.is_none() => {
                active = Some(number::<usize>(e, "activeTab").unwrap_or(0));
            }
            _ => {}
        }
        Ok(())
    })?;
    let mut part = |kind: &str| -> Option<String> {
        let link = links.iter().find(|r| r.kind.ends_with(kind))?;
        pkg.part(&link.target).ok()?
    };
    let mut colors = Colors {
        theme: part("/theme")
            .and_then(|xml| theme(&xml, l).ok())
            .unwrap_or_else(|| THEME.to_vec()),
        indexed: INDEXED.to_vec(),
    };
    let named = part("/styles")
        .and_then(|xml| named(&xml, &mut colors, l).ok())
        .unwrap_or_default();
    let font = named.fonts.first().cloned().unwrap_or_default();
    let mut styles = Styles {
        looks: Looks::new(named.forms.first().map(|f| f.0.clone()).unwrap_or_default()),
        forms: Vec::new(),
        colors,
        font,
        changes: named.changes,
        tables: named.tables,
    };
    for (look, code) in named.forms {
        let own = named.codes.get(&code).cloned();
        let code = own.unwrap_or_else(|| number::code(code).into());
        styles.forms.push((styles.looks.number(look), code));
    }
    let strings = part("/sharedStrings")
        .and_then(|xml| shared(&xml, &styles.colors, &styles.font, l).ok())
        .unwrap_or_default();
    let mut book = Book::default();
    let (mut found, mut dressed) = (Vec::new(), Vec::new());
    for (name, id, hidden) in names {
        let Some(link) = links.iter().find(|r| {
            r.id == id
                && ["/worksheet", "/chartsheet"]
                    .iter()
                    .any(|k| r.kind.ends_with(k))
        }) else {
            continue;
        };
        let xml = match pkg.part(&link.target) {
            Ok(Some(xml)) => xml,
            Ok(None) => continue,
            Err(_) => {
                book.cut = true;
                continue;
            }
        };
        let mut own = Sheet {
            name: decode(&name).chars().take(MAX_NAME).collect(),
            hidden,
            bare: link.kind.ends_with("/chartsheet"),
            ..Sheet::default()
        };
        // A sheet that ends too early shows what stands before.
        let mut more = Gathered::default();
        let mut all = (&mut own, &mut more, &mut book);
        if sheet(&xml, l, &mut styles, &strings, epoch, &mut all).is_err() {
            book.cut = true;
        }
        // A chart that is a sheet of its own is nothing but its drawing.
        own.lines &= !own.bare;
        let ties = if more.tables || more.drawing || own.bare {
            pkg.rels(&link.target)
        } else {
            Ok(Vec::new())
        };
        for tie in ties.unwrap_or_default() {
            if tie.kind.ends_with("/drawing") {
                if book.things.is_none() {
                    book.things = OnSheets::open(bytes.to_vec(), l.clone()).ok();
                }
                if let Some(things) = &mut book.things {
                    own.things.extend(things.stand(&tie.target));
                }
                for (_, end) in own.things.iter_mut().filter(|_| own.bare) {
                    if matches!(end, End::Size(w, h) if *w < 1.0 || *h < 1.0) {
                        *end = End::Size(720.0, 480.0);
                    }
                }
            } else if tie.kind.ends_with("/table") && dressed.len() < TABLES {
                let part = pkg.part(&tie.target).ok().flatten();
                let own = part.and_then(|xml| a_table(&xml, l).ok()?);
                dressed.extend(own.map(|own| (book.sheets.len(), own)));
            }
        }
        found.push(more.found);
        if active == Some(book.sheets.len()) {
            book.first = book.sheets.len();
        }
        book.sheets.push(own);
    }
    if book.sheets.get(book.first).is_none_or(|s| s.hidden) {
        book.first = book.sheets.iter().position(|s| !s.hidden).unwrap_or(0);
    }
    book.looks = styles.looks;
    let mut left = table::PLACES;
    for (here, own) in &dressed {
        let theme = &styles.colors.theme;
        table::apply(
            &mut book,
            *here,
            std::slice::from_ref(own),
            &styles.tables,
            theme,
            &mut left,
        );
    }
    let ways = rules::Ways {
        open: false,
        epoch,
        until: l.deadline,
    };
    rules::apply(&mut book, &mut found, ways);
    Ok(book)
}

/// Where a table stands and which style it has.
fn a_table(xml: &str, l: &Limits) -> Result<Option<Table>, Error> {
    let mut own = None;
    walk(xml, l, |e| {
        match e {
            Xml::Start("table", e) => {
                own = attr(e, "ref").as_deref().and_then(area).map(|area| Table {
                    area,
                    heads: number(e, "headerRowCount").unwrap_or(1),
                    totals: number(e, "totalsRowCount").unwrap_or(0),
                    ..Table::default()
                });
            }
            Xml::Start("tableStyleInfo", e) => {
                if let Some(own) = &mut own {
                    let yes = |key| on(e, key).unwrap_or(false);
                    own.style = attr(e, "name").unwrap_or_default();
                    (own.first, own.last) = (yes("showFirstColumn"), yes("showLastColumn"));
                    (own.rows, own.columns) = (yes("showRowStripes"), yes("showColumnStripes"));
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(own)
}

fn need(pkg: &mut Package<Cursor<&[u8]>>, name: &str) -> Result<String, Error> {
    pkg.part(name)?
        .ok_or_else(|| Error::NotDocx(format!("missing part {name}")))
}

fn sheet(
    xml: &str,
    l: &Limits,
    styles: &mut Styles,
    strings: &[Rich],
    epoch: bool,
    (to, more, book): &mut (&mut Sheet, &mut Gathered, &mut Book),
) -> Result<(), Error> {
    let digit = digit(&styles.font);
    // Eight letters and the space beside them, up to the next multiple of eight.
    (to.width, to.height, to.lines) = (((8.0 * digit + 5.0) / 8.0).ceil() as u32 * 8, 20, true);
    let mut rows: BTreeMap<u32, Cells> = BTreeMap::new();
    let (mut row, mut column_now) = (0u32, 0u32);
    let mut open: Option<Open> = None;
    let (mut words, mut inline) = (Words::default(), false);
    let mut value = false;
    let mut within = false;
    let mut full = false;
    let mut unseen = false;
    let ended = walk(xml, l, |e| {
        if !within && more.see(&e, styles) {
            return Ok(());
        }
        match &e {
            Xml::Start("sheetData", _) => within = true,
            Xml::End("sheetData") => within = false,
            Xml::Start("row", e) if within => {
                row = number(e, "r").unwrap_or(row.saturating_add(1));
                column_now = 0;
                if !(1..=MAX_ROWS).contains(&row) {
                    return Err(Error::TooLarge("sheet rows"));
                }
                let height = real(e, "ht").map(pixels);
                let own = on(e, "customFormat").unwrap_or(false);
                let form = number::<usize>(e, "s").filter(|_| own);
                let look = form.and_then(|n| styles.forms.get(n)).map_or(0, |f| f.0);
                let shut = on(e, "hidden").unwrap_or(unseen);
                let size = if shut { Some(0) } else { height };
                to.row((row, row), size, look);
            }
            Xml::Start("c", e) if within => {
                let place = attr(e, "r").map(|r| column(&r)).filter(|c| *c > 0);
                let place = place.and_then(|c| u32::try_from(c).ok());
                column_now = place.unwrap_or(column_now.saturating_add(1));
                (inline, value) = (false, false);
                open = (1..=MAX_COLUMNS).contains(&column_now).then(|| Open {
                    column: column_now,
                    kind: attr(e, "t").unwrap_or_default(),
                    form: number(e, "s").unwrap_or(0),
                    value: String::new(),
                });
            }
            Xml::Start("v", _) if open.is_some() => value = true,
            Xml::End("v") => value = false,
            Xml::Text(t) if value => {
                if let Some(c) = &mut open
                    && c.value.len() < 4 * MAX_WORDS
                {
                    c.value.push_str(t);
                }
            }
            Xml::Start("is", _) if open.is_some() => {
                words.begin();
                inline = true;
            }
            Xml::End("is") => inline = false,
            Xml::End("c") if within => {
                if let Some(open) = open.take() {
                    let own = std::mem::take(&mut words.parts);
                    let silent = &mut more.found.silent;
                    if open.kind == "str" && open.value.is_empty() && silent.len() < STRINGS / 10 {
                        silent.insert((row, open.column));
                    }
                    let cell = cell(open, own, styles, strings, epoch);
                    if !put(&mut rows, row, cell, book) {
                        full = true;
                        return Err(Error::TooLarge("sheet cells"));
                    }
                }
            }
            e if inline => words.see(e, &styles.colors, &styles.font),
            Xml::Start("sheetPr", _) | Xml::End("sheetPr") => {}
            Xml::Start("tabColor", e) => to.tab = styles.colors.of(e),
            Xml::Start("sheetFormatPr", e) => {
                if let Some(points) = real(e, "defaultRowHeight") {
                    to.height = pixels(points);
                }
                unseen = on(e, "zeroHeight").unwrap_or(false);
                if let Some(letters) = real(e, "defaultColWidth") {
                    to.width = wide(letters, digit);
                } else if let Some(letters) = real(e, "baseColWidth") {
                    let letters = letters.clamp(0.0, 255.0);
                    to.width = ((letters * digit + 5.0) / 8.0).ceil() as u32 * 8;
                }
            }
            Xml::Start("sheetView", e) => {
                to.lines = on(e, "showGridLines").unwrap_or(true);
                to.right = on(e, "rightToLeft").unwrap_or(false);
            }
            Xml::Start("pane", e) if attr(e, "state").is_some_and(|s| s.starts_with("frozen")) => {
                let count =
                    |key, most| real(e, key).map_or(0, |n| n.clamp(0.0, f64::from(most)) as u32);
                to.fixed = (count("ySplit", MAX_ROWS), count("xSplit", MAX_COLUMNS));
            }
            Xml::Start("col", e) => {
                let (first, last) = (number(e, "min"), number::<u32>(e, "max"));
                if let (Some(first), Some(last)) = (first, last)
                    && first >= 1
                    && first <= last.min(MAX_COLUMNS)
                    && to.wide.len() < MAX_SIZES
                {
                    let form = number::<usize>(e, "style");
                    let size = if on(e, "hidden").unwrap_or(false) {
                        Some(0)
                    } else {
                        real(e, "width").map(|w| wide(w, digit))
                    };
                    to.wide.push(Size {
                        first,
                        last: last.min(MAX_COLUMNS),
                        size,
                        look: form.and_then(|n| styles.forms.get(n)).map_or(0, |f| f.0),
                    });
                }
            }
            Xml::Start("mergeCell", e) if to.joined.len() < MAX_JOINED => {
                if let Some([a, b, c, d]) = attr(e, "ref").as_deref().and_then(area)
                    && (a, c) != (b, d)
                {
                    to.joined.push([a, b, c, d]);
                }
            }
            _ => {}
        }
        Ok(())
    });
    laid(rows, to, &styles.looks);
    if full { Ok(()) } else { ended }
}

fn cell(open: Open, own: Rich, styles: &mut Styles, strings: &[Rich], epoch: bool) -> Cell {
    let (look, code) = match styles.forms.get(open.form) {
        Some((look, code)) => (*look, code.clone()),
        None => (0, "General".into()),
    };
    let mut cell = Cell {
        column: open.column,
        last: open.column,
        look,
        ..Cell::default()
    };
    let looks = &mut styles.looks;
    let text = open.value.trim();
    match open.kind.as_str() {
        "s" => {
            let words = text.parse::<usize>().ok().and_then(|n| strings.get(n));
            worded(&mut cell, words.map_or(&[], Vec::as_slice), &code, looks);
        }
        "inlineStr" => worded(&mut cell, &own, &code, looks),
        "str" => worded(&mut cell, &[(decode(&open.value), None)], &code, looks),
        "b" | "e" => {
            cell.sort = Sort::Middle;
            let text = match (open.kind.as_str(), text) {
                ("e", text) => decode(text),
                (_, "1" | "true") => "TRUE".into(),
                _ => "FALSE".into(),
            };
            cell.words = vec![(text, look)];
        }
        "d" => {
            cell.sort = Sort::Number;
            cell.words = vec![(format::iso(text, &code, epoch), look)];
        }
        _ => {
            if let Some(x) = text.parse::<f64>().ok().filter(|x| x.is_finite()) {
                valued(&mut cell, number::shown(x, &code, epoch), looks);
                cell.value = Some(x);
            }
        }
    }
    cell.words.retain(|w| !w.0.is_empty());
    cell
}
