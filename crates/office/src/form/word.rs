//! A Word file as its writer laid it out: headings, lists, tables, bold and italic words. Only
//! the body is walked here; what else the file says (heads and feet of its pages, notes,
//! comments, text inside pictures) the caller adds from the saved text, see `left_out`.
use super::{
    BOLD, Block, Cell, Form, ITALIC, LINK, MAX_BLOCKS, MAX_CHARS, MAX_COLUMNS, MAX_LEVEL, MAX_ROWS,
    STRUCK, Shape, Span,
};
use crate::hidden::{SAME_COLOUR, plant};
use crate::package::Package;
use crate::story::{Ctx, inside, parent_is, run_bits, run_property, symbol_char};
use crate::styles::{RunProps, parse_numbering, parse_styles, roman_lower};
use crate::xml::{Clock, Ns, attr, ns_of, push_ref, xml_err};
use crate::{Error, Limits};
use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::ops::Range;

/// Lines of an address or a letterhead that stand close together, as one block.
const CLOSE: usize = 40;
const BEGINNING: usize = 300;
/// Longest line that its size alone makes a heading.
const HEADLINE: usize = 120;

struct Words {
    text: String,
    style: u8,
    hidden: bool,
    size: u32,
}
#[derive(Default)]
struct Para {
    style: Option<String>,
    level: Option<u8>,
    num: Option<String>,
    depth: Option<u8>,
    shaded: bool,
    words: Vec<Words>,
    after: Vec<Laid>,
}
#[derive(Default)]
struct Table {
    rows: Vec<Vec<Vec<Laid>>>,
    row: Vec<Vec<Laid>>,
    cell: Vec<Laid>,
    span: usize,
    head: bool,
}
enum Open {
    Para(Para),
    Table(Table),
}
#[derive(Default)]
struct Run {
    props: RunProps,
    text: String,
}
/// A block with the size of its letters in half points; `None` for an empty paragraph.
type Laid = (Option<Block>, u32);

pub fn read<R: Read + Seek>(input: R, limits: &Limits) -> Result<Form, Error> {
    let mut pkg = Package::open(input, limits)?;
    let main = pkg
        .main("word/document.xml")
        .unwrap_or_else(|_| "word/document.xml".into());
    let rels = pkg.rels(&main).unwrap_or_default();
    let mut part = |suffix: &str| {
        let rel = rels.iter().find(|r| r.kind.ends_with(suffix))?;
        pkg.part(&rel.target).ok().flatten()
    };
    let (styles, numbering) = (part("/styles"), part("/numbering"));
    let mut ctx = Ctx::default();
    ctx.styles = styles
        .and_then(|x| parse_styles(&x, limits).ok())
        .unwrap_or_default();
    ctx.numbering = numbering
        .and_then(|x| parse_numbering(&x, limits).ok())
        .unwrap_or_default();
    let body = pkg
        .part(&main)?
        .ok_or_else(|| Error::NotDocx("no main document part".into()))?;
    let mut walk = Walk {
        ctx,
        open: Vec::new(),
        out: Vec::new(),
        left: MAX_CHARS,
        notes: (0, 0),
    };
    let cut = walk.body(&body, limits)?;
    Ok(composed(walk.out, cut))
}

struct Walk {
    ctx: Ctx,
    open: Vec<Open>,
    out: Vec<Laid>,
    left: usize,
    notes: (u32, u32),
}
impl Walk {
    /// Whether anything was left out for its size or its time.
    fn body(&mut self, xml: &str, limits: &Limits) -> Result<bool, Error> {
        let mut reader = NsReader::from_str(xml);
        reader.config_mut().check_end_names = false;
        let mut stack: Vec<(Ns, String)> = Vec::new();
        let mut skip: Option<usize> = None;
        let mut runs: Vec<Run> = Vec::new();
        let mut in_text = false;
        let mut clock = Clock::new(limits);
        loop {
            if clock.tick().is_err() || self.left == 0 || self.out.len() > MAX_BLOCKS {
                return Ok(true);
            }
            let (ns, event) = reader.read_resolved_event().map_err(xml_err)?;
            let ns = ns_of(&ns);
            match event {
                Event::Start(ref e) | Event::Empty(ref e) => {
                    let empty = matches!(event, Event::Empty(_));
                    let local = e.local_name().as_ref().to_string();
                    if !empty {
                        stack.push((ns, local.clone()));
                        if stack.len() > limits.max_depth {
                            return Err(Error::TooLarge("xml depth"));
                        }
                    }
                    if skip.is_some() {
                        continue;
                    }
                    if unread(ns, &local) {
                        skip = (!empty).then_some(stack.len());
                        continue;
                    }
                    if run_property(&stack, empty)
                        && let Some(run) = runs.last_mut()
                    {
                        run.props.set(ns, &local, e);
                    }
                    match (ns, local.as_str()) {
                        (Ns::W | Ns::M, "r") if !empty => runs.push(Run::default()),
                        (Ns::W | Ns::M, "t") => in_text = !empty,
                        _ => self.element(ns, &local, e, &stack, empty, &mut runs),
                    }
                }
                Event::Text(ref t) if in_text && skip.is_none() => {
                    said(&mut runs, &t.xml10_content());
                }
                Event::CData(ref t) if in_text && skip.is_none() => {
                    said(&mut runs, &t.xml10_content());
                }
                Event::GeneralRef(ref r) if in_text && skip.is_none() => {
                    let mut s = String::new();
                    push_ref(&mut s, r);
                    said(&mut runs, &s);
                }
                Event::End(_) => {
                    let Some((ns, local)) = stack.pop() else {
                        continue;
                    };
                    if let Some(depth) = skip {
                        if stack.len() + 1 == depth {
                            skip = None;
                        }
                        continue;
                    }
                    match (ns, local.as_str()) {
                        (Ns::W | Ns::M, "t") => in_text = false,
                        (Ns::W | Ns::M, "r") => {
                            if let Some(run) = runs.pop() {
                                self.run(run, &stack);
                            }
                        }
                        (Ns::W, "p" | "tc" | "tr" | "tbl") => self.end(&local),
                        _ => {}
                    }
                }
                Event::Eof => return Ok(false),
                _ => {}
            }
        }
    }

    fn element(
        &mut self,
        ns: Ns,
        local: &str,
        e: &BytesStart<'_>,
        stack: &[(Ns, String)],
        empty: bool,
        runs: &mut [Run],
    ) {
        if ns != Ns::W {
            return;
        }
        let own = parent_is(stack, empty, "pPr");
        let listed = parent_is(stack, empty, "numPr") && inside(stack, "pPr");
        let value = || attr(e, "val");
        match local {
            "p" if !empty => self.open.push(Open::Para(Para::default())),
            // An empty paragraph keeps two blocks apart.
            "p" => self.give(vec![(None, 0)]),
            "background" => self.ctx.background = true,
            "tbl" if !empty => self.open.push(Open::Table(Table::default())),
            "gridSpan" => {
                if let Some(Open::Table(t)) = self.open.last_mut() {
                    t.span = value().and_then(|v| v.parse().ok()).unwrap_or(1);
                }
            }
            "tblHeader" => {
                if let Some(Open::Table(t)) = self.open.last_mut()
                    && t.rows.is_empty()
                    && value().is_none_or(|v| v != "0" && v != "false")
                {
                    t.head = true;
                }
            }
            "tab" | "ptab" if !inside(stack, "tabs") => said(runs, "\t"),
            "br" | "cr" => said(runs, "\n"),
            "noBreakHyphen" => said(runs, "-"),
            "sym" => {
                let sign = attr(e, "char")
                    .and_then(|c| u32::from_str_radix(&c, 16).ok())
                    .and_then(|c| symbol_char(attr(e, "font").as_deref().unwrap_or(""), c));
                if let Some(sign) = sign {
                    said(runs, sign.encode_utf8(&mut [0; 4]));
                }
            }
            "footnoteReference" | "endnoteReference" => {
                let mark = if local == "endnoteReference" {
                    self.notes.1 += 1;
                    roman_lower(self.notes.1)
                } else {
                    self.notes.0 += 1;
                    self.notes.0.to_string()
                };
                if attr(e, "customMarkFollows").is_none_or(|v| v == "0" || v == "false") {
                    said(runs, &format!("[{mark}]"));
                }
            }
            _ => {
                let Some(Open::Para(para)) = self.open.last_mut() else {
                    return;
                };
                match local {
                    "shd" if own => para.shaded = true,
                    "pStyle" if own => {
                        para.style = value();
                        let style = para.style.as_ref();
                        para.level = style.and_then(|s| self.ctx.styles.heading.get(s).copied());
                    }
                    "outlineLvl" if own => {
                        if let Some(n) = value().and_then(|v| v.parse::<u8>().ok()) {
                            para.level = (n < 9).then(|| (n + 1).min(6));
                        }
                    }
                    "numId" if listed => para.num = value(),
                    "ilvl" if listed => para.depth = value().and_then(|v| v.parse().ok()),
                    _ => {}
                }
            }
        }
    }

    fn run(&mut self, run: Run, stack: &[(Ns, String)]) {
        let Some(Open::Para(para)) = self.open.last_mut() else {
            return;
        };
        if run.text.is_empty() {
            return;
        }
        let ctx = &self.ctx;
        let own = para.style.as_deref();
        let named = own.or(ctx.styles.default_paragraph.as_deref());
        let all = ctx.styles.defaults.under(&ctx.styles.chain(named).0);
        let all = all
            .under(&ctx.styles.chain(run.props.style.as_deref()).0)
            .under(&run.props);
        let mut style = 0;
        for (set, sign) in [(all.bold, BOLD), (all.italic, ITALIC), (all.struck, STRUCK)] {
            if set == Some(true) {
                style |= sign;
            }
        }
        if inside(stack, "hyperlink") {
            style |= LINK;
        }
        let mut bits = run_bits(ctx, stack, own, para.shaded, &run.props, &run.text);
        // The colour of the page may lie under white words.
        if ctx.background {
            bits &= !SAME_COLOUR;
        }
        let mut text = run.text;
        let most = text.floor_char_boundary(self.left.min(text.len()));
        text.truncate(most);
        self.left -= most;
        para.words.push(Words {
            text,
            style,
            hidden: bits != 0 && !plant("word-hidden-shown"),
            size: all.sz.unwrap_or(20),
        });
    }

    fn end(&mut self, local: &str) {
        match (local, self.open.last_mut()) {
            ("p", Some(Open::Para(_))) => {
                if let Some(Open::Para(para)) = self.open.pop() {
                    let laid = self.paragraph(para);
                    self.give(laid);
                }
            }
            ("tc", Some(Open::Table(t))) => {
                t.row.push(std::mem::take(&mut t.cell));
                for _ in 1..std::mem::replace(&mut t.span, 1).clamp(1, MAX_COLUMNS) {
                    t.row.push(Vec::new());
                }
                t.row.truncate(MAX_COLUMNS);
            }
            ("tr", Some(Open::Table(t))) => {
                let row = std::mem::take(&mut t.row);
                t.rows.push(row);
            }
            ("tbl", Some(Open::Table(_))) => {
                if let Some(Open::Table(t)) = self.open.pop() {
                    self.give(table(t));
                }
            }
            _ => {}
        }
    }

    /// To what is open around it: a text box stands after the paragraph it hangs on.
    fn give(&mut self, laid: Vec<Laid>) {
        match self.open.last_mut() {
            Some(Open::Para(p)) => p.after.extend(laid),
            Some(Open::Table(t)) => t.cell.extend(laid),
            None => self.out.extend(laid),
        }
    }

    fn paragraph(&mut self, para: Para) -> Vec<Laid> {
        let styled = para.style.as_ref();
        let numbered = styled.and_then(|s| self.ctx.styles.numbering.get(s));
        let deep = para.depth.or(numbered.map(|n| n.1)).unwrap_or(0);
        let depth = deep.min(MAX_LEVEL as u8 - 1);
        let num = para.num.or_else(|| numbered.map(|n| n.0.clone()));
        let label = num
            .filter(|n| n != "0")
            .and_then(|n| self.ctx.numbering.label(&n, deep));
        let mut size: HashMap<u32, usize> = HashMap::new();
        let (mut spans, mut hidden) = (Vec::new(), Vec::new());
        for w in para.words {
            *size.entry(w.size).or_default() += w.text.trim().len();
            let to = if w.hidden { &mut hidden } else { &mut spans };
            push(to, &w.text, w.style);
        }
        let (mut spans, hidden) = (trimmed(spans), trimmed(hidden));
        let size = most(size);
        let mut shape = Shape::Paragraph;
        let mut level = 0;
        if let Some(n) = para.level.filter(|_| !spans.is_empty()) {
            shape = Shape::Heading(n);
            // A heading is set apart as it is.
            spans.iter_mut().for_each(|s| s.style &= !BOLD);
        }
        if let Some(label) = label {
            let plain = shape == Shape::Paragraph && !plant("word-list-lost");
            let number = label.strip_suffix('.').and_then(|n| n.parse().ok());
            if plain && (number.is_some() || !label.contains(char::is_alphanumeric)) {
                (shape, level) = (Shape::Item(number), depth);
            } else {
                level = if plain { depth } else { 0 };
                let gap = if spans.is_empty() { "" } else { " " };
                let first = Span {
                    text: format!("{label}{gap}"),
                    style: 0,
                };
                spans.insert(0, first);
            }
        }
        let item = matches!(shape, Shape::Item(_)) && hidden.is_empty();
        let mut laid = Vec::new();
        if spans.is_empty() && !item {
            laid.push((None, 0));
        } else {
            laid.push((
                Some(Block {
                    shape,
                    level,
                    quote: 0,
                    spans,
                }),
                size,
            ));
        }
        if !hidden.is_empty() {
            laid.push((Some(block(Shape::Hidden, hidden)), 0));
        }
        laid.extend(para.after);
        laid
    }
}

/// Deleted words, field codes, earlier looks, and the copy of a drawing for old programs. The
/// reading guide over a word is left to the saved text.
fn unread(ns: Ns, local: &str) -> bool {
    match ns {
        Ns::Mc => local == "Fallback",
        Ns::W => {
            matches!(
                local,
                "del" | "delText" | "instrText" | "delInstrText" | "moveFrom" | "rt"
            ) || local.ends_with("PrChange")
                || matches!(local, "numberingChange" | "tblGridChange")
        }
        _ => false,
    }
}

fn said(runs: &mut [Run], text: &str) {
    if let Some(run) = runs.last_mut() {
        run.text.push_str(text);
    }
}

fn block(shape: Shape, spans: Vec<Span>) -> Block {
    Block {
        shape,
        level: 0,
        quote: 0,
        spans,
    }
}

fn push(to: &mut Vec<Span>, text: &str, style: u8) {
    match to.last_mut() {
        Some(last) if last.style == style => last.text.push_str(text),
        _ if text.is_empty() => {}
        _ => to.push(Span {
            text: text.into(),
            style,
        }),
    }
}

fn trimmed(mut spans: Vec<Span>) -> Vec<Span> {
    while let Some(first) = spans.first_mut() {
        first
            .text
            .drain(..first.text.len() - first.text.trim_start().len());
        if !first.text.is_empty() {
            break;
        }
        spans.remove(0);
    }
    while let Some(last) = spans.last_mut() {
        last.text.truncate(last.text.trim_end().len());
        if !last.text.is_empty() {
            break;
        }
        spans.pop();
    }
    spans
}

/// A table of one column is a frame around ordinary text. Others stay tables, their empty rows
/// and columns left out; what a cell hides stands behind the table.
fn table(t: Table) -> Vec<Laid> {
    let filled = |cell: &Vec<Laid>| cell.iter().any(|(b, _)| b.is_some());
    let mut rows = t.rows;
    let head = t.head && rows.first().is_some_and(|r| r.iter().any(filled));
    rows.retain(|row| row.iter().any(filled));
    let across = rows.iter().map(Vec::len).max().unwrap_or(0);
    let kept: Vec<usize> = (0..across)
        .filter(|i| rows.iter().any(|r| r.get(*i).is_some_and(filled)))
        .collect();
    if kept.len() < 2 || plant("word-table-flat") {
        return rows.into_iter().flatten().flatten().collect();
    }
    let mut behind = Vec::new();
    let mut shown: Vec<Vec<Cell>> = Vec::new();
    for mut row in rows {
        let mut cells = Vec::new();
        for &i in &kept {
            let laid = row.get_mut(i).map(std::mem::take).unwrap_or_default();
            cells.push(cell(laid, &mut behind));
        }
        shown.push(cells);
    }
    let bold = |c: &Cell| {
        c.iter()
            .all(|s| s.style & BOLD > 0 || s.text.trim().is_empty())
    };
    let head = head || shown.len() > 1 && shown[0].iter().all(bold) && !shown[1].iter().all(bold);
    let mut laid: Vec<Laid> = Vec::new();
    let mut rest = shown.into_iter().peekable();
    while rest.peek().is_some() {
        let shape = Shape::Table {
            head: head && laid.is_empty(),
            rows: rest.by_ref().take(MAX_ROWS).collect(),
            wide: Vec::new(),
        };
        laid.push((Some(block(shape, Vec::new())), 0));
    }
    laid.extend(behind);
    laid
}

/// The paragraphs of one cell below each other; a table within it as lines.
fn cell(laid: Vec<Laid>, behind: &mut Vec<Laid>) -> Cell {
    let mut cell = Vec::new();
    for (b, size) in laid {
        let Some(b) = b else { continue };
        if b.shape == Shape::Hidden {
            behind.push((Some(b), size));
            continue;
        }
        if !cell.is_empty() {
            push(&mut cell, "\n", 0);
        }
        match b.shape {
            Shape::Table { rows, .. } => {
                for (n, row) in rows.into_iter().enumerate() {
                    if n > 0 {
                        push(&mut cell, "\n", 0);
                    }
                    for (n, one) in row.into_iter().enumerate() {
                        if n > 0 {
                            push(&mut cell, "  ", 0);
                        }
                        one.iter().for_each(|s| push(&mut cell, &s.text, s.style));
                    }
                }
                continue;
            }
            Shape::Item(Some(n)) => push(&mut cell, &format!("{n}. "), 0),
            Shape::Item(None) => push(&mut cell, "• ", 0),
            _ => {}
        }
        let more = if matches!(b.shape, Shape::Heading(_)) {
            BOLD
        } else {
            0
        };
        for s in &b.spans {
            push(&mut cell, &s.text, s.style | more);
        }
    }
    cell
}

/// The size most of a text has; of two that are as common the larger one.
fn most(sizes: HashMap<u32, usize>) -> u32 {
    let most = sizes.into_iter().max_by_key(|&(size, n)| (n, size));
    most.map_or(0, |s| s.0)
}

/// Headings somebody made by size alone, and lines that stand close together as one block.
fn composed(laid: Vec<Laid>, cut: bool) -> Form {
    let mut sizes: HashMap<u32, usize> = HashMap::new();
    let len = |b: &Block| b.spans.iter().map(|s| s.text.len()).sum::<usize>();
    let (mut said, mut empty) = (0, 0);
    for (b, size) in &laid {
        match b {
            Some(b) if matches!(b.shape, Shape::Paragraph | Shape::Item(_)) => {
                *sizes.entry(*size).or_default() += len(b);
                said += 1;
            }
            None => empty += 1,
            _ => {}
        }
    }
    let usual = most(sizes);
    // Whoever parts paragraphs with empty ones writes the others close together.
    let close = empty * 4 >= said;
    let mut form = Form {
        blocks: Vec::new(),
        cut,
    };
    let (mut after, mut lines) = (false, 0);
    for (b, size) in laid {
        let Some(mut b) = b else {
            after = false;
            continue;
        };
        let plain = b.shape == Shape::Paragraph && b.level == 0;
        if plain && usual > 0 && size * 4 >= usual * 5 && len(&b) <= HEADLINE {
            let n = if size * 5 >= usual * 9 {
                1
            } else if size * 5 >= usual * 7 {
                2
            } else {
                3
            };
            b.shape = Shape::Heading(n);
            b.spans.iter_mut().for_each(|s| s.style &= !BOLD);
        }
        let line = b.shape == Shape::Paragraph && b.level == 0;
        if line
            && after
            && close
            && lines < CLOSE
            && let Some(last) = form.blocks.last_mut()
        {
            push(&mut last.spans, "\n", 0);
            b.spans
                .iter()
                .for_each(|s| push(&mut last.spans, &s.text, s.style));
            lines += 1;
        } else {
            lines = 1;
            form.blocks.push(b);
        }
        after = line;
    }
    form
}

/// Letters and figures only: how a line is told again wherever it stands. Of a long one, which
/// may be shown in parts, its beginning.
pub fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .take(BEGINNING)
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Left {
    pub text: String,
    pub hidden: bool,
    /// It comes before everything the document shows, as the heads of its pages do.
    pub above: bool,
}

/// The lines of the saved text that a document does not show, each once. `shown` holds its
/// paragraphs, lines and cells, squeezed; `hidden` is in order. A row of a table is saved as `row, column = value`.
pub fn left_out(shown: &HashSet<String>, text: &str, hidden: &[Range<usize>]) -> Vec<Left> {
    let there = |s: &str| {
        let s = squeezed(s);
        s.is_empty() || shown.contains(&s)
    };
    let pair = |s: &str| {
        s.match_indices(", ")
            .any(|(i, _)| there(&s[..i]) && there(&s[i + 2..]))
    };
    let row = |line: &str| {
        pair(line)
            || line
                .match_indices(" = ")
                .any(|(i, _)| there(&line[i + 3..]) && (there(&line[..i]) || pair(&line[..i])))
    };
    let mut left = Vec::new();
    let mut told = HashSet::new();
    let (mut offset, mut above) = (0, true);
    for line in text.split_inclusive('\n') {
        let from = offset;
        offset += line.len();
        // What a line hides is compared, and told, apart from what it shows.
        let [mut seen, mut unseen] = [String::new(), String::new()];
        for (i, c) in line.char_indices() {
            let at = hidden.partition_point(|h| h.end <= from + i);
            let hides = hidden.get(at).is_some_and(|h| h.start <= from + i);
            if hides { &mut unseen } else { &mut seen }.push(c);
        }
        if unseen.is_empty() && row(line.trim()) {
            above = false;
            continue;
        }
        for (part, hidden) in [(seen, false), (unseen, true)] {
            let part = part.trim().trim_start_matches('#').trim();
            if squeezed(part).is_empty() {
                continue;
            }
            if there(part) {
                above = false;
            } else if told.insert((part.to_owned(), hidden)) {
                left.push(Left {
                    text: part.to_owned(),
                    hidden,
                    above,
                });
            }
        }
    }
    left
}
