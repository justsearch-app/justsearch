//! Walking a story part (document body, header, footer, notes, comments) and writing its text.

use crate::hidden::{SAME_COLOUR, Spans, TINY, VANISH, moved, tidy};
use crate::styles::{Colour, Numbering, RunProps, Styles};
use crate::xml::{Clock, Ns, attr, ns_of, push_ref, xml_err};
use crate::{Error, Limits, ooxml_objects::Reference};
use jsr_record::{Mark, MarkKind};
use quick_xml::NsReader;
use quick_xml::events::Event;
use std::collections::HashMap;

/// Text with heading provenance, carried through table and note formatting.
#[derive(Clone, Default)]
pub struct Block {
    pub text: String,
    pub marks: Vec<Mark>,
    anchors: Vec<(usize, Anchor)>,
    /// Hidden ranges of `text` (evidence).
    pub hidden: Spans,
}
impl std::ops::Deref for Block {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}
impl From<String> for Block {
    fn from(text: String) -> Self {
        Self {
            text,
            marks: Vec::new(),
            anchors: Vec::new(),
            hidden: Vec::new(),
        }
    }
}
impl Block {
    fn append(&mut self, other: &Block) {
        self.marks.extend(other.marks.iter().cloned().map(|mut m| {
            m.offset += self.text.len();
            m
        }));
        self.anchors.extend(
            other
                .anchors
                .iter()
                .cloned()
                .map(|(at, a)| (self.text.len() + at, a)),
        );
        self.hidden
            .extend(moved(&other.hidden, 0, other.text.len(), self.text.len()));
        self.text.push_str(&other.text);
    }
    fn plain(&mut self, s: &str) {
        self.text.push_str(s);
    }
    fn trimmed(&self) -> Block {
        let start = self.text.len() - self.text.trim_start().len();
        let text = self.text.trim().to_string();
        let marks = self
            .marks
            .iter()
            .filter(|m| m.offset >= start && m.offset < start + text.len())
            .cloned()
            .map(|mut m| {
                m.offset -= start;
                m
            })
            .collect();
        let anchors = self
            .anchors
            .iter()
            .cloned()
            .map(|(at, a)| (at.saturating_sub(start).min(text.len()), a))
            .collect();
        let hidden = moved(&self.hidden, start, start + text.len(), 0);
        Block {
            text,
            marks,
            anchors,
            hidden,
        }
    }
    fn normalised(&self) -> Block {
        let mut result = Block::default();
        let mut cursor = 0;
        let mut marks = self.marks.iter().peekable();
        let mut anchors = self.anchors.iter().peekable();
        for word in self.text.split_whitespace() {
            let at = cursor + self.text[cursor..].find(word).unwrap_or(0);
            while anchors.peek().is_some_and(|(offset, _)| *offset <= at) {
                if let Some((_, a)) = anchors.next() {
                    result.anchors.push((result.text.len(), a.clone()));
                }
            }
            if !result.text.is_empty() {
                result.plain(" ");
            }
            while marks.peek().is_some_and(|m| m.offset < at) {
                marks.next();
            }
            while marks.peek().is_some_and(|m| m.offset < at + word.len()) {
                if let Some(m) = marks.next() {
                    result.marks.push(Mark {
                        offset: result.text.len() + m.offset - at,
                        kind: m.kind.clone(),
                    });
                }
            }
            while anchors
                .peek()
                .is_some_and(|(offset, _)| *offset < at + word.len())
            {
                if let Some((offset, a)) = anchors.next() {
                    result
                        .anchors
                        .push((result.text.len() + offset - at, a.clone()));
                }
            }
            // Planted: hidden spans keep their offsets of before the white space was folded.
            let to = if crate::hidden::plant("docx-hidden-unmoved") {
                at
            } else {
                result.text.len()
            };
            result
                .hidden
                .extend(moved(&self.hidden, at, at + word.len(), to));
            result.plain(word);
            cursor = at + word.len();
        }
        result
            .anchors
            .extend(anchors.map(|(_, a)| (result.text.len(), a.clone())));
        // A space put between two words hidden alike is hidden with them.
        let spans = std::mem::take(&mut result.hidden);
        let mut joined: Spans = Vec::with_capacity(spans.len());
        for (s, e, b) in spans {
            match joined.last_mut() {
                Some(last) if last.2 == b && last.1 + 1 == s && &result.text[last.1..s] == " " => {
                    last.1 = e
                }
                _ => joined.push((s, e, b)),
            }
        }
        result.hidden = joined;
        result
    }
}
fn joined(blocks: &[Block], sep: &str) -> Block {
    let mut result = Block::default();
    let mut first = true;
    for b in blocks {
        let anchor_only = b.text.is_empty() && !b.anchors.is_empty();
        if !first && !anchor_only {
            result.plain(sep);
        }
        result.append(b);
        first &= anchor_only;
    }
    result
}

/// Output with a character cap.
#[derive(Clone)]
pub(crate) struct Anchor {
    pub part: String,
    pub reference: Reference,
    pub alt: bool,
}

pub struct Writer {
    out: String,
    chars: usize,
    max: usize,
    pub truncated: bool,
    pub marks: Vec<Mark>,
    pub anchors: Vec<(usize, Anchor)>,
    /// Hidden ranges of the text written (evidence).
    pub hidden: Spans,
}

impl Writer {
    pub fn new(max: usize) -> Self {
        Writer {
            out: String::new(),
            chars: 0,
            max,
            truncated: false,
            marks: Vec::new(),
            anchors: Vec::new(),
            hidden: Vec::new(),
        }
    }
    pub fn block(&mut self, s: &str) {
        self.marked_block(&Block::from(s.to_string()));
    }
    pub fn marked_block(&mut self, b: &Block) {
        let s: &str = &b.text;
        let s = s.trim_end();
        if self.truncated {
            return;
        }
        if s.trim().is_empty() {
            self.anchors
                .extend(b.anchors.iter().cloned().map(|(_, a)| (self.out.len(), a)));
            return;
        }
        if !self.out.is_empty() {
            self.push("\n\n");
        }
        let start = self.out.len();
        self.push(s);
        self.hidden
            .extend(moved(&b.hidden, 0, self.out.len() - start, start));
        self.anchors.extend(
            b.anchors
                .iter()
                .filter(|(at, _)| *at <= self.out.len() - start)
                .cloned()
                .map(|(at, a)| (start + at, a)),
        );
        self.marks.extend(
            b.marks
                .iter()
                .filter(|m| m.offset < self.out.len() - start)
                .cloned()
                .map(|mut m| {
                    m.offset += start;
                    m
                }),
        );
    }
    fn push(&mut self, s: &str) {
        let n = s.chars().count();
        if self.chars + n <= self.max {
            self.out.push_str(s);
            self.chars += n;
        } else {
            let room = self.max.saturating_sub(self.chars);
            self.out.extend(s.chars().take(room));
            self.chars = self.max;
            self.truncated = true;
        }
    }
    pub fn text(&self) -> &str {
        &self.out
    }
}

/// A part a drawing points at, by relationship id: its text is placed after the paragraph holding it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Embed {
    Diagram,
    Picture,
    Chart,
}

/// Loads the text of an embedded part of the story being walked; `None` when there is none.
pub type Loader<'a> = dyn FnMut(Embed, &str) -> Option<String> + 'a;

/// Document-wide state shared by all story parts.
#[derive(Default)]
pub struct Ctx {
    pub styles: Styles,
    pub numbering: Numbering,
    /// Note id -> text, filled from the notes parts before the body is read.
    pub footnotes: HashMap<String, Block>,
    pub endnotes: HashMap<String, Block>,
    /// Notes in the order the text cites them, with their displayed marks.
    pub cited: Vec<Block>,
    pub section_refs: std::collections::HashSet<String>,
    /// The document sets a page background (`w:background`): white text is not judged.
    pub background: bool,
    /// A top-level reading: header cells that no value below repeats are kept.
    pub headers: bool,
    footnote_count: u32,
    endnote_count: u32,
}

/// What is open while walking: paragraphs, tables and notes, innermost last. A finished block goes
/// to the innermost holder: an open paragraph keeps it for after its own text (a text box in a
/// run), an open table adds it to the current cell, a note collects it; with nothing open it is
/// written out.
enum Holder {
    Para {
        text: String,
        level: Option<u8>,
        style: Option<String>,
        num: Option<String>,
        ilvl: Option<u8>,
        after: Vec<Block>,
        /// Hidden ranges of `text`, and whether the paragraph's own properties shade it.
        hidden: Spans,
        shaded: bool,
    },
    Table {
        rows: Vec<Vec<Block>>,
        row: Vec<Block>,
        cell: Vec<Block>,
    },
    Note {
        endnote: bool,
        id: String,
        blocks: Vec<Block>,
    },
}

fn give(holders: &mut [Holder], out: &mut Writer, blocks: Vec<Block>) {
    match holders.last_mut() {
        Some(Holder::Para { after, .. }) => after.extend(
            blocks
                .into_iter()
                .filter(|b| !b.trim().is_empty() || !b.anchors.is_empty()),
        ),
        Some(Holder::Table { cell, .. }) => cell.extend(blocks),
        Some(Holder::Note { blocks: b, .. }) => b.extend(
            blocks
                .into_iter()
                .filter(|b| !b.trim().is_empty() || !b.anchors.is_empty()),
        ),
        None => blocks.iter().for_each(|b| out.marked_block(b)),
    }
}

fn anchor(holders: &mut [Holder], out: &mut Writer, part: &str, reference: Reference, alt: bool) {
    let block = Block {
        anchors: vec![(
            0,
            Anchor {
                part: part.into(),
                reference,
                alt,
            },
        )],
        ..Block::default()
    };
    after_paragraph(holders, out, block);
}

fn after_paragraph(holders: &mut [Holder], out: &mut Writer, block: Block) {
    match para(holders) {
        Some(Holder::Para { after, .. }) => after.push(block),
        _ => give(holders, out, vec![block]),
    }
}

fn push_text(holders: &mut [Holder], s: &str) {
    // Text belongs to the innermost paragraph; text outside any paragraph is not story text.
    if let Some(Holder::Para { text, .. }) = holders.last_mut() {
        text.push_str(s);
    }
}

fn para(holders: &mut [Holder]) -> Option<&mut Holder> {
    holders
        .last_mut()
        .filter(|h| matches!(h, Holder::Para { .. }))
}

/// Walk one story part. Text comes from `w:t` in runs (17.3.3.31) and `m:t` in math; tabs and
/// breaks become whitespace. Left out: deleted stories (including their drawings and objects), field
/// instructions (`w:instrText`), tracked earlier properties (`w:*PrChange`), the fallback branch of
/// markup-compatibility blocks (it repeats the chosen branch) and note separators.
pub fn text_of(
    xml: &str,
    ctx: &mut Ctx,
    limits: &Limits,
    out: &mut Writer,
    load: &mut Loader,
    part: Option<&str>,
) -> Result<(), Error> {
    let mut reader = NsReader::from_str(xml);
    reader.config_mut().check_end_names = false;
    let mut stack: Vec<(Ns, String)> = Vec::new();
    let mut skip_depth: Option<usize> = None;
    let mut in_text = false;
    let mut holders: Vec<Holder> = Vec::new();
    // Ruby (17.3.3.25): the phonetic guide (w:rt) comes before its base text in the file; it is
    // written after the base, in parentheses, so that neither runs into the other.
    let mut rt_start: Option<usize> = None;
    let mut ruby_text = String::new();
    let mut object = None::<Reference>;
    // Open runs (evidence): the paragraph and offset where each began, and its own properties.
    struct OpenRun {
        para: Option<(usize, usize)>,
        props: RunProps,
    }
    let mut runs: Vec<OpenRun> = Vec::new();

    let mut clock = Clock::new(limits);
    loop {
        clock.tick()?;
        let (ns, ev) = reader.read_resolved_event().map_err(xml_err)?;
        let ns = ns_of(&ns);
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(ev, Event::Empty(_));
                let local = e.local_name().as_ref().to_string();
                if !empty {
                    stack.push((ns, local.clone()));
                    if stack.len() > limits.max_depth {
                        return Err(Error::TooLarge("xml depth"));
                    }
                }
                if skip_depth.is_some() {
                    continue;
                }
                let skip_this = match (ns, local.as_str()) {
                    (Ns::Mc, "Fallback") => true,
                    (Ns::W, "del" | "delText" | "instrText" | "delInstrText" | "moveFrom") => true,
                    (Ns::W, l)
                        if l.ends_with("PrChange")
                            || l == "numberingChange"
                            || l == "tblGridChange" =>
                    {
                        true
                    }
                    (Ns::W, "footnote" | "endnote") => matches!(
                        attr(e, "type").as_deref(),
                        Some("separator" | "continuationSeparator" | "continuationNotice")
                    ),
                    _ => false,
                };
                if skip_this {
                    if !empty {
                        skip_depth = Some(stack.len());
                    }
                    continue;
                }
                // A run's own property (`w:r/w:rPr/*`).
                if run_property(&stack, empty)
                    && let Some(run) = runs.last_mut()
                {
                    run.props.set(ns, &local, e);
                }
                let in_ppr = |name: &str| parent_is(&stack, empty, name) && inside(&stack, "pPr");
                match (ns, local.as_str()) {
                    (Ns::W, "headerReference" | "footerReference")
                        if part.is_some()
                            && let Some(id) = attr(e, "id") =>
                    {
                        ctx.section_refs.insert(id);
                    }
                    (Ns::W, "object") if part.is_some() && !empty => {
                        object = Some(Reference::default());
                    }
                    (Ns::W, "altChunk") if let Some(part) = part => {
                        anchor(
                            &mut holders,
                            out,
                            part,
                            Reference {
                                id: attr(e, "id").unwrap_or_default(),
                                ..Reference::default()
                            },
                            true,
                        );
                    }
                    (Ns::Other, "OLEObject") if let Some(part) = part => {
                        let reference = Reference {
                            id: attr(e, "id").unwrap_or_default(),
                            linked: attr(e, "link").is_some()
                                || attr(e, "Type").is_some_and(|s| s.eq_ignore_ascii_case("Link")),
                            ..Reference::default()
                        };
                        if let Some(item) = &mut object {
                            item.id = reference.id;
                            item.linked = reference.linked;
                        } else {
                            anchor(&mut holders, out, part, reference, false);
                        }
                    }
                    (Ns::Other, "imagedata") if object.is_some() => {
                        if let Some(item) = &mut object {
                            item.preview = attr(e, "id");
                        }
                    }

                    (Ns::W, "p") if !empty => holders.push(Holder::Para {
                        text: String::new(),
                        level: None,
                        style: None,
                        num: None,
                        ilvl: None,
                        after: Vec::new(),
                        hidden: Vec::new(),
                        shaded: false,
                    }),
                    (Ns::W | Ns::M, "r") if !empty => runs.push(OpenRun {
                        para: match holders.last() {
                            Some(Holder::Para { text, .. }) => {
                                Some((holders.len() - 1, text.len()))
                            }
                            _ => None,
                        },
                        props: RunProps::default(),
                    }),
                    (Ns::W, "shd") if parent_is(&stack, empty, "pPr") => {
                        if let Some(Holder::Para { shaded, .. }) = para(&mut holders) {
                            *shaded = true;
                        }
                    }
                    (Ns::W, "background") => ctx.background = true,
                    (Ns::W, "footnote" | "endnote") if !empty => holders.push(Holder::Note {
                        endnote: local == "endnote",
                        id: attr(e, "id").unwrap_or_default(),
                        blocks: Vec::new(),
                    }),
                    (Ns::W, "pStyle") if parent_is(&stack, empty, "pPr") => {
                        if let (Some(Holder::Para { level, style, .. }), Some(v)) =
                            (para(&mut holders), attr(e, "val"))
                        {
                            *level = ctx.styles.heading.get(&v).copied();
                            *style = Some(v);
                        }
                    }
                    (Ns::W, "outlineLvl") if parent_is(&stack, empty, "pPr") => {
                        // Direct outline level (17.3.1.20); 9 means body text.
                        if let (Some(Holder::Para { level, .. }), Some(v)) = (
                            para(&mut holders),
                            attr(e, "val").and_then(|v| v.parse::<u8>().ok()),
                        ) {
                            *level = if v < 9 { Some((v + 1).min(6)) } else { None };
                        }
                    }
                    (Ns::W, "numId") if in_ppr("numPr") => {
                        if let Some(Holder::Para { num, .. }) = para(&mut holders) {
                            *num = attr(e, "val");
                        }
                    }
                    (Ns::W, "ilvl") if in_ppr("numPr") => {
                        if let Some(Holder::Para { ilvl, .. }) = para(&mut holders) {
                            *ilvl = attr(e, "val").and_then(|v| v.parse().ok());
                        }
                    }
                    (Ns::W, "footnoteReference" | "endnoteReference") => {
                        let endnote = local == "endnoteReference";
                        let id = attr(e, "id").unwrap_or_default();
                        let mark = if endnote {
                            ctx.endnote_count += 1;
                            crate::styles::roman_lower(ctx.endnote_count)
                        } else {
                            ctx.footnote_count += 1;
                            ctx.footnote_count.to_string()
                        };
                        // A custom mark (w:customMarkFollows) is written by the run itself.
                        if attr(e, "customMarkFollows")
                            .as_deref()
                            .is_none_or(|v| v == "0" || v == "false")
                        {
                            push_text(&mut holders, &format!("[{mark}]"));
                        }
                        let notes = if endnote {
                            &ctx.endnotes
                        } else {
                            &ctx.footnotes
                        };
                        if let Some(t) = notes.get(&id) {
                            let mut note = Block::from(format!("[{mark}] "));
                            note.append(t);
                            ctx.cited.push(note);
                        }
                    }
                    (Ns::W | Ns::M, "t") => in_text = !empty,
                    (Ns::W, "rt") if !empty => {
                        if let Some(Holder::Para { text, .. }) = para(&mut holders) {
                            rt_start = Some(text.len());
                        }
                    }
                    (Ns::W, "comment") if !empty => {
                        let who = attr(e, "author").filter(|a| !a.trim().is_empty());
                        give(
                            &mut holders,
                            out,
                            vec![match who {
                                Some(a) => format!("Comment by {}:", a.trim()).into(),
                                None => "Comment:".to_string().into(),
                            }],
                        );
                    }
                    // w:tab inside w:tabs is a tab stop definition, not a tab character.
                    (Ns::W, "tab" | "ptab") if !inside(&stack, "tabs") => {
                        push_text(&mut holders, "\t")
                    }
                    (Ns::W, "br" | "cr") => push_text(&mut holders, "\n"),
                    (Ns::W, "noBreakHyphen") => push_text(&mut holders, "-"),
                    (Ns::W, "tbl") if !empty => holders.push(Holder::Table {
                        rows: Vec::new(),
                        row: Vec::new(),
                        cell: Vec::new(),
                    }),
                    (Ns::W, "sym") => {
                        if let Some(c) =
                            attr(e, "char").and_then(|c| u32::from_str_radix(&c, 16).ok())
                            && let Some(ch) =
                                symbol_char(attr(e, "font").as_deref().unwrap_or(""), c)
                        {
                            push_text(&mut holders, &ch.to_string());
                        }
                    }
                    (Ns::Other, "relIds" | "blip" | "imagedata" | "chart") => {
                        let (kind, key) = match local.as_str() {
                            "relIds" => (Embed::Diagram, "dm"),
                            "blip" => (Embed::Picture, "embed"),
                            "imagedata" => (Embed::Picture, "id"),
                            _ => (Embed::Chart, "id"),
                        };
                        if let Some(text) = attr(e, key)
                            .and_then(|rid| load(kind, &rid))
                            .filter(|t| !t.trim().is_empty())
                        {
                            match para(&mut holders) {
                                Some(Holder::Para { after, .. }) => after.push(text.into()),
                                _ => give(&mut holders, out, vec![text.into()]),
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(ref t) if in_text && skip_depth.is_none() => {
                push_text(&mut holders, &t.xml10_content())
            }
            Event::CData(ref t) if in_text && skip_depth.is_none() => {
                push_text(&mut holders, &t.xml10_content())
            }
            Event::GeneralRef(ref r) if in_text && skip_depth.is_none() => {
                let mut s = String::new();
                push_ref(&mut s, r);
                push_text(&mut holders, &s);
            }
            Event::End(_) => {
                let Some((ns, local)) = stack.pop() else {
                    continue;
                };
                if let Some(d) = skip_depth {
                    if stack.len() + 1 == d {
                        skip_depth = None;
                    }
                    continue;
                }
                match (ns, local.as_str()) {
                    (Ns::W | Ns::M, "r") => {
                        if let Some(OpenRun {
                            para: Some((index, start)),
                            props,
                        }) = runs.pop()
                            && let Some(Holder::Para {
                                text,
                                style,
                                hidden,
                                shaded,
                                ..
                            }) = holders.get_mut(index)
                            && start < text.len()
                            && text.is_char_boundary(start)
                        {
                            let bits = run_bits(
                                ctx,
                                &stack,
                                style.as_deref(),
                                *shaded,
                                &props,
                                &text[start..],
                            );
                            if bits != 0 {
                                hidden.push((start, text.len(), bits));
                            }
                        }
                    }
                    (Ns::W, "object") if let Some(part) = part => {
                        if let Some(item) = object.take().filter(|item| !item.linked) {
                            if item.id.is_empty() {
                                if let Some(text) = item
                                    .preview
                                    .as_deref()
                                    .and_then(|id| load(Embed::Picture, id))
                                {
                                    after_paragraph(&mut holders, out, text.into());
                                }
                            } else {
                                anchor(&mut holders, out, part, item, false);
                            }
                        }
                    }
                    (Ns::W | Ns::M, "t") => in_text = false,
                    (Ns::W, "rt") => {
                        if let (Some(start), Some(Holder::Para { text, .. })) =
                            (rt_start.take(), para(&mut holders))
                            && start <= text.len()
                            && text.is_char_boundary(start)
                        {
                            ruby_text = text.split_off(start);
                        }
                        if let Some(Holder::Para { text, hidden, .. }) = para(&mut holders) {
                            let len = text.len();
                            *hidden = moved(hidden, 0, len, 0);
                        }
                    }
                    (Ns::W, "rubyBase") => {
                        let guide = std::mem::take(&mut ruby_text);
                        if !guide.trim().is_empty() {
                            push_text(&mut holders, &format!("({})", guide.trim()));
                        }
                    }
                    (Ns::W, "p") => {
                        if matches!(holders.last(), Some(Holder::Para { .. }))
                            && let Some(Holder::Para {
                                text,
                                level,
                                style,
                                num,
                                ilvl,
                                after,
                                hidden,
                                ..
                            }) = holders.pop()
                        {
                            let mut block = text.trim().to_string();
                            let lead = text.len() - text.trim_start().len();
                            let mut hidden = tidy(moved(&hidden, lead, lead + block.len(), 0));
                            // Our heading sign before a paragraph hidden as a whole goes with it.
                            let whole = !block.is_empty()
                                && block.char_indices().all(|(i, c)| {
                                    c.is_whitespace()
                                        || hidden.iter().any(|(s, e, _)| *s <= i && i < *e)
                                });
                            // Numbering: the paragraph's own, else its style's; numId 0 removes it.
                            let style_num = style
                                .as_ref()
                                .and_then(|s| ctx.styles.numbering.get(s))
                                .cloned();
                            let (num_id, lvl) = match (num, style_num) {
                                (Some(n), sn) => (Some(n), ilvl.or(sn.map(|s| s.1)).unwrap_or(0)),
                                (None, Some((n, l))) => (Some(n), ilvl.unwrap_or(l)),
                                (None, None) => (None, 0),
                            };
                            let mut labelled = false;
                            if let Some(n) = num_id.filter(|n| n != "0")
                                && let Some(label) = ctx.numbering.label(&n, lvl)
                            {
                                // Word shows the label even on an empty paragraph (often a number
                                // alone in a table cell).
                                let by = if block.is_empty() { 0 } else { label.len() + 1 };
                                hidden = moved(&hidden, 0, block.len(), by);
                                labelled = true;
                                block = if block.is_empty() {
                                    label
                                } else {
                                    format!("{label} {block}")
                                };
                            }
                            if let (Some(l), false) = (level, block.is_empty()) {
                                let by = l as usize + 1;
                                let first = hidden.first().map(|h| h.2);
                                hidden = moved(&hidden, 0, block.len(), by);
                                if let (true, false, Some(bits)) = (whole, labelled, first) {
                                    hidden.insert(0, (0, by, bits));
                                    hidden = tidy(hidden);
                                }
                                block = format!("{} {}", "#".repeat(l as usize), block);
                            }
                            let mut block = Block::from(block);
                            block.hidden = hidden;
                            if let Some(l) = level.filter(|_| !block.text.is_empty()) {
                                block.marks.push(Mark {
                                    offset: 0,
                                    kind: MarkKind::Heading(l),
                                });
                            }
                            let mut blocks = vec![block];
                            blocks.extend(after);
                            give(&mut holders, out, blocks);
                        }
                    }
                    (Ns::W, "tc") => {
                        if let Some(Holder::Table { row, cell, .. }) = holders.last_mut() {
                            row.push(joined(cell, " ").normalised());
                            cell.clear();
                        }
                    }
                    (Ns::W, "tr") => {
                        if let Some(Holder::Table { rows, row, .. }) = holders.last_mut() {
                            rows.push(std::mem::take(row));
                        }
                    }
                    (Ns::W, "tbl") => {
                        if matches!(holders.last(), Some(Holder::Table { .. }))
                            && let Some(Holder::Table { rows, .. }) = holders.pop()
                        {
                            // A top-level table is written as JustSearch writes tables; one nested
                            // in a cell, text box or note becomes plain text in its holder.
                            let block = if holders.is_empty() {
                                render_table(&rows, ctx.headers)
                            } else {
                                joined(
                                    &rows.iter().map(|r| joined(r, " ")).collect::<Vec<_>>(),
                                    "\n",
                                )
                            };
                            give(&mut holders, out, vec![block]);
                        }
                    }
                    (Ns::W, "footnote" | "endnote") => {
                        if matches!(holders.last(), Some(Holder::Note { .. }))
                            && let Some(Holder::Note {
                                endnote,
                                id,
                                blocks,
                            }) = holders.pop()
                        {
                            let text = joined(&blocks, " ").trimmed();
                            if !text.is_empty() || !text.anchors.is_empty() {
                                if endnote {
                                    &mut ctx.endnotes
                                } else {
                                    &mut ctx.footnotes
                                }
                                .insert(id, text);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if out.truncated {
            break;
        }
    }
    Ok(())
}

/// Whether the element is a property of a run: a child of `w:rPr` in a `w:r` or `m:r`.
pub(crate) fn run_property(stack: &[(Ns, String)], empty: bool) -> bool {
    let skip = if empty { 0 } else { 1 };
    let mut up = stack.iter().rev().skip(skip);
    matches!(up.next(), Some((Ns::W, l)) if l == "rPr")
        && matches!(up.next(), Some((Ns::W | Ns::M, l)) if l == "r")
}

/// Text of the scripts whose size Word takes from `w:szCs` or that may be laid out by it:
/// right-to-left, Indic and South-East Asian, and East Asian scripts.
fn complex_or_east_asian(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x08FF
            | 0x0900..=0x109F
            | 0x1780..=0x17FF
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFB1D..=0xFDFF
            | 0xFE30..=0xFE4F
            | 0xFE70..=0xFEFF
            | 0xFF00..=0xFFEF
            | 0x20000..)
}

/// What hides a run's text in Word's default view, from the file alone (the evidence bits);
/// 0 where it is shown or not decided by the file. Run properties resolve from the document
/// defaults through the paragraph style chain and the character style chain to the run's own
/// (17.7.2). Inside a table, whose style may set run properties too, the document defaults
/// decide nothing.
pub(crate) fn run_bits(
    ctx: &Ctx,
    stack: &[(Ns, String)],
    para_style: Option<&str>,
    para_shaded: bool,
    direct: &RunProps,
    text: &str,
) -> u16 {
    let table = inside(stack, "tbl");
    let defaults = if table {
        RunProps::default()
    } else {
        ctx.styles.defaults.clone()
    };
    let (para, para_style_shaded) = ctx
        .styles
        .chain(para_style.or(ctx.styles.default_paragraph.as_deref()));
    let (character, _) = ctx.styles.chain(direct.style.as_deref());
    let all = defaults.under(&para).under(&character).under(direct);
    let mut bits = 0;
    // Vanish is a toggle: set by both a paragraph and a character style, the two cancel
    // (17.7.3); the file then decides nothing here.
    let vanish = match (direct.vanish, para.vanish, character.vanish) {
        // Planted: any vanish along the chain hides, whatever overrides it.
        _ if crate::hidden::plant("docx-vanish-or") => [direct.vanish, para.vanish]
            .into_iter()
            .chain([character.vanish, defaults.vanish])
            .any(|v| v == Some(true)),
        (Some(v), _, _) => v,
        (None, Some(true), Some(true)) => false,
        (None, p, c) => c.or(p).or(defaults.vanish).unwrap_or(false),
    };
    if vanish {
        bits |= VANISH;
    }
    let under_a_point = |size: Option<u32>| size.is_some_and(|s| s < 2);
    if under_a_point(all.sz)
        && (!(all.cs || text.chars().any(complex_or_east_asian))
            || under_a_point(all.sz_cs)
            // Planted: the complex-script size is not consulted.
            || crate::hidden::plant("docx-tiny-ignores-cs"))
    {
        bits |= TINY;
    }
    // White only where nothing around the run may lie under it: shading, highlight, text
    // effects, tables, text boxes and other drawings (and, at the end, a page background).
    let drawn = ["drawing", "pict", "object", "txbxContent"]
        .iter()
        .any(|d| inside(stack, d));
    // Planted: nothing around the run is consulted.
    let surroundings = crate::hidden::plant("docx-white-ignores-surroundings");
    let clear =
        !all.shaded && !all.effects && !para_shaded && !para_style_shaded && !table && !drawn;
    if all.color == Some(Colour::White) && (clear || surroundings) {
        bits |= SAME_COLOUR;
    }
    bits
}

pub(crate) fn parent_is(stack: &[(Ns, String)], empty: bool, local: &str) -> bool {
    // For a Start event the element itself is already on the stack.
    let skip = if empty { 0 } else { 1 };
    stack
        .iter()
        .rev()
        .nth(skip)
        .is_some_and(|(ns, l)| *ns == Ns::W && l == local)
}

pub(crate) fn inside(stack: &[(Ns, String)], local: &str) -> bool {
    stack.iter().any(|(ns, l)| *ns == Ns::W && l == local)
}

/// JustSearch's table text (StructuredDocument.appendTable): with more than one row, the first row
/// is the header and every other non-empty cell becomes "row id, column header = value" (the row
/// id is the row's first cell; the first column gets no row id); a single row is one cell per line.
/// With `unused`, a header cell that no value below repeats (a question whose answer is still
/// empty, a column left blank) is written first, on its own line, so that its words are kept.
fn render_table(rows: &[Vec<Block>], unused: bool) -> Block {
    let mut s = Block::default();
    if rows.len() > 1 {
        let (headers, body) = rows.split_at(1);
        let headers = headers.first().map(Vec::as_slice).unwrap_or(&[]);
        if unused && !crate::hidden::plant("docx-unused-headers-dropped") {
            for (c, header) in headers.iter().enumerate() {
                let repeated = body
                    .iter()
                    .any(|row| row.get(c).is_some_and(|cell| !cell.trimmed().is_empty()));
                if !repeated && !header.trimmed().is_empty() {
                    s.append(&header.trimmed());
                    s.plain("\n");
                }
            }
        }
        for row in body {
            let row_id = row.first().map(Block::trimmed).unwrap_or_default();
            for (c, cell) in row.iter().enumerate() {
                let value = cell.trimmed();
                if value.is_empty() {
                    s.append(&value);
                    continue;
                }
                let header = headers.get(c).map(Block::trimmed).unwrap_or_default();
                if c < headers.len() && !row_id.is_empty() && c > 0 {
                    s.append(&row_id);
                    s.plain(", ");
                }
                if !header.is_empty() {
                    s.append(&header);
                    s.plain(" = ");
                }
                s.append(&value);
                s.plain("\n");
            }
        }
    } else {
        for cell in rows.iter().flatten() {
            s.append(&cell.trimmed());
            if !cell.trim().is_empty() {
                s.plain("\n");
            }
        }
    }
    s
}

/// Characters of the Symbol font (Adobe Symbol encoding), as Word stores them: in the private-use
/// range F020-F0FF or as plain bytes. Other symbol fonts (Wingdings and the like) are pictures and
/// are left out.
pub(crate) fn symbol_char(font: &str, code: u32) -> Option<char> {
    if !font.eq_ignore_ascii_case("Symbol") {
        return None;
    }
    let c = if (0xF020..=0xF0FF).contains(&code) {
        code - 0xF000
    } else {
        code
    };
    let greek_upper = "ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ";
    let greek_lower = "αβχδεφγηιϕκλμνοπθρστυϖωξψζ";
    let ch = match c {
        0x41..=0x5A => greek_upper.chars().nth((c - 0x41) as usize)?,
        0x61..=0x7A => greek_lower.chars().nth((c - 0x61) as usize)?,
        0x20..=0x40 | 0x5B..=0x60 | 0x7B..=0x7E => match c {
            0x22 => '∀',
            0x24 => '∃',
            0x27 => '∋',
            0x2A => '∗',
            0x2D => '−',
            0x40 => '≅',
            0x5C => '∴',
            0x5E => '⊥',
            0x60 => '\u{F8E5}',
            _ => char::from_u32(c)?,
        },
        0xA3 => '≤',
        0xA5 => '∞',
        0xB0 => '°',
        0xB1 => '±',
        0xB3 => '≥',
        0xB4 => '×',
        0xB5 => '∝',
        0xB7 => '•',
        0xB8 => '÷',
        0xB9 => '≠',
        0xBA => '≡',
        0xBB => '≈',
        0xBC => '…',
        0xAE => '→',
        0xAC => '←',
        0xAD => '↑',
        0xAF => '↓',
        0xAB => '↔',
        0xD2 | 0xE2 => '®',
        0xD3 | 0xE3 => '©',
        0xD4 | 0xE4 => '™',
        0xD6 => '√',
        0xD7 => '⋅',
        0xD8 => '¬',
        0xD9 => '∧',
        0xDA => '∨',
        0xE0 => '◊',
        0xA2 => '′',
        0xB2 => '″',
        0xA6 => 'ƒ',
        0xB6 => '∂',
        0xC5 => '⊕',
        0xC6 => '∅',
        0xC7 => '∩',
        0xC8 => '∪',
        0xCE => '∈',
        0xCF => '∉',
        0xE5 => '∑',
        0xF2 => '∫',
        _ => return None,
    };
    Some(ch)
}
