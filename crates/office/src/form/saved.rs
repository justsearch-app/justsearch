//! Documents from what the index already holds: the text a reader took out of a Word file, a
//! sheet, slides, a mail or an archive, with its headings and slides marked.
use super::{
    BEFORE, Block, CELL, Cell, Form, MAX_CHARS, MAX_COLUMNS, MAX_LEVEL, Shape, Span, visible, wire,
};
use jsr_record::{Mark, MarkKind};
use std::ops::Range;

/// Lines of one paragraph; a longer stretch goes on in the next.
const LINES: usize = 40;

/// `hidden` are the stretches the file itself does not show, in order.
pub fn read(kind: &str, text: &str, marks: &[Mark], hidden: &[Range<usize>]) -> Form {
    let mut to = Saved::new(matches!(kind, "xlsx" | "xls" | "ods" | "numbers" | "tsv"));
    let page = match kind {
        "pptx" | "ppt" | "odp" => Some("Slide"),
        "pdf" | "picture" => Some("Page"),
        // One that was heard only at its beginning needs no time beside its words.
        "sound"
            if marks
                .iter()
                .any(|m| matches!(m.kind, MarkKind::Page(n) if n > 1)) =>
        {
            (!crate::hidden::plant("minutes-unsaid")).then_some("")
        }
        _ => None,
    };
    let mail = matches!(kind, "mail" | "msg" | "mbox" | "pst");
    let mut marks = marks.iter().peekable();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let mut heading = None;
        while let Some(mark) = marks.next_if(|m| m.offset <= offset) {
            match mark.kind {
                MarkKind::Heading(n) if mark.offset == offset => heading = Some(n),
                MarkKind::Page(n) => {
                    if let Some(page) = page {
                        to.end();
                        let said = match page {
                            "" => jsr_record::clock(n.saturating_sub(1)),
                            page => format!("{page} {n}"),
                        };
                        to.block(Shape::Heading(6), 0, &said);
                    }
                }
                _ => {}
            }
        }
        let from = offset;
        offset += line.len();
        let line = line.trim_end_matches(['\n', '\r']);
        let shown = to.shown(line, from, hidden);
        let line = shown.as_deref().unwrap_or(line);
        // A table's first row can be marked as the heading of what follows.
        if let Some(n) = heading.filter(|_| !(line.contains('\t') || kind == "tsv")) {
            to.end();
            let bare = line.trim_start_matches('#');
            let bare = bare.strip_prefix(' ').unwrap_or(line);
            // A file's own title, written once more above its first heading.
            if let [first] = &mut to.form.blocks[..]
                && first.shape == Shape::Paragraph
                && first.spans.iter().map(|s| s.text.as_str()).eq([bare])
            {
                first.shape = Shape::Title;
            }
            to.block(Shape::Heading(n.clamp(1, 6)), 0, bare);
        } else if line.trim().is_empty() {
            to.end();
        } else if line.contains('\t') || to.sheet {
            to.end_lines();
            to.rows.push(line.split('\t').map(str::to_owned).collect());
        } else {
            to.end_rows();
            if mail && line.starts_with("From: ") {
                to.begins_mail();
            }
            let quote = if mail { quoted(line) } else { 0 };
            if quote != to.quote || to.lines.len() >= LINES {
                to.end_lines();
            }
            to.quote = quote;
            let line = if quote > 0 {
                line.trim_start_matches(['>', ' '])
            } else {
                line
            };
            let sender = mail && line.starts_with("From: ");
            to.lines.push(line.to_owned());
            if sender {
                to.end_lines();
            }
        }
        if to.form.cut {
            return to.form;
        }
    }
    to.end();
    to.form
}

/// A list of values between commas, semicolons, tabs or bars, as programs export them. Of a longer one the rows from
/// the beginning, and those around row `near` where that lies further on.
pub fn separated(text: &str, near: Option<usize>) -> Form {
    let sign = sign(text);
    // Too wide for a table here: as its lines, where nothing is missing and the match is found.
    let first = text.lines().find(|line| !line.trim().is_empty());
    let wide = first.is_some_and(|line| line.matches(sign).count() >= MAX_COLUMNS);
    if wide && !crate::hidden::plant("wide-list-cut-short") {
        return super::plain(text, false, near);
    }
    let mut to = Saved::new(true);
    let (mut row, mut cell) = (Vec::new(), String::new());
    let (mut within, mut long) = (false, 0);
    let (mut count, mut room) = (0, wire::ROOM);
    // Where the rows from the beginning end, and the later ones with the number of the first.
    let (mut gap, mut later) = (None, Vec::new());
    let (mut head, mut first) = (None, 0);
    let mut chars = text.chars().filter(|c| *c != '\r').chain(['\n']).peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if within && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if within || cell.trim().is_empty() => {
                within = !within;
                cell = if within { String::new() } else { cell };
            }
            '\n' if !within || chars.peek().is_none() => {
                row.push(std::mem::take(&mut cell));
                let row: Vec<String> = std::mem::take(&mut row);
                long = 0;
                if row.iter().all(|cell| cell.trim().is_empty()) {
                    continue;
                }
                count += 1;
                let cells = row.iter().take(MAX_COLUMNS);
                let weight: usize = cells.map(|c| wire::SMALL + c.len().min(CELL)).sum();
                let ahead = near.is_some_and(|n| n > count);
                let kept = if ahead { wire::ROOM / 2 } else { 0 };
                if gap.is_none() && room >= weight + kept {
                    room -= weight;
                    if head.is_none() {
                        head = Some(row.clone());
                    }
                    to.rows.push(row);
                    continue;
                }
                to.form.cut = true;
                if gap.is_none() && !ahead || weight > room {
                    break;
                }
                gap.get_or_insert(count);
                if near.is_none_or(|n| n <= count + BEFORE) {
                    first = if later.is_empty() { count } else { first };
                    room -= weight;
                    later.push(row);
                }
            }
            c if c == sign && !within => row.push(std::mem::take(&mut cell)),
            // A value that never ends is not kept whole.
            c if long < MAX_CHARS => {
                long += 1;
                cell.push(c);
            }
            _ => to.form.cut = true,
        }
    }
    let cut = to.form.cut;
    to.end_rows();
    if let Some(gap) = gap.filter(|_| !later.is_empty())
        && !crate::hidden::plant("table-around-the-match-lost")
    {
        if first > gap {
            let away = format!("Rows {gap} to {} are not shown.", first - 1);
            to.block(Shape::Gap, 0, &away);
        }
        to.left = MAX_CHARS;
        to.rows = head.into_iter().chain(later).collect();
        to.end_rows();
    }
    to.form.cut |= cut;
    to.form
}

/// The separator most of the first lines agree on.
pub(crate) fn sign(text: &str) -> char {
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(10)
        .collect();
    let most = |sign: char| {
        let counts: Vec<usize> = lines.iter().map(|l| l.matches(sign).count()).collect();
        let first = counts.first().copied().unwrap_or(0);
        (first > 0).then(|| counts.iter().filter(|n| **n == first).count() * 1000 + first)
    };
    [',', ';', '\t', '|']
        .into_iter()
        .rev()
        .max_by_key(|sign| most(*sign))
        .unwrap_or(',')
}

fn quoted(line: &str) -> u8 {
    let signs = line.chars().take_while(|c| matches!(c, '>' | ' '));
    let depth = signs.filter(|c| *c == '>').count();
    if line.starts_with('>') {
        depth.min(MAX_LEVEL) as u8
    } else {
        0
    }
}

struct Saved {
    form: Form,
    left: usize,
    lines: Vec<String>,
    quote: u8,
    rows: Vec<Vec<String>>,
    /// Words the file hides, kept until the paragraph or table around them ends.
    hidden: Vec<String>,
    sheet: bool,
}
impl Saved {
    fn new(sheet: bool) -> Self {
        Self {
            form: Form::default(),
            left: MAX_CHARS,
            lines: Vec::new(),
            quote: 0,
            rows: Vec::new(),
            hidden: Vec::new(),
            sheet,
        }
    }
    fn cell(&mut self, text: &str) -> Cell {
        let text: String = text.trim().chars().take(self.left).map(visible).collect();
        self.left -= text.chars().count();
        self.form.cut |= self.left == 0;
        if text.is_empty() {
            Vec::new()
        } else {
            vec![Span { text, style: 0 }]
        }
    }
    fn block(&mut self, shape: Shape, quote: u8, text: &str) {
        let spans = self.cell(text);
        self.push(shape, quote, spans);
    }
    fn push(&mut self, shape: Shape, quote: u8, spans: Cell) {
        self.form.push(Block {
            shape,
            level: 0,
            quote,
            spans,
        });
    }
    fn end(&mut self) {
        self.end_lines();
        self.end_rows();
        for words in std::mem::take(&mut self.hidden) {
            self.block(Shape::Hidden, 0, &words);
        }
    }
    /// The line without what the file hides of it; nothing when it shows all.
    fn shown(&mut self, line: &str, from: usize, hidden: &[Range<usize>]) -> Option<String> {
        let first = hidden.partition_point(|h| h.end <= from);
        let mut at = 0;
        let mut out: Option<String> = None;
        if crate::hidden::plant("saved-hidden-shown") {
            return None;
        }
        for h in &hidden[first..] {
            let (a, b) = (
                h.start.saturating_sub(from).max(at),
                (h.end - from).min(line.len()),
            );
            if h.start >= from + line.len() {
                break;
            }
            let (Some(before), Some(away)) = (line.get(at..a), line.get(a..b)) else {
                break;
            };
            let out = out.get_or_insert_default();
            out.push_str(before);
            // The cells of a row stay under their columns.
            out.extend(away.chars().filter(|c| *c == '\t'));
            let words: Vec<_> = away.split_whitespace().collect();
            if !words.is_empty() {
                self.hidden.push(words.join(" "));
            }
            at = b;
        }
        let mut out = out?;
        out.push_str(line.get(at..).unwrap_or_default());
        Some(out)
    }
    /// The line before a mail's sender is its subject.
    fn begins_mail(&mut self) {
        if let Some(subject) = self.lines.pop() {
            self.end_lines();
            self.block(Shape::Heading(2), 0, &subject);
        }
    }
    fn end_lines(&mut self) {
        let lines = std::mem::take(&mut self.lines).join("\n");
        if !lines.is_empty() {
            self.block(Shape::Paragraph, self.quote, &lines);
        }
    }
    fn end_rows(&mut self) {
        let rows = std::mem::take(&mut self.rows);
        // In a letter one line with a tab is a line with a gap.
        if rows.is_empty() {
            return;
        }
        if rows.len() == 1 && !self.sheet {
            return self.block(Shape::Paragraph, 0, &rows[0].join("\u{2003}"));
        }
        let columns = rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .min(MAX_COLUMNS);
        let head = rows.len() > 1 && headed(&rows[0], columns);
        let mut cells = Vec::with_capacity(rows.len());
        // Each row is given back as soon as it is a row of the table.
        for row in rows {
            self.form.cut |= row.len() > MAX_COLUMNS;
            cells.push(row.iter().take(MAX_COLUMNS).map(|c| self.cell(c)).collect());
            if self.left == 0 {
                break;
            }
        }
        for shape in super::tables(head, cells) {
            self.push(shape, 0, Vec::new());
        }
    }
}

/// The first row names the columns: a word in each, and no number.
fn headed(row: &[String], columns: usize) -> bool {
    let word = |cell: &String| {
        let cell = cell.trim();
        cell.chars().any(char::is_alphabetic) && !cell.starts_with(|c: char| c.is_ascii_digit())
    };
    row.len() == columns && row.iter().all(word)
}
