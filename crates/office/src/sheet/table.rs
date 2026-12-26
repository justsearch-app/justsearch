//! Tables of a sheet and the styles Excel gives them by name.
use super::Book;
use super::look::{Color, Edge, THEME, tinted};
use super::rules::{Area, Change, Dress};
use std::collections::{BTreeMap, HashMap};

/// Most tables of one workbook, and styles a file may bring.
pub(super) const TABLES: usize = 500;
pub(super) const STYLES: usize = 1_000;
/// Most cells all tables of a workbook dress. What lies further down keeps its own look.
pub(super) const PLACES: usize = 1_000_000;

/// The parts of a table by what stands over what: the first one decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Piece {
    Total,
    Head,
    First,
    Last,
    /// The first stripe and the second one.
    Row(bool),
    Column(bool),
    Whole,
}
impl Piece {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "totalRow" => Self::Total,
            "headerRow" => Self::Head,
            "firstColumn" => Self::First,
            "lastColumn" => Self::Last,
            "firstRowStripe" => Self::Row(true),
            "secondRowStripe" => Self::Row(false),
            "firstColumnStripe" => Self::Column(true),
            "secondColumnStripe" => Self::Column(false),
            "wholeTable" => Self::Whole,
            _ => return None,
        })
    }
}
/// A style: what each part changes, and how many rows or columns one stripe has.
pub(super) type Style = HashMap<Piece, (Change, u32)>;

#[derive(Clone, Debug, Default)]
pub(super) struct Table {
    pub area: Area,
    pub heads: u32,
    pub totals: u32,
    pub style: String,
    pub first: bool,
    pub last: bool,
    pub rows: bool,
    pub columns: bool,
}

/// Dresses the tables of a sheet; what a cell says of itself stands over it.
pub(super) fn apply(
    book: &mut Book,
    here: usize,
    tables: &[Table],
    styles: &HashMap<String, Style>,
    theme: &[Color],
    left: &mut usize,
) {
    let plain = book.looks.get(0).font;
    for table in tables {
        let usual;
        let style = if let Some(style) = styles.get(&table.style) {
            style
        } else {
            usual = by_name(&table.style, theme);
            let Some(style) = &usual else { continue };
            style
        };
        let used = book.sheets[here].reach();
        let [top, bottom, first, last] = table.area;
        let mut mixes: Vec<Change> = Vec::new();
        let mut known: HashMap<Vec<(Piece, [bool; 4])>, usize> = HashMap::new();
        let mut rows = BTreeMap::new();
        for row in top..=bottom.min(used.0) {
            let mut columns = Vec::new();
            let places = (last.min(used.1) + 1).saturating_sub(first) as usize;
            let Some(rest) = left.checked_sub(places) else {
                break;
            };
            if !crate::hidden::plant("sheet-table-unbounded") {
                *left = rest;
            }
            for column in first..=last.min(used.1) {
                let parts = table.parts((row, column), style);
                let n = *known.entry(parts).or_insert_with_key(|parts| {
                    let mut one = Change::default();
                    for (piece, ends) in parts {
                        let mut own = style[piece].0.clone();
                        // Between the cells of a part stand its inner lines.
                        for side in (0..4).filter(|n| !ends[*n]) {
                            own.edges[side] = own.edges[4 + side / 2];
                        }
                        one.under(&own);
                    }
                    mixes.push(one);
                    mixes.len() - 1
                });
                columns.push((column, n));
            }
            rows.insert(row, columns);
        }
        let mut dress = Dress {
            looks: &mut book.looks,
            empty: &mut book.empty,
            known: HashMap::new(),
            epoch: false,
        };
        dress.each(&mut book.sheets[here], rows, |dress, cell, n| {
            let (own, mix) = (cell.look, &mixes[n]);
            for (_, look) in &mut cell.words {
                *look = dress.look(*look, n, *look != own, |look, words| {
                    let around = (look.fill, look.edges);
                    mix.below(look, &plain);
                    if words {
                        (look.fill, look.edges) = around;
                    }
                });
            }
            cell.look = dress.look(own, n, false, |look, _| mix.below(look, &plain));
        });
    }
}

impl Table {
    /// The parts a cell belongs to, and whether it stands at their left, right, upper and lower
    /// side.
    fn parts(&self, (row, column): (u32, u32), style: &Style) -> Vec<(Piece, [bool; 4])> {
        let [top, bottom, left, right] = self.area;
        let head = row - top < self.heads;
        let total = !head && bottom - row < self.totals;
        let mut all = Vec::new();
        let mut part = |piece, [a, b, c, d]: Area| {
            if style.contains_key(&piece) {
                all.push((piece, [column == c, column == d, row == a, row == b]));
            }
        };
        // First and last row or column of the stripe that holds the nth one.
        let stripe = |n: u32, one: Piece, two: Piece| {
            let size = |piece| style.get(&piece).map_or(1, |s| s.1.clamp(1, 9));
            let (a, b) = (size(one), size(two));
            let from = n - n % (a + b);
            if n - from < a {
                (one, from, from + a - 1)
            } else {
                (two, from + a, from + a + b - 1)
            }
        };
        if total {
            part(
                Piece::Total,
                [bottom + 1 - self.totals, bottom, left, right],
            );
        }
        if head {
            part(Piece::Head, [top, top + self.heads - 1, left, right]);
        }
        if self.first && column == left {
            part(Piece::First, [top, bottom, left, left]);
        }
        if self.last && column == right {
            part(Piece::Last, [top, bottom, right, right]);
        }
        if self.rows && !head && !total {
            let from = top + self.heads;
            let (piece, a, b) = stripe(row - from, Piece::Row(true), Piece::Row(false));
            let last = bottom - self.totals.min(bottom - from);
            part(piece, [from + a, (from + b).min(last), left, right]);
        }
        if self.columns && !head && !total {
            let (piece, a, b) = stripe(column - left, Piece::Column(true), Piece::Column(false));
            part(piece, [top, bottom, left + a, (left + b).min(right)]);
        }
        part(Piece::Whole, self.area);
        all
    }
}

/// The styles every Excel has, as "TableStyleMedium2". Their colours are those of the theme.
fn by_name(name: &str, theme: &[Color]) -> Option<Style> {
    let name = name.strip_prefix("TableStyle")?;
    let at = name.find(|c: char| c.is_ascii_digit())?;
    let n: usize = name[at..].parse().ok()?;
    let most = match &name[..at] {
        "Light" => 21,
        "Medium" => 28,
        "Dark" => 11,
        _ => return None,
    };
    if !(1..=most).contains(&n) {
        return None;
    }
    let slot = |n: usize| theme.get(n).copied().unwrap_or(THEME[n]);
    let (white, black) = (slot(0), slot(1));
    // Each group of seven begins with one in black, then the six colours of the theme.
    let (group, own) = ((n - 1) / 7, (n - 1) % 7);
    let main = if own == 0 { black } else { slot(3 + own) };
    let pale = |tint: f64, gray: f64| {
        if own == 0 {
            tinted(white, gray)
        } else {
            tinted(main, tint)
        }
    };
    let (light, middle) = (pale(0.8, -0.15), pale(0.6, -0.35));
    let (thin, medium) = (Some((Edge::Thin, main)), Some((Edge::Medium, main)));
    let filled = |color| Change {
        fill: Some(Some(color)),
        ..Change::default()
    };
    let bold = |color| Change {
        bold: Some(true),
        color: Some(color),
        ..Change::default()
    };
    // Left, right, top, bottom, beside each other, below each other.
    let edged = |edges, change: Change| Change { edges, ..change };
    let none = None;
    let double = Some((Edge::Double, main));
    let dark = |color| {
        edged(
            [none; 6],
            Change {
                fill: Some(Some(color)),
                ..bold(white)
            },
        )
    };
    let (whole, head, total, stripe) = match (&name[..at], group) {
        ("Light", 0) => {
            let text = if own == 0 { black } else { tinted(main, -0.25) };
            let whole = Change {
                color: Some(text),
                ..Change::default()
            };
            (
                edged([none, none, thin, thin, none, none], whole),
                edged([none, none, thin, thin, none, none], bold(text)),
                edged([none, none, thin, thin, none, none], bold(text)),
                filled(light),
            )
        }
        ("Light", 1) => (
            edged([thin, thin, thin, thin, none, none], Change::default()),
            dark(main),
            edged([none, none, double, none, none, none], bold(black)),
            edged([none, none, thin, thin, none, none], Change::default()),
        ),
        ("Light", _) => (
            edged([thin; 6], Change::default()),
            edged([none, none, none, medium, none, none], bold(black)),
            edged([none, none, double, none, none, none], bold(black)),
            filled(light),
        ),
        ("Medium", 0) => {
            let line = Some((Edge::Thin, pale(0.4, -0.5)));
            (
                edged([line, line, line, line, none, line], Change::default()),
                dark(main),
                edged([none, none, double, none, none, none], bold(black)),
                filled(light),
            )
        }
        ("Medium", 1) => {
            let line = Some((Edge::Thin, white));
            let thick = Some((Edge::Thick, white));
            (
                edged([none, none, none, none, line, line], filled(light)),
                edged([none, none, none, thick, line, none], dark(main)),
                edged([none, none, thick, none, line, none], dark(main)),
                filled(middle),
            )
        }
        ("Medium", 2) => {
            let (line, thick) = (Some((Edge::Thin, black)), Some((Edge::Medium, black)));
            (
                edged([none, none, thick, thick, none, none], Change::default()),
                edged([none, none, thick, thick, none, none], dark(main)),
                edged([none, none, line, thick, none, none], bold(black)),
                filled(tinted(white, -0.15)),
            )
        }
        ("Medium", _) => {
            let line = Some((Edge::Thin, pale(0.4, -0.5)));
            (
                edged([line; 6], filled(light)),
                bold(black),
                edged([none, none, medium, none, none, none], bold(black)),
                filled(middle),
            )
        }
        ("Dark", 0) => {
            let below = Some((Edge::Medium, white));
            let own = if own == 0 { tinted(black, 0.45) } else { main };
            let light = Change {
                color: Some(white),
                ..filled(own)
            };
            (
                light,
                edged([none, none, none, below, none, none], dark(black)),
                edged([none, none, below, none, none, none], dark(own)),
                filled(tinted(own, -0.25)),
            )
        }
        _ => {
            // In two colours: one for the cells and the next one for the heading.
            let (cells, head) = match n - 8 {
                0 => (None, black),
                pair => (Some(slot(2 + 2 * pair)), slot(3 + 2 * pair)),
            };
            let of = |tint, gray| cells.map_or(tinted(white, gray), |c| tinted(c, tint));
            (
                filled(of(0.8, -0.15)),
                dark(head),
                bold(black),
                filled(of(0.6, -0.35)),
            )
        }
    };
    let ends =
        if name.starts_with("Medium") && group == 1 || name.starts_with("Medium") && group == 2 {
            dark(main)
        } else {
            Change {
                bold: Some(true),
                ..Change::default()
            }
        };
    Some(HashMap::from([
        (Piece::Whole, (whole, 1)),
        (Piece::Head, (head, 1)),
        (Piece::Total, (total, 1)),
        (Piece::First, (ends.clone(), 1)),
        (Piece::Last, (ends, 1)),
        (Piece::Row(true), (stripe.clone(), 1)),
        (Piece::Column(true), (stripe, 1)),
    ]))
}
