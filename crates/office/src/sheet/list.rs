//! A list of values between commas, semicolons, tabs or bars as a sheet: the words stand as the
//! file has them, numbers and days to the right, and each column is as wide as its words.
use super::build::{digit, wide};
use super::look::{Font, Look, Looks};
use super::{
    Book, Cell, MAX_CELLS, MAX_CHARS, MAX_COLUMNS, MAX_ROWS, MAX_WORDS, Row, Sheet, Size, Sort,
};
use crate::hidden::plant;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::time::Instant;

/// A quote that is not closed within this many bytes is a letter like any other.
const QUOTED: usize = 1 << 20;
/// Widest column in letters; longer words go on over empty neighbours or are cut off.
const WIDEST: usize = 50;
/// Rows shown before the wanted one where not all fit.
const BEFORE: u32 = 2_000;

/// Of a list that is too long the rows from the beginning, and those around row `near` where it
/// lies further on; `gap` says which are missing between them.
pub(super) fn read(text: &str, near: Option<u32>, until: Option<Instant>) -> Book {
    let whole = part(text, None, until);
    let last = whole.sheets[0].rows.last().map_or(0, |row| row.number);
    if !whole.cut || near.is_none_or(|n| n <= last) || plant("list-around-the-match-lost") {
        return whole;
    }
    part(text, near, until)
}

fn part(text: &str, near: Option<u32>, until: Option<Instant>) -> Book {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut book = Book {
        looks: Looks::new(Look {
            font: Font {
                name: "Calibri".into(),
                size: 110,
                ..Font::default()
            },
            ..Look::default()
        }),
        ..Book::default()
    };
    let mut lines = Look::clone(&book.looks.get(0));
    lines.wrap = true;
    let lines = book.looks.number(lines);
    let (text, sign) = declared(text).unwrap_or_else(|| (text, crate::form::sign(text)));
    let mut from = Records {
        text,
        at: 0,
        sign: sign as u8,
        cut: false,
    };
    let near = near.filter(|n| *n <= MAX_ROWS);
    let mut left = Room::whole();
    let (mut rows, mut later) = (Vec::new(), VecDeque::<(Row, Room)>::new());
    let (mut number, mut gap) = (0, None);
    while let Some(values) = from.next() {
        number += 1;
        let late = number % 512 == 0 && until.is_some_and(|end| Instant::now() >= end);
        if number > MAX_ROWS || late && !plant("list-time-ignored") {
            from.cut = true;
            break;
        }
        let ahead = near.is_some_and(|n| n > number);
        if gap.is_some() && near.is_some_and(|n| number + BEFORE < n) {
            continue;
        }
        let row = row(number, &values, lines, &mut from.cut);
        if row.cells.is_empty() {
            continue;
        }
        let own = Room::of(&row);
        // Half of the room is kept for what lies around the wanted row.
        let kept = if ahead {
            Room::whole().half()
        } else {
            Room::default()
        };
        if gap.is_none() && left.holds(&own, &kept) {
            left.take(&own);
            rows.push(row);
            continue;
        }
        from.cut = true;
        if gap.is_none() && !ahead {
            break;
        }
        gap.get_or_insert(number);
        if number + BEFORE < near.unwrap_or(0) {
            continue;
        }
        // Nearer rows push out those further up.
        while !left.holds(&own, &Room::default())
            && near.is_some_and(|n| n >= number)
            && let Some((_, room)) = later.pop_front()
        {
            left.give(&room);
        }
        if !left.holds(&own, &Room::default()) {
            break;
        }
        left.take(&own);
        later.push_back((row, own));
    }
    let gap = gap.zip(later.front().map(|(row, _)| row.number - 1));
    let gap = gap.filter(|(first, last)| first <= last);
    rows.extend(later.into_iter().map(|(row, _)| row));
    book.cut = from.cut;
    let (wide, columns) = widths(&rows);
    book.sheets.push(Sheet {
        width: 64,
        height: 20,
        fixed: (u32::from(headed(&rows, columns)), 0),
        lines: true,
        wide,
        gap,
        rows,
        ..Sheet::default()
    });
    book
}

/// The first line some programs write to name the separator; no program shows it.
fn declared(text: &str) -> Option<(&str, char)> {
    let rest = text.strip_prefix("sep=")?;
    let sign = rest
        .chars()
        .next()
        .filter(|c| c.is_ascii_punctuation() || *c == '\t')?;
    let rest = &rest[1..];
    let rest = rest.strip_prefix('\r').unwrap_or(rest);
    Some((rest.strip_prefix('\n')?, sign))
}

/// What is still free of one sheet.
#[derive(Default)]
struct Room {
    cells: usize,
    chars: usize,
}
impl Room {
    fn whole() -> Self {
        Self {
            cells: MAX_CELLS,
            chars: 2 * MAX_CHARS - MAX_WORDS,
        }
    }
    fn half(self) -> Self {
        Self {
            cells: self.cells / 2,
            chars: self.chars / 2,
        }
    }
    fn of(row: &Row) -> Self {
        Self {
            cells: row.cells.len(),
            chars: row.cells.iter().map(|c| c.words[0].0.len()).sum(),
        }
    }
    fn holds(&self, own: &Self, kept: &Self) -> bool {
        self.cells >= own.cells + kept.cells && self.chars >= own.chars + kept.chars
            || plant("list-values-unbounded")
    }
    fn take(&mut self, own: &Self) {
        self.cells = self.cells.saturating_sub(own.cells);
        self.chars = self.chars.saturating_sub(own.chars);
    }
    fn give(&mut self, own: &Self) {
        self.cells += own.cells;
        self.chars += own.chars;
    }
}

/// The values of a file one record after the other.
struct Records<'a> {
    text: &'a str,
    at: usize,
    sign: u8,
    cut: bool,
}
impl<'a> Records<'a> {
    fn next(&mut self) -> Option<Vec<Cow<'a, str>>> {
        if self.at >= self.text.len() {
            return None;
        }
        let bytes = self.text.as_bytes();
        let mut all = Vec::new();
        loop {
            let value = self.value();
            if all.len() < MAX_COLUMNS as usize {
                all.push(value);
            } else {
                self.cut = true;
            }
            let end = bytes.get(self.at).copied();
            self.at += 1;
            if end == Some(b'\r') && bytes.get(self.at) == Some(&b'\n') {
                self.at += 1;
            }
            if end != Some(self.sign) {
                return Some(all);
            }
        }
    }
    /// Up to the next separator or the end of the line.
    fn plain(&mut self) -> &'a str {
        let from = self.at;
        let rest = &self.text.as_bytes()[from..];
        let ends = |b: &u8| *b == self.sign || matches!(b, b'\r' | b'\n');
        self.at += rest.iter().position(ends).unwrap_or(rest.len());
        &self.text[from..self.at]
    }
    fn value(&mut self) -> Cow<'a, str> {
        let bytes = self.text.as_bytes();
        let blank = bytes[self.at..].iter().take_while(|b| **b == b' ').count();
        if bytes.get(self.at + blank) == Some(&b'"') {
            let before = self.at;
            self.at += blank + 1;
            if let Some(value) = self.quoted() {
                return value;
            }
            self.at = before;
        }
        Cow::Borrowed(self.plain())
    }
    /// After its first quote; nothing where it never ends.
    fn quoted(&mut self) -> Option<Cow<'a, str>> {
        let (bytes, begin) = (self.text.as_bytes(), self.at);
        let mut value = Cow::Borrowed("");
        loop {
            let from = self.at;
            let most = bytes.len().min(begin.saturating_add(QUOTED));
            let own = bytes.get(from..most)?.iter().position(|b| *b == b'"')?;
            self.at = from + own + 1;
            let part = &self.text[from..from + own];
            if value.is_empty() {
                value = Cow::Borrowed(part);
            } else {
                value.to_mut().push_str(part);
            }
            if bytes.get(self.at) != Some(&b'"') {
                break;
            }
            value.to_mut().push('"');
            self.at += 1;
        }
        let after = self.plain();
        if !after.trim().is_empty() {
            value.to_mut().push_str(after);
        }
        Some(value)
    }
}

fn row(number: u32, values: &[Cow<'_, str>], lines: usize, cut: &mut bool) -> Row {
    let mut cells = Vec::with_capacity(values.len());
    for (column, value) in (1..).zip(values) {
        if value.trim().is_empty() {
            continue;
        }
        let mut words = String::with_capacity(value.len().min(4 * MAX_WORDS));
        let mut shown = value.trim_end().chars().filter(|c| *c != '\r');
        words.extend(shown.by_ref().take(MAX_WORDS).map(crate::form::visible));
        *cut |= shown.next().is_some();
        let look = if words.contains('\n') { lines } else { 0 };
        cells.push(Cell {
            column,
            last: column,
            look,
            sort: if counts(&words) {
                Sort::Number
            } else {
                Sort::Text
            },
            words: vec![(words, look)],
            ..Cell::default()
        });
    }
    Row { number, cells }
}

/// A number or a day as programs write them. One that begins with a nought or is longer than any
/// amount is a name, as of a place or an account.
fn counts(words: &str) -> bool {
    let bare = words.trim();
    let digits = bare.bytes().filter(u8::is_ascii_digit).count();
    if digits == 0 || bare.len() > 26 {
        return false;
    }
    let sign = bare.trim_start_matches(['-', '+']);
    if bare.len() - sign.len() < 2 {
        let amount = sign.strip_suffix('%').unwrap_or(sign).trim_end();
        let nought =
            amount.len() > 1 && amount.starts_with('0') && !amount[1..].starts_with(['.', ',']);
        let (value, power) = amount.split_once(['e', 'E']).unwrap_or((amount, "0"));
        let power = power.trim_start_matches(['-', '+']);
        let digits_only = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        // Between two signs stand thousands.
        let groups: Vec<_> = value.split(['.', ',']).collect();
        let fine = groups.iter().all(|t| digits_only(t))
            && (groups.len() < 3
                || groups[0].len() <= 3
                    && groups[1..groups.len() - 1].iter().all(|t| t.len() == 3))
            && power.len() <= 3
            && digits_only(power);
        if fine && !nought && digits <= 15 {
            return true;
        }
    }
    let day = bare.split(['T', ' ']).next().unwrap_or(bare);
    let time = bare[day.len()..].trim_start_matches(['T', ' ']);
    let parts: Vec<_> = day.split(['-', '/', '.']).collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
        && time
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b':' | b'.' | b'Z' | b'+'))
}

/// How wide each column has to be for its words, and how many there are.
fn widths(rows: &[Row]) -> (Vec<Size>, u32) {
    let mut most: Vec<f64> = Vec::new();
    for cell in rows.iter().flat_map(|row| &row.cells) {
        let at = cell.column as usize;
        if most.len() < at {
            most.resize(at, 0.0);
        }
        let line = |line: &str| line.chars().take(2 * WIDEST).map(breadth).sum::<f64>();
        let own = cell.words[0].0.lines().map(line).fold(0.0, f64::max);
        most[at - 1] = most[at - 1].max(own);
    }
    let digit = digit(&Font {
        name: "Calibri".into(),
        ..Font::default()
    });
    let columns = most.len() as u32;
    let sizes = (1..).zip(most).filter_map(|(n, letters)| {
        let size = wide((letters + 1.5).min(WIDEST as f64), digit);
        (size > 64).then_some(Size {
            first: n,
            last: n,
            size: Some(size),
            look: 0,
        })
    });
    (sizes.collect(), columns)
}
/// About how wide a letter is, measured in digits.
fn breadth(c: char) -> f64 {
    match c {
        'i' | 'j' | 'l' | 'f' | 't' | 'r' | 'I' | ' ' | '.' | ',' | ':' | ';' | '-' | '/'
        | '\'' => 0.6,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 1.7,
        c if c.is_uppercase() => 1.2,
        c if c > '\u{2e7f}' => 2.0,
        _ => 1.03,
    }
}

/// Whether the first row names the columns: then it stays in sight.
fn headed(rows: &[Row], columns: u32) -> bool {
    let Some(first) = rows.first().filter(|_| rows.len() > 1) else {
        return false;
    };
    first.number == 1
        && first.cells.len() == columns as usize
        && first
            .cells
            .iter()
            .all(|c| c.sort == Sort::Text && c.look == 0)
}

#[cfg(test)]
mod tests;
