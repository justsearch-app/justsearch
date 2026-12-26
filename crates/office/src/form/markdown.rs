//! A Markdown note as blocks. Line by line and character by character; the work grows evenly
//! with the size of the note. HTML inside goes through the reader of web pages.
mod inline;
use super::web::{Web, is_block};
use super::{Cell, Form, Line, MAX_COLUMNS, MAX_ROWS, Shape};
use crate::Limits;
use inline::inline;

/// Stands for a line break the writer asked for, inside running text.
const BREAK: char = '\x0b';
/// How far an address in brackets may reach.
const FAR: usize = 1000;

pub fn read(text: &str, limits: &Limits) -> Form {
    let text = text.replace("\r\n", "\n").replace(['\r', BREAK], "\n");
    let mut note = Note {
        web: Web::new(),
        limits,
        lists: Vec::new(),
        words: String::new(),
        blank: true,
    };
    note.lines(&text.split('\n').collect::<Vec<_>>());
    note.end();
    note.web.finish()
}

struct Note<'a> {
    web: Web,
    limits: &'a Limits,
    /// For each open list the column its text starts at.
    lists: Vec<usize>,
    words: String,
    blank: bool,
}

fn indent(line: &str) -> (usize, &str) {
    let mut columns = 0;
    for (at, c) in line.char_indices() {
        match c {
            ' ' => columns += 1,
            '\t' => columns += 4 - columns % 4,
            _ => return (columns, &line[at..]),
        }
    }
    (columns, "")
}

/// The line without so many columns of space before it.
fn without(line: &str, columns: usize) -> String {
    let (has, rest) = indent(line);
    format!("{}{rest}", " ".repeat(has.saturating_sub(columns).min(400)))
}

fn fence(line: &str) -> Option<(char, usize)> {
    let c = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = line.chars().take_while(|x| *x == c).count();
    (n >= 3 && !(c == '`' && line[n..].contains('`'))).then_some((c, n))
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let n = line.bytes().take_while(|b| *b == b'#').count();
    let rest = &line[n..];
    if !(1..=6).contains(&n) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let rest = rest.trim();
    let bare = rest.trim_end_matches('#');
    let rest = if bare.is_empty() || bare.ends_with([' ', '\t']) {
        bare.trim_end()
    } else {
        rest
    };
    Some((n as u8, rest))
}

fn rule(line: &str) -> bool {
    let mut signs = line.chars().filter(|c| !matches!(c, ' ' | '\t'));
    let Some(c) = signs.next().filter(|c| matches!(c, '-' | '*' | '_')) else {
        return false;
    };
    let mut n = 1;
    signs.all(|x| {
        n += 1;
        x == c
    }) && n >= 3
}

/// The number of an item, and how many bytes its sign takes with the space after it.
fn item(line: &str) -> Option<(Option<u32>, usize)> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let (number, sign) = match line.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => (None, 1),
        b'.' | b')' if (1..=9).contains(&digits) => {
            (Some(line[..digits].parse().ok()?), digits + 1)
        }
        _ => return None,
    };
    let rest = &line[sign..];
    if rest.is_empty() {
        return Some((number, sign));
    }
    rest.starts_with([' ', '\t']).then_some((number, sign + 1))
}

/// The dashes under the head of a table.
fn dashes(line: &str) -> bool {
    line.contains('-')
        && line.contains('|')
        && line
            .chars()
            .all(|c| matches!(c, ' ' | '\t' | '|' | ':' | '-'))
}

fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = vec![String::new()];
    let mut chars = line.chars().peekable();
    let mut code = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                chars.next();
                if let Some(cell) = cells.last_mut() {
                    cell.push('|');
                }
                continue;
            }
            '`' => code = !code,
            '|' if !code => {
                if chars.peek().is_some() {
                    cells.push(String::new());
                }
                continue;
            }
            _ => {}
        }
        if let Some(cell) = cells.last_mut() {
            cell.push(c);
        }
    }
    cells
}

fn html(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('<') else {
        return false;
    };
    if rest.starts_with("!--") {
        return true;
    }
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name: String = rest
        .chars()
        .take(12)
        .take_while(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    is_block(&name) || name == "img" || name == "picture"
}

impl Note<'_> {
    fn end(&mut self) {
        if self.words.is_empty() {
            return;
        }
        let words = std::mem::take(&mut self.words);
        let (spans, hidden) = inline(&words);
        self.web.out.hide(&hidden);
        for span in spans {
            let text = span.text.trim_end_matches(BREAK);
            self.web.out.text(text, span.style, false);
            if span.text.ends_with(BREAK) {
                self.web.out.line.breaks = true;
            }
        }
        self.web.out.end();
    }

    fn add(&mut self, line: &str) {
        let (_, text) = indent(line);
        let hard = text.ends_with("  ") || text.ends_with('\\');
        let text = text.trim_end();
        let text = if hard {
            text.strip_suffix('\\').unwrap_or(text)
        } else {
            text
        };
        self.words.push_str(text);
        self.words.push(if hard { BREAK } else { ' ' });
    }

    fn code(&mut self, text: &str) {
        self.web.out.start(Shape::Code);
        self.web
            .out
            .text(text.strip_suffix('\n').unwrap_or(text), 0, true);
        self.web.out.end();
    }

    fn lines(&mut self, lines: &[&str]) {
        let mut at = 0;
        // What some notes say about themselves first, between two lines of dashes.
        if lines.first() == Some(&"---")
            && let Some(end) = lines.iter().take(200).skip(1).position(|l| *l == "---")
        {
            self.code(&lines[1..=end].join("\n"));
            at = end + 2;
        }
        while at < lines.len() && !self.web.out.form.cut {
            at += self.line(&lines[at..]);
        }
    }

    /// Read the first of these lines and what belongs to it; how many lines that took.
    fn line(&mut self, lines: &[&str]) -> usize {
        let (mut line, mut quote) = (lines[0], 0);
        loop {
            let (spaces, rest) = indent(line);
            match rest.strip_prefix('>') {
                Some(inner) if spaces < 4 || quote > 0 => {
                    quote += 1;
                    line = inner.strip_prefix(' ').unwrap_or(inner);
                }
                _ => break,
            }
        }
        let (mut spaces, mut rest) = indent(line);
        if rest.is_empty() {
            self.end();
            self.blank = true;
            if quote == 0 {
                self.web.out.quote = 0;
            }
            return 1;
        }
        let blank = std::mem::take(&mut self.blank);
        // A quote goes on over a line that forgot its sign.
        let goes_on = quote < self.web.out.quote && !self.words.is_empty() && !starts(rest);
        if quote != self.web.out.quote && !goes_on {
            self.end();
            self.lists.clear();
            self.web.out.quote = quote;
        }
        let sign = item(rest).filter(|_| !rule(rest));
        while let Some(column) = self.lists.last() {
            if spaces >= *column || !(blank || sign.is_some() || starts(rest)) {
                break;
            }
            self.end();
            self.lists.pop();
        }
        let base = self.lists.last().copied().unwrap_or(0);
        self.web.out.level = self.lists.len();
        if spaces >= base + 4
            && self.words.is_empty()
            && (blank || self.lists.is_empty())
            && sign.is_none()
        {
            return self.indented(lines, base + 4, quote);
        }
        if let Some((number, sign)) = sign {
            self.end();
            let after = indent(&rest[sign.min(rest.len())..]);
            // Text far to the right of its sign is still text of the item.
            let column = spaces + sign + if after.0 < 4 { after.0 } else { 0 };
            self.lists.push(column);
            self.web.out.level = self.lists.len();
            self.web.out.shape = Shape::Item(number);
            rest = after.1;
            spaces = column;
            for (box_, shown) in [("[ ] ", "☐ "), ("[x] ", "☑ "), ("[X] ", "☑ ")] {
                if let Some(task) = rest.strip_prefix(box_) {
                    self.words.push_str(shown);
                    rest = task;
                    break;
                }
            }
            if rest.is_empty() {
                return 1;
            }
        }
        if let Some((c, n)) = fence(rest) {
            self.end();
            return self.fenced(lines, (c, n), spaces, quote);
        }
        if let Some((level, words)) = heading(rest) {
            self.end();
            self.web.out.shape = Shape::Heading(level);
            self.words = words.into();
            self.end();
            self.web.out.shape = Shape::Paragraph;
            return 1;
        }
        if !self.words.is_empty() && !goes_on && matches!(self.web.out.shape, Shape::Paragraph) {
            let under = rest.trim_end();
            if under.chars().all(|c| c == '=') || under.chars().all(|c| c == '-') {
                self.web.out.shape = Shape::Heading(if under.starts_with('=') { 1 } else { 2 });
                self.end();
                return 1;
            }
        }
        if rule(rest) {
            self.end();
            self.web.out.block(Shape::Rule, Vec::new());
            return 1;
        }
        if self.words.is_empty() {
            if html(rest) {
                return self.html(lines);
            }
            if quote == 0 && rest.contains('|') && lines.get(1).is_some_and(|l| dashes(l)) {
                return self.table(lines);
            }
            if let Some((name, _)) = rest.strip_prefix('[').and_then(|r| r.split_once("]:"))
                && !name.starts_with('^')
                && !name.contains([']', '['])
            {
                // Where a link of this name leads is not part of what the note shows.
                self.web.out.hide(rest);
                self.web.out.end();
                return 1;
            }
        }
        self.add(rest);
        1
    }

    fn inner(line: &str, quote: usize) -> &str {
        let mut line = line;
        for _ in 0..quote {
            let Some(inner) = indent(line).1.strip_prefix('>') else {
                break;
            };
            line = inner.strip_prefix(' ').unwrap_or(inner);
        }
        line
    }

    fn indented(&mut self, lines: &[&str], columns: usize, quote: usize) -> usize {
        let mut code = String::new();
        let (mut taken, mut kept) = (0, 0);
        for line in lines {
            let line = Self::inner(line, quote);
            let (spaces, rest) = indent(line);
            if !rest.is_empty() && spaces < columns {
                break;
            }
            taken += 1;
            code.push_str(&without(line, columns));
            code.push('\n');
            if !rest.is_empty() {
                kept = code.len();
            }
        }
        code.truncate(kept);
        self.code(&code);
        self.blank = true;
        taken
    }

    fn fenced(
        &mut self,
        lines: &[&str],
        open: (char, usize),
        columns: usize,
        quote: usize,
    ) -> usize {
        let mut code = String::new();
        let mut taken = 1;
        for line in &lines[1..] {
            taken += 1;
            let line = Self::inner(line, quote);
            let rest = indent(line).1.trim_end();
            if rest.len() >= open.1 && rest.chars().all(|c| c == open.0) {
                break;
            }
            code.push_str(&without(line, columns));
            code.push('\n');
        }
        self.code(&code);
        taken
    }

    fn html(&mut self, lines: &[&str]) -> usize {
        let start = indent(lines[0]).1.to_ascii_lowercase();
        // These may hold empty lines; everything else ends at one.
        let until = [
            ("<!--", "-->"),
            ("<script", "</script"),
            ("<style", "</style"),
            ("<pre", "</pre"),
        ]
        .into_iter()
        .find(|(from, _)| start.starts_with(from))
        .map(|(_, to)| to);
        let mut taken = 0;
        for line in lines {
            if until.is_none() && line.trim().is_empty() {
                break;
            }
            taken += 1;
            if until.is_some_and(|to| line.to_ascii_lowercase().contains(to)) {
                break;
            }
        }
        let quote = self.web.out.quote;
        self.web.feed(&lines[..taken].join("\n"), self.limits);
        self.web.close();
        self.web.out.quote = quote;
        self.lists.clear();
        self.blank = true;
        taken
    }

    fn table(&mut self, lines: &[&str]) -> usize {
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        let mut taken = 0;
        for (n, line) in lines.iter().enumerate() {
            if line.trim().is_empty() || !line.contains('|') {
                break;
            }
            taken += 1;
            if n == 1 {
                continue;
            }
            if rows.len() >= MAX_ROWS {
                self.web.out.form.cut = true;
                break;
            }
            let row = cells(line)
                .iter()
                .take(MAX_COLUMNS)
                .map(|cell| {
                    let mut line = Line::default();
                    let (spans, hidden) = inline(cell);
                    self.web.out.hide(&hidden);
                    for span in spans {
                        if !line.push(&span.text, span.style, false, &mut self.web.out.left) {
                            self.web.out.form.cut = true;
                        }
                    }
                    line.take()
                })
                .collect();
            rows.push(row);
        }
        self.web.out.block(
            Shape::Table {
                head: true,
                rows,
                wide: Vec::new(),
            },
            Vec::new(),
        );
        self.blank = true;
        taken
    }
}

/// Lines that begin something of their own even right after running text.
fn starts(line: &str) -> bool {
    heading(line).is_some() || fence(line).is_some() || rule(line) || item(line).is_some()
}
