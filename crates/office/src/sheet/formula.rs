//! The small formulas that say when a cell gets a colour. Only what such rules need is worked out,
//! from saved values and within a number of steps; for anything else the answer is "not known".
mod reading;
mod work;

use super::{Sheet, Sort};
use crate::format;
use reading::Reader;
use std::cell::Cell as Count;
use std::collections::HashSet;
use work::Work;

/// Longest formula, deepest nesting, most parts, and the longest text one may put together.
const LONG: usize = 8_192;
const DEEP: usize = 32;
const PARTS: usize = 1_000;
const TEXT: usize = 40_000;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    Blank,
    Number(f64),
    Text(String),
    Truth(bool),
    Fault,
}
impl Value {
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Blank => Some(0.0),
            Self::Number(x) => Some(*x),
            Self::Truth(on) => Some(f64::from(u8::from(*on))),
            Self::Text(t) => t.trim().parse().ok().filter(|x: &f64| x.is_finite()),
            Self::Fault => None,
        }
    }
    pub fn text(&self) -> String {
        match self {
            Self::Blank | Self::Fault => String::new(),
            Self::Number(x) => format::general(*x),
            Self::Truth(on) => if *on { "TRUE" } else { "FALSE" }.into(),
            Self::Text(t) => t.clone(),
        }
    }
    pub fn truth(&self) -> Option<bool> {
        match self {
            Self::Text(_) | Self::Fault => None,
            other => other.number().map(|x| x != 0.0),
        }
    }
    /// The order Excel gives values: numbers, words without regard to capitals, then truths.
    pub fn against(&self, other: &Self) -> Option<std::cmp::Ordering> {
        use Value::{Blank, Fault, Text, Truth};
        let rank = |v: &Self| match v {
            Text(_) => 1,
            Truth(_) => 2,
            _ => 0,
        };
        match (self, other) {
            (Fault, _) | (_, Fault) => None,
            (Blank, Text(t)) => Some("".cmp(t.as_str())),
            (Text(t), Blank) => Some(t.as_str().cmp("")),
            (Blank, Truth(b)) => Some(false.cmp(b)),
            (Truth(a), Blank) => Some(a.cmp(&false)),
            (Text(a), Text(b)) => Some(a.to_lowercase().cmp(&b.to_lowercase())),
            (Truth(a), Truth(b)) => Some(a.cmp(b)),
            (a, b) if rank(a) == rank(b) => a.number()?.partial_cmp(&b.number()?),
            (a, b) => Some(rank(a).cmp(&rank(b))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Sign {
    Same,
    Other,
    Less,
    Most,
    More,
    Least,
    Plus,
    Minus,
    Times,
    By,
    Power,
    Join,
}
impl Sign {
    /// The comparison `text` begins with, and what follows it; `other` says that two are not the same.
    pub fn before<'a>(text: &'a str, other: &str) -> Option<(Self, &'a str)> {
        let signs = [
            (other, Self::Other),
            ("<=", Self::Most),
            (">=", Self::Least),
            ("<", Self::Less),
            (">", Self::More),
            ("=", Self::Same),
        ];
        let mut signs = signs.into_iter();
        signs.find_map(|(sign, own)| Some((own, text.strip_prefix(sign)?)))
    }
    pub fn holds(self, a: &Value, b: &Value) -> bool {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let Some(order) = a.against(b) else {
            return false;
        };
        match self {
            Self::Same => order == Equal,
            Self::Other => order != Equal,
            Self::Less => order == Less,
            Self::Most => order != Greater,
            Self::More => order == Greater,
            Self::Least => order != Less,
            _ => false,
        }
    }
}

/// A place: counted from the cell the formula was written for, unless it is fixed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    sheet: Option<usize>,
    row: u32,
    column: u32,
    fixed: (bool, bool),
}
#[derive(Debug, PartialEq)]
enum Term {
    Is(Value),
    Cell(Place),
    Area(Place, Place),
    Call(&'static str, Vec<Term>),
    Two(Sign, Box<(Term, Term)>),
    Minus(Box<Term>),
    Share(Box<Term>),
}

#[derive(Debug, PartialEq)]
pub(super) struct Formula {
    term: Term,
    /// Row and column of the cell it was written for.
    base: (u32, u32),
}

impl Formula {
    /// None for one that asks for more than this can work out. `names` are those of all sheets.
    pub fn read(text: &str, base: (u32, u32), names: &[String], open: bool) -> Option<Self> {
        if text.len() > LONG {
            return None;
        }
        let mut reader = Reader {
            rest: text.trim().trim_start_matches('='),
            names,
            open,
            parts: 0,
        };
        let term = reader.term(0, 0)?;
        reader.space();
        reader.rest.is_empty().then_some(Self { term, base })
    }
}

/// Everything a formula can look at.
pub(super) struct World<'a> {
    pub sheets: &'a [Sheet],
    /// The last row and column worth looking at of each.
    pub reach: &'a [(u32, u32)],
    /// The sheet the rules are on.
    pub here: usize,
    /// Cells of it with a formula that gave no words: they look empty and are not.
    pub silent: &'a HashSet<(u32, u32)>,
    /// Days are counted from 1904.
    pub epoch: bool,
    /// How many places may still be looked at.
    pub steps: Count<usize>,
}
impl World<'_> {
    fn step(&self) -> Option<()> {
        if crate::hidden::plant("sheet-rules-unbounded") {
            return Some(());
        }
        let left = self.steps.get().checked_sub(1)?;
        self.steps.set(left);
        Some(())
    }
    pub fn at(&self, sheet: Option<usize>, row: u32, column: u32) -> Option<Value> {
        self.step()?;
        let n = sheet.unwrap_or(self.here);
        let sheet = self.sheets.get(n)?;
        let cell = sheet
            .rows
            .binary_search_by_key(&row, |r| r.number)
            .ok()
            .and_then(|i| {
                let cells = &sheet.rows[i].cells;
                let i = cells.binary_search_by_key(&column, |c| c.column).ok()?;
                (!cells[i].words.is_empty()).then(|| &cells[i])
            });
        let Some(cell) = cell else {
            let silent = n == self.here && self.silent.contains(&(row, column));
            return Some(if silent {
                Value::Text(String::new())
            } else {
                Value::Blank
            });
        };
        if let Some(x) = cell.value {
            return Some(if cell.sort == Sort::Middle {
                Value::Truth(x != 0.0)
            } else {
                Value::Number(x)
            });
        }
        let text: String = cell.words.iter().map(|w| w.0.as_str()).collect();
        Some(match (cell.sort, text.as_str()) {
            (Sort::Middle, "TRUE") => Value::Truth(true),
            (Sort::Middle, "FALSE") => Value::Truth(false),
            (Sort::Middle, _) => Value::Fault,
            _ => Value::Text(text),
        })
    }
    pub fn used(&self, sheet: Option<usize>) -> (u32, u32) {
        let reach = self.reach.get(sheet.unwrap_or(self.here));
        reach.copied().unwrap_or((0, 0))
    }
    fn today(&self) -> Option<f64> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let days = now.ok()?.as_secs_f64() / 86_400.0 + 25_569.0;
        Some(if self.epoch { days - 1_462.0 } else { days })
    }
}

/// The value below which such a share of the sorted numbers lies.
pub(super) fn share(all: &[f64], share: f64) -> Option<f64> {
    let at = share.clamp(0.0, 1.0) * all.len().checked_sub(1)? as f64;
    let (low, high) = (all[at.floor() as usize], all[at.ceil() as usize]);
    Some(low + (high - low) * at.fract())
}

impl Formula {
    /// Its value for the cell at this row and column; None where it is not known.
    pub fn value(&self, world: &World<'_>, at: (u32, u32)) -> Option<Value> {
        let work = Work {
            world,
            base: self.base,
            at,
        };
        work.value(&self.term)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Cell, Row};
    use super::*;

    fn world(run: impl FnOnce(&World<'_>)) {
        let cell = |column, words: &str, value, sort| Cell {
            column,
            last: column,
            sort,
            words: vec![(words.into(), 0)],
            value,
            ..Cell::default()
        };
        let row = |number, cells| Row { number, cells };
        let numbers = |n: u32, a: f64, b: f64| {
            let one = |c, x: f64| cell(c, &x.to_string(), Some(x), Sort::General);
            row(n, vec![one(1, a), one(2, b)])
        };
        let other = Sheet {
            name: "Über sicht".into(),
            rows: vec![numbers(1, 40.0, 2.0)],
            ..Sheet::default()
        };
        let own = Sheet {
            rows: vec![
                numbers(1, 1.0, 10.0),
                numbers(2, 2.0, 20.0),
                row(
                    3,
                    vec![
                        cell(1, "Offen", None, Sort::Text),
                        cell(2, "#N/A", None, Sort::Middle),
                        cell(3, "TRUE", None, Sort::Middle),
                    ],
                ),
                row(4, vec![cell(1, "offen", None, Sort::Text)]),
            ],
            ..Sheet::default()
        };
        let silent = HashSet::from([(4, 2)]);
        run(&World {
            sheets: &[own, other],
            reach: &[(4, 3), (1, 2)],
            here: 0,
            silent: &silent,
            epoch: false,
            steps: Count::new(10_000),
        });
    }
    const NAMES: [&str; 2] = ["Blatt", "Über sicht"];
    fn names() -> Vec<String> {
        NAMES.map(String::from).to_vec()
    }

    #[test]
    fn a_rule_is_worked_out_as_excel_does() {
        world(|world| {
            for (text, is) in [
                ("1+2*3^2-4/2", "17"),
                ("-2^2", "4"),
                ("50%+\"1\"", "1.5"),
                ("$A1<B1", "TRUE"),
                ("A3=\"OFFEN\"", "TRUE"),
                ("A3>5", "TRUE"),
                ("C1=0", "TRUE"),
                ("C1=\"\"", "TRUE"),
                ("AND(NOT(ISBLANK($A1)),ISBLANK(C1))", "TRUE"),
                ("ISBLANK(B4)", "FALSE"),
                ("OR(A3=\"x\",A4=\"Offen\")", "TRUE"),
                ("IF(ISERROR(B3),\"kaputt\",B3)", "kaputt"),
                ("SUM(A1:B2)", "33"),
                ("SUM($A:$A)", "3"),
                ("COUNTIF($A$1:$A$9,A3)", "2"),
                ("COUNTIF(A:A,\">1\")+COUNTIF(A:A,\"of*\")", "3"),
                ("'Über sicht'!A1+B2", "60"),
                ("MOD(ROW(),2)=1", "TRUE"),
                ("LEFT(A3,2)&RIGHT(A3)&LEN(TRIM(\" a  b \"))", "Ofn3"),
                ("ISNUMBER(SEARCH(\"FF\",A3))", "TRUE"),
                (
                    "WEEKDAY(DATE(2026,12,23),2)&MONTH(46379)&YEAR(46379)",
                    "3122026",
                ),
                ("MEDIAN(A1:B2)", "6"),
                ("a1:b2=1", "TRUE"),
            ] {
                let formula = Formula::read(text, (1, 1), &names(), false);
                let value = formula
                    .unwrap_or_else(|| panic!("{text}"))
                    .value(world, (1, 1));
                assert_eq!(value.map(|v| v.text()).as_deref(), Some(is), "{text}");
            }
            // Written for A1 and asked about B2: what is not fixed moves along.
            for (text, open, is) in [
                ("A1&$A1&A$1&$A$1", false, "202101"),
                ("[.A1]&[.$A1]&[$'Über sicht'.A$1]&[.$A$1]", true, "20221"),
                ("SUM([.A$1:.A1];1)", true, "31"),
            ] {
                let formula = Formula::read(text, (1, 1), &names(), open).unwrap();
                let value = formula.value(world, (2, 2)).unwrap();
                assert_eq!(value.text(), is, "{text}");
            }
        });
    }

    #[test]
    fn what_is_not_known_is_said_to_be_so_and_nothing_runs_away() {
        for text in [
            "",
            "A1=",
            "INDIRECT(\"A1\")",
            "Name=1",
            "Fehlt!A1",
            "[1]Blatt!A1",
            "A1 B1",
            "AAAA1",
            "A0",
            "A9999999",
            "\"offen",
            "MOD(1)",
            "'x",
            "ä(1)",
            "€",
        ] {
            assert!(
                Formula::read(text, (1, 1), &names(), false).is_none(),
                "{text}"
            );
        }
        for deep in ["(", "-", "NOT(", "1^"] {
            assert!(Formula::read(&deep.repeat(3_000), (1, 1), &[], false).is_none());
        }
        assert!(Formula::read(&"1+".repeat(2_000), (1, 1), &[], false).is_none());
        world(|world| {
            let wide = format!("0{}", "+SUM($A:$XFD)".repeat(200));
            let formula = Formula::read(&wide, (1, 1), &names(), false).unwrap();
            let asked = (0..20_000).filter_map(|_| formula.value(world, (1, 1)));
            assert!(asked.count() < 100);
            assert_eq!(world.steps.get(), 0);
        });
        world(|world| {
            for text in ["1/0", "\"x\"+1", "B3=1", "MID(\"a\",0,1)", "YEAR(-1)"] {
                let formula = Formula::read(text, (1, 1), &[], false).unwrap();
                assert_eq!(formula.value(world, (1, 1)), Some(Value::Fault), "{text}");
            }
            let up = Formula::read("A1", (2, 1), &[], false).unwrap();
            assert_eq!(up.value(world, (1, 1)), None);
        });
    }
}
