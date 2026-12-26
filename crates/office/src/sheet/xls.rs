//! BIFF8 workbooks (MS-XLS) as they look, from the same records `xls.rs` takes the text of. Only
//! saved values are shown.
mod looks;
use super::build::{digit, laid, valued, wide, worded};
use super::look::Font;
use super::things::OnSheets;
use super::{
    Book, Cell, Cells, MAX_JOINED, MAX_NAME, MAX_SHEETS, MAX_SIZES, MAX_WORDS, Sheet, Size, Sort,
    number, pixels,
};
use super::{art, graph};
use crate::binary::{self, Fault, Result, required, u16le, u32le};
use crate::cfb::Compound;
use crate::hidden::plant;
use crate::xls::{self, BOF, CONTINUE, Continued, EOF, Records, Value, bof, cells_from};
use crate::xml::Clock;
use crate::{Error, Limits};
pub(super) use looks::cover;
use looks::{Globals, OWN, Styles, Words, place};
use std::collections::{BTreeMap, HashSet};

pub(super) fn read(bytes: &[u8], l: &Limits) -> std::result::Result<Book, Error> {
    let mut cfb = Compound::open(bytes).map_err(|e| binary::error("xls", e))?;
    let stream = required(&mut cfb, "Workbook").map_err(|e| binary::error("xls", e))?;
    workbook(&stream, l).map_err(|e| binary::error("xls", e))
}

pub(super) fn workbook(bytes: &[u8], l: &Limits) -> Result<Book> {
    let (mut count, mut clock) = (0, Clock::new(l));
    let mut records = Records {
        rest: bytes,
        count: &mut count,
        clock: &mut clock,
    };
    let all = Globals::read(&mut records)?;
    let mut styles = all.styles()?;
    let mut book = Book::default();
    let mut places = vec![None; all.tabs.len()];
    let mut above = Vec::new();
    for (n, tab) in all.tabs.iter().enumerate() {
        // The other kinds are macros.
        let known = tab.kind == 0 || tab.kind == 2 && !plant("old-chart-sheet-left-out");
        if !known || book.sheets.len() == MAX_SHEETS {
            continue;
        }
        let mut own = Sheet {
            name: tab.name.chars().take(MAX_NAME).collect(),
            hidden: tab.hidden,
            bare: tab.kind == 2,
            ..Sheet::default()
        };
        let mut records = Records {
            rest: bytes.get(tab.offset..).unwrap_or_default(),
            count: &mut count,
            clock: &mut clock,
        };
        // A sheet that ends too early shows what stands before.
        let mut drawn = art::Drawn::default();
        let ended = if own.bare {
            alone(&mut records, &styles.fonts, &mut drawn)
        } else {
            sheet(
                &mut records,
                &all,
                &mut styles,
                &mut own,
                &mut book,
                &mut drawn,
            )
        };
        book.cut |= ended.is_err();
        if n == all.first {
            book.first = book.sheets.len();
        }
        places[n] = Some(book.sheets.len());
        above.push(drawn);
        book.sheets.push(own);
    }
    laid_on(&mut book, &all, &styles, (&places, &above), l);
    if book.sheets.get(book.first).is_none_or(|s| s.hidden) {
        book.first = book.sheets.iter().position(|s| !s.hidden).unwrap_or(0);
    }
    book.looks = styles.looks;
    Ok(book)
}

/// What lies on the cells, once all of them are read: a chart can show those of any sheet.
/// `places` are the sheets by the workbook's numbers.
fn laid_on(
    book: &mut Book,
    all: &Globals,
    styles: &Styles,
    (places, above): (&[Option<usize>], &[art::Drawn]),
    l: &Limits,
) {
    if above
        .iter()
        .all(|d| d.all.is_empty() && d.charts.is_empty())
    {
        return;
    }
    let Ok(mut things) = OnSheets::older(l.clone()) else {
        return;
    };
    let pictures = art::pictures(&all.art);
    let (mut given, mut left) = (HashSet::new(), art::LEFT);
    let mut stand = Vec::new();
    {
        let sheets = &book.sheets;
        let named = |sheet| {
            let tab = *all.others.get(usize::from(sheet))?;
            sheets.get((*places.get(usize::from(tab?))?)?)
        };
        let cell = |sheet, row, column| {
            let own = named(sheet)?;
            let at = own.rows.binary_search_by_key(&row, |r| r.number).ok()?;
            let cells = &own.rows[at].cells;
            let at = cells.binary_search_by_key(&column, |c| c.column).ok()?;
            Some(&cells[at])
        };
        let words = |c: &super::Cell| c.words.iter().map(|w| w.0.as_str()).collect::<String>();
        let usual = graph::Usual {
            color: &|n| all.color(n),
            font: &|n| styles.fonts.get(place(n)).cloned(),
            code: &|n| all.code(n).to_string(),
            cell: &|sheet, row, column| {
                let own = cell(sheet, row, column)?;
                Some(match own.value {
                    Some(n) => graph::Said::Number(n),
                    None => graph::Said::Text(words(own)),
                })
            },
            form: &|sheet, row, column| Some(graph::form_of(&words(cell(sheet, row, column)?))),
            seen: &|sheet, row, column| {
                named(sheet).is_none_or(|own| {
                    let (wide, high) = own.cell(row, column);
                    wide > 0.0 && high > 0.0
                })
            },
            left: &std::cell::Cell::new(graph::ALL),
        };
        for (own, drawn) in sheets.iter().zip(above) {
            let reader = art::Reader {
                drawn,
                pictures: &pictures,
                usual: &usual,
                things: &mut things,
                given: &mut given,
                left: &mut left,
                met: 0,
                chart: false,
            };
            stand.push(if own.bare {
                reader.alone()
            } else {
                reader.read(own)
            });
        }
    }
    for (own, things) in book.sheets.iter_mut().zip(stand) {
        own.things = things;
    }
    book.things = Some(things);
}
/// A chart that is a sheet of its own is nothing but its drawing.
fn alone(records: &mut Records<'_>, fonts: &[Font], drawn: &mut art::Drawn) -> Result<()> {
    let (kind, data) = records.next()?;
    bof(kind, data)?;
    drawn.charts.push((0, graph::read(records, fonts)?));
    Ok(())
}

/// Points of a height in twentieths.
fn high(twentieths: u16) -> u32 {
    pixels(f64::from(twentieths & 0x7fff) / 20.0)
}

/// A record of what lies on a sheet or in a chart.
pub(super) fn drawing(
    kind: u16,
    data: &[u8],
    records: &mut Records<'_>,
    fonts: &[Font],
    to: &mut art::Drawn,
) -> Result<()> {
    match kind {
        0x00ec => to.all.extend(data),
        0x005d if u16le(data, 0)? == 0x15 => to.kinds.push((to.all.len(), u16le(data, 4)?)),
        0x01b6 => {
            let mut input = Continued {
                data: &[],
                records: Some(records),
            };
            let (flags, len) = (u16le(data, 0)?, u16le(data, 10)?);
            let runs = u16le(data, 12)? / 8;
            let mut own = Words {
                text: input.chars(usize::from(len), false)?,
                runs: Vec::new(),
            };
            for _ in 0..runs {
                let run = (
                    u16::from_le_bytes(input.uint()?),
                    u16::from_le_bytes(input.uint()?),
                );
                input.skip(4)?;
                // The last one only says where the words end.
                if own.runs.len() < 200 && run.0 < len {
                    own.runs.push(run);
                }
            }
            let parts = own.parts(fonts);
            to.words.push((to.all.len(), art::Text { parts, flags }));
        }
        _ => {}
    }
    Ok(())
}
fn sheet(
    records: &mut Records<'_>,
    all: &Globals,
    styles: &mut Styles,
    to: &mut Sheet,
    book: &mut Book,
    drawn: &mut art::Drawn,
) -> Result<()> {
    let digit = digit(styles.fonts.first().unwrap_or(&Font::default()));
    let usual = |letters: f64| ((letters * digit + 5.0) / 8.0).ceil() as u32 * 8;
    (to.width, to.height, to.lines) = (usual(8.0), 17, true);
    let mut rows: BTreeMap<u32, Cells> = BTreeMap::new();
    let ended = records
        .next()
        .and_then(|(kind, data)| bof(kind, data))
        .and_then(|_| {
            let mut nested = 0usize;
            let mut unseen = false;
            let mut frozen = false;
            let mut read = Vec::new();
            let mut last = 0;
            loop {
                let (mut kind, data) = records.next()?;
                if kind == CONTINUE && last == 0x00ec {
                    kind = last;
                }
                if nested == 0 {
                    last = kind;
                }
                match kind {
                    // The chart of the object before it.
                    BOF if nested == 0 && bof(kind, data).is_ok_and(|kind| kind == 0x20) => {
                        let own = graph::read(records, &styles.fonts)?;
                        drawn.charts.push((drawn.all.len(), own));
                    }
                    BOF => nested += 1,
                    EOF if nested == 0 => return Ok(()),
                    EOF => nested -= 1,
                    _ if nested != 0 => {}
                    0x0055 => to.width = usual(f64::from(u16le(data, 0)?.min(255))),
                    0x0099 => to.width = wide(f64::from(u16le(data, 0)?) / 256.0, digit),
                    0x0225 => {
                        unseen = u16le(data, 0)? & 2 != 0;
                        to.height = high(u16le(data, 2)?);
                    }
                    0x007d => {
                        let (first, last) = (u16le(data, 0)?, u16le(data, 2)?.min(255));
                        let shut = u16le(data, 8)? & 1 != 0;
                        let size = wide(f64::from(u16le(data, 4)?) / 256.0, digit);
                        if first <= last && to.wide.len() < MAX_SIZES {
                            to.wide.push(Size {
                                first: u32::from(first) + 1,
                                last: u32::from(last) + 1,
                                size: Some(if shut { 0 } else { size }),
                                look: styles.look(u16le(data, 6)?),
                            });
                        }
                    }
                    0x0208 => {
                        let (height, flags) = (u16le(data, 6)?, u16le(data, 12)?);
                        let look = if flags & 0x80 != 0 {
                            styles.look(u16le(data, 14)? & 0x0fff)
                        } else {
                            0
                        };
                        let size = if flags & 0x20 != 0 || unseen && height & 0x8000 != 0 {
                            Some(0)
                        } else {
                            (height & 0x8000 == 0).then(|| high(height))
                        };
                        let row = u32::from(u16le(data, 0)?) + 1;
                        to.row((row, row), size, look);
                    }
                    0x00e5 => {
                        for part in data.get(2..).unwrap_or_default().as_chunks::<8>().0 {
                            let at = |n| u16le(part, n).map(|v| u32::from(v) + 1);
                            let (top, bottom, left, right) = (at(0)?, at(2)?, at(4)?, at(6)?);
                            let sound = top <= bottom && left <= right && right <= 256;
                            if sound
                                && (top, left) != (bottom, right)
                                && to.joined.len() < MAX_JOINED
                            {
                                to.joined.push([top, bottom, left, right]);
                            }
                        }
                    }
                    0x00ec | 0x005d | 0x01b6 => drawing(kind, data, records, &styles.fonts, drawn)?,
                    0x023e => {
                        let flags = u16le(data, 0)?;
                        to.lines = flags & 2 != 0;
                        to.right = flags & 0x40 != 0;
                        frozen = flags & 8 != 0;
                    }
                    0x0041 if frozen => {
                        let columns = u32::from(u16le(data, 0)?).min(256);
                        to.fixed = (u32::from(u16le(data, 2)?), columns);
                    }
                    0x0862 => {
                        to.tab = u32le(data, 16)
                            .ok()
                            .map(|n| n & 127)
                            .filter(|n| *n >= OWN as u32)
                            .and_then(|n| all.color(n));
                    }
                    0x0201 | 0x00be => {
                        let (row, first) = (u32::from(u16le(data, 0)?) + 1, u16le(data, 2)?);
                        let forms = data.get(4..).unwrap_or_default().as_chunks::<2>().0;
                        // The last number of several is not a format but the last column.
                        let count = forms.len() - usize::from(kind == 0x00be && !forms.is_empty());
                        for (column, form) in (u32::from(first) + 1..=256).zip(&forms[..count]) {
                            let look = styles.look(u16::from_le_bytes(*form));
                            put(&mut rows, row, plain(column, look), book)?;
                        }
                    }
                    0x00fd | 0x0204 | 0x00d6 | 0x0203 | 0x027e | 0x00bd | 0x0205 | 0x0006 => {
                        cells_from(kind, data, records, &mut read)?;
                        for cell in read.drain(..) {
                            let row = cell.key / 256 + 1;
                            put(&mut rows, row, shown(cell, all, styles), book)?;
                        }
                    }
                    _ => {}
                }
            }
        });
    laid(rows, to, &styles.looks);
    ended
}

fn put(rows: &mut BTreeMap<u32, Cells>, row: u32, cell: Cell, book: &mut Book) -> Result<()> {
    if super::put(rows, row, cell, book) {
        Ok(())
    } else {
        Err(Fault::Bound("sheet cells", super::MAX_VALUES))
    }
}

fn plain(column: u32, look: usize) -> Cell {
    Cell {
        column,
        last: column,
        look,
        ..Cell::default()
    }
}

fn shown(from: xls::Cell, all: &Globals, styles: &mut Styles) -> Cell {
    let mut cell = plain(from.key % 256 + 1, styles.look(from.xf));
    let form = styles.forms.get(usize::from(from.xf));
    let code = form.map_or_else(|| "General".into(), |f| f.1.clone());
    match from.value {
        Value::None => {}
        Value::Number(x) if x.is_finite() => {
            valued(
                &mut cell,
                number::shown(x, &code, all.epoch),
                &mut styles.looks,
            );
            cell.value = Some(x);
        }
        Value::Number(_) => {}
        Value::Shared(n) => {
            if let Some(words) = all.shared.get(n as usize) {
                worded(
                    &mut cell,
                    &words.parts(&styles.fonts),
                    &code,
                    &mut styles.looks,
                );
            }
        }
        Value::Text(text) => {
            let text = text.chars().take(MAX_WORDS).collect();
            worded(&mut cell, &[(text, None)], &code, &mut styles.looks);
        }
        Value::Literal(text) => {
            cell.sort = Sort::Middle;
            cell.words = vec![(text.to_owned(), cell.look)];
        }
    }
    cell.words.retain(|w| !w.0.is_empty());
    cell
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::look::{Across, Edge};
    use super::*;

    pub fn record(kind: u16, data: &[u8]) -> Vec<u8> {
        let len = u16::try_from(data.len()).expect("short");
        [&kind.to_le_bytes()[..], &len.to_le_bytes(), data].concat()
    }
    pub fn numbers(all: &[u16]) -> Vec<u8> {
        all.iter().flat_map(|n| n.to_le_bytes()).collect()
    }
    /// Every book that comes of `whole` when it ends too early or one byte of it is another.
    pub fn broken_off(whole: &[u8], mut each: impl FnMut(&mut Book)) {
        for i in 0..whole.len() {
            let mut other = whole.to_vec();
            other[i] ^= 0xff;
            for bytes in [&whole[..i], &other[..]] {
                if let Ok(mut book) = workbook(bytes, &Limits::default()) {
                    each(&mut book);
                }
            }
        }
    }
    fn begin(kind: u16) -> Vec<u8> {
        record(BOF, &numbers(&[0x0600, kind, 0, 0, 0, 0, 0, 0]))
    }
    fn letters(size: u16, bold: bool, color: u16, name: &str) -> Vec<u8> {
        let weight = if bold { 700 } else { 400 };
        let mut data = numbers(&[size * 20, 0, color, weight, 0, 0, 0]);
        data.extend([name.len() as u8, 0]);
        data.extend(name.bytes());
        record(0x31, &data)
    }
    fn form(font: u16, code: u16, across: u8, bottom: u32, fill: u16) -> Vec<u8> {
        let mut data = numbers(&[font, code, 0]);
        data.extend([across, 0, 0, 0]);
        data.extend((bottom << 12).to_le_bytes());
        data.extend((u32::from(fill != 0) << 26 | 10 << 7).to_le_bytes());
        data.extend((fill | 65 << 7).to_le_bytes());
        record(0xe0, &data)
    }

    /// A workbook with one sheet of these records.
    pub fn book(records: &[Vec<u8>]) -> Vec<u8> {
        let mut words = vec![1, 0, 0, 0, 1, 0, 0, 0];
        // "Red ink" of which "ink" stands in the sixth font, which cells count as number 6.
        words.extend([7, 0, 8, 1, 0]);
        words.extend(b"Red ink");
        words.extend(numbers(&[4, 6]));
        let mut all = begin(5);
        all.extend((0..5).flat_map(|_| letters(10, false, 0x7fff, "Arial")));
        all.extend(letters(12, true, 10, "Verdana"));
        all.extend(record(0x92, &[1, 0, 1, 2, 3, 0]));
        all.extend(form(0, 0, 0x20, 0, 0));
        all.extend(form(6, 4, 0x02, 5, 8));
        all.extend(record(0xfc, &words));
        let mut tab = vec![0; 4];
        tab.extend([0, 0, 1, 0, b'K']);
        let at = all.len() + 4 + tab.len() + 4;
        tab[..4].copy_from_slice(&(at as u32).to_le_bytes());
        all.extend(record(0x85, &tab));
        all.extend(record(EOF, &[]));
        all.extend(begin(0x10));
        all.extend(records.concat());
        all.extend(record(EOF, &[]));
        all
    }
    fn whole() -> Vec<Vec<u8>> {
        let mut rich = numbers(&[0, 0, 0]);
        rich.extend([0; 4]);
        let mut money = numbers(&[2, 1, 1]);
        money.extend(1234.5f64.to_le_bytes());
        vec![
            record(0x7d, &numbers(&[1, 2, 20 * 256, 0, 0, 0])),
            record(0x7d, &numbers(&[4, 4, 256, 0, 1, 0])),
            record(0x208, &numbers(&[2, 0, 0, 600, 0, 0, 0, 0])),
            record(0xfd, &rich),
            record(0x203, &money),
            record(0xbe, &numbers(&[2, 2, 1, 1, 1, 4])),
            record(0xe5, &numbers(&[1, 0, 0, 0, 1])),
            record(0x23e, &numbers(&[0x08, 0, 0])),
            record(0x41, &numbers(&[1, 3, 0, 0, 0])),
        ]
    }

    #[test]
    fn an_old_workbook_says_how_its_cells_look() {
        let book = workbook(&book(&whole()), &Limits::default()).expect("sound");
        let sheet = &book.sheets[0];
        assert_eq!(
            (sheet.fixed, sheet.lines, &sheet.joined[..]),
            ((3, 1), false, &[[1, 1, 1, 2]][..])
        );
        let sizes = |all: &[Size]| {
            all.iter()
                .map(|z| (z.first, z.last, z.size))
                .collect::<Vec<_>>()
        };
        assert_eq!(sizes(&sheet.wide), [(2, 3, Some(140)), (5, 5, Some(0))]);
        assert_eq!(sizes(&sheet.high), [(3, 3, Some(40))]);
        // The part after the change has the font cells count as number 6: there is no number 4.
        let words = &sheet.rows[0].cells[0].words;
        assert_eq!((&words[0].0[..], &words[1].0[..]), ("Red ", "ink"));
        let ink = book.looks.get(words[1].1).font;
        assert_eq!(
            (ink.bold, &ink.name[..], ink.color),
            (true, "Verdana", Some(0xff_0000))
        );
        let money = &sheet.rows[1].cells[0];
        assert_eq!(money.words[0].0, "1,234.50");
        let look = book.looks.get(money.look);
        // Filled with the colour the workbook put at the first place of its own.
        assert_eq!(
            (look.fill, look.across, look.font.size),
            (Some(0x01_0203), Across::Middle, 120)
        );
        assert_eq!(look.edges[3], (Edge::Thick, 0xff_0000));
        assert_eq!(sheet.rows[1].cells[1].column, 3);
    }

    #[test]
    fn an_old_workbook_broken_off_anywhere_ends_in_an_answer() {
        let whole = book(&whole());
        let mut sound = 0;
        for i in 0..whole.len() {
            let mut other = whole.clone();
            other[i] ^= 0xff;
            for bytes in [&whole[..i], &other[..]] {
                sound += usize::from(workbook(bytes, &Limits::default()).is_ok());
            }
        }
        assert!(sound > 100, "{sound}");
        // What stood before the end is shown.
        let short = workbook(&whole[..whole.len() - 40], &Limits::default()).expect("sound");
        assert!(short.cut && short.sheets[0].rows.len() == 2);
    }
}
