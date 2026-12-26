//! What a web page, a Markdown note or a plain text looks like, as a flat list of blocks: the
//! only thing about such a file the window ever sees. Nothing of the file's own markup, styles,
//! addresses or attributes is in it, and no nesting, however deep the file's own is.
mod markdown;
mod saved;
mod web;
mod wire;
mod word;

pub use markdown::read as markdown;
pub(crate) use saved::sign;
pub use saved::{read as saved, separated};
pub use web::read as web;
pub use wire::{piece, pieces, split};
pub use word::{Left, left_out, read as word, squeezed};

/// Most characters and blocks of one file; what comes after is left out and `cut` says so.
pub const MAX_CHARS: usize = 3_000_000;
pub const MAX_BLOCKS: usize = 60_000;
const MAX_LEVEL: usize = 8;
const MAX_COLUMNS: usize = 64;
const MAX_ROWS: usize = 5_000;
/// A picture is shown by its description only.
const MAX_ALT: usize = 200;
const LINES: usize = 100;
/// Lines shown before the wanted one.
const BEFORE: usize = 200;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const CODE: u8 = 4;
pub const LINK: u8 = 8;
pub const STRUCK: u8 = 16;
pub const PICTURE: u8 = 32;
/// On the last words of a block: its line was cut there and goes on in the next block.
pub const ON: u8 = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: u8,
}
pub type Cell = Vec<Span>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The title a web page gives itself, which stands outside its text.
    Title,
    Heading(u8),
    Paragraph,
    Item(Option<u32>),
    Code,
    Plain,
    Rule,
    Table {
        head: bool,
        rows: Vec<Vec<Cell>>,
        /// Letters each column takes, when a long table comes as several blocks.
        wide: Vec<u8>,
    },
    /// Which part of a long file is left out here.
    Gap,
    /// Words the file itself hides from the person reading it.
    Hidden,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub shape: Shape,
    /// How deep in lists, and in quotes.
    pub level: u8,
    pub quote: u8,
    pub spans: Vec<Span>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form {
    pub blocks: Vec<Block>,
    pub cut: bool,
}

impl Form {
    fn push(&mut self, block: Block) {
        if self.blocks.len() < MAX_BLOCKS {
            self.blocks.push(block);
        } else {
            self.cut = true;
        }
    }
}

/// Rows of one block of a table. A longer one comes as several, which share their columns' widths.
const ROWS: usize = 50;
/// Characters of one block, of one cell and of one block of a table, so that no single step of
/// the window takes long, also with a file of one endless line.
const LONG: usize = 4_000;
const CELL: usize = 2_000;
const SHEET: usize = 20_000;
const NARROW: usize = 4;
const BROAD: usize = 40;

/// The same form in blocks of a bounded size.
fn short(form: Form) -> Form {
    let mut out = Form {
        blocks: Vec::with_capacity(form.blocks.len()),
        cut: form.cut,
    };
    let size = |cell: &Cell| -> usize { cell.iter().map(|s| s.text.len()).sum() };
    for mut block in form.blocks {
        if crate::hidden::plant("one-line-in-one-block") {
            out.blocks.push(block);
        } else if let Shape::Table { head, rows, wide } = block.shape {
            let all: usize = rows.iter().flatten().map(size).sum();
            if all <= SHEET && rows.len() <= ROWS {
                block.shape = Shape::Table { head, rows, wide };
                out.blocks.push(block);
                continue;
            }
            for shape in sliced(head, rows, wide) {
                out.blocks.push(Block {
                    shape,
                    level: block.level,
                    quote: block.quote,
                    spans: Vec::new(),
                });
            }
        } else if size(&block.spans) <= LONG {
            out.blocks.push(block);
        } else {
            for spans in parts(std::mem::take(&mut block.spans)) {
                out.blocks.push(Block {
                    spans,
                    ..block.clone()
                });
            }
        }
    }
    out
}

/// Long running text in parts, broken at a line end, else between words, else after a sign.
fn parts(spans: Vec<Span>) -> Vec<Vec<Span>> {
    let signs: Vec<(char, u8)> = spans
        .iter()
        .flat_map(|s| s.text.chars().map(|c| (c, s.style)))
        .collect();
    let mut all = Vec::new();
    let mut rest = &signs[..];
    while !rest.is_empty() {
        let near = &rest[..rest.len().min(LONG)];
        let last = |is: fn(char) -> bool| {
            let at = near.iter().rposition(|(c, _)| is(*c))?;
            (at >= LONG / 2).then_some(at + 1)
        };
        let end = if near.len() == rest.len() {
            near.len()
        } else {
            last(|c| c == '\n')
                .or_else(|| last(|c| c == ' '))
                .or_else(|| last(|c| !c.is_alphanumeric()))
                .unwrap_or(near.len())
        };
        let mut part: Vec<Span> = Vec::new();
        for (c, style) in &rest[..end] {
            match part.last_mut() {
                Some(span) if span.style == *style => span.text.push(*c),
                _ => part.push(Span {
                    text: (*c).into(),
                    style: *style,
                }),
            }
        }
        rest = &rest[end..];
        if !rest.is_empty()
            && let Some(span) = part.last_mut()
        {
            // The next part begins a line of its own, or goes on with this one.
            if span.text.ends_with('\n') {
                span.text.pop();
            } else if !crate::hidden::plant("cut-line-says-nothing") {
                span.style |= ON;
            }
        }
        all.push(part);
    }
    all
}

/// A cell and a row with more than they can hold end with "…".
fn trimmed(row: &mut [Cell]) {
    let mut left = SHEET;
    for cell in row {
        let mut room = CELL.min(left);
        let mut full = false;
        cell.retain_mut(|span| {
            if full {
                return false;
            }
            match span.text.char_indices().nth(room) {
                Some((at, _)) => {
                    span.text.truncate(at);
                    span.text.push('…');
                    full = true;
                }
                None => {
                    let has = span.text.chars().count();
                    (room, left) = (room - has, left - has);
                }
            }
            true
        });
        if full {
            left -= room;
        }
    }
}

fn tables(head: bool, rows: Vec<Vec<Cell>>) -> Vec<Shape> {
    sliced(head, rows, Vec::new())
}

fn sliced(head: bool, mut rows: Vec<Vec<Cell>>, mut wide: Vec<u8>) -> Vec<Shape> {
    rows.iter_mut().for_each(|row| trimmed(row));
    let size = |row: &Vec<Cell>| -> usize { row.iter().flatten().map(|s| s.text.len()).sum() };
    let large = rows.len() > ROWS || rows.iter().map(size).sum::<usize>() > SHEET;
    if wide.is_empty() && large {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        for n in 0..columns {
            let cells = rows.iter().filter_map(|row| row.get(n));
            let long = |cell: &Cell| {
                let text = cell.iter().flat_map(|s| s.text.chars());
                text.take(BROAD).count()
            };
            wide.push(cells.map(long).max().unwrap_or(0).max(NARROW) as u8);
        }
    }
    let mut all = Vec::new();
    while !rows.is_empty() {
        let mut full = 0;
        let end = rows.iter().take(ROWS).take_while(|row| {
            let first = full == 0;
            full += size(row).max(1);
            first || full <= SHEET
        });
        let rest = rows.split_off(end.count());
        all.push(Shape::Table {
            head: head && all.is_empty(),
            rows: std::mem::replace(&mut rows, rest),
            wide: wide.clone(),
        });
    }
    all
}

/// Lines as they are, some at a time so that a long file can be shown bit by bit. Of a longer one
/// the lines from the beginning, and those around line `near` where that lies further on.
pub fn plain(text: &str, code: bool, near: Option<usize>) -> Form {
    let mut form = Form::default();
    let nth = |chars| text.char_indices().nth(chars).map(|(at, _)| at);
    let from = near.filter(|_| nth(MAX_CHARS).is_some()).and_then(|n| {
        let mut ends = text.match_indices('\n');
        Some(ends.nth(n.checked_sub(BEFORE + 2)?)?.0 + 1)
    });
    let half = nth(MAX_CHARS / 2).unwrap_or(text.len());
    let head = text[..half].rfind('\n').map_or(half, |at| at + 1);
    let Some(from) = from.filter(|from| *from > head) else {
        lines(text, code, MAX_CHARS, &mut form);
        return form;
    };
    lines(&text[..head], code, MAX_CHARS, &mut form);
    form.cut = true;
    if !crate::hidden::plant("lines-around-the-match-lost") {
        let count = |text: &str| text.matches('\n').count();
        let (gap, end) = (count(&text[..head]) + 1, count(&text[..from]));
        form.blocks.push(Block {
            shape: Shape::Gap,
            level: 0,
            quote: 0,
            spans: vec![Span {
                text: format!("Lines {gap} to {end} are not shown."),
                style: 0,
            }],
        });
        lines(&text[from..], code, MAX_CHARS / 2, &mut form);
    }
    form
}
fn lines(text: &str, code: bool, mut left: usize, form: &mut Form) {
    let mut whole = true;
    let mut lines = text.split_inclusive('\n').peekable();
    while lines.peek().is_some() && left > 0 {
        let mut part = String::new();
        for line in lines.by_ref().take(LINES) {
            for c in line.chars().filter(|c| *c != '\r') {
                if left == 0 {
                    whole = false;
                    break;
                }
                left -= 1;
                part.push(visible(c));
            }
        }
        if part.ends_with('\n') {
            part.pop();
        }
        if form.blocks.len() >= MAX_BLOCKS {
            form.cut = true;
            break;
        }
        form.blocks.push(Block {
            shape: if code { Shape::Code } else { Shape::Plain },
            level: 0,
            quote: 0,
            spans: vec![Span {
                text: part,
                style: 0,
            }],
        });
    }
    form.cut |= !whole || lines.peek().is_some();
}

/// What one file of several is called.
pub fn name(text: &str) -> Form {
    let text = text.trim().chars().take(CELL).map(visible).collect();
    Form {
        blocks: vec![Block {
            shape: Shape::Heading(1),
            level: 0,
            quote: 0,
            spans: vec![Span { text, style: 0 }],
        }],
        cut: false,
    }
}

/// Several files as one, within the limits of one.
#[derive(Default)]
pub struct Gathering {
    pub form: Form,
    chars: usize,
}
impl Gathering {
    /// Whether there is room for more.
    pub fn add(&mut self, form: Form) -> bool {
        // The title of the whole is not that of one file in it.
        for block in form.blocks.into_iter().filter(|b| b.shape != Shape::Title) {
            let cells = match &block.shape {
                Shape::Table { rows, .. } => rows.iter().flatten().flatten().collect(),
                _ => Vec::new(),
            };
            let spans = block.spans.iter().chain(cells);
            self.chars += spans.map(|s| s.text.len()).sum::<usize>();
            if self.form.blocks.len() >= MAX_BLOCKS || self.chars > MAX_CHARS {
                self.form.cut = true;
                return false;
            }
            self.form.blocks.push(block);
        }
        self.form.cut |= form.cut;
        true
    }
}

pub(crate) fn visible(c: char) -> char {
    match c {
        '\0' => char::REPLACEMENT_CHARACTER,
        '\n' | '\t' => c,
        c if c.is_control() => ' ',
        c => c,
    }
}

/// One line of running text: outer and repeated spaces fall away.
#[derive(Default)]
struct Line {
    spans: Vec<Span>,
    gap: bool,
    breaks: bool,
}
impl Line {
    fn put(&mut self, c: char, style: u8) {
        match self.spans.last_mut() {
            Some(last) if last.style == style => last.text.push(c),
            _ => self.spans.push(Span {
                text: c.into(),
                style,
            }),
        }
    }
    fn push(&mut self, text: &str, style: u8, keep: bool, left: &mut usize) -> bool {
        let mut going = false;
        for c in text.chars() {
            if !keep && matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                self.gap = true;
                continue;
            }
            // Signs of a font that only the page itself had: here they would be empty boxes.
            if matches!(c, '\u{e000}'..='\u{f8ff}') && !crate::hidden::plant("form-icons-as-boxes")
            {
                continue;
            }
            if *left == 0 {
                return false;
            }
            *left -= 1;
            let (gap, breaks) = (
                std::mem::take(&mut self.gap),
                std::mem::take(&mut self.breaks),
            );
            if !self.spans.is_empty() && (gap || breaks) {
                // The space belongs to what came before, so that a link does not begin with one
                // and two pictures side by side stay two.
                let apart = if going { 0 } else { PICTURE };
                let style = self.spans.last().map_or(0, |s| s.style & style & !apart);
                self.put(if breaks { '\n' } else { ' ' }, style);
            }
            self.put(visible(c), style);
            going = true;
        }
        true
    }
    fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }
    fn take(&mut self) -> Vec<Span> {
        std::mem::take(self).spans
    }
}

/// Collects blocks within the limits; both readers write through it.
struct Writer {
    form: Form,
    left: usize,
    line: Line,
    unseen: Line,
    shape: Shape,
    level: usize,
    quote: usize,
}
impl Writer {
    fn new() -> Self {
        Self {
            form: Form::default(),
            left: MAX_CHARS,
            line: Line::default(),
            unseen: Line::default(),
            shape: Shape::Paragraph,
            level: 0,
            quote: 0,
        }
    }
    fn text(&mut self, text: &str, style: u8, keep: bool) {
        if !self.line.push(text, style, keep, &mut self.left) {
            self.form.cut = true;
        }
    }
    fn hide(&mut self, text: &str) {
        if !self.unseen.push(text, 0, false, &mut self.left) {
            self.form.cut = true;
        }
    }
    fn block(&mut self, shape: Shape, spans: Vec<Span>) {
        self.form.push(Block {
            shape,
            level: self.level.min(MAX_LEVEL) as u8,
            quote: self.quote.min(MAX_LEVEL) as u8,
            spans,
        });
    }
    /// End the block being written; the next one is a paragraph unless said otherwise.
    fn end(&mut self) {
        let shape = std::mem::replace(&mut self.shape, Shape::Paragraph);
        if self.line.is_empty() {
            self.line = Line::default();
            // "- " before a paragraph of its own: the sign waits for its words.
            if matches!(shape, Shape::Item(_)) {
                self.shape = shape;
            }
        } else {
            let spans = self.line.take();
            self.block(shape, spans);
        }
        if !self.unseen.is_empty() {
            let spans = self.unseen.take();
            self.block(Shape::Hidden, spans);
        }
    }
    fn start(&mut self, shape: Shape) {
        self.end();
        self.shape = shape;
    }
    fn picture(&mut self, alt: &str) {
        let alt: String = alt.trim().chars().take(MAX_ALT).collect();
        if !alt.is_empty() {
            self.line.gap = true;
            self.text(&alt, PICTURE, false);
            self.line.gap = true;
        }
    }
    fn table(&mut self, head: bool, mut rows: Vec<Vec<Cell>>) {
        rows.retain(|row| row.iter().any(|cell| !cell.is_empty()));
        // With words in one column only it is a way to place things, not a table.
        let filled = |row: &Vec<Cell>| row.iter().filter(|cell| !cell.is_empty()).count();
        if rows.iter().all(|row| filled(row) < 2) {
            for cell in rows.into_iter().flatten().filter(|cell| !cell.is_empty()) {
                self.block(Shape::Paragraph, cell);
            }
        } else {
            for shape in tables(head, rows) {
                self.block(shape, Vec::new());
            }
        }
    }
    fn finish(mut self) -> Form {
        self.shape = Shape::Paragraph;
        self.end();
        self.form
    }
}
