//! Lines of right-to-left scripts (Arabic, Persian, Hebrew): put a page's glyphs in reading order
//! from where they stand, whatever order the producer wrote them in; README, "Right-to-left lines".
use crate::content::{Glyph, ltr_strong};
use std::borrow::Cow;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Hebrew, Arabic and their neighbours, as `content::rtl`, without their digits and separators,
/// which run left to right between numbers.
fn letter(c: char) -> bool {
    crate::content::rtl(c) && !digit(c) && !matches!(c, '\u{60C}' | '\u{66A}'..='\u{66C}')
}

fn alphabetic(c: char) -> bool {
    letter(c) && !mark(c)
}

fn digit(c: char) -> bool {
    matches!(c, '0'..='9' | '\u{660}'..='\u{669}' | '\u{6F0}'..='\u{6F9}')
}

/// Stands between two digits of one number, date or time.
fn joins_digits(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | ':' | '/' | '-' | '\u{60C}' | '\u{66B}' | '\u{66C}'
    )
}

/// Takes no place of its own: a vowel or reading mark, or a (non-)joiner.
fn mark(c: char) -> bool {
    is_combining_mark(c) || matches!(c, '\u{200C}' | '\u{200D}')
}

/// The right-to-left letters of `text` and its other letters; a mark is neither.
pub fn letters_by_direction(text: &str) -> (usize, usize) {
    let mut n = (0, 0);
    for c in text.chars().filter(|c| c.is_alphabetic() && !mark(*c)) {
        if crate::content::rtl(c) {
            n.0 += 1;
        } else {
            n.1 += 1;
        }
    }
    n
}

fn direction_control(c: char) -> bool {
    matches!(c, '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Which of its four drawn shapes a presentation form is.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Isolated or final: joined to no letter after it.
    Closed,
    /// Initial: joined to no letter before it.
    Initial,
    Medial,
    /// Not named: an ordinary letter or anything else.
    Other,
}

/// The shape a presentation form names. Unicode lists the letters that join on both sides as
/// isolated, final, initial, medial; the others as isolated, final.
fn shape(c: char) -> Shape {
    let u = c as u32;
    let first = match u {
        0xFB52..=0xFB81 => 0xFB52,
        0xFB8E..=0xFB9D => 0xFB8E,
        0xFBA0..=0xFBA3 => 0xFBA0,
        0xFBA6..=0xFBAD => 0xFBA6,
        0xFBD3..=0xFBD6 => 0xFBD3,
        0xFBE4..=0xFBE7 => 0xFBE4,
        0xFBFC..=0xFBFF => 0xFBFC,
        0xFE89..=0xFE8C => 0xFE89,
        0xFE8F..=0xFE92 => 0xFE8F,
        0xFE95..=0xFEA8 => 0xFE95,
        0xFEB1..=0xFEEC => 0xFEB1,
        // Final yeh is often named by its dotless twin.
        0xFEEF..=0xFEF0 => 0xFEEF,
        0xFEF1..=0xFEF4 => 0xFEF1,
        0xFB50..=0xFBB1 | 0xFBD7..=0xFBE3 | 0xFE81..=0xFEEE => return Shape::Closed,
        _ => return Shape::Other,
    };
    match (u - first) % 4 {
        0 | 1 => Shape::Closed,
        2 => Shape::Initial,
        _ => Shape::Medial,
    }
}

/// Letters that join the letter after them.
fn joins_next(c: char) -> bool {
    matches!(c, '\u{626}' | '\u{628}' | '\u{62A}'..='\u{62E}' | '\u{633}'..='\u{63A}'
        | '\u{641}'..='\u{647}' | '\u{649}' | '\u{64A}' | '\u{679}'..='\u{687}'
        | '\u{6A9}' | '\u{6AF}' | '\u{6BE}' | '\u{6C1}' | '\u{6CC}')
}

/// A drawn shape as the letters it stands for; everything else as it is.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            // A mark shown alone stands on a space or a stretched line of its own.
            '\u{FE70}'..='\u{FE7F}' | '\u{FC5E}'..='\u{FC63}' | '\u{FCF2}'..='\u{FCF4}' => {
                out.extend(c.nfkc().filter(|c| !matches!(c, ' ' | '\u{640}')))
            }
            '\u{FB1D}'..='\u{FDFF}' | '\u{FE80}'..='\u{FEFC}' => out.extend(c.nfkc()),
            // A glyph the font gives no letter for can be named U+0000.
            c if direction_control(c) || c.is_control() && !c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out
}

struct Item {
    /// In reading order.
    text: String,
    /// Extent along the line.
    lo: f64,
    hi: f64,
    base: f64,
    space: bool,
    /// Replacement text (ActualText): written as it is.
    kept: bool,
    /// Shape of the first and last letter, where the font names it.
    shape: Shape,
}

impl Item {
    fn is(&self, f: impl Fn(char) -> bool) -> bool {
        !self.space && self.text.chars().any(f)
    }
}

/// A mark on its way to its letter.
struct Loose {
    text: String,
    x: f64,
    /// Where the middle of a mark without a Unicode value stands across the line.
    up: Option<f64>,
}

impl Loose {
    fn near(&self, i: &Item, size: f64) -> bool {
        self.x > i.lo - 0.6 * size && self.x < i.hi + 0.6 * size
    }
    /// A mark without a Unicode value over or under an alef is a hamza with its vowel: a doubled
    /// alef does not occur. On other letters it is left out; it changes how they are said only.
    fn set(self, i: &mut Item, size: f64) {
        let Some(up) = self.up else {
            i.text.push_str(&self.text);
            return;
        };
        let last = i.text.char_indices().rfind(|&(_, c)| !mark(c));
        if let Some((at, '\u{627}')) = last
            && !i.kept
        {
            let hamza = if up < i.base + 0.1 * size {
                "\u{625}"
            } else {
                "\u{623}"
            };
            i.text.replace_range(at..at + 2, hamza);
        }
    }
}

/// A glyph's place along and across its own direction, and its extent: lowest, highest, baseline.
fn place(g: &Glyph) -> (f64, f64, f64) {
    let hull = g.hull;
    #[cfg(feature = "planted")]
    let hull =
        hull.filter(|_| std::env::var("JSR_PLANT").as_deref() != Ok("pdf-replacement-extent-lost"));
    if let Some(h) = hull {
        return h;
    }
    let (sn, cs) = if g.ang.is_finite() {
        g.ang.sin_cos()
    } else {
        (0.0, 1.0)
    };
    let (a, b) = (g.x * cs + g.y * sn, g.ex * cs + g.ey * sn);
    (a.min(b), a.max(b), -g.x * sn + g.y * cs)
}

fn blank(g: &Glyph) -> bool {
    g.text.chars().all(char::is_whitespace)
}

fn only_marks(g: &Glyph) -> bool {
    !g.unplaced && !g.text.is_empty() && plain(&g.text).chars().all(mark)
}

/// How many letter steps go right (glyphs written as they stand) less those going left (written
/// as they are read).
fn steps(glyphs: &[Glyph]) -> i64 {
    let mut n = 0;
    let mut last: Option<(f64, f64)> = None;
    for g in glyphs {
        if only_marks(g) {
            continue;
        }
        if !g.text.chars().any(letter) {
            last = None;
            continue;
        }
        let (lo, hi, base) = place(g);
        let c = (lo + hi) / 2.0;
        if let Some((before, line)) = last
            && (line - base).abs() < 0.5 * g.size
            && (c - before).abs() < 2.5 * g.size
        {
            n += (c > before) as i64 - (c < before) as i64;
        }
        last = Some((c, base));
    }
    n
}

/// Replace every line that runs right to left by one glyph whose text is that line in reading
/// order (`Glyph::line`), and so every right-to-left stretch in another line. All other glyphs,
/// and pages without such letters, stay as they are.
pub fn arrange(glyphs: &mut Vec<Glyph>) {
    let any = |g: &Glyph| !g.nameless && g.text.chars().any(letter);
    if !glyphs.iter().any(any) {
        glyphs.retain(|g| !g.nameless);
        return;
    }
    let count = |f: fn(char) -> bool| -> usize {
        glyphs
            .iter()
            .map(|g| g.text.chars().filter(|&c| f(c)).count())
            .sum()
    };
    let page = Page {
        rightward: steps(glyphs) >= 0,
        mostly: count(alphabetic) > count(ltr_strong),
    };
    let mut out: Vec<Glyph> = Vec::with_capacity(glyphs.len());
    let mut at = 0;
    while at < glyphs.len() {
        let end = line_end(glyphs, at);
        let line = &glyphs[at..end];
        if !line.iter().any(any) {
            out.extend(line.iter().filter(|g| !g.nameless).cloned());
        } else if page.reads_right(line) {
            page.read(line, &mut out);
        } else {
            page.read_within(line, &mut out);
        }
        at = end;
    }
    *glyphs = out;
}

/// The end of the run of glyphs from `at` on one baseline, wherever along it they stand.
fn line_end(glyphs: &[Glyph], at: usize) -> usize {
    let mut line: Option<(f64, f64, f64)> = None;
    // Where marks after the last letter begin: they may belong to the next line.
    let mut marks = None;
    for (i, g) in glyphs.iter().enumerate().skip(at) {
        if only_marks(g) {
            marks.get_or_insert(i);
            continue;
        }
        let (_, _, base) = place(g);
        if let Some((y, size, ang)) = line {
            // White space standing for itself has no place of its own.
            let follows = g.unplaced && blank(g);
            if !follows
                && ((base - y).abs() > 0.45 * size.max(g.size) || (g.ang - ang).abs() > 0.05)
            {
                let next = |j: usize| {
                    let (_, _, m) = place(&glyphs[j]);
                    (m - base).abs() < (m - y).abs()
                };
                let from = marks.unwrap_or(i);
                return (from..i).find(|&j| next(j)).unwrap_or(i);
            }
        } else if !blank(g) || !g.unplaced {
            line = Some((base, g.size, g.ang));
        }
        marks = None;
    }
    glyphs.len()
}

struct Page {
    rightward: bool,
    mostly: bool,
}

impl Page {
    /// Whether the line runs right to left. The letters at its two ends tell, then the full stop,
    /// then what the page is made of.
    fn reads_right(&self, line: &[Glyph]) -> bool {
        // Leftmost and rightmost place, and whether a right-to-left letter stands there.
        let mut ends: Option<[(f64, bool); 2]> = None;
        let mut stops = [f64::MAX, f64::MIN];
        let (mut right, mut left) = (0, 0);
        for g in line.iter().filter(|g| !only_marks(g)) {
            let (lo, hi, _) = place(g);
            let mid = (lo + hi) / 2.0;
            let rtl = g.text.chars().filter(|&c| alphabetic(c)).count();
            let ltr = g.text.chars().filter(|&c| ltr_strong(c)).count();
            (right, left) = (right + rtl, left + ltr);
            if rtl + ltr > 0 {
                let here = (mid, rtl >= ltr);
                let e = ends.get_or_insert([here, here]);
                if mid < e[0].0 {
                    e[0] = here;
                }
                if mid > e[1].0 {
                    e[1] = here;
                }
            } else if g.text.ends_with(['.', '!', '?', ':']) {
                stops = [stops[0].min(mid), stops[1].max(mid)];
            }
        }
        let Some([(first, first_rtl), (last, last_rtl)]) = ends else {
            return true;
        };
        if left == 0 {
            return true;
        }
        match (stops[0] < first, stops[1] > last) {
            (true, false) => true,
            (false, true) => false,
            _ if first_rtl && last_rtl => self.mostly || right >= left,
            _ if !first_rtl && !last_rtl => self.mostly && right > left,
            _ => self.mostly,
        }
    }

    /// The right-to-left stretches of a line that runs left to right, each as one glyph.
    fn read_within(&self, line: &[Glyph], out: &mut Vec<Glyph>) {
        let rtl = |g: &Glyph| !g.nameless && g.text.chars().any(letter);
        let mut at = 0;
        while at < line.len() {
            if !rtl(&line[at]) {
                if !line[at].nameless {
                    out.push(line[at].clone());
                }
                at += 1;
                continue;
            }
            let mut end = at + 1;
            let mut before = at;
            for (i, g) in line.iter().enumerate().skip(at + 1) {
                if g.text.chars().any(ltr_strong) {
                    break;
                }
                // Replacement text standing well apart is a stretch of its own.
                let (a, b) = (place(&line[before]), place(g));
                if (line[before].unplaced || g.unplaced) && (b.0 - a.1).max(a.0 - b.1) > g.size {
                    break;
                }
                if rtl(g) || g.nameless {
                    end = i + 1;
                }
                if !blank(g) {
                    before = i;
                }
            }
            self.read(&line[at..end], out);
            at = end;
        }
    }

    /// The line, or stretch, as one glyph; as it is when nothing of it can be placed.
    fn read(&self, line: &[Glyph], out: &mut Vec<Glyph>) {
        match self.whole(line) {
            Some(g) => out.push(g),
            None => out.extend(line.iter().filter(|g| !g.nameless).cloned()),
        }
    }

    fn whole(&self, line: &[Glyph]) -> Option<Glyph> {
        let n = steps(line);
        let rightward = if n == 0 { self.rightward } else { n > 0 };
        let size = line
            .iter()
            .filter(|g| !blank(g) && !only_marks(g))
            .map(|g| g.size)
            .fold(0.0, f64::max);
        if size.is_nan() || size <= 0.0 {
            return None;
        }
        let items = in_place(items(line, rightward, size), rightward, size);
        let first = items.iter().map(|i| i.lo).fold(f64::MAX, f64::min);
        let last = items.iter().map(|i| i.hi).fold(f64::MIN, f64::max);
        if !first.is_finite() || !last.is_finite() || first > last {
            return None;
        }
        let sp = line.iter().map(|g| g.sp).fold(0.0, f64::max);
        let cells = spaced(items.iter(), sp, size);
        let mut read = Vec::with_capacity(cells.len());
        from_right(&cells, &mut read);
        let text = joined(&read);
        // Its place: the line's extent on the baseline of its first letter.
        let g = line.iter().find(|g| !blank(g) && !only_marks(g))?;
        let (_, _, base) = place(g);
        let (sn, cs) = g.ang.sin_cos();
        let to = |x: f64| (x * cs - base * sn, x * sn + base * cs);
        let ((x, y), (ex, ey)) = (to(first), to(last));
        let mut whole = g.clone();
        (whole.x, whole.y) = (x, y);
        (whole.ex, whole.ey) = (ex, ey);
        whole.text = text;
        whole.size = size;
        whole.line = true;
        whole.replaced = line.iter().any(|g| g.unplaced);
        whole.unplaced = false;
        whole.hull = None;
        Some(whole)
    }
}

/// The line's glyphs with every mark given to its letter: written after the letter where glyphs
/// are written as read, before it where they are written as they stand.
fn items(line: &[Glyph], rightward: bool, size: f64) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::with_capacity(line.len());
    let mut waiting: Vec<Loose> = Vec::new();
    // The last item that is no space.
    let mut last: Option<usize> = None;
    for g in line {
        let (lo, hi, base) = place(g);
        if !lo.is_finite() || !hi.is_finite() {
            continue;
        }
        let text = if g.unplaced {
            g.text.clone()
        } else {
            plain(&g.text)
        };
        if text.is_empty() {
            continue;
        }
        if only_marks(g) {
            let mark = Loose {
                text,
                x: lo,
                up: g.nameless.then_some(base),
            };
            match items.last_mut() {
                Some(i) if !rightward && !i.space && mark.near(i, size) => mark.set(i, size),
                _ => waiting.push(mark),
            }
            continue;
        }
        let mut item = Item {
            space: text.chars().all(char::is_whitespace),
            text,
            lo,
            hi,
            base,
            kept: g.unplaced,
            shape: match g.text.chars().next() {
                Some(c) if !g.unplaced && g.text.chars().nth(1).is_none() => shape(c),
                _ => Shape::Other,
            },
        };
        if !item.space {
            for mark in waiting.drain(..).rev() {
                match last.and_then(|i| items.get_mut(i)) {
                    Some(before) if !mark.near(&item, size) => mark.set(before, size),
                    _ => mark.set(&mut item, size),
                }
            }
        }
        if !item.space {
            last = Some(items.len());
        }
        items.push(item);
    }
    if let Some(i) = items.iter_mut().rev().find(|i| !i.space) {
        for mark in waiting {
            mark.set(i, size);
        }
    }
    items
}

/// The items as they stand, left to right. Pieces written one after the other keep the order they
/// were written in, so that letters set over each other are not exchanged; the pieces are sorted.
fn in_place(items: Vec<Item>, rightward: bool, size: f64) -> Vec<Item> {
    let mut runs: Vec<Vec<Item>> = Vec::new();
    let eps = 0.02 * size;
    for item in items {
        let follows = runs.last().and_then(|r| r.last()).is_some_and(|b| {
            let (step, back) = if rightward {
                (item.lo - b.hi, item.hi <= b.lo + eps && item.hi < b.hi)
            } else {
                (b.lo - item.hi, item.lo >= b.hi - eps && item.lo > b.lo)
            };
            !b.space && !item.space && !back && step < 0.15 * size
        });
        match runs.last_mut() {
            Some(r) if follows => r.push(item),
            _ => runs.push(vec![item]),
        }
    }
    let extent = |r: &[Item]| {
        r.iter()
            .fold((f64::MAX, f64::MIN), |(a, b), i| (a.min(i.lo), b.max(i.hi)))
    };
    let mut runs: Vec<((f64, f64), Vec<Item>)> =
        runs.into_iter().map(|r| (extent(&r), r)).collect();
    let middle = |(a, b): (f64, f64)| {
        #[cfg(feature = "planted")]
        if std::env::var("JSR_PLANT").as_deref() == Ok("pdf-rtl-words-as-written") {
            return 0.0;
        }
        a + b
    };
    runs.sort_by(|(a, _), (b, _)| middle(*a).total_cmp(&middle(*b)));
    // Drawn twice at (almost) the same place, as fake bold is.
    runs.dedup_by(|(b, second), (a, first)| {
        let tol = (0.3 * (a.1 - a.0)).clamp(0.02 * size, 0.1 * size);
        (a.0 - b.0).abs() < tol
            && (a.1 - b.1).abs() < tol
            && second.len() == first.len()
            && first
                .iter()
                .zip(second.iter())
                .all(|(a, b)| a.text == b.text && !a.kept)
    });
    runs.into_iter()
        .flat_map(|(_, mut r)| {
            if !rightward {
                r.reverse();
            }
            r
        })
        .collect()
}

/// An item as it stands on the line, or the space between two.
#[derive(Clone, Copy)]
enum Cell<'a> {
    Space,
    Item(&'a Item),
}

impl Cell<'_> {
    fn is(&self, f: impl Fn(char) -> bool) -> bool {
        matches!(self, Cell::Item(i) if i.is(f))
    }
    /// Part of a number: digits, no letters.
    fn number(&self) -> bool {
        self.is(digit) && !self.is(letter) && !self.is(ltr_strong)
    }
}

/// Spaces where the producer wrote one or left a gap. Where it writes them, a gap alone counts
/// only when it is as wide as one: letters that do not join can stand apart.
fn spaced<'a>(items: impl Iterator<Item = &'a Item> + Clone, sp: f64, size: f64) -> Vec<Cell<'a>> {
    let written = items.clone().any(|i| i.space);
    let nominal = if sp > 0.0 { sp } else { 0.25 * size };
    let wide = if written {
        nominal.clamp(0.2 * size, 0.3 * size)
    } else {
        (0.5 * nominal).clamp(0.1 * size, 0.2 * size)
    };
    let mut out: Vec<Cell> = Vec::new();
    let mut edge: Option<f64> = None;
    for item in items {
        if item.space && !item.kept {
            if edge.is_some() && !matches!(out.last(), Some(Cell::Space)) {
                out.push(Cell::Space);
            }
            continue;
        }
        if !matches!(out.last(), Some(Cell::Space)) && edge.is_some_and(|e| item.lo - e > wide) {
            out.push(Cell::Space);
        }
        out.push(Cell::Item(item));
        edge = Some(edge.map_or(item.hi, |e| e.max(item.hi)));
    }
    if matches!(out.last(), Some(Cell::Space)) {
        out.pop();
    }
    out
}

/// Read a stretch that runs right to left; Latin words and numbers in it run left to right. Each
/// cell says whether it is read from the right, where a bracket is drawn turned.
fn from_right<'a>(cells: &[Cell<'a>], out: &mut Vec<(Cell<'a>, bool)>) {
    // For every cell the leftmost Latin letter or number that no right-to-left letter parts from
    // it, and whether a Latin letter is among those between.
    let mut reach: Vec<(Option<usize>, bool)> = Vec::with_capacity(cells.len());
    let mut now = (None, false);
    for (i, c) in cells.iter().enumerate() {
        // Arabic digits never run on with Latin words.
        if c.is(|c| letter(c) || digit(c) && !c.is_ascii()) {
            now = (None, false);
        } else if c.is(ltr_strong) {
            now = (now.0.or(Some(i)), true);
        } else if c.number() {
            now.0 = now.0.or(Some(i));
        }
        reach.push(now);
    }
    let mut end = cells.len();
    while end > 0 {
        let p = end - 1;
        let start = match reach[p] {
            (Some(from), true)
                if cells[p].is(ltr_strong) || cells[p].number() || closes_latin(cells, p) =>
            {
                from
            }
            _ if cells[p].number() => {
                let mut from = p;
                loop {
                    let at = |back: usize| from.checked_sub(back).map(|i| &cells[i]);
                    if at(1).is_some_and(Cell::number) {
                        from -= 1;
                    } else if at(1).is_some_and(|c| c.is(joins_digits))
                        && at(2).is_some_and(Cell::number)
                    {
                        from -= 2;
                    } else {
                        break from;
                    }
                }
            }
            _ => {
                out.push((cells[p], true));
                end = p;
                continue;
            }
        };
        out.extend(cells[start..end].iter().map(|&c| (c, false)));
        end = start;
    }
}

/// Whether the bracket at `p` closes one opened right after Latin letters: "Writer (Calc)".
fn closes_latin(cells: &[Cell], p: usize) -> bool {
    let open = |c: &Cell| c.is(|c| matches!(c, '(' | '['));
    cells[p].is(|c| matches!(c, ')' | ']'))
        && cells[p.saturating_sub(200)..p]
            .iter()
            .rposition(open)
            .map(|i| p.saturating_sub(200) + i)
            .is_some_and(|i| {
                !cells[i..p].iter().any(|c| c.is(letter))
                    && cells[..i]
                        .iter()
                        .rev()
                        .find(|c| !matches!(c, Cell::Space))
                        .is_some_and(|c| c.is(ltr_strong))
            })
}

/// The text of cells in reading order.
fn joined(cells: &[(Cell, bool)]) -> String {
    let mut out = String::new();
    // Fonts name a bracket in such text as it is drawn or as it is read; the side its text stands
    // on tells which it is, else brackets take turns.
    let mut open = false;
    for (i, (cell, from_right)) in cells.iter().enumerate() {
        let Cell::Item(item) = cell else {
            if !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            continue;
        };
        let next = cells.get(i + 1).map(|(c, _)| c);
        if item.kept {
            out.push_str(&item.text);
            continue;
        }
        let text: Cow<str> = match item.text.as_str() {
            "(" | ")" | "[" | "]" | "<" | ">" | "{" | "}" | "«" | "»" if *from_right => {
                let empty =
                    |c: Option<&(Cell, bool)>| c.is_none_or(|(c, _)| matches!(c, Cell::Space));
                let after = empty(i.checked_sub(1).and_then(|i| cells.get(i)));
                let before = empty(cells.get(i + 1));
                open = if after == before { !open } else { after };
                facing(&item.text, open).into()
            }
            t => t.into(),
        };
        out.push_str(&text);
        // Two letters that would join but are drawn apart: a non-joiner stands between them.
        if let Some(Cell::Item(after)) = next
            && let Some(last) = item.text.chars().rev().find(|&c| !mark(c))
            && !item.text.contains('\u{200C}')
            && joins_next(last)
            && after.text.starts_with(|c| letter(c) && c != '\u{640}')
            && after.text.starts_with(char::is_alphabetic)
            && match item.shape {
                Shape::Closed => after.shape != Shape::Closed,
                Shape::Other => after.shape == Shape::Initial,
                _ => false,
            }
        {
            out.push('\u{200C}');
        }
    }
    unstretched(&out)
}

/// Without the lines that only stretch a word; one at a word's end is a letter's own ("\u{647}\u{640}").
fn unstretched(text: &str) -> String {
    const LINE: char = '\u{640}';
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if c != LINE {
            out.push(c);
            continue;
        }
        let mut lines = 1;
        while rest.next_if_eq(&LINE).is_some() {
            lines += 1;
        }
        let inside = out.ends_with(letter) && rest.peek().is_some_and(|&c| letter(c));
        if !inside {
            out.extend(std::iter::repeat_n(LINE, lines));
        }
    }
    out
}

fn facing(bracket: &str, open: bool) -> &'static str {
    let pair = match bracket {
        "(" | ")" => ["(", ")"],
        "[" | "]" => ["[", "]"],
        "<" | ">" => ["<", ">"],
        "{" | "}" => ["{", "}"],
        _ => ["«", "»"],
    };
    pair[!open as usize]
}
