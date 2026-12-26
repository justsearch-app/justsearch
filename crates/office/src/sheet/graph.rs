//! A chart of an old workbook (MS-XLS 2.1.7.20.3), told in the words newer ones use for theirs, so
//! that all are drawn by one hand. The values it was last drawn with are saved beside it, or else
//! they are looked up in the sheets it names.
mod making;
mod rec;

use super::art::Drawn;
use super::look::{Color, Font};
use super::xls::drawing;
use crate::binary::{Result, u16le};
use crate::shapes::tree::Node;
use crate::xls::{BOF, CONTINUE, Cell, EOF, Records, Value, cells_from};
use making::Making;
use rec::Rec;
use std::cell::Cell as Left;
use std::collections::BTreeMap;

/// Records of one chart, how deep they stand in each other, its values, and its series.
/// `ALL` are the values of all charts: many can name the same cells.
const RECORDS: usize = 50_000;
const DEEP: usize = 24;
const POINTS: usize = 40_000;
const SERIES: usize = 300;
pub(super) const ALL: usize = 400_000;

const LINE: u16 = 0x1007;
const AREA: u16 = 0x100a;
const FILL: u16 = 0x1066;
const FRAME: u16 = 0x1032;
const TEXT: u16 = 0x1025;
const FONT: u16 = 0x1026;
const FORMAT: u16 = 0x1006;
const LABEL: u16 = 0x100c;

/// The colours, fonts and number forms of the workbook.
pub(super) struct Usual<'a> {
    pub color: &'a dyn Fn(u32) -> Option<Color>,
    pub font: &'a dyn Fn(u16) -> Option<Font>,
    pub code: &'a dyn Fn(u16) -> String,
    /// What a cell says: the number the workbook gives its sheet, row and column from 1.
    pub cell: &'a dyn Fn(u16, u32, u32) -> Option<Said>,
    /// The number form a cell is seen to have.
    pub form: &'a dyn Fn(u16, u32, u32) -> Option<String>,
    /// Whether a cell stands in a row and a column that are shown.
    pub seen: &'a dyn Fn(u16, u32, u32) -> bool,
    /// How many values may still be told.
    pub left: &'a Left<usize>,
}
#[cfg(test)]
impl<'a> Usual<'a> {
    /// A workbook that knows nothing.
    pub fn none(left: &'a Left<usize>) -> Self {
        Self {
            color: &|_| None,
            font: &|_| None,
            code: &|_| String::new(),
            cell: &|_, _, _| None,
            form: &|_, _, _| None,
            seen: &|_, _, _| true,
            left,
        }
    }
}
#[derive(Clone)]
pub(super) enum Said {
    Number(f64),
    Text(String),
}

/// Reads a chart from behind its beginning to its end. Only a workbook that breaks off is an error.
pub(super) fn read(records: &mut Records<'_>, fonts: &[Font]) -> Result<Graph> {
    let mut open = vec![Rec::default()];
    let (mut nested, mut met, mut left) = (0_usize, 0, POINTS);
    // Values, names of the groups and sizes of bubbles, by series and point.
    let mut told: [Told; 3] = Default::default();
    let (mut which, mut cells) = (0, Vec::new());
    let (mut drawn, mut last) = (Drawn::default(), 0);
    loop {
        let (mut kind, data) = records.next()?;
        if kind == CONTINUE && last == 0x00ec {
            kind = last;
        }
        last = kind;
        match kind {
            BOF => nested += 1,
            EOF if nested == 0 => break,
            EOF => nested -= 1,
            _ if nested != 0 => {}
            0x1065 => which = usize::from(u16le(data, 0)?),
            0x0203 | 0x0204 | 0x027e | 0x00bd => {
                let Some(told) = which.checked_sub(1).and_then(|n| told.get_mut(n)) else {
                    continue;
                };
                cells_from(kind, data, records, &mut cells)?;
                for Cell { key, value, .. } in cells.drain(..) {
                    let said = match value {
                        Value::Number(n) if n.is_finite() => Said::Number(n),
                        Value::Text(t) => Said::Text(t),
                        _ => continue,
                    };
                    if left > 0 {
                        left -= 1;
                        told.entry(key % 256).or_default().insert(key / 256, said);
                    }
                }
            }
            0x00ec | 0x005d | 0x01b6 => drawing(kind, data, records, fonts, &mut drawn)?,
            // What stands between a begin and an end belongs to the record before.
            0x1033 => {
                let last = open.last_mut().and_then(|r| r.kids.pop());
                open.push(last.unwrap_or_default());
            }
            0x1034 if open.len() > 1 => close(&mut open),
            0x086b | 0x1000..=0x1066 if met < RECORDS => {
                met += 1;
                if let Some(own) = open.last_mut() {
                    own.kids.push(Rec {
                        kind,
                        data: data.to_vec(),
                        kids: Vec::new(),
                    });
                }
            }
            _ => {}
        }
        if open.len() > DEEP {
            close(&mut open);
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    let mut all = open.pop().unwrap_or_default();
    all.kids.retain(|k| k.kind == 0x1002);
    Ok(Graph {
        chart: all.kids.pop(),
        told,
        drawn,
    })
}
fn close(open: &mut Vec<Rec>) {
    if let (Some(own), Some(to)) = (open.pop(), open.last_mut()) {
        to.kids.push(own);
    }
}

type Told = BTreeMap<u32, BTreeMap<u32, Said>>;
pub(super) struct Graph {
    chart: Option<Rec>,
    told: [Told; 3],
    /// What was drawn into it by hand.
    pub drawn: Drawn,
}
impl Graph {
    /// Width and height in points.
    pub fn size(&self) -> Option<(f64, f64)> {
        let chart = self.chart.as_ref()?;
        // Sixteen places stand after the point.
        let side = |at| (f64::from(chart.long(at)) / 65_536.0).min(5_000.0);
        Some((side(8), side(12)))
    }
    /// As newer workbooks tell it. Nothing where it is of a kind that is not known here.
    pub fn node(&self, usual: &Usual<'_>) -> Option<Node> {
        let making = Making {
            usual,
            chart: self.chart.as_ref()?,
            told: &self.told,
        };
        making.whole()
    }
}

/// The form a number was written in, as far as it matters beside a chart: shares and thousands.
pub(super) fn form_of(words: &str) -> String {
    let after = words.trim_end_matches('%').split_once('.');
    let zeros = after.map_or(0, |(_, own)| own.len().min(9));
    let whole = if words.contains(',') { "#,##0" } else { "0" };
    match words {
        w if w.ends_with('%') && zeros > 0 => format!("{whole}.{:0<zeros$}%", ""),
        w if w.ends_with('%') => format!("{whole}%"),
        w if w.contains(',') && zeros > 0 => format!("{whole}.{:0<zeros$}", ""),
        w if w.contains(',') => whole.into(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Book;
    use super::super::xls::tests::{book, broken_off, numbers, record};
    use super::super::xls::workbook;
    use super::*;
    use crate::Limits;
    use crate::shapes::said as words_of;
    use crate::xml::Clock;

    fn longs(all: &[i32]) -> Vec<u8> {
        all.iter().flat_map(|n| n.to_le_bytes()).collect()
    }
    fn rec(kind: u16, own: &[u16], kids: &[Vec<u8>]) -> Vec<u8> {
        with(kind, &numbers(own), kids)
    }
    /// A record with what belongs to it between a begin and an end.
    fn with(kind: u16, data: &[u8], kids: &[Vec<u8>]) -> Vec<u8> {
        let mut own = record(kind, data);
        if !kids.is_empty() {
            own.extend(record(0x1033, &[]));
            own.extend(kids.concat());
            own.extend(record(0x1034, &[]));
        }
        own
    }
    fn text(words: &str) -> Vec<u8> {
        let head = [0, 0, words.len() as u8, 0];
        record(0x100d, &[&head, words.as_bytes()].concat())
    }
    /// What a series names: nothing, or the cells of one column of the first sheet told.
    fn names(kind: u8, cells: Option<[u16; 3]>) -> Vec<u8> {
        let mut own = vec![kind, 2, 0, 0, 0, 0];
        let cells = cells.map_or(Vec::new(), |[top, bottom, column]| {
            [&[0x3b][..], &numbers(&[0, top, bottom, column, column])].concat()
        });
        own.extend((cells.len() as u16).to_le_bytes());
        own.extend(cells);
        record(0x1051, &own)
    }
    fn series(name: &str, cells: Option<[u16; 3]>, more: &[Vec<u8>]) -> Vec<u8> {
        let mut kids = vec![names(0, None), text(name), names(1, cells), names(2, None)];
        kids.extend_from_slice(more);
        kids.push(rec(0x1045, &[0], &[]));
        rec(0x1003, &[1, 1, 3, 3, 1, 0], &kids)
    }
    /// An axis with its line, which says by a bit whether its numbers are there.
    fn axis(n: u16, shown: bool) -> Vec<u8> {
        let line = [longs(&[0]), numbers(&[0, 0, if shown { 4 } else { 0 }, 0])].concat();
        let kids = [rec(0x1021, &[0], &[]), record(LINE, &line)];
        rec(0x101d, &[n], &kids)
    }
    /// The chart between its beginning and its end, 200 points wide and 100 high.
    fn chart(series: &[Vec<u8>], group: &[u8], axes: [bool; 2], more: &[Vec<u8>]) -> Vec<u8> {
        let legend = with(0x1015, &[0; 20], &[rec(TEXT, &[0; 16], &[])]);
        let mut around = numbers(&[0]);
        around.extend(longs(&[400, 800, 2_000, 2_400]));
        let mut kids = series.to_vec();
        kids.push(rec(0x1044, &[2, 0], &[]));
        let within = [
            axis(0, axes[0]),
            axis(1, axes[1]),
            with(0x1014, &[0; 20], &[group.to_vec(), legend]),
        ];
        kids.push(with(0x1041, &around, &within));
        kids.extend_from_slice(more);
        let size = longs(&[0, 0, 200 << 16, 100 << 16]);
        with(0x1002, &size, &kids)
    }
    fn bars() -> Vec<u8> {
        rec(0x1017, &[0xffe7, 50, 0], &[])
    }
    fn saved(kind: u16, all: &[(u16, u16, f64)]) -> Vec<u8> {
        let mut own = rec(0x1065, &[kind], &[]);
        for (point, series, v) in all {
            let data = [numbers(&[*point, *series, 0]), v.to_le_bytes().to_vec()];
            own.extend(record(0x203, &data.concat()));
        }
        own
    }
    fn begin() -> Vec<u8> {
        record(BOF, &numbers(&[0x0600, 0x20, 0, 0, 0, 0, 0, 0]))
    }

    fn read_all(bytes: &[u8]) -> Graph {
        let limits = Limits::default();
        let (mut count, mut clock) = (0, Clock::new(&limits));
        let mut records = Records {
            rest: bytes,
            count: &mut count,
            clock: &mut clock,
        };
        read(&mut records, &[]).expect("whole")
    }

    /// The same read by itself: `cell` answers for the cells it names.
    fn told_as(chart: Vec<u8>, cell: &dyn Fn(u16, u32, u32) -> Option<Said>) -> Node {
        let bytes = [chart, record(EOF, &[])].concat();
        read_all(&bytes)
            .node(&Usual {
                color: &|n| Some(n),
                font: &|_| None,
                code: &|_| "General".into(),
                cell,
                form: &|_, _, _| None,
                // The second row is hidden.
                seen: &|_, row, _| row != 2,
                left: &Left::new(ALL),
            })
            .expect("a known kind")
    }
    fn values(ser: &Node) -> Vec<(&str, &str)> {
        let all = ser.at(&["val", "numLit"]).expect("values").all("pt");
        all.map(|p| (p.a("idx").unwrap(), &*p.kid("v").unwrap().text))
            .collect()
    }
    fn plot(all: &Node) -> &Node {
        all.at(&["chart", "plotArea"]).expect("a plot")
    }

    #[test]
    fn a_chart_of_an_old_sheet_is_told_as_newer_ones_are() {
        let own = [
            chart(
                &[series("Nord", Some([0, 2, 0]), &[])],
                &bars(),
                [true, false],
                &[],
            ),
            saved(1, &[(0, 0, 4.0), (1, 0, 5.5)]),
        ];
        // What was saved with it counts, not what the cells say today.
        let all = told_as(own.concat(), &|_, _, _| Some(Said::Number(9.0)));
        let bars = plot(&all).kid("barChart").unwrap();
        let ser = bars.kid("ser").unwrap();
        assert_eq!(values(ser), [("0", "4"), ("1", "5.5")]);
        assert_eq!(&*ser.at(&["tx", "v"]).unwrap().text, "Nord");
        let says = |n: &Node, key: &str| n.kid(key).and_then(|k| k.a("val")).map(str::to_owned);
        assert_eq!(says(bars, "gapWidth").as_deref(), Some("50"));
        assert_eq!(says(bars, "overlap").as_deref(), Some("25"));
        assert_eq!(
            says(all.at(&["chart", "legend"]).unwrap(), "legendPos").as_deref(),
            Some("b")
        );
        let place = plot(&all).at(&["layout", "manualLayout"]).unwrap();
        let sides = ["x", "y", "w", "h"].map(|k| says(place, k).unwrap());
        assert_eq!(sides, ["0.1", "0.2", "0.5", "0.6"]);
        // An axis whose line says so has no numbers, and still its measure.
        let marks = |kind| says(plot(&all).kid(kind).unwrap(), "tickLblPos");
        assert_eq!(marks("catAx"), None);
        assert_eq!(marks("valAx").as_deref(), Some("none"));
    }

    #[test]
    fn a_chart_without_saved_values_shows_those_of_the_cells_that_are_seen() {
        let own = |more: &[u8]| {
            let one = chart(
                &[series("Nord", Some([0, 3, 2]), &[])],
                &bars(),
                [true; 2],
                &[],
            );
            [&one[..], more].concat()
        };
        let cell = |sheet, row, column| {
            assert_eq!((sheet, column), (0, 3));
            Some(Said::Number(f64::from(row) * 10.0))
        };
        // Nothing but zeros was saved before anything was worked out.
        for own in [own(&[]), own(&saved(1, &[(0, 0, 0.0), (1, 0, 0.0)]))] {
            let all = told_as(own, &cell);
            let ser = plot(&all).at(&["barChart", "ser"]).unwrap().clone();
            assert_eq!(values(&ser), [("0", "10"), ("1", "30"), ("2", "40")]);
        }
    }

    #[test]
    fn charts_that_name_the_same_cells_again_and_again_have_an_end() {
        let told = |many: &[_]| {
            let one = |_: u16, _: u32, _: u32| Some(Said::Number(1.0));
            told_as(chart(many, &bars(), [true; 2], &[]), &one)
        };
        let short = told(&vec![series("x", Some([0, 1, 0]), &[]); SERIES + 9]);
        let short = plot(&short).kid("barChart").unwrap().all("ser").count();
        assert_eq!(short, SERIES);
        let long = told(&vec![
            series("x", Some([0, 0xffff, 0]), &[]);
            ALL / POINTS + 2
        ]);
        let long = plot(&long).kid("barChart").unwrap();
        let long = long.all("ser").filter(|s| s.kid("val").is_some());
        let long: usize = long.map(|s| values(s).len()).sum();
        assert!(long > POINTS && long <= ALL, "{long}");
    }

    #[test]
    fn a_pie_shows_one_series_and_an_unknown_kind_is_none() {
        let two = [series("a", None, &[]), series("b", None, &[])];
        let pie = |hole| rec(0x1019, &[0, hole, 0], &[]);
        let count = |hole, name| {
            let all = told_as(chart(&two, &pie(hole), [true; 2], &[]), &|_, _, _| None);
            plot(&all).kid(name).unwrap().all("ser").count()
        };
        assert_eq!((count(0, "pieChart"), count(50, "doughnutChart")), (1, 2));
        let bytes = [
            chart(&two, &rec(0x103e, &[0], &[]), [true; 2], &[]),
            record(EOF, &[]),
        ];
        let bytes = bytes.concat();
        let none = read_all(&bytes).node(&Usual::none(&Left::new(ALL)));
        assert!(none.is_none());
    }

    fn part(kind: u16, head: u16, data: &[u8]) -> Vec<u8> {
        let long = (data.len() as u32).to_le_bytes();
        [&head.to_le_bytes()[..], &kind.to_le_bytes(), &long, data].concat()
    }
    fn shape(form: u16, place: Vec<u8>) -> Vec<u8> {
        let head = part(0xf00a, form << 4 | 2, &longs(&[1, 0xa00]));
        part(0xf004, 15, &[head, place, part(0xf011, 0, &[])].concat())
    }
    fn page(shape: Vec<u8>) -> Vec<u8> {
        let first = part(0xf004, 15, &part(0xf00a, 2, &longs(&[1, 5])));
        part(0xf002, 15, &part(0xf003, 15, &[first, shape].concat()))
    }
    /// A sheet with two numbers and a chart of them, into which a box was drawn by hand.
    fn on_a_sheet() -> Vec<u8> {
        let number = |row, v: f64| {
            record(
                0x203,
                &[numbers(&[row, 0, 0]), v.to_le_bytes().to_vec()].concat(),
            )
        };
        let kind = |n| record(0x5d, &numbers(&[0x15, 18, n, 1, 0, 0, 0, 0, 0, 0, 0]));
        let place = part(0xf010, 0, &numbers(&[0, 1, 0, 1, 0, 5, 0, 9, 0]));
        let inner = [numbers(&[0]), longs(&[1_000, 2_000, 3_000, 4_000])].concat();
        let inner = page(shape(1, part(0xf010, 0, &inner)));
        let ground = |n: u16| [numbers(&[n, 0x0401])].concat();
        let own = [
            number(0, 3.0),
            number(1, 7.0),
            record(0xec, &page(shape(201, place))),
            kind(5),
            begin(),
            record(0xec, &inner),
            kind(2),
            chart(
                &[series("Nord", Some([0, 1, 0]), &[])],
                &bars(),
                [true; 2],
                &[],
            ),
            record(EOF, &[]),
        ];
        let mut bytes = book(&own);
        // This book, and in it the first sheet: what formulas name by the number 0.
        let named = [
            record(0x1ae, &ground(1)),
            record(0x17, &numbers(&[1, 0, 0, 0])),
        ]
        .concat();
        let end = bytes.windows(4).position(|w| w == [10, 0, 0, 0]).unwrap();
        let tab = end - 9;
        let at = u32::from_le_bytes(bytes[tab..tab + 4].try_into().unwrap());
        bytes[tab..tab + 4].copy_from_slice(&(at + named.len() as u32).to_le_bytes());
        bytes.splice(end..end, named);
        bytes
    }
    fn one(book: &mut Book) -> serde_json::Value {
        let things = book.things.as_mut().expect("things");
        things.sized(0, (300.0, 150.0));
        things.one(1, None).expect("drawn")
    }

    #[test]
    fn a_chart_on_an_old_sheet_is_drawn_with_what_was_drawn_into_it() {
        let mut book = workbook(&on_a_sheet(), &Limits::default()).expect("sound");
        assert_eq!(book.sheets[0].things.len(), 1);
        let thing = one(&mut book);
        let text = words_of(&thing);
        assert!(text.contains("Nord"), "{text}");
        // The box, from a quarter of the chart to three quarters, half way down to its end.
        let items = thing["items"].as_array().unwrap();
        let place = &items.last().unwrap()["at"];
        assert_eq!(
            *place,
            serde_json::json!([75.0, 75.0, 150.0, 75.0]),
            "{thing}"
        );
        assert!(
            items.len() == 2 && items[0]["drawing"].is_object(),
            "{thing}"
        );
    }

    #[test]
    fn a_chart_that_is_a_sheet_of_its_own_is_shown() {
        let own = [
            chart(&[series("Nord", None, &[])], &bars(), [true; 2], &[]),
            saved(1, &[(0, 0, 4.0)]),
        ];
        let mut bytes = book(&own);
        let end = bytes.windows(4).position(|w| w == [10, 0, 0, 0]).unwrap();
        // The tab says what kind of sheet it is.
        bytes[end - 4] = 2;
        let mut book = workbook(&bytes, &Limits::default()).expect("sound");
        assert!(book.sheets[0].bare);
        assert!(
            matches!(book.sheets[0].things[0].1, super::super::End::Size(w, h) if (w, h) == (200.0, 100.0))
        );
        assert!(words_of(&one(&mut book)).contains("Nord"));
    }

    #[test]
    fn an_old_chart_broken_off_anywhere_ends_in_an_answer() {
        let mut drawn = 0;
        broken_off(&on_a_sheet(), |book| {
            if book.sheets.iter().any(|s| !s.things.is_empty()) {
                one(book);
                drawn += 1;
            }
        });
        assert!(drawn > 100, "{drawn}");
    }

    #[test]
    fn records_within_records_have_an_end() {
        let mut deep = Vec::new();
        for _ in 0..200 {
            deep.extend(rec(0x1002, &[0; 8], &[]));
            deep.extend(record(0x1033, &[]));
        }
        let many = rec(0x1006, &[0; 4], &[]).repeat(RECORDS + 9);
        for own in [deep, many] {
            let bytes = [own, record(EOF, &[])].concat();
            read_all(&bytes);
        }
    }

    #[test]
    fn numbers_beside_a_chart_have_the_form_of_their_cells() {
        let all = ["12", "1,234", "1,234.50", "12.5%", "7%", "12.5"].map(form_of);
        assert_eq!(all, ["", "#,##0", "#,##0.00", "0.0%", "0%", ""]);
    }
}
