//! Shared bounded ODF XML traversal. Only namespace-qualified ODF structures have meaning.
//! The streaming parser retains a bounded arena so deferred stories can be emitted in citation
//! order without reparsing XML or expanding repeated cells, spaces, or external resources.
mod visibility;

use crate::embedding::{self, EmbeddedReader, Objects, Reading, Route};
use crate::{Document, Error, Limits, html::Warnings, package::Package, readers::Output};
use jsr_record::{Mark, MarkKind};
use quick_xml::{
    NsReader,
    events::Event,
    name::{Namespace, ResolveResult},
};
use std::io::{Cursor, Read, Seek};

const MAX_NODES: usize = 500_000;
const MAX_PAGES: usize = 20_000;
const MAX_DEPTH: usize = 256;
const COLUMNS: u64 = 16_384;
const ROWS: u64 = 1_048_576;
fn err(kind: &'static str, message: impl Into<String>) -> Error {
    Error::Office(kind, message.into())
}
fn prefix(ns: ResolveResult<'_>) -> &'static str {
    match ns {
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:office:1.0")) => {
            "office"
        }
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:text:1.0")) => "text",
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:table:1.0")) => {
            "table"
        }
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0")) => {
            "draw"
        }
        ResolveResult::Bound(Namespace(
            "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0",
        )) => "presentation",
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:style:1.0")) => {
            "style"
        }
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:meta:1.0")) => "meta",
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:config:1.0")) => {
            "config"
        }
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:manifest:1.0")) => {
            "manifest"
        }
        ResolveResult::Bound(Namespace("http://www.w3.org/1999/xlink")) => "xlink",
        ResolveResult::Bound(Namespace("urn:oasis:names:tc:opendocument:xmlns:chart:1.0")) => {
            "chart"
        }
        ResolveResult::Bound(Namespace("http://purl.org/dc/elements/1.1/")) => "dc",
        _ => "foreign",
    }
}
#[derive(Default)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<usize>,
}
impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}
#[derive(Default)]
struct Tree {
    nodes: Vec<Node>,
    bound: Option<&'static str>,
    /// Sheet rows read as they closed; their cells are no longer in `nodes`.
    rows: std::collections::HashMap<usize, RowLine>,
}
/// One sheet row as its line, kept instead of its cells. Only a row whose cells hold nothing
/// read later (no note, comment, drawing, object or heading) and whose repeats are valid.
struct RowLine {
    text: String,
    chars: usize,
    cut: bool,
    spans: Vec<Span>,
    column_cut: bool,
}
/// A cell's place in its row line, and whether a closed row or column could hide it.
#[derive(Clone, Copy)]
struct Span {
    column: u64,
    start: usize,
    end: usize,
    closed_row: bool,
    single_column: bool,
}
/// Rows of a large sheet are read as they close, so a sheet is not cut at the node bound.
/// Lines kept this way stop at a few times the character bound; after rows certainly
/// filling the character bound, later rows are not kept at all (the reading is cut there).
struct Stream {
    /// The sheet being read, and whether every row in it so far was read as it closed.
    sheet: usize,
    certain: bool,
    rows: u64,
    counted: usize,
    stored: usize,
    dropping: bool,
}
impl Stream {
    /// Called as any element closes; reads a sheet row whose parents are only row groups.
    fn close(&mut self, tree: &mut Tree, stack: &[usize], l: &Limits) {
        let Some(&id) = stack.last() else {
            return;
        };
        let name = |k: usize| stack.get(k).map(|&i| tree.nodes[i].name.as_str());
        if tree.nodes[id].name != "table:table-row"
            || stack.len() < 5
            || name(1) != Some("office:body")
            || name(2) != Some("office:spreadsheet")
            || name(3) != Some("table:table")
        {
            return;
        }
        if stack[3] != self.sheet {
            self.sheet = stack[3];
            self.certain = true;
            self.rows = 0;
        }
        let parent = stack[stack.len() - 2];
        if !stack[4..stack.len() - 1]
            .iter()
            .all(|&i| ROW_GROUPS.contains(&tree.nodes[i].name.as_str()))
        {
            self.certain = false;
            return;
        }
        if self.dropping {
            // Rows before this one certainly fill the character bound: nothing here is read.
            tree.nodes.truncate(id);
            tree.nodes[parent].children.pop();
            return;
        }
        let row = &tree.nodes[id];
        let valid = |n: &Node, key: &str| n.attr(key).is_none_or(|v| count(v).is_some());
        let readable = tree.rows.len() < ROWS as usize
            && self.stored <= l.max_chars.saturating_mul(4)
            && tree.nodes[id + 1..]
                .iter()
                .all(|n| !STREAM_DENIED.contains(&n.name.as_str()))
            && row.children.iter().all(|&c| {
                let c = &tree.nodes[c];
                !c.name.ends_with("table-cell") || valid(c, "table:number-columns-repeated")
            });
        if !readable {
            self.certain = false;
            return;
        }
        let closed_row = row.attr("table:visibility") == Some("collapse");
        let repeats = row
            .attr("table:number-rows-repeated")
            .and_then(count)
            .unwrap_or(1);
        let (mut warnings, mut bounds) = (Warnings::default(), Vec::new());
        let (line, spans, column_cut) = Render {
            l,
            kind: "ods",
            warnings: &mut warnings,
            bounds: &mut bounds,
            deferred: Deferred::default(),
            objects: None,
        }
        .row_line(tree, id, closed_row, &mut true);
        debug_assert!(line.anchors.is_empty() && line.marks.is_empty());
        let chars = line.chars();
        if self.certain {
            // Mirror the sheet's own row count: a stopped sheet appends no later row.
            let permitted = repeats.min(ROWS.saturating_sub(self.rows));
            self.rows = self.rows.saturating_add(repeats);
            if permitted > 0 {
                self.counted = self.counted.saturating_add(chars);
            }
            if column_cut || self.rows > ROWS {
                self.certain = false;
            }
            if self.counted > l.max_chars {
                self.dropping = true;
            }
        }
        self.stored = self.stored.saturating_add(line.text.len());
        tree.nodes.truncate(id + 1);
        tree.nodes[id].children = Vec::new();
        tree.rows.insert(
            id,
            RowLine {
                text: line.text,
                chars,
                cut: line.cut,
                spans,
                column_cut,
            },
        );
    }
}
const STREAM_DENIED: &[&str] = &[
    "office:annotation",
    "draw:object",
    "draw:object-ole",
    "draw:frame",
    "draw:custom-shape",
    "text:note",
    "text:h",
];
const ROW_GROUPS: &[&str] = &[
    "table:table-row-group",
    "table:table-header-rows",
    "table:table-rows",
];
impl Tree {
    /// Nodes still held, besides one per row read as it closed.
    fn live(&self) -> usize {
        self.nodes.len().saturating_sub(self.rows.len())
    }
    fn child(&self, id: usize, name: &str) -> Option<usize> {
        self.nodes[id]
            .children
            .iter()
            .copied()
            .find(|&i| self.nodes[i].name == name)
    }
    fn master_pages(&self) -> impl Iterator<Item = usize> + '_ {
        let mut stack = vec![0];
        std::iter::from_fn(move || {
            while let Some(i) = stack.pop() {
                if matches!(
                    self.nodes[i].name.as_str(),
                    "draw:object" | "draw:object-ole"
                ) {
                    continue;
                }
                stack.extend(self.nodes[i].children.iter().rev().copied());
                if self.nodes[i].name == "style:master-page" {
                    return Some(i);
                }
            }
            None
        })
    }
    fn subtree(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        let mut stack = vec![id];
        std::iter::from_fn(move || {
            let i = stack.pop()?;
            stack.extend(self.nodes[i].children.iter().rev().copied());
            Some(i)
        })
    }
    fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = usize> + 'a {
        self.nodes
            .iter()
            .enumerate()
            .filter(move |(_, n)| n.name == name)
            .map(|(i, _)| i)
    }
}
fn parse(xml: &str, l: &Limits, roots: &[&str]) -> Result<Tree, Error> {
    parse_with(xml, l, roots, false)
}
fn parse_with(xml: &str, l: &Limits, roots: &[&str], stream: bool) -> Result<Tree, Error> {
    let mut reader = NsReader::from_str(xml);
    let mut clock = crate::xml::Clock::new(l);
    let mut tree = Tree::default();
    let mut stack: Vec<usize> = Vec::new();
    let mut closed = false;
    let mut rows = stream.then_some(Stream {
        sheet: usize::MAX,
        certain: true,
        rows: 0,
        counted: 0,
        stored: 0,
        dropping: false,
    });
    loop {
        clock.tick()?;
        let event = reader.read_event().map_err(crate::xml::xml_err)?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                if closed {
                    return Err(Error::Xml("trailing XML content".into()));
                }
                if stack.len() >= l.max_depth.min(MAX_DEPTH) {
                    tree.bound = Some("xml depth");
                    break;
                }
                if tree.live() >= MAX_NODES {
                    tree.bound = Some("xml nodes");
                    break;
                }
                let (ns, local) = reader.resolver().resolve_element(e.name());
                let name = format!("{}:{}", prefix(ns), local.as_ref());
                if stack.is_empty() && !roots.contains(&name.as_str()) {
                    return Err(Error::Xml(format!("wrong root {name}")));
                }
                let mut attrs = Vec::new();
                for a in e.attributes() {
                    let a = a.map_err(|e| Error::Xml(e.to_string()))?;
                    let (ns, local) = reader.resolver().resolve_attribute(a.key);
                    let ns = prefix(ns);
                    if ns != "foreign" {
                        attrs.push((
                            format!("{ns}:{}", local.as_ref()),
                            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .map_err(crate::xml::xml_err)?
                                .into_owned(),
                        ));
                    }
                }
                let id = tree.nodes.len();
                tree.nodes.push(Node {
                    name,
                    attrs,
                    ..Node::default()
                });
                if let Some(&parent) = stack.last() {
                    tree.nodes
                        .get_mut(parent)
                        .ok_or_else(|| Error::Xml("XML parent".into()))?
                        .children
                        .push(id);
                }
                if empty {
                    if stack.is_empty() {
                        closed = true;
                    }
                    if let Some(s) = &mut rows {
                        stack.push(id);
                        s.close(&mut tree, &stack, l);
                        stack.pop();
                    }
                } else {
                    stack.push(id);
                }
            }
            Event::End(_) => {
                if let Some(s) = &mut rows {
                    s.close(&mut tree, &stack, l);
                }
                stack.pop();
                if stack.is_empty() {
                    closed = true;
                }
            }
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {
                let mut text = String::new();
                match event {
                    Event::Text(t) => text.push_str(&t.xml10_content()),
                    Event::CData(t) => text.push_str(&t.xml10_content()),
                    Event::GeneralRef(r) => crate::xml::push_ref(&mut text, &r),
                    _ => {}
                }
                if let Some(&parent) = stack.last() {
                    if tree.live() >= MAX_NODES {
                        tree.bound = Some("xml nodes");
                        break;
                    }
                    let id = tree.nodes.len();
                    tree.nodes.push(Node {
                        text,
                        ..Node::default()
                    });
                    tree.nodes[parent].children.push(id);
                } else if !text.trim().is_empty() {
                    return Err(Error::Xml("text outside XML root".into()));
                }
            }
            Event::Eof => {
                if !closed || !stack.is_empty() {
                    return Err(Error::Xml("truncated XML".into()));
                }
                break;
            }
            _ => {}
        }
    }
    Ok(tree)
}
/// Admit the simple, positive declarations from an ordinary clear Writer save.
/// Extra manifest structures are not needed to display a cover: abstain.
pub(super) fn simple_cover_manifest(xml: &str, limits: &Limits) -> Result<bool, Error> {
    let tree = parse(xml, limits, &["manifest:manifest"])?;
    if tree.bound.is_some() {
        return Ok(false);
    }
    let Some(root) = tree.nodes.first() else {
        return Ok(false);
    };
    let mut found = [false; 3];
    for &id in &root.children {
        let n = &tree.nodes[id];
        if n.name.is_empty() && n.text.trim().is_empty() {
            continue;
        }
        if n.name != "manifest:file-entry" || !n.children.is_empty() {
            return Ok(false);
        }
        let path = n.attr("manifest:full-path");
        let (i, required) = match path {
            Some("/") => (0, "application/vnd.oasis.opendocument.text"),
            Some("content.xml") => (1, "text/xml"),
            Some("Thumbnails/thumbnail.png") => (2, "image/png"),
            _ => continue,
        };
        if found[i] || n.attr("manifest:media-type") != Some(required) {
            return Ok(false);
        }
        found[i] = true;
    }
    Ok(found == [true; 3])
}

fn bound(kind: &str, what: &str, l: &Limits) -> (String, u64) {
    match what {
        "pages" => (format!("{kind}-pages"), MAX_PAGES as u64),
        "xml nodes" => (format!("{kind}-xml-nodes"), MAX_NODES as u64),
        "xml depth" => (
            format!("{kind}-xml-depth"),
            l.max_depth.min(MAX_DEPTH) as u64,
        ),
        "columns" => ("ods-columns".into(), COLUMNS),
        "rows" => ("ods-rows".into(), ROWS),
        _ => {
            let (name, value) = crate::own_bound(what, l);
            (name.replacen("docx-", &format!("{kind}-"), 1), value)
        }
    }
}
fn mime(value: &str) -> Option<&'static str> {
    match value {
        "application/vnd.oasis.opendocument.text"
        | "application/vnd.oasis.opendocument.text-template" => Some("odt"),
        "application/vnd.oasis.opendocument.spreadsheet"
        | "application/vnd.oasis.opendocument.spreadsheet-template" => Some("ods"),
        "application/vnd.oasis.opendocument.presentation"
        | "application/vnd.oasis.opendocument.presentation-template" => Some("odp"),
        _ => None,
    }
}
fn kind_name(kind: &str) -> &str {
    match kind {
        "odt" => "text",
        "ods" => "spreadsheet",
        "odp" => "presentation",
        _ => kind,
    }
}
fn body_kind(name: &str) -> Option<&'static str> {
    match name {
        "office:text" => Some("odt"),
        "office:spreadsheet" => Some("ods"),
        "office:presentation" => Some("odp"),
        _ => None,
    }
}
fn raw_text(t: &Tree, id: usize, cap: usize) -> String {
    let mut result = String::new();
    let mut left = cap;
    let mut stack = vec![id];
    while let Some(i) = stack.pop() {
        for c in t.nodes[i].text.chars().take(left) {
            result.push(c);
            left -= 1;
        }
        if left == 0 {
            break;
        }
        stack.extend(t.nodes[i].children.iter().rev());
    }
    result
}
fn metadata(t: &Tree) -> (Option<String>, Option<String>) {
    let Some(meta) = t.child(0, "office:meta") else {
        return (None, None);
    };
    let field = |name: &str| t.child(meta, name).map(|id| raw_text(t, id, 512));
    (
        field("dc:title"),
        field("meta:initial-creator").or_else(|| field("dc:creator")),
    )
}
/// Saturating decimal parsing makes even arbitrarily large counts constant-space.
fn count(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = value.bytes().fold(0u64, |n, c| {
        n.saturating_mul(10).saturating_add((c - b'0') as u64)
    });
    (n > 0).then_some(n)
}
struct Inline {
    pending: bool,
    started: bool,
}
impl Inline {
    fn literal(&mut self, out: &mut Output, s: &str) {
        if self.pending {
            out.push(" ");
        }
        self.pending = false;
        out.push(s);
        self.started |= !s.is_empty();
    }
    fn text(&mut self, out: &mut Output, s: &str) {
        for piece in s.split_inclusive([' ', '\t', '\r', '\n']) {
            let core = piece.trim_end_matches([' ', '\t', '\r', '\n']);
            if !core.is_empty() {
                self.literal(out, core);
            }
            if core.len() < piece.len() && self.started {
                self.pending = true;
            }
            if out.cut {
                break;
            }
        }
    }
}
#[derive(Default)]
struct Deferred<'a> {
    notes: Vec<(&'a Tree, usize)>,
    extras: Vec<(&'a Tree, usize)>,
}
struct Render<'a> {
    l: &'a Limits,
    kind: &'static str,
    warnings: &'a mut Warnings,
    bounds: &'a mut Vec<(String, u64)>,
    deferred: Deferred<'a>,
    objects: Option<Vec<(&'a Tree, usize)>>,
}
impl<'a> Render<'a> {
    fn inline(
        &mut self,
        t: &'a Tree,
        id: usize,
        out: &mut Output,
        flow: &mut Inline,
        cell: bool,
        fields: bool,
    ) {
        if out.cut {
            return;
        }
        let n = &t.nodes[id];
        match n.name.as_str() {
            "text:tracked-changes"
            | "text:deletion"
            | "text:ruby-text"
            | "office:change-info"
            | "draw:image" => return,
            "draw:object" | "draw:object-ole" => {
                self.object(t, id, out);
                return;
            }
            "office:annotation" => {
                self.deferred.extras.push((t, id));
                return;
            }
            "text:note" => {
                if let Some(body) = t.child(id, "text:note-body") {
                    self.deferred.notes.push((t, body));
                }
                if let Some(cite) = t.child(id, "text:note-citation") {
                    self.inline(t, cite, out, flow, cell, fields);
                }
                return;
            }
            "draw:frame" | "draw:custom-shape" if self.kind == "ods" => {
                self.deferred.extras.push((t, id));
                return;
            }
            "text:s" => {
                let n = n.attr("text:c").and_then(count).unwrap_or(1);
                #[cfg(feature = "planted")]
                let n = if std::env::var("JSR_PLANT").as_deref()
                    == Ok("shared-odt-only-version-changed")
                {
                    n.saturating_sub(1)
                } else {
                    n
                };
                let permitted = n.min(self.l.max_chars.saturating_add(1) as u64) as usize;
                flow.literal(out, &" ".repeat(permitted));
                return;
            }
            "text:tab" => {
                flow.literal(out, "\t");
                return;
            }
            "text:line-break" => {
                flow.literal(out, if cell { " " } else { "\n" });
                return;
            }
            "text:sheet-name" | "text:page-number" | "text:page-count" | "text:date"
            | "text:time" | "text:file-name"
                if fields =>
            {
                return;
            }
            _ => {}
        }
        flow.text(out, &n.text);
        for &i in &n.children {
            self.inline(t, i, out, flow, cell, fields);
            if out.cut {
                break;
            }
        }
    }
    fn paragraph(&mut self, t: &'a Tree, id: usize, out: &mut Output, cell: bool, fields: bool) {
        if out.cut {
            return;
        }
        let n = &t.nodes[id];
        if n.name == "text:h" {
            let h = n
                .attr("text:outline-level")
                .and_then(count)
                .unwrap_or(1)
                .min(6) as u8;
            out.marks.push(Mark {
                offset: out.text.len(),
                kind: MarkKind::Heading(h),
            });
        }
        self.inline(
            t,
            id,
            out,
            &mut Inline {
                pending: false,
                started: false,
            },
            cell,
            fields,
        );
    }
    fn blocks(&mut self, t: &'a Tree, id: usize, out: &mut Output, cell: bool, fields: bool) {
        if out.cut {
            return;
        }
        let n = &t.nodes[id];
        match n.name.as_str() {
            "text:tracked-changes"
            | "text:deletion"
            | "text:ruby-text"
            | "office:change-info"
            | "draw:image"
            | "table:covered-table-cell" => return,
            "draw:object" | "draw:object-ole" => {
                self.object(t, id, out);
                return;
            }
            "office:annotation" => {
                self.deferred.extras.push((t, id));
                return;
            }
            "draw:frame" | "draw:custom-shape" if self.kind == "ods" && !fields => {
                self.deferred.extras.push((t, id));
                return;
            }
            "text:table-of-content-source"
            | "text:illustration-index-source"
            | "text:table-index-source"
            | "text:alphabetical-index-source"
            | "text:user-index-source"
            | "text:bibliography-source"
            | "text:object-index-source" => return,
            "text:p" | "text:h" => {
                if cell && !out.text.is_empty() {
                    out.push(" ");
                }
                let before = out.text.len();
                self.paragraph(t, id, out, cell, fields);
                if !cell && (out.text.len() > before || out.cut) {
                    out.push("\n");
                }
                return;
            }
            "table:table" => {
                self.table(t, id, out, cell, fields);
                return;
            }
            _ => {}
        }
        for &i in &n.children {
            self.blocks(t, i, out, cell, fields);
            if out.cut {
                break;
            }
        }
    }
    fn object(&mut self, t: &'a Tree, id: usize, out: &mut Output) {
        if let Some(objects) = &mut self.objects {
            out.anchors.push((out.text.len(), objects.len()));
            objects.push((t, id));
        }
    }
    fn table(&mut self, t: &'a Tree, id: usize, out: &mut Output, cell: bool, fields: bool) {
        let n = &t.nodes[id];
        if n.name == "table:table-row" {
            let mut any = false;
            for &i in &n.children {
                if t.nodes[i].name != "table:table-cell" {
                    continue;
                }
                let mut c = Output::new(self.l.max_chars.saturating_add(1));
                for &j in &t.nodes[i].children {
                    self.blocks(t, j, &mut c, true, fields);
                }
                if !c.text.is_empty() || c.cut {
                    if any {
                        out.push("\t");
                    }
                    any = true;
                    out.append(&c);
                } else if !c.anchors.is_empty() {
                    out.append(&c);
                }
                if out.cut {
                    break;
                }
            }
            if any && !cell {
                out.push("\n");
            }
            return;
        }
        for &i in &n.children {
            if t.nodes[i].name != "table:table-cell" {
                self.table(t, i, out, cell, fields);
            }
        }
    }
    fn notes(&mut self, out: &mut Output) {
        for (t, id) in std::mem::take(&mut self.deferred.notes) {
            self.blocks(t, id, out, false, false);
            if out.cut {
                break;
            }
        }
    }
    fn extras(&mut self, out: &mut Output) {
        // Rendering a drawing can discover another deferred annotation or drawing. Drain the
        // same bounded arena-backed queue so it stays with its sheet/page and is read once.
        let mut at = 0;
        while let Some(&(t, id)) = self.deferred.extras.get(at) {
            at += 1;
            for &i in &t.nodes[id].children {
                self.blocks(t, i, out, false, false);
            }
            if out.cut {
                break;
            }
        }
        self.deferred.extras.clear();
    }
    fn repeat(&mut self, n: &Node, axis: &str, known: &mut bool) -> u64 {
        let key = if axis == "columns" {
            "table:number-columns-repeated"
        } else {
            "table:number-rows-repeated"
        };
        let Some(value) = n.attr(key) else {
            return 1;
        };
        count(value).unwrap_or_else(|| {
            *known = false;
            self.warnings.add(
                "repeat",
                format!("invalid {axis} repetition {value}; using 1"),
            );
            1
        })
    }
    /// The line of one sheet row and its cells' places in it, and whether its columns ran out.
    fn row_line(
        &mut self,
        t: &'a Tree,
        id: usize,
        closed_row: bool,
        known_cell: &mut bool,
    ) -> (Output, Vec<Span>, bool) {
        let n = &t.nodes[id];
        let mut line = Output::new(self.l.max_chars.saturating_add(1));
        let mut columns = 0u64;
        let mut spans = Vec::new();
        let mut column_cut = false;
        for &j in &n.children {
            let c = &t.nodes[j];
            if c.name != "table:table-cell" && c.name != "table:covered-table-cell" {
                continue;
            }
            let first_col = columns + 1;
            let repeats = self.repeat(c, "columns", known_cell);
            let permitted = repeats.min(COLUMNS.saturating_sub(columns));
            columns = columns.saturating_add(repeats);
            if columns > COLUMNS {
                column_cut = true;
            }
            if c.name == "table:table-cell" && permitted > 0 {
                let mut value = Output::new(self.l.max_chars.saturating_add(1));
                for &k in &c.children {
                    self.blocks(t, k, &mut value, true, false);
                }
                let has_paragraph = c
                    .children
                    .iter()
                    .any(|&k| matches!(t.nodes[k].name.as_str(), "text:p" | "text:h"));
                if !has_paragraph && value.text.is_empty() {
                    value.push(&cell_value(c));
                }
                if !value.text.is_empty() || value.cut {
                    for j in 0..permitted {
                        if !line.text.is_empty() {
                            line.push("\t");
                        }
                        let start = line.text.len();
                        line.append(&value);
                        if *known_cell {
                            spans.push(Span {
                                column: first_col + j,
                                start,
                                end: line.text.len(),
                                closed_row: closed_row
                                    && visibility::single(c, "table:number-rows-spanned"),
                                single_column: visibility::single(
                                    c,
                                    "table:number-columns-spanned",
                                ),
                            });
                        }
                        value.anchors.clear();
                        if line.cut {
                            break;
                        }
                    }
                } else if !value.anchors.is_empty() {
                    line.append(&value);
                }
            }
            if column_cut || line.cut {
                break;
            }
        }
        (line, spans, column_cut)
    }
    fn sheet(&mut self, t: &'a Tree, id: usize, hidden_sheet: bool, out: &mut Output) {
        use crate::hidden::{HIDDEN_COLUMN, HIDDEN_ROW, HIDDEN_SHEET};
        let sheet = &t.nodes[id];
        let collapsed = if hidden_sheet {
            Vec::new()
        } else {
            visibility::columns(t, sheet)
        };
        let start = out.text.len();
        out.line(sheet.attr("table:name").unwrap_or(""), true);
        let name = (start, out.text.len().saturating_sub(1));
        let mut stack: Vec<_> = sheet.children.iter().rev().copied().collect();
        let mut rows = 0u64;
        let mut known_row = true;
        let mut stopped = false;
        while let Some(i) = stack.pop() {
            let n = &t.nodes[i];
            if n.name == "table:table-row" {
                if stopped || out.cut {
                    continue;
                }
                let first_row = rows + 1;
                let closed_row = n.attr("table:visibility") == Some("collapse");
                let repeats = self.repeat(n, "rows", &mut known_row);
                let permitted_rows = repeats.min(ROWS.saturating_sub(rows));
                rows = rows.saturating_add(repeats);
                let (mut line, spans, column_cut) = match t.rows.get(&i) {
                    Some(r) => (
                        Output::restore(
                            self.l.max_chars.saturating_add(1),
                            r.text.clone(),
                            r.chars,
                            r.cut,
                        ),
                        if known_row && !crate::hidden::plant("ods-row-line-unknown") {
                            r.spans.clone()
                        } else {
                            Vec::new()
                        },
                        r.column_cut,
                    ),
                    None => {
                        let mut known_cell = known_row;
                        self.row_line(t, i, closed_row, &mut known_cell)
                    }
                };
                let spans: Vec<_> = spans
                    .into_iter()
                    .map(|s| {
                        let mut why = 0;
                        if !hidden_sheet {
                            if s.closed_row {
                                why |= HIDDEN_ROW;
                            }
                            if s.single_column && visibility::collapsed_at(&collapsed, s.column) {
                                why |= HIDDEN_COLUMN;
                            }
                        }
                        (s.column, s.start, s.end, why)
                    })
                    .collect();
                if !line.text.is_empty() || line.cut {
                    line.push("\n");
                    for r in 0..permitted_rows {
                        let at = out.text.len();
                        out.append(&line);
                        for &(column, start, end, why) in &spans {
                            out.cell(name, first_row + r, column, at + start, at + end);
                            if why != 0 && start < end {
                                visibility::add(
                                    &mut out.hidden,
                                    at + start.saturating_sub(1),
                                    (at + end).min(out.text.len()),
                                    why,
                                );
                            }
                        }
                        line.anchors.clear();
                        if out.cut {
                            break;
                        }
                    }
                } else if !line.anchors.is_empty() && permitted_rows > 0 {
                    out.append(&line);
                }
                if column_cut {
                    self.bounds.push(bound("ods", "columns", self.l));
                    stopped = true;
                }
                if rows > ROWS {
                    self.bounds.push(bound("ods", "rows", self.l));
                    stopped = true;
                }
            } else if matches!(
                n.name.as_str(),
                "office:annotation" | "draw:frame" | "draw:custom-shape"
            ) {
                self.deferred.extras.push((t, i));
            } else if n.name != "table:table" {
                stack.extend(n.children.iter().rev().copied());
            }
        }
        self.extras(out);
        self.notes(out);
        if hidden_sheet && out.text.len() > start {
            visibility::add(&mut out.hidden, start, out.text.len(), HIDDEN_SHEET);
        }
    }
    fn presentation(&mut self, t: &'a Tree, body: usize, out: &mut Output) {
        let mut page = 0;
        for &id in &t.nodes[body].children {
            if t.nodes[id].name != "draw:page" {
                continue;
            }
            if out.cut {
                break;
            }
            if page == MAX_PAGES {
                self.bounds.push(bound("odp", "pages", self.l));
                break;
            }
            page += 1;
            out.page(page);
            for &i in &t.nodes[id].children {
                if t.nodes[i].name == "presentation:notes" {
                    continue;
                }
                self.shape(t, i, out);
            }
            for &i in &t.nodes[id].children {
                if t.nodes[i].name == "presentation:notes" {
                    for &j in &t.nodes[i].children {
                        if t.nodes[j].name.starts_with("draw:")
                            && t.nodes[j].attr("presentation:class") == Some("notes")
                        {
                            self.blocks(t, j, out, false, true);
                        }
                    }
                }
            }
            self.notes(out);
            self.extras(out);
        }
    }
    fn shape(&mut self, t: &'a Tree, id: usize, out: &mut Output) {
        if out.cut {
            return;
        }
        if t.nodes[id].name.starts_with("draw:")
            && t.nodes[id].attr("presentation:class") == Some("title")
        {
            out.marks.push(Mark {
                offset: out.text.len(),
                kind: MarkKind::Heading(1),
            });
        }
        if t.nodes[id].name == "draw:g" {
            for &i in &t.nodes[id].children {
                self.shape(t, i, out);
            }
        } else {
            self.blocks(t, id, out, false, false);
        }
    }
}
fn cell_value(n: &Node) -> String {
    match n.attr("office:value-type").unwrap_or("") {
        "float" | "percentage" | "currency" => n
            .attr("office:value")
            .and_then(|v| v.parse().ok())
            .map(crate::format::general)
            .unwrap_or_default(),
        "date" => n.attr("office:date-value").unwrap_or("").into(),
        "time" => n.attr("office:time-value").unwrap_or("").into(),
        "boolean" => match n.attr("office:boolean-value") {
            Some("true" | "1") => "TRUE".into(),
            Some("false" | "0") => "FALSE".into(),
            _ => String::new(),
        },
        "string" => n.attr("office:string-value").unwrap_or("").into(),
        _ => String::new(),
    }
}
fn optional<R: Read + Seek>(
    pkg: &mut Package<R>,
    name: &str,
    root: &str,
    l: &Limits,
    w: &mut Warnings,
    bounds: &mut Vec<(String, u64)>,
    kind: &'static str,
) -> Result<Option<Tree>, Error> {
    let result = pkg
        .part(name)
        .and_then(|v| v.map(|v| parse(&v, l, &[root])).transpose());
    match result {
        Ok(Some(t)) if t.bound.is_some() => {
            if let Some(b) = t.bound {
                bounds.push(bound(kind, b, l));
                w.add("optional", format!("{name}: {b} bound reached"));
            }
            Ok(None)
        }
        Ok(t) => Ok(t),
        Err(Error::TooLarge(b)) => {
            bounds.push(bound(kind, b, l));
            w.add("optional", format!("{name}: {b} bound reached"));
            Ok(None)
        }
        Err(Error::TimeLimit) => Err(Error::TimeLimit),
        Err(e) => {
            w.add("optional", format!("{name}: {e}; skipped"));
            Ok(None)
        }
    }
}
struct Subdocuments {
    package: Option<Package<Cursor<Vec<u8>>>>,
    seen: std::collections::HashSet<String>,
    encrypted: std::collections::HashSet<String>,
    /// A spreadsheet read on its own (see `read`).
    top: bool,
}

impl Subdocuments {
    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        content: &Tree,
        styles: Option<&Tree>,
        document: usize,
        body: usize,
        directory: &str,
        kind: &'static str,
        l: &Limits,
        access: Option<EmbeddedReader<'_>>,
        out: &mut Output,
        warnings: &mut Warnings,
        bounds: &mut Vec<(String, u64)>,
    ) -> Result<(), Error> {
        let mut r = Render {
            l,
            // A flat document holds its styles itself, as for the master pages below.
            kind,
            warnings,
            bounds,
            deferred: Deferred::default(),
            objects: access.map(|_| Vec::new()),
        };
        let masters = styles.unwrap_or(content);
        if kind == "odt" {
            for i in masters.master_pages() {
                for &j in &masters.nodes[i].children {
                    if masters.nodes[j].name.starts_with("style:header") {
                        r.blocks(masters, j, out, false, false);
                    }
                }
            }
            r.blocks(content, body, out, false, false);
            for i in masters.master_pages() {
                for &j in &masters.nodes[i].children {
                    if masters.nodes[j].name.starts_with("style:footer") {
                        r.blocks(masters, j, out, false, false);
                    }
                }
            }
            r.notes(out);
            r.extras(out);
        } else if kind == "ods" {
            let sheets = content.nodes[body]
                .children
                .iter()
                .copied()
                .filter(|&i| content.nodes[i].name == "table:table");
            let unique = crate::readers::unique_sheets(
                sheets
                    .clone()
                    .map(|i| content.nodes[i].attr("table:name").unwrap_or("")),
            );
            let ids: Vec<_> = sheets.collect();
            let hidden = if unique {
                visibility::sheets(content, document, styles, &ids)
            } else {
                Vec::new()
            };
            for (j, i) in ids.into_iter().enumerate() {
                r.sheet(content, i, hidden.get(j) == Some(&true), out);
            }
            if !unique {
                out.locations.clear();
            }
            for side in ["style:header", "style:footer"] {
                for i in masters.master_pages() {
                    for &j in &masters.nodes[i].children {
                        if !masters.nodes[j].name.starts_with(side) {
                            continue;
                        }
                        if !self.top {
                            r.blocks(masters, j, out, false, true);
                            continue;
                        }
                        let mut part = Output::new(out.remaining().saturating_add(1));
                        r.blocks(masters, j, &mut part, false, true);
                        // A field's label alone says nothing a person searches for.
                        let field = masters.subtree(j).any(|k| {
                            matches!(
                                masters.nodes[k].name.as_str(),
                                "text:sheet-name"
                                    | "text:page-number"
                                    | "text:page-count"
                                    | "text:date"
                                    | "text:time"
                                    | "text:file-name"
                            )
                        });
                        if !(field
                            && crate::xlsx::only_field_labels(&part.text)
                            && !crate::hidden::plant("ods-page-footer-kept"))
                        {
                            out.append(&part);
                        }
                    }
                }
            }
        } else if kind == "chart" {
            let mut todo = vec![body];
            while let Some(i) = todo.pop() {
                let n = &content.nodes[i];
                match n.name.as_str() {
                    "chart:title" | "chart:subtitle" | "table:table" => {
                        r.blocks(content, i, out, false, false);
                    }
                    "office:chart" | "chart:chart" | "chart:plot-area" | "chart:axis" => {
                        todo.extend(n.children.iter().rev().copied());
                    }
                    _ => {}
                }
            }
        } else {
            r.presentation(content, body, out);
        }
        let Some(objects) = r.objects else {
            return Ok(());
        };
        if out.anchors.is_empty() {
            return Ok(());
        }
        let mut embeds = Objects::new(access);
        let prior_cut = out.cut;
        let text = std::mem::take(&mut out.text);
        let marks = std::mem::take(&mut out.marks);
        *out = embedding::splice_logged(
            &text,
            marks,
            std::mem::take(&mut out.anchors),
            l,
            |item, out| {
                let (tree, id) = objects[item];
                let node = &tree.nodes[id];
                if let Some(href) = node.attr("xlink:href") {
                    let Some(target) = internal_target(directory, href) else {
                        return Ok(());
                    };
                    // In flat ODF, a reference can only name an external file.
                    let Some(pkg) = &self.package else {
                        return Ok(());
                    };
                    let ole = node.name == "draw:object-ole";
                    let part = if ole || pkg.has(&target) {
                        target
                    } else if target.is_empty() {
                        "content.xml".into()
                    } else {
                        format!("{target}/content.xml")
                    };
                    if !pkg.has(&part) || !self.seen.insert(part.clone()) {
                        return Ok(());
                    }
                    embeds.read(part.clone(), out, |a, room| {
                        self.read_part(&part, ole, l, a, room)
                    })?;
                } else if self.package.is_none()
                    && let Some(child) = tree.child(id, "office:document")
                {
                    let key = format!("inline:{:p}:{child}", tree);
                    embeds.read(key, out, |a, room| {
                        self.body(tree, child, directory, l, a, room)
                    })?;
                }
                Ok(())
            },
            &mut Vec::new(),
        )?;
        out.cut |= prior_cut;
        let mut notes = Vec::new();
        embeds.finish(&mut notes, bounds);
        for note in notes {
            warnings.add("embedded object", note);
        }
        let _ = document;
        Ok(())
    }

    fn read_part(
        &mut self,
        part: &str,
        ole: bool,
        l: &Limits,
        a: EmbeddedReader<'_>,
        room: usize,
    ) -> Result<Reading, Error> {
        if self.encrypted.contains(part) {
            return Ok(Reading::Warning("encrypted OpenDocument object".into()));
        }
        let Some(pkg) = &mut self.package else {
            return Ok(Reading::Ignored);
        };
        let Some(bytes) = pkg.object_bytes(part, a)? else {
            return Ok(Reading::Ignored);
        };
        if ole {
            return a.reader.bytes(&bytes, Route::Compound, a.level, room);
        }
        let directory = part.rsplit_once('/').map_or("", |(d, _)| d);
        let xml = crate::package::decode_text(bytes);
        let tree = parse(&xml, l, &["office:document", "office:document-content"])?;
        self.body(&tree, 0, directory, l, a, room)
    }

    fn body(
        &mut self,
        tree: &Tree,
        document: usize,
        directory: &str,
        l: &Limits,
        access: EmbeddedReader<'_>,
        room: usize,
    ) -> Result<Reading, Error> {
        let Some(body) = tree.child(document, "office:body").and_then(|b| {
            tree.nodes[b].children.iter().copied().find(|&i| {
                body_kind(&tree.nodes[i].name).is_some() || tree.nodes[i].name == "office:chart"
            })
        }) else {
            return Ok(Reading::Warning(
                "unsupported OpenDocument object body".into(),
            ));
        };
        let kind = body_kind(&tree.nodes[body].name).unwrap_or("chart");
        let l = Limits {
            max_chars: room,
            ..l.clone()
        };
        let mut out = Output::new(room);
        let mut warnings = Warnings::default();
        let mut bounds = Vec::new();
        if let Some(what) = tree.bound {
            bounds.push(bound(kind, what, &l));
        }
        if let Some(title) = tree
            .child(document, "office:meta")
            .and_then(|meta| tree.child(meta, "dc:title"))
        {
            out.line(&raw_text(tree, title, room), false);
        }
        self.render(
            tree,
            None,
            document,
            body,
            directory,
            kind,
            &l,
            Some(access),
            &mut out,
            &mut warnings,
            &mut bounds,
        )?;
        let (text, marks, chars_cut) = out.finish();
        Ok(Reading::text(Document {
            text,
            marks,
            chars_cut,
            bounds,
            warnings: warnings.finish(),
            ..Document::default()
        }))
    }
}

fn internal_target(directory: &str, href: &str) -> Option<String> {
    let href = crate::package::percent_decode(href);
    if href.starts_with('/') || href.contains([':', '\\', '#', '?', '\0']) {
        return None;
    }
    let mut parts: Vec<_> = directory.split('/').filter(|s| !s.is_empty()).collect();
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

pub(crate) fn read<R: Read + Seek>(
    input: R,
    l: &Limits,
    kind: &'static str,
    access: Option<EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    // A spreadsheet read on its own reads its rows as they close and leaves out a footer
    // that only numbers pages. An embedded one reads as before, so no container changes.
    let top = kind == "ods" && access.as_ref().is_some_and(|a| a.top);
    read_as(input, l, kind, access, top)
}
fn read_as<R: Read + Seek>(
    mut input: R,
    l: &Limits,
    kind: &'static str,
    access: Option<EmbeddedReader<'_>>,
    top: bool,
) -> Result<Document, Error> {
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take(l.max_input_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > l.max_input_bytes {
        return Ok(Document {
            truncated: true,
            bounds: vec![("file-bytes".into(), l.max_input_bytes)],
            ..Document::default()
        });
    }
    let mut out = Output::new(l.max_chars);
    let mut warnings = Warnings::default();
    let mut bounds = Vec::new();
    let (mut title, mut author) = (None, None);
    let result = (|| -> Result<(), Error> {
        let mut declarations = Vec::new();
        let (content, styles, meta);
        let mut embedded_package = None;
        let mut encrypted = std::collections::HashSet::new();
        if bytes.starts_with(b"PK") {
            crate::epub::first_entries(&mut bytes, l, &mut warnings, true).map_err(
                |e| match e {
                    Error::TooLarge(_) | Error::TimeLimit => e,
                    _ => err(kind, format!("zip: {e}")),
                },
            )?;
            let mut pkg = Package::open(Cursor::new(bytes), l)?
                .exact()
                .embedded(access);
            if let Some(m) = pkg.part("mimetype")? {
                declarations.push(m.trim().to_owned());
            }
            if let Some(xml) = pkg.part("META-INF/manifest.xml")? {
                let manifest = parse(&xml, l, &["manifest:manifest"])
                    .map_err(|e| err(kind, format!("META-INF/manifest.xml: {e}")))?;
                if let Some(b) = manifest.bound {
                    return Err(Error::TooLarge(b));
                }
                for i in manifest.named("manifest:file-entry") {
                    let n = &manifest.nodes[i];
                    let name = n.attr("manifest:full-path").unwrap_or("");
                    if name == "/"
                        && let Some(m) = n.attr("manifest:media-type").filter(|m| !m.is_empty())
                    {
                        declarations.push(m.to_owned());
                    }
                    if n.children
                        .iter()
                        .any(|&i| manifest.nodes[i].name == "manifest:encryption-data")
                    {
                        if ["/", "content.xml", "styles.xml", "meta.xml"].contains(&name) {
                            return Err(err(
                                kind,
                                format!("password-protected OpenDocument part {name}"),
                            ));
                        }
                        encrypted.insert(name.to_owned());
                    }
                }
            }
            // Metadata is independent of body expansion. Optional bounds never discard the body.
            meta = optional(
                &mut pkg,
                "meta.xml",
                "office:document-meta",
                l,
                &mut warnings,
                &mut bounds,
                kind,
            )?;
            if let Some(t) = &meta {
                (title, author) = metadata(t);
            }
            if let Some(t) = title.as_deref().filter(|s| !s.trim().is_empty()) {
                out.line(t.trim(), false);
            }
            styles = optional(
                &mut pkg,
                "styles.xml",
                "office:document-styles",
                l,
                &mut warnings,
                &mut bounds,
                kind,
            )?;
            let xml = pkg
                .part("content.xml")?
                .ok_or_else(|| err(kind, "missing content.xml"))?;
            content =
                parse_with(&xml, l, &["office:document-content"], top).map_err(|e| match e {
                    Error::TooLarge(_) | Error::TimeLimit => e,
                    _ => err(kind, format!("content.xml: {e}")),
                })?;
            embedded_package = Some(pkg);
        } else {
            let xml = crate::package::decode_text(bytes);
            content = parse_with(&xml, l, &["office:document"], top).map_err(|e| match e {
                Error::TooLarge(_) | Error::TimeLimit => e,
                _ => err(kind, format!("neither zip nor flat XML: {e}")),
            })?;
            if let Some(m) = content
                .nodes
                .first()
                .and_then(|n| n.attr("office:mimetype"))
            {
                declarations.push(m.to_owned());
            }
            (title, author) = metadata(&content);
            if let Some(t) = title.as_deref().filter(|s| !s.trim().is_empty()) {
                out.line(t.trim(), false);
            }
            styles = None;
            meta = None;
        }
        let _ = meta;
        if let Some(b) = content.bound {
            bounds.push(bound(kind, b, l));
        }
        let body = content.child(0, "office:body");
        let bodies: Vec<_> = body
            .map(|b| {
                content.nodes[b]
                    .children
                    .iter()
                    .copied()
                    .filter(|&i| content.nodes[i].name.starts_with("office:"))
                    .collect()
            })
            .unwrap_or_default();
        let mut decided = None;
        for m in &declarations {
            let k = mime(m)
                .ok_or_else(|| err(kind, format!("declared type {m} disagrees with {kind}")))?;
            if let Some((old, old_type)) = decided
                && old != k
            {
                return Err(err(kind, format!("disagreeing types {old_type} and {m}")));
            }
            decided = Some((k, m.as_str()));
        }
        let mut actual = decided.map(|(k, _)| k);
        for &i in &bodies {
            let name = &content.nodes[i].name;
            let k = body_kind(name).ok_or_else(|| err(kind, format!("body holds {name}")))?;
            if let Some(a) = actual
                && a != k
            {
                return Err(err(
                    kind,
                    format!("disagreeing types {} and {name}", kind_name(a)),
                ));
            }
            actual = Some(k);
        }
        if let Some(a) = actual
            && a != kind
        {
            return Err(err(
                kind,
                format!("holds {} ({a}), expected {kind}", kind_name(a)),
            ));
        }
        let Some(&body) = bodies.first() else {
            if content.bound.is_some() {
                return Ok(());
            }
            return Err(err(kind, "content.xml: missing office body kind"));
        };
        let mut package = Subdocuments {
            package: embedded_package,
            seen: Default::default(),
            encrypted,
            top,
        };
        package.render(
            &content,
            styles.as_ref(),
            0,
            body,
            "",
            kind,
            l,
            access,
            &mut out,
            &mut warnings,
            &mut bounds,
        )?;
        // Do not spend the text/embedding budget on this optional check until
        // all real content has been read. If display state is not established,
        // leave its sheet-level claim out; row/column evidence remains usable.
        if kind == "ods"
            && out
                .hidden
                .iter()
                .any(|h| h.2 == crate::hidden::HIDDEN_SHEET)
        {
            let ordinary = visibility::unselected(&content, 0)
                && !package.encrypted.contains("settings.xml")
                && package.package.as_mut().is_none_or(|pkg| {
                    match pkg.small_part("settings.xml", 256 * 1024) {
                        Ok(None) => true,
                        Ok(Some(bytes)) => parse(
                            &crate::package::decode_text(bytes),
                            l,
                            &["office:document-settings"],
                        )
                        .is_ok_and(|t| visibility::unselected(&t, 0)),
                        Err(_) => false,
                    }
                });
            if !ordinary {
                out.hidden.retain(|h| h.2 != crate::hidden::HIDDEN_SHEET);
            }
        }
        Ok(())
    })();
    match result {
        Err(Error::TooLarge(b)) => {
            bounds.push(bound(kind, b, l));
            warnings.add("bound", format!("reading incomplete: {b} bound reached"));
        }
        Err(e) => return Err(e),
        Ok(()) => {}
    }
    bounds.sort();
    bounds.dedup();
    let locations = std::mem::take(&mut out.locations);
    let hidden = std::mem::take(&mut out.hidden);
    let (text, marks, chars_cut) = out.finish();
    let hidden = crate::hidden::lines(hidden, &text);
    #[cfg(feature = "planted")]
    let text =
        if std::env::var("JSR_PLANT").ok().as_deref() == Some(&format!("{kind}-reading-changed")) {
            format!("{text} changed")
        } else {
            text
        };
    Ok(Document {
        text,
        locations,
        pictured_slides: Vec::new(),
        marks,
        title,
        author,
        truncated: chars_cut || !bounds.is_empty(),
        chars_cut,
        bounds,
        warnings: warnings.finish(),
        embedded: Vec::new(),
        hidden,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/""#;

    fn cell(text: &str) -> String {
        format!("<table:table-cell><text:p>{text}</text:p></table:table-cell>")
    }

    /// A flat spreadsheet with what a sheet row can hold: repeats, closed rows and columns,
    /// spans, covered cells, numbers without text, fields, comments, drawings, headings,
    /// nested tables, a broken repeat and a hidden second sheet.
    fn sample() -> String {
        let mut rows = String::new();
        rows.push_str(&format!(
            "<table:table-header-rows><table:table-row>{}{}{}</table:table-row></table:table-header-rows>",
            cell("Datum"),
            cell("Betrag"),
            cell("Notiz")
        ));
        rows.push_str("<table:table-row-group>");
        for i in 0..40 {
            rows.push_str(&format!(
                "<table:table-row>{}<table:table-cell office:value-type=\"float\" office:value=\"{i}.5\"/>{}</table:table-row>",
                cell(&format!("2018-04-{:02}", i % 28 + 1)),
                cell(&format!("Miete <text:span>Wohnung</text:span><text:s text:c=\"3\"/>{i}<text:tab/>x<text:line-break/>y"))
            ));
        }
        rows.push_str(&format!(
            "<table:table-row table:number-rows-repeated=\"3\">{}{}</table:table-row>",
            cell("Wiederholt"),
            "<table:table-cell table:number-columns-repeated=\"2\"><text:p>zwei</text:p></table:table-cell>"
        ));
        rows.push_str(&format!(
            "<table:table-row table:visibility=\"collapse\">{}{}{}</table:table-row>",
            cell("Zu"),
            cell("geklappt"),
            cell("Zeile")
        ));
        rows.push_str(&format!(
            "<table:table-row><table:table-cell table:number-columns-spanned=\"2\"><text:p>breit</text:p></table:table-cell><table:covered-table-cell><text:p>verdeckt</text:p></table:covered-table-cell>{}</table:table-row>",
            cell("<text:sheet-name>Feld</text:sheet-name> und <text:page-number>1</text:page-number>")
        ));
        rows.push_str(&format!(
            "<table:table-row>{}<table:table-cell><office:annotation><text:p>Anmerkung</text:p></office:annotation><text:p>mit Kommentar</text:p></table:table-cell></table:table-row>",
            cell("Zeile mit")
        ));
        rows.push_str(&format!(
            "<table:table-row>{}<table:table-cell><text:h text:outline-level=\"2\">Kopf</text:h></table:table-cell></table:table-row>",
            cell("Überschrift")
        ));
        rows.push_str(&format!(
            "<table:table-row>{}<table:table-cell><table:table><table:table-row>{}{}</table:table-row></table:table></table:table-cell></table:table-row>",
            cell("innen"),
            cell("A"),
            cell("B")
        ));
        rows.push_str("</table:table-row-group>");
        for i in 0..10 {
            rows.push_str(&format!(
                "<table:table-row>{}{}</table:table-row>",
                cell(&format!("nach Gruppe {i}")),
                cell("<text:note><text:note-citation>1</text:note-citation><text:note-body><text:p>Fußnote</text:p></text:note-body></text:note>")
            ));
        }
        rows.push_str(&format!(
            "<table:table-row><table:table-cell table:number-columns-repeated=\"zwei\"><text:p>kaputt</text:p></table:table-cell>{}</table:table-row>",
            cell("Spalte")
        ));
        rows.push_str(&format!(
            "<table:table-row table:number-rows-repeated=\"-1\">{}</table:table-row>",
            cell("kaputte Zeile")
        ));
        for i in 0..10 {
            rows.push_str(&format!(
                "<table:table-row>{}{}</table:table-row><table:table-row/>",
                cell(&format!("später {i}")),
                cell("<text:a>Verweis</text:a>")
            ));
        }
        let hidden: String = (0..5)
            .map(|i| {
                format!(
                    "<table:table-row>{}</table:table-row>",
                    cell(&format!("geheim {i}"))
                )
            })
            .collect();
        format!(
            "<office:document {NS}><office:meta><dc:title>Kasse</dc:title></office:meta>\
             <office:automatic-styles><style:style style:name=\"ta2\" style:family=\"table\"><style:table-properties table:display=\"false\"/></style:style></office:automatic-styles>\
             <office:master-styles><style:master-page style:name=\"Default\"><style:footer><text:p>Vertraulich</text:p></style:footer></style:master-page></office:master-styles>\
             <office:body><office:spreadsheet>\
             <table:table table:name=\"Kasse\"><table:table-column/><table:table-column table:visibility=\"collapse\"/><table:table-column table:number-columns-repeated=\"3\"/>{rows}\
             <table:shapes><draw:frame><draw:text-box><text:p>Rahmen</text:p></draw:text-box></draw:frame></table:shapes></table:table>\
             <table:table table:name=\"Geheim\" table:style-name=\"ta2\">{hidden}</table:table>\
             </office:spreadsheet></office:body></office:document>"
        )
    }

    /// Rows read as they close give exactly the reading of the whole tree, at every
    /// character bound, so a sheet that was read whole before reads the same.
    #[test]
    fn rows_read_as_they_close_read_exactly_as_the_whole_sheet() {
        let xml = sample();
        let streamed = parse_with(&xml, &Limits::default(), &["office:document"], true).unwrap();
        assert!(streamed.rows.len() > 50, "{}", streamed.rows.len());
        let whole = |l: &Limits, top| read_as(Cursor::new(xml.as_bytes()), l, "ods", None, top);
        let full = whole(&Limits::default(), false).unwrap();
        for needle in [
            "Kasse\nDatum\tBetrag\tNotiz\n",
            "Wiederholt\tzwei\tzwei\n",
            "Zu\tgeklappt\tZeile",
            "breit\tFeld und 1\n",
            "Anmerkung",
            "Kopf",
            "innen\tA\tB",
            "Fußnote",
            "später 9\tVerweis",
            "geheim 4",
            "Rahmen",
            "Vertraulich",
        ] {
            assert!(full.text.contains(needle), "{needle}: {}", full.text);
        }
        assert!(!full.hidden.is_empty() && !full.locations.is_empty() && !full.warnings.is_empty());
        let chars = full.text.chars().count();
        for max_chars in (0..chars + 3).chain([Limits::default().max_chars]) {
            let l = Limits {
                max_chars,
                ..Limits::default()
            };
            let (before, after) = (whole(&l, false).unwrap(), whole(&l, true).unwrap());
            assert_eq!(before, after, "at {max_chars} characters");
        }
    }
}
