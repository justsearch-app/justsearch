//! A web page as blocks. The tokens are those the search text is read from; tags outside the
//! short list below leave their words and nothing else.
use super::{
    BOLD, CODE, Cell, Form, ITALIC, LINK, Line, MAX_COLUMNS, MAX_ROWS, STRUCK, Shape, Writer,
};
use crate::{
    Limits, web_entities,
    web_tokens::{Tag, Token, Tokens},
};

const DEEPEST: usize = 64;

struct Table {
    rows: Vec<Vec<Cell>>,
    /// Used to place things on the page: its cells are ordinary blocks.
    places: bool,
    cell: bool,
    head: bool,
    /// Columns and rows the open cell reaches over.
    wide: usize,
    tall: usize,
    /// For how many more rows each column is taken by a cell from above.
    taken: Vec<usize>,
}
impl Table {
    /// A cell stands in its own column also below and beside one that covers several.
    fn place(&mut self, spans: Cell) -> bool {
        let Some(cells) = self.rows.last_mut() else {
            return true;
        };
        self.taken.resize(MAX_COLUMNS, 0);
        while let Some(more) = self.taken.get_mut(cells.len()).filter(|more| **more > 0) {
            *more -= 1;
            cells.push(Cell::new());
        }
        if cells.len() >= MAX_COLUMNS {
            return false;
        }
        let mut spans = Some(spans);
        for _ in 0..self.wide.min(MAX_COLUMNS - cells.len()) {
            self.taken[cells.len()] = self.tall - 1;
            cells.push(spans.take().unwrap_or_default());
        }
        true
    }
    fn end_row(&mut self) {
        let done = self.rows.last().map_or(0, Vec::len);
        for more in self.taken.iter_mut().skip(done) {
            *more = more.saturating_sub(1);
        }
    }
}

pub(super) struct Web {
    pub out: Writer,
    lists: Vec<Option<u32>>,
    tables: Vec<Table>,
    beyond: usize,
    /// Open tags of each kind of emphasis; a stray end tag closes nothing.
    open: [usize; 5],
    hidden: Option<(String, usize)>,
    skipped: Option<String>,
    template: usize,
    title: Option<Line>,
    titled: bool,
    pre: bool,
    fresh: bool,
}

const KINDS: [u8; 5] = [BOLD, ITALIC, CODE, LINK, STRUCK];

pub(super) fn emphasis(name: &str) -> Option<usize> {
    Some(match name {
        "b" | "strong" => 0,
        "i" | "em" | "cite" | "dfn" | "var" => 1,
        "code" | "kbd" | "samp" | "tt" => 2,
        "a" => 3,
        "s" | "del" | "strike" => 4,
        _ => return None,
    })
}

pub(super) fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "ul"
            | "ol"
            | "li"
            | "dl"
            | "dt"
            | "dd"
            | "table"
            | "caption"
            | "tr"
            | "td"
            | "th"
            | "thead"
            | "tbody"
            | "tfoot"
            | "blockquote"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "nav"
            | "aside"
            | "main"
            | "figure"
            | "figcaption"
            | "form"
            | "fieldset"
            | "address"
            | "pre"
            | "hr"
            | "details"
            | "summary"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "html"
            | "body"
            | "center"
            | "option"
            | "legend"
            | "script"
            | "style"
            | "iframe"
            | "video"
            | "audio"
            | "object"
            | "svg"
    )
}

fn void(name: &str) -> bool {
    matches!(
        name,
        "br" | "img"
            | "hr"
            | "input"
            | "meta"
            | "link"
            | "area"
            | "base"
            | "col"
            | "embed"
            | "source"
            | "track"
            | "wbr"
    )
}

pub(super) fn hides(tag: &Tag) -> bool {
    if tag.get("hidden").is_some() {
        return true;
    }
    tag.get("style").is_some_and(|style| {
        style.split(';').any(|rule| {
            rule.split_once(':').is_some_and(|(name, value)| {
                let is = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b);
                let value = value.split('!').next().unwrap_or_default();
                (is(name, "display") && is(value, "none"))
                    || (is(name, "visibility") && is(value, "hidden"))
            })
        })
    })
}

/// A page, as far as it can be read. A file that breaks a limit shows what came before.
pub fn read(text: &str, limits: &Limits) -> Form {
    let mut web = Web::new();
    web.feed(text, limits);
    web.finish()
}

impl Web {
    pub fn new() -> Self {
        Self {
            out: Writer::new(),
            lists: Vec::new(),
            tables: Vec::new(),
            beyond: 0,
            open: [0; 5],
            hidden: None,
            skipped: None,
            template: 0,
            title: None,
            titled: false,
            pre: false,
            fresh: false,
        }
    }

    pub fn feed(&mut self, text: &str, limits: &Limits) {
        let mut tokens = Tokens::with_all_attrs(text);
        while !self.out.form.cut {
            match tokens.next(limits) {
                Ok(Some(Token::Tag(tag))) => self.tag(&tag),
                Ok(Some(Token::Text(text, references))) => self.text(text, references),
                Ok(None) => return,
                Err(_) => self.out.form.cut = true,
            }
        }
    }

    /// Everything left open ends here, as at the end of a piece of a note.
    pub fn close(&mut self) {
        self.end_title();
        while let Some(table) = self.tables.pop() {
            self.end_table(table);
        }
        self.out.end();
        self.lists.clear();
        self.out.level = 0;
        self.open = [0; 5];
        (self.hidden, self.skipped, self.template, self.beyond) = (None, None, 0, 0);
        self.pre = false;
    }

    pub fn finish(mut self) -> Form {
        self.close();
        self.out.finish()
    }

    fn style(&self) -> u8 {
        KINDS
            .iter()
            .zip(self.open)
            .filter(|(_, open)| *open > 0)
            .fold(0, |all, (kind, _)| all | kind)
    }

    fn text(&mut self, text: &str, references: bool) {
        if self.skipped.is_some() || self.template > 0 || text.is_empty() {
            return;
        }
        let decoded;
        let mut text = if references {
            decoded = web_entities::decode(text, false, false).0;
            decoded.as_str()
        } else {
            text
        };
        if let Some(title) = &mut self.title {
            if !title.push(text, 0, false, &mut self.out.left) {
                self.out.form.cut = true;
            }
            return;
        }
        if self.hidden.is_some() {
            return self.out.hide(text);
        }
        if self.fresh {
            self.fresh = false;
            text = text
                .strip_prefix("\r\n")
                .or_else(|| text.strip_prefix('\n'))
                .unwrap_or(text);
        }
        if self.pre {
            let text = text.replace("\r\n", "\n");
            self.out.text(&text, self.style(), true);
        } else {
            self.out.text(text, self.style(), false);
        }
    }

    fn tag(&mut self, tag: &Tag) {
        let name = tag.name.as_str();
        if let Some(skipped) = &self.skipped {
            if tag.end && skipped == name {
                self.skipped = None;
            }
            return;
        }
        if name == "template" {
            self.template = if tag.end {
                self.template.saturating_sub(1)
            } else {
                self.template + 1
            };
            return;
        }
        if self.template > 0 {
            return;
        }
        if name == "style" || name == "script" && !crate::hidden::plant("form-script-shown") {
            if !tag.end {
                self.skipped = Some(name.into());
            }
            return;
        }
        if name == "title" {
            if tag.end {
                self.end_title();
            } else if !self.titled {
                self.titled = true;
                self.out.end();
                self.title = Some(Line::default());
            }
            return;
        }
        if self.stays_hidden(tag) {
            return;
        }
        let hides = hides(tag) && !crate::hidden::plant("form-hidden-shown");
        if !tag.end && !void(name) && !tag.empty && hides {
            self.hidden = Some((name.into(), 1));
            self.out.unseen.breaks = true;
            return;
        }
        if let Some(kind) = emphasis(name) {
            self.open[kind] = if tag.end {
                self.open[kind].saturating_sub(1)
            } else {
                self.open[kind] + 1
            };
            return;
        }
        self.structure(tag);
    }

    /// Inside something hidden only its own end counts. A paragraph and a cell end without one.
    fn stays_hidden(&mut self, tag: &Tag) -> bool {
        let Some((name, open)) = &mut self.hidden else {
            return false;
        };
        let same = *name == tag.name;
        let over = match (tag.end, name.as_str()) {
            (true, _) if same => {
                *open -= 1;
                *open == 0
            }
            (false, "p") => is_block(&tag.name),
            (false, "td" | "th" | "tr") => same || (tag.name == "tr"),
            _ => false,
        };
        if over {
            let ended = tag.end;
            self.hidden = None;
            return ended;
        }
        if same && !tag.end && !tag.empty {
            *open += 1;
        }
        if is_block(&tag.name) || tag.name == "br" {
            self.out.unseen.breaks = true;
        }
        true
    }

    fn end_title(&mut self) {
        if let Some(mut title) = self.title.take()
            && !title.is_empty()
        {
            let spans = title.take();
            self.out.block(Shape::Title, spans);
        }
    }

    /// A cell of a real table: its paragraphs are lines of the cell.
    fn in_cell(&self) -> bool {
        self.tables.last().is_some_and(|t| t.cell && !t.places)
    }

    fn structure(&mut self, tag: &Tag) {
        let (name, start) = (tag.name.as_str(), !tag.end);
        match name {
            "br" => self.out.line.breaks = !self.out.line.is_empty(),
            "img" | "input" if name == "img" => {
                let alt = tag.get("alt").unwrap_or_default().to_owned();
                self.out.picture(&alt);
            }
            "table" => self.table(tag),
            "tr" => self.end_cell(start),
            "td" | "th" => self.cell(tag),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.only_places();
                let level = name.as_bytes()[1] - b'0';
                self.out.start(if start {
                    Shape::Heading(level)
                } else {
                    Shape::Paragraph
                });
            }
            "ul" | "ol" => {
                self.only_places();
                self.out.end();
                if start && self.lists.len() < DEEPEST {
                    self.lists.push((name == "ol").then_some(1));
                } else if start {
                    self.beyond += 1;
                } else if self.beyond > 0 {
                    self.beyond -= 1;
                } else {
                    self.lists.pop();
                }
                self.out.level = self.lists.len();
                self.out.shape = Shape::Paragraph;
            }
            "li" => {
                self.only_places();
                self.out.end();
                self.out.shape = Shape::Paragraph;
                if start {
                    let number = self.lists.last_mut().and_then(|n| {
                        let now = *n;
                        *n = n.map(|n| n.saturating_add(1));
                        now
                    });
                    self.out.level = self.lists.len().max(1);
                    self.out.shape = Shape::Item(number);
                }
            }
            "blockquote" if !self.in_cell() => {
                self.out.end();
                self.out.quote = if start {
                    self.out.quote + 1
                } else {
                    self.out.quote.saturating_sub(1)
                };
            }
            "pre" if !self.in_cell() => {
                self.out
                    .start(if start { Shape::Code } else { Shape::Paragraph });
                (self.pre, self.fresh) = (start, start);
            }
            "hr" => {
                self.only_places();
                self.out.end();
                self.out.block(Shape::Rule, Vec::new());
            }
            _ if is_block(name) => {
                if self.in_cell() {
                    self.out.line.breaks = !self.out.line.is_empty();
                } else if !self.pre {
                    self.out.end();
                }
            }
            _ => {}
        }
    }

    /// Headings, lists and tables in its cells: the table around them only places them.
    fn only_places(&mut self) {
        let Some(table) = self.tables.last_mut().filter(|t| !t.places) else {
            return;
        };
        table.places = true;
        let cells: Vec<_> = std::mem::take(&mut table.rows)
            .into_iter()
            .flatten()
            .collect();
        let now = std::mem::take(&mut self.out.line);
        for cell in cells.into_iter().filter(|c| !c.is_empty()) {
            self.out.block(Shape::Paragraph, cell);
        }
        self.out.line = now;
        self.out.end();
    }

    fn table(&mut self, tag: &Tag) {
        if tag.end {
            self.end_cell(false);
            if let Some(table) = self.tables.pop() {
                self.end_table(table);
            }
            return;
        }
        self.only_places();
        self.out.end();
        if self.tables.len() < DEEPEST {
            self.tables.push(Table {
                rows: Vec::new(),
                places: tag
                    .get("role")
                    .is_some_and(|r| matches!(r, "presentation" | "none")),
                cell: false,
                head: false,
                wide: 1,
                tall: 1,
                taken: Vec::new(),
            });
        }
    }

    fn end_cell(&mut self, row: bool) {
        let real = self.tables.last().is_some_and(|t| !t.places);
        if !real {
            return self.out.end();
        }
        let spans = self.out.line.take();
        if !self.out.unseen.is_empty() {
            self.out.end();
        }
        if let Some(table) = self.tables.last_mut() {
            if table.cell {
                if !table.place(spans) {
                    self.out.form.cut = true;
                }
            } else if !spans.is_empty() {
                // Words between the cells, such as a caption, stand before the table.
                self.out.block(Shape::Paragraph, spans);
            }
            table.cell = false;
            if row {
                table.end_row();
                if table.rows.len() < MAX_ROWS {
                    table.rows.push(Vec::new());
                } else {
                    self.out.form.cut = true;
                }
            }
        }
    }

    fn cell(&mut self, tag: &Tag) {
        let (head, start) = (tag.name == "th", !tag.end);
        let no_row = self.tables.last().is_some_and(|t| t.rows.is_empty());
        self.end_cell(no_row && start);
        if start && let Some(table) = self.tables.last_mut() {
            table.cell = true;
            let covers = |name, most| {
                let said = tag.get(name).and_then(|n| n.trim().parse().ok());
                said.unwrap_or(1).clamp(1, most)
            };
            table.wide = covers("colspan", MAX_COLUMNS);
            table.tall = covers("rowspan", MAX_ROWS);
            table.head |= head && table.rows.len() == 1;
        }
    }

    fn end_table(&mut self, table: Table) {
        if table.places {
            self.out.end();
        } else {
            self.out.table(table.head, table.rows);
        }
    }
}
