//! Colours that depend on what a cell says. They change how cells look after all of them are read;
//! a rule that asks for more than can be worked out here changes nothing.
use super::formula::{Formula, Sign, Value, World, share};
use super::look::{Color, Edge, Font, Look, Looks, mixed};
use super::number;
use super::{Book, Cell, MAX_WORDS, Row, Sheet, Size};
use crate::format;
use std::cell::Cell as Count;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// Most rules of one sheet, areas of one rule, and places all rules of one workbook
/// may look at.
pub(super) const RULES: usize = 5_000;
pub(super) const AREAS: usize = 5_000;
const STEPS: usize = 4_000_000;
/// Colours between two of a scale.
const TONES: f64 = 48.0;

/// First and last row, first and last column.
pub(super) type Area = [u32; 4];

/// What a rule or a table changes of a look; the rest stays as it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Change {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub struck: Option<bool>,
    pub under: Option<u8>,
    pub color: Option<Color>,
    /// `Some(None)` takes a colour away.
    pub fill: Option<Option<Color>>,
    /// Left, right, top, bottom, and between the cells of a table: beside and below each other.
    pub edges: [Option<(Edge, Color)>; 6],
    pub code: Option<Arc<str>>,
}
impl Change {
    /// Of two rules the first one decides.
    pub fn under(&mut self, other: &Self) {
        self.bold = self.bold.or(other.bold);
        self.italic = self.italic.or(other.italic);
        self.struck = self.struck.or(other.struck);
        self.under = self.under.or(other.under);
        self.color = self.color.or(other.color);
        self.fill = self.fill.or(other.fill);
        for (own, other) in self.edges.iter_mut().zip(&other.edges) {
            *own = own.or(*other);
        }
        if self.code.is_none() {
            self.code.clone_from(&other.code);
        }
    }
    fn write(&self, font: &mut Font) {
        font.bold = self.bold.unwrap_or(font.bold);
        font.italic = self.italic.unwrap_or(font.italic);
        font.struck = self.struck.unwrap_or(font.struck);
        font.under = self.under.unwrap_or(font.under);
        font.color = self.color.or(font.color);
    }
    /// Over what the cell says of itself.
    fn over(&self, look: &mut Look) {
        self.write(&mut look.font);
        look.fill = self.fill.unwrap_or(look.fill);
        for (own, new) in look.edges.iter_mut().zip(&self.edges) {
            *own = new.unwrap_or(*own);
        }
    }
    /// Below what the cell says of itself. `plain` is the usual font.
    pub fn below(&self, look: &mut Look, plain: &Font) {
        let font = &mut look.font;
        font.bold |= self.bold.unwrap_or(false);
        font.italic |= self.italic.unwrap_or(false);
        if font.color.is_none() || font.color == plain.color {
            font.color = self.color.or(font.color);
        }
        look.fill = if crate::hidden::plant("sheet-table-over-its-cells") {
            self.fill.flatten().or(look.fill)
        } else {
            look.fill.or(self.fill.flatten())
        };
        for (own, new) in look.edges.iter_mut().zip(&self.edges) {
            if own.0 == Edge::None {
                *own = new.unwrap_or(*own);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Part {
    Within,
    Start,
    End,
}
/// Where a colour of a scale stands.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Point {
    Least,
    Most,
    Number(f64),
    Percent(f64),
    Percentile(f64),
    Formula(String),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum When {
    Is(Sign, String),
    Between(bool, String, String),
    True(String),
    Says(Part, bool, String),
    Blank(bool),
    Fault(bool),
    /// Values that stand there more than once, or only once.
    Twice(bool),
    /// So many, or so many of a hundred, of the highest or lowest.
    Top {
        count: u32,
        percent: bool,
        lowest: bool,
    },
    /// Above or below the average, or equal to it as well.
    Mean {
        above: bool,
        equal: bool,
    },
    Scale(Vec<(Point, Color)>),
}
#[derive(Clone, Debug)]
pub(super) struct Rule {
    pub areas: Arc<[Area]>,
    /// The cell its formulas are written for, where the file names it.
    pub base: Option<(u32, u32)>,
    pub order: i64,
    /// No later rule changes a cell this one fits.
    pub stop: bool,
    /// Of rules in one group, above 0, only the first one that fits counts.
    pub group: u32,
    pub when: When,
    pub change: Change,
}

/// What a sheet has beside its cells for these colours.
#[derive(Default)]
pub(super) struct Found {
    pub rules: Vec<Rule>,
    /// Cells with a formula that gave no words.
    pub silent: HashSet<(u32, u32)>,
}

/// How a file writes its formulas and counts its days.
#[derive(Clone, Copy)]
pub(super) struct Ways {
    pub open: bool,
    pub epoch: bool,
    pub until: Option<Instant>,
}

/// Applies the rules of all sheets. Ends early where time or the number of places runs out: the
/// rules left then change nothing.
pub(super) fn apply(book: &mut Book, found: &mut [Found], ways: Ways) {
    let names: Vec<String> = book.sheets.iter().map(|s| s.name.clone()).collect();
    let reach: Vec<_> = book.sheets.iter().map(Sheet::reach).collect();
    let mut left = STEPS;
    for (here, found) in found.iter_mut().enumerate() {
        if found.rules.is_empty() || here >= book.sheets.len() {
            continue;
        }
        if !crate::hidden::plant("sheet-rule-order-ignored") {
            found.rules.sort_by_key(|r| r.order);
        }
        let world = World {
            sheets: &book.sheets,
            reach: &reach,
            here,
            silent: &found.silent,
            epoch: ways.epoch,
            steps: Count::new(left),
        };
        let changed = changed(&world, &found.rules, &names, ways);
        left = world.steps.get();
        let mut dress = Dress {
            looks: &mut book.looks,
            empty: &mut book.empty,
            known: HashMap::new(),
            epoch: ways.epoch,
        };
        dress.over(&mut book.sheets[here], &changed);
        if left == 0 {
            return;
        }
    }
}

/// The changes of a sheet, and which cell gets which.
struct Changed {
    all: Vec<Change>,
    cells: BTreeMap<(u32, u32), usize>,
}

fn changed(world: &World<'_>, rules: &[Rule], names: &[String], ways: Ways) -> Changed {
    // For each cell the rules that fit it, and whether later ones still count.
    let mut fits: BTreeMap<(u32, u32), (Vec<u32>, bool, u32)> = BTreeMap::new();
    let mut all: Vec<Change> = rules.iter().map(|r| r.change.clone()).collect();
    let mut tones: HashMap<Color, u32> = HashMap::new();
    let used = world.used(None);
    'rules: for (n, rule) in rules.iter().enumerate() {
        let late = |until: Option<Instant>| until.is_some_and(|t| Instant::now() >= t);
        if late(ways.until) || world.steps.get() == 0 {
            break;
        }
        let areas = rule
            .areas
            .iter()
            .map(|[a, b, c, d]| [*a, (*b).min(used.0), *c, (*d).min(used.1)]);
        let areas: Vec<Area> = areas.filter(|[a, b, c, d]| a <= b && c <= d).collect();
        let base = rule.base.unwrap_or((
            rule.areas.iter().map(|a| a[0]).min().unwrap_or(1),
            rule.areas.iter().map(|a| a[2]).min().unwrap_or(1),
        ));
        let test = Test::of(rule, &areas, base, world, names, ways.open);
        let blind = || crate::hidden::plant("sheet-rule-colours-without-knowing");
        let Some(test) = test.or_else(|| blind().then_some(Test::Blank(false))) else {
            continue;
        };
        // A rule that can't be asked for all of its cells counts for none: colours on some of them
        // would say something about the others.
        let mut hits = Vec::new();
        let half = || crate::hidden::plant("sheet-rule-half-done");
        for [top, bottom, left, right] in areas {
            for row in top..=bottom {
                if row % 256 == 0 && late(ways.until) {
                    break 'rules;
                }
                for column in left..=right {
                    let Some(hit) = test.hit(world, (row, column)) else {
                        if world.steps.get() == 0 && !half() {
                            break 'rules;
                        }
                        continue;
                    };
                    let number = match hit {
                        Hit::No => continue,
                        Hit::Yes => n as u32,
                        Hit::Tone(color) => *tones.entry(color).or_insert_with(|| {
                            all.push(Change {
                                fill: Some(Some(color)),
                                ..Change::default()
                            });
                            all.len() as u32 - 1
                        }),
                    };
                    if fits.len() + hits.len() >= super::MAX_CELLS {
                        break 'rules;
                    }
                    hits.push(((row, column), number));
                }
            }
        }
        for (place, number) in hits {
            let own = fits.entry(place).or_default();
            let again = rule.group != 0
                && own.2 == rule.group
                && !crate::hidden::plant("sheet-conditions-all-count");
            if !own.1 && !again && !own.0.contains(&number) {
                own.0.push(number);
                (own.1, own.2) = (rule.stop, rule.group);
            }
        }
    }
    // Every mix of rules once.
    let mut mixes: HashMap<Vec<u32>, usize> = HashMap::new();
    let mut cells = BTreeMap::new();
    let mut told = Vec::new();
    for (place, (numbers, ..)) in fits {
        let mix = *mixes.entry(numbers).or_insert_with_key(|numbers| {
            let mut one = Change::default();
            for n in numbers {
                one.under(&all[*n as usize]);
            }
            told.push(one);
            told.len() - 1
        });
        cells.insert(place, mix);
    }
    Changed { all: told, cells }
}

enum Hit {
    No,
    Yes,
    Tone(Color),
}

/// A rule ready to be asked for each cell.
enum Test {
    Is(Sign, Formula),
    Between(bool, Formula, Formula),
    True(Formula),
    Says(Part, bool, String),
    Blank(bool),
    Fault(bool),
    Among(HashSet<Key>, bool),
    Number(Box<dyn Fn(f64) -> bool>),
    Scale(Vec<(f64, Color)>),
}
/// A value as duplicates are counted: words without regard to capitals.
#[derive(PartialEq, Eq, Hash)]
enum Key {
    Number(u64),
    Text(String),
    Truth(bool),
}
fn key(v: &Value) -> Option<Key> {
    Some(match v {
        Value::Number(x) => Key::Number(if *x == 0.0 { 0 } else { x.to_bits() }),
        Value::Text(t) if !t.is_empty() => Key::Text(t.to_lowercase()),
        Value::Truth(on) => Key::Truth(*on),
        _ => return None,
    })
}

impl Test {
    fn of(
        rule: &Rule,
        areas: &[Area],
        base: (u32, u32),
        world: &World<'_>,
        names: &[String],
        open: bool,
    ) -> Option<Self> {
        let formula = |text: &str| Formula::read(text, base, names, open);
        let every = |see: &mut dyn FnMut(Value)| -> Option<()> {
            for [top, bottom, left, right] in areas {
                for row in *top..=*bottom {
                    for column in *left..=*right {
                        see(world.at(None, row, column)?);
                    }
                }
            }
            Some(())
        };
        let numbers = || {
            let mut all = Vec::new();
            every(&mut |v| {
                if let Value::Number(x) = v {
                    all.push(x);
                }
            })?;
            all.sort_by(f64::total_cmp);
            Some(all).filter(|all| !all.is_empty())
        };
        Some(match &rule.when {
            When::Is(sign, text) => Self::Is(*sign, formula(text)?),
            When::Between(within, a, b) => Self::Between(*within, formula(a)?, formula(b)?),
            When::True(text) => Self::True(formula(text)?),
            When::Says(part, on, text) => Self::Says(*part, *on, text.to_lowercase()),
            When::Blank(on) => Self::Blank(*on),
            When::Fault(on) => Self::Fault(*on),
            When::Twice(twice) => {
                let mut counts: HashMap<Key, u32> = HashMap::new();
                every(&mut |v| {
                    if let Some(key) = key(&v) {
                        *counts.entry(key).or_default() += 1;
                    }
                })?;
                let several = counts.into_iter().filter(|(_, n)| *n > 1);
                Self::Among(several.map(|(key, _)| key).collect(), *twice)
            }
            When::Top {
                count,
                percent,
                lowest,
            } => {
                let all = numbers()?;
                let count = if *percent {
                    (all.len() as f64 * f64::from(*count) / 100.0)
                        .floor()
                        .max(1.0) as usize
                } else {
                    *count as usize
                };
                let count = count.min(all.len());
                if count == 0 {
                    return None;
                }
                if *lowest {
                    let edge = all[count - 1];
                    Self::Number(Box::new(move |x| x <= edge))
                } else {
                    let edge = all[all.len() - count];
                    Self::Number(Box::new(move |x| x >= edge))
                }
            }
            When::Mean { above, equal } => {
                let all = numbers()?;
                let mean = all.iter().sum::<f64>() / all.len() as f64;
                let (above, equal) = (*above, *equal);
                Self::Number(Box::new(move |x| {
                    equal && x == mean || if above { x > mean } else { x < mean }
                }))
            }
            When::Scale(points) => {
                let all = numbers()?;
                let (least, most) = (*all.first()?, *all.last()?);
                let mut stops = Vec::new();
                for (point, color) in points {
                    let x = match point {
                        Point::Least => least,
                        Point::Most => most,
                        Point::Number(x) => *x,
                        Point::Percent(p) => least + (most - least) * p / 100.0,
                        Point::Percentile(p) => share(&all, p / 100.0)?,
                        Point::Formula(text) => formula(text)?.value(world, base)?.number()?,
                    };
                    stops.push((x, *color));
                }
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                Self::Scale(stops)
            }
        })
    }

    /// None where it can't be known.
    fn hit(&self, world: &World<'_>, at: (u32, u32)) -> Option<Hit> {
        let own = || world.at(None, at.0, at.1);
        let yes = match self {
            Self::Is(sign, with) => sign.holds(&own()?, &with.value(world, at)?),
            Self::Between(within, a, b) => {
                let (own, a, b) = (own()?, a.value(world, at)?, b.value(world, at)?);
                let (a, b) = if Sign::More.holds(&a, &b) {
                    (b, a)
                } else {
                    (a, b)
                };
                (Sign::Least.holds(&own, &a) && Sign::Most.holds(&own, &b)) == *within
            }
            Self::True(formula) => formula.value(world, at)?.truth() == Some(true),
            Self::Says(part, on, what) => {
                let text = own()?.text().to_lowercase();
                let says = match part {
                    Part::Within => text.contains(what),
                    Part::Start => text.starts_with(what),
                    Part::End => text.ends_with(what),
                };
                says == *on
            }
            Self::Blank(on) => {
                let own = own()?;
                (own != Value::Fault && own.text().trim().is_empty()) == *on
            }
            Self::Fault(on) => (own()? == Value::Fault) == *on,
            Self::Among(several, twice) => {
                key(&own()?).is_some_and(|key| several.contains(&key) == *twice)
            }
            Self::Number(fits) => matches!(own()?, Value::Number(x) if fits(x)),
            Self::Scale(stops) => {
                let Value::Number(x) = own()? else {
                    return Some(Hit::No);
                };
                return Some(tone(stops, x).map_or(Hit::No, Hit::Tone));
            }
        };
        Some(if yes { Hit::Yes } else { Hit::No })
    }
}

fn tone(stops: &[(f64, Color)], x: f64) -> Option<Color> {
    let next = stops.iter().position(|s| s.0 >= x);
    Some(match next {
        None => stops.last()?.1,
        Some(0) => stops[0].1,
        Some(n) => {
            let ((a, low), (b, high)) = (stops[n - 1], stops[n]);
            let share = (((x - a) / (b - a)) * TONES).round() / TONES;
            if crate::hidden::plant("sheet-scale-in-steps") {
                return Some(low);
            }
            mixed(high, low, share)
        }
    })
}

/// Gives cells their changed looks, and makes the ones that were not there because they are empty.
pub(super) struct Dress<'a> {
    pub looks: &'a mut Looks,
    pub empty: &'a mut usize,
    /// The look a change makes of another; the last says it is only for some of the words.
    pub known: HashMap<(usize, usize, bool), usize>,
    pub epoch: bool,
}
impl Dress<'_> {
    fn over(&mut self, sheet: &mut Sheet, changed: &Changed) {
        let mut rows: BTreeMap<u32, Vec<(u32, usize)>> = BTreeMap::new();
        for ((row, column), n) in &changed.cells {
            rows.entry(*row).or_default().push((*column, *n));
        }
        self.each(sheet, rows, |dress, cell, n| {
            let change = &changed.all[n];
            if let Some(code) = &change.code {
                let own = cell.look;
                if let Some(x) = cell.value {
                    let shown = number::shown(x, code, dress.epoch);
                    super::build::valued(cell, shown, dress.looks);
                } else if format::sections(code).is_some_and(|s| s.len() == 4) {
                    let text: String = cell.words.iter().map(|w| w.0.as_str()).collect();
                    cell.words = vec![(format::text(&text, code, MAX_WORDS), own)];
                }
                cell.words.retain(|w| !w.0.is_empty());
            }
            let own = cell.look;
            for (_, look) in &mut cell.words {
                *look = dress.look(*look, n, *look != own, |look, words| {
                    if words {
                        change.write(&mut look.font);
                    } else {
                        change.over(look);
                    }
                });
            }
            cell.look = dress.look(own, n, false, |look, _| change.over(look));
        });
    }

    pub fn look(
        &mut self,
        look: usize,
        n: usize,
        words: bool,
        write: impl Fn(&mut Look, bool),
    ) -> usize {
        if let Some(known) = self.known.get(&(look, n, words)) {
            return *known;
        }
        let mut own = self.looks.get(look);
        write(&mut own, words);
        let number = self.looks.number(own);
        self.known.insert((look, n, words), number);
        number
    }

    /// `rows` in order, their columns too, each with the number of its change.
    pub fn each(
        &mut self,
        sheet: &mut Sheet,
        rows: BTreeMap<u32, Vec<(u32, usize)>>,
        mut change: impl FnMut(&mut Self, &mut Cell, usize),
    ) {
        let mut new = Vec::new();
        for (number, columns) in rows {
            let at = sheet.rows.binary_search_by_key(&number, |r| r.number);
            let old = at.map_or_else(|_| Vec::new(), |i| std::mem::take(&mut sheet.rows[i].cells));
            let below = stretch(&sheet.high, number).filter(|look| *look != 0);
            let mut cells: BTreeMap<u32, Cell> = old.into_iter().map(|c| (c.column, c)).collect();
            for (column, n) in columns {
                let near = cells.range(..=column).next_back();
                let near = near.filter(|(_, c)| c.last >= column).map(|(at, _)| *at);
                let alone = near
                    .and_then(|at| cells.get(&at))
                    .is_some_and(|c| c.column == c.last);
                if !alone {
                    *self.empty += 1;
                    if *self.empty > super::MAX_EMPTY {
                        continue;
                    }
                    let mut one = Cell {
                        column,
                        last: column,
                        look: below.or_else(|| stretch(&sheet.wide, column)).unwrap_or(0),
                        ..Cell::default()
                    };
                    if let Some(run) = near.and_then(|at| cells.remove(&at)) {
                        // It stands in a run of empty cells: what is left of that on both sides.
                        one.look = run.look;
                        for (from, to) in [(run.column, column - 1), (column + 1, run.last)] {
                            if from <= to {
                                let side = Cell {
                                    column: from,
                                    last: to,
                                    ..run.clone()
                                };
                                cells.insert(from, side);
                            }
                        }
                    }
                    cells.insert(column, one);
                }
                if let Some(cell) = cells.get_mut(&column) {
                    change(self, cell, n);
                }
            }
            let mut all: Vec<Cell> = Vec::with_capacity(cells.len());
            for cell in cells.into_values() {
                match all.last_mut() {
                    Some(last)
                        if last.words.is_empty()
                            && cell.words.is_empty()
                            && last.look == cell.look
                            && last.last + 1 == cell.column =>
                    {
                        last.last = cell.last;
                    }
                    _ => all.push(cell),
                }
            }
            match at {
                Ok(i) => sheet.rows[i].cells = all,
                Err(_) if all.is_empty() => {}
                Err(_) => new.push(Row { number, cells: all }),
            }
        }
        if !new.is_empty() {
            sheet.rows.append(&mut new);
            sheet.rows.sort_by_key(|r| r.number);
        }
    }
}

/// The look of the row or column at `n`, where it has one of its own.
fn stretch(all: &[Size], n: u32) -> Option<usize> {
    let i = all.partition_point(|z| z.last < n);
    all.get(i).filter(|z| z.first <= n).map(|z| z.look)
}
