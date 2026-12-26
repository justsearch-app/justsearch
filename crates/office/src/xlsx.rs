//! Bounded SpreadsheetML reader; cached values only, with fixed-locale display formats.
use crate::hidden::{HIDDEN_COLUMN, HIDDEN_ROW, HIDDEN_SHEET, NOT_IN_VIEW};
use crate::{
    Document, Error, Limits, format,
    package::Package,
    readers::{self, Output, Xml, load, optional, rels, walk},
    xml::attr,
};
use quick_xml::{
    events::Event,
    name::{Namespace, ResolveResult},
};
use std::{
    collections::{BTreeMap, HashMap},
    io::{Read, Seek},
    sync::Arc,
};
pub const VERSION: &str = "3";
/// Revision of the top-level reading's evidence, which its maker names (`Kind::maker`); the
/// text and the embedded identity stay `VERSION`'s. 1: no `hidden-sheet` claim for the sheet
/// a viewer opens, and none where workbook.xml leaves that sheet unclear.
pub const REVISION: &str = "1";
/// Reader-owned bounds on custom display codes, measured before rendering.
pub const MAX_FORMAT_BYTES: usize = 4096;
pub const MAX_FORMAT_DIGITS: usize = 100;
pub fn read<R: Read + Seek>(input: R, limits: &Limits) -> Result<Document, Error> {
    read_with(input, limits, None)
}
pub fn read_with<R: Read + Seek>(
    input: R,
    limits: &Limits,
    access: Option<crate::embedding::EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    readers::read(input, limits, "xlsx", access)
}
pub fn read_path(path: &std::path::Path, limits: &Limits) -> Result<Document, Error> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > limits.max_input_bytes {
        return Err(Error::TooLarge("input file size"));
    }
    read(std::io::BufReader::new(file), limits)
}

pub(crate) fn workbook<R: Read + Seek>(
    pkg: &mut Package<R>,
    main: &str,
    xml: &str,
    l: &Limits,
    out: &mut Output,
    w: &mut Vec<String>,
    embeds: &mut crate::embedding::Objects<'_>,
) -> Result<(), Error> {
    let links = rels(pkg, main, w)?;
    let mut sheets = Vec::new();
    let mut epoch = false;
    let mut in_sheets = false;
    walk(xml, l, |e| {
        match e {
            Xml::Start("sheets", _) => in_sheets = true,
            Xml::End("sheets") => in_sheets = false,
            Xml::Start("sheet", e) if in_sheets => {
                sheets.push((attr(e, "name").unwrap_or_default(), readers::rel_id(e)))
            }
            Xml::Start("workbookPr", e) => {
                epoch = attr(e, "date1904").is_some_and(|s| s == "1" || s == "true")
            }
            _ => {}
        }
        Ok(())
    })?;
    let mut claims = hidden_sheets(xml, l)?;
    if claims.len() != sheets.len() {
        claims.clear();
    }
    let mut shared = Vec::new();
    let mut styles = Vec::new();
    for rel in &links {
        if rel.kind.ends_with("/sharedStrings") {
            let result = load(pkg, &rel.target).and_then(|xml| shared_strings(&xml, l));
            if let Some(s) = optional(w, &rel.target, result)? {
                shared = s;
            }
        } else if rel.kind.ends_with("/styles") {
            let result = load(pkg, &rel.target).and_then(|xml| style_codes(&xml, l, w));
            if let Some(s) = optional(w, &rel.target, result)? {
                styles = s;
            }
        }
    }
    let mut unique = readers::unique_sheets(sheets.iter().map(|(name, _)| decode(name)));
    for (i, (name, id)) in sheets.into_iter().enumerate() {
        let hidden_sheet = claims.get(i).copied().unwrap_or(false);
        let sheet_start = out.text.len();
        let Some(rel) = links
            .iter()
            .find(|r| r.id == id && r.kind.ends_with("/worksheet"))
        else {
            w.push(format!("sheet {name}: missing worksheet relationship {id}"));
            continue;
        };
        let xml = optional(w, &rel.target, load(pkg, &rel.target))?;
        let Some(xml) = xml else {
            continue;
        };
        let result = sheet(&xml, l, &shared, &styles, w);
        let Some((rows, headers, view)) = optional(w, &rel.target, result)? else {
            continue;
        };
        unique &= !view.ambiguous;
        out.line(&decode(&name), true);
        let sheet = (sheet_start, out.text.len().saturating_sub(1));
        for (&r, row) in &rows {
            crate::xml::past(l.deadline)?;
            if out.cut {
                break;
            }
            let mut line = Output::new(l.max_chars.saturating_add(1));
            // Evidence: each value's start, end and what hides it.
            let mut cells = Vec::new();
            for cell in row.values() {
                if line.cut {
                    break;
                }
                let value = value(
                    cell,
                    &shared,
                    &styles,
                    epoch,
                    w,
                    l.max_chars.saturating_add(1),
                );
                let value = value.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
                if !value.is_empty() {
                    if !line.text.is_empty() {
                        line.push("\t");
                    }
                    let start = line.text.len();
                    line.push(&value);
                    cells.push((
                        start,
                        line.text.len(),
                        view.hides(r, cell),
                        cell.address,
                        cell.col,
                    ));
                }
            }
            let at = out.text.len();
            out.line(&line.text, false);
            // A hidden value goes with the tab before it, or the first with the tab after it.
            for (i, &(start, end, bits, address, column)) in cells.iter().enumerate() {
                if let Some(row) = address {
                    out.cell(sheet, row, column, at + start, at + end);
                }
                if bits == 0 {
                    continue;
                }
                let (start, end) = match (i, cells.get(i + 1)) {
                    (0, Some(next)) => (start, next.0),
                    (0, None) => (start, end),
                    _ => (start - 1, end),
                };
                out.hidden
                    .push((at + start, (at + end).min(out.text.len()), bits));
            }
        }
        let sheet_links = rels(pkg, &rel.target, w)?;
        let mut seen = std::collections::HashSet::new();
        for r in &sheet_links {
            if (r.kind.ends_with("/comments") || r.kind.ends_with("/threadedComment"))
                && seen.insert(r.target.clone())
            {
                let result = load(pkg, &r.target).and_then(|xml| comments(&xml, l));
                if let Some(texts) = optional(w, &r.target, result)? {
                    // Comments show on hover or in a pane, not in the sheet's view.
                    let start = out.text.len();
                    for s in texts {
                        out.line(&s, false);
                    }
                    // Planted: comments count as in view.
                    if !crate::hidden::plant("xlsx-comments-in-view") {
                        out.hidden.push((start, out.text.len(), NOT_IN_VIEW));
                    }
                }
            }
        }
        // Headers and footers show in Page Layout view and print, not in Normal view.
        let start = out.text.len();
        for s in headers {
            out.line(&header(&s), false);
        }
        out.hidden.push((start, out.text.len(), NOT_IN_VIEW));
        for r in &sheet_links {
            if r.kind.ends_with("/drawing") && seen.insert(r.target.clone()) {
                let result = load(pkg, &r.target).and_then(|xml| {
                    readers::drawing_part(pkg, &r.target, &xml, l, false, false, w, &[])
                });
                if let Some(d) = optional(w, &r.target, result)? {
                    out.append(&d);
                }
            }
        }
        if embeds.access.is_some() && xml.contains("oleObject") {
            let mut objects = Vec::new();
            let mut in_objects = false;
            walk(&xml, l, |event| {
                match event {
                    Xml::Start("oleObjects", _) => in_objects = true,
                    Xml::End("oleObjects") => in_objects = false,
                    Xml::Start("oleObject", e) if in_objects => {
                        objects.push(crate::ooxml_objects::Reference {
                            id: readers::rel_id(e),
                            linked: attr(e, "link").is_some(),
                            ..Default::default()
                        });
                    }
                    _ => {}
                }
                Ok(())
            })?;
            for object in objects {
                crate::ooxml_objects::object(pkg, &sheet_links, object, out, l, embeds, None)?;
            }
        }
        if hidden_sheet {
            out.hidden.push((sheet_start, out.text.len(), HIDDEN_SHEET));
        }
    }
    if !unique {
        out.locations.clear();
    }
    Ok(())
}
const SML_NS: [&str; 2] = [
    "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
    "http://purl.oclc.org/ooxml/spreadsheetml/main",
];
/// Evidence: which `<sheets>/<sheet>` entries, by position among all of them, are hidden in the
/// default view. A hidden or very hidden sheet has no tab (18.2.19), but a viewer opens and
/// shows one sheet whatever its state: Calc opens the sheet at the first workbook view's
/// `activeTab` when that is a valid index, and the first sheet when it is absent. None is
/// claimed (an empty list) where that sheet is not known so: an `activeTab` that is not plain
/// digits below the number of sheets, more than one workbook view, or a workbook.xml whose
/// sheets or views could be read otherwise (those elements anywhere but the root's `sheets` and
/// `bookViews` in the SpreadsheetML namespace, so also anywhere inside a markup compatibility
/// alternative; more than one of either; a prefixed `activeTab`). An alternative holding none
/// of them, such as Excel's saved path, changes nothing.
fn hidden_sheets(xml: &str, l: &Limits) -> Result<Vec<bool>, Error> {
    let mut r = quick_xml::NsReader::from_str(xml);
    let mut clock = crate::xml::Clock::new(l);
    let mut depth = 0usize;
    // The root's child being read, where it is a SpreadsheetML `sheets` or `bookViews`.
    let mut top: Option<&str> = None;
    let (mut lists, mut view_lists) = (0, 0);
    let mut hidden = Vec::new();
    let mut views = 0;
    let mut active = None;
    loop {
        clock.tick()?;
        let Ok((ns, event)) = r.read_resolved_event() else {
            return Ok(Vec::new());
        };
        let (e, empty) = match event {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(_) => {
                if depth == 2 {
                    top = None;
                }
                depth = depth.saturating_sub(1);
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        depth += 1;
        let sml = matches!(ns, ResolveResult::Bound(Namespace(n)) if SML_NS.contains(&n));
        let local = e.local_name();
        let name = local.as_ref();
        let attrs: Vec<_> = e.attributes().with_checks(false).flatten().collect();
        if attrs
            .iter()
            .any(|a| a.key.local_name().as_ref() == "activeTab" && a.key.prefix().is_some())
        {
            return Ok(Vec::new());
        }
        let value = |key: &str| {
            attrs.iter().find(|a| a.key.as_ref() == key).map(|a| {
                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map(|v| v.into_owned())
                    .unwrap_or_else(|_| a.value.to_string())
            })
        };
        let placed = match name {
            "sheets" | "bookViews" if sml && depth == 2 => {
                if name == "sheets" {
                    lists += 1;
                } else {
                    view_lists += 1;
                }
                if !empty {
                    top = Some(if name == "sheets" {
                        "sheets"
                    } else {
                        "bookViews"
                    });
                }
                true
            }
            "sheet" if sml && depth == 3 && top == Some("sheets") => {
                hidden.push(matches!(
                    value("state").as_deref(),
                    Some("hidden" | "veryHidden")
                ));
                true
            }
            "workbookView" if sml && depth == 3 && top == Some("bookViews") => {
                views += 1;
                active = value("activeTab");
                true
            }
            "sheets" | "sheet" | "bookViews" | "workbookView" => false,
            _ => true,
        };
        if !placed || lists > 1 || view_lists > 1 || views > 1 {
            return Ok(Vec::new());
        }
        if depth > l.max_depth {
            return Err(Error::TooLarge("xml depth"));
        }
        if empty {
            depth -= 1;
        }
    }
    let opened = match active {
        None => 0,
        Some(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => {
            match s.parse::<usize>() {
                Ok(n) if n < hidden.len() => n,
                _ => return Ok(Vec::new()),
            }
        }
        Some(_) => return Ok(Vec::new()),
    };
    // Planted: the sheet at activeTab is taken for the first.
    let opened = if crate::hidden::plant("xlsx-sheet-ignores-active") {
        0
    } else {
        opened
    };
    if let Some(h) = hidden.get_mut(opened) {
        *h = false;
    }
    Ok(hidden)
}
/// What of a sheet's grid its view leaves out (evidence): hidden rows and columns.
#[derive(Default)]
struct View {
    ambiguous: bool,
    rows: std::collections::HashSet<u64>,
    columns: Vec<(u64, u64)>,
    merges: Vec<(u64, u64, u64, u64)>,
}
impl View {
    fn column_hidden(&self, c: u64) -> bool {
        self.columns.iter().any(|(a, b)| *a <= c && c <= *b)
    }
    /// What hides a cell's value; a merged cell's value hides only where its whole area does.
    fn hides(&self, r: u64, cell: &Cell) -> u16 {
        let c = cell.col;
        let area = self
            .merges
            .iter()
            .find(|m| m.0 == r && m.2 == c)
            .copied()
            .unwrap_or((r, r, c, c));
        let mut bits = 0;
        if area.1 - area.0 < self.rows.len() as u64
            && (area.0..=area.1).all(|r| self.rows.contains(&r))
        {
            bits |= HIDDEN_ROW;
        }
        if (area.2..=area.3)
            .take(16_385)
            .all(|c| self.column_hidden(c))
        {
            bits |= HIDDEN_COLUMN;
        }
        bits
    }
}
fn shared_strings(xml: &str, l: &Limits) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    let mut value = String::new();
    let mut phonetic = false;
    let mut capture = false;
    walk(xml, l, |e| {
        match e {
            Xml::Start("si", _) => value.clear(),
            Xml::Start("rPh", _) => phonetic = true,
            Xml::End("rPh") => phonetic = false,
            Xml::Start("t", _) => capture = true,
            Xml::End("t") => capture = false,
            Xml::Text(s) if capture && !phonetic => value.push_str(s),
            Xml::End("si") => out.push(decode(&value)),
            _ => {}
        }
        Ok(())
    })?;
    Ok(out)
}
fn style_codes(xml: &str, l: &Limits, w: &mut Vec<String>) -> Result<Vec<Arc<str>>, Error> {
    let mut formats = HashMap::new();
    let mut ids = Vec::new();
    let mut in_xfs = false;
    walk(xml, l, |e| {
        match e {
            Xml::Start("numFmt", e) => {
                if let Some(id) = attr(e, "numFmtId").and_then(|s| s.parse::<u32>().ok()) {
                    let code = attr(e, "formatCode").unwrap_or_default();
                    let bounded = format::limit(&code);
                    #[cfg(feature = "planted")]
                    let bounded = if std::env::var("JSR_PLANT").as_deref()
                        == Ok("xlsx-format-bound-ignored")
                    {
                        None
                    } else {
                        bounded
                    };
                    if let Some(what) = bounded {
                        return Err(Error::TooLarge(what));
                    }
                    formats.insert(id, Arc::<str>::from(code));
                }
            }
            Xml::Start("cellXfs", _) => in_xfs = true,
            Xml::End("cellXfs") => in_xfs = false,
            Xml::Start("xf", e) if in_xfs => ids.push(
                attr(e, "numFmtId")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0),
            ),
            _ => {}
        }
        Ok(())
    })?;
    Ok(ids
        .into_iter()
        .map(|id| {
            formats.get(&id).cloned().unwrap_or_else(|| {
                if id >= 164 {
                    w.push(format!(
                        "styles: invalid number format reference {id}; using General"
                    ));
                }
                format::builtin(id).into()
            })
        })
        .collect())
}
#[derive(Default)]
struct Cell {
    address: Option<u64>,
    kind: String,
    style: Option<String>,
    value: String,
    inline: String,
    col: u64,
    formula: bool,
    cache: bool,
}
type Rows = BTreeMap<u64, BTreeMap<u64, Cell>>;
fn sheet(
    xml: &str,
    l: &Limits,
    shared: &[String],
    styles: &[Arc<str>],
    w: &mut Vec<String>,
) -> Result<(Rows, Vec<String>, View), Error> {
    readers::root(
        xml,
        "worksheet",
        "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
        l,
    )?;
    let mut rows = Rows::new();
    let mut row = 0u64;
    let mut declared_row = None;
    let mut previous = (0, 0);
    let mut col = 0u64;
    let mut cell = None;
    let mut capture = "";
    let mut phonetic = false;
    let mut header_name = String::new();
    let mut headers = Vec::new();
    let mut header_value = String::new();
    let mut in_data = false;
    let mut merges = Vec::new();
    let mut view = View::default();
    let set = |e: &quick_xml::events::BytesStart<'_>, k: &str| {
        matches!(attr(e, k).as_deref(), Some("1" | "true"))
    };
    // Planted: a height or width of 0 hides nothing.
    let sized = !crate::hidden::plant("xlsx-zero-size-ignored");
    let zero = |e: &quick_xml::events::BytesStart<'_>, k: &str| {
        attr(e, k).and_then(|v| v.trim().parse::<f64>().ok()) == Some(0.0)
    };
    walk(xml, l, |e| {
        match e {
            // Hidden rows and columns: hidden, or a custom height or width of exactly 0.
            Xml::Start("col", e) => {
                if set(e, "hidden") || set(e, "customWidth") && zero(e, "width") && sized {
                    let n = |k| attr(e, k).and_then(|v| v.parse::<u64>().ok());
                    if let (Some(a), Some(b)) = (n("min"), n("max")) {
                        view.columns.push((a, b));
                    }
                }
            }
            Xml::Start("mergeCell", e) => {
                if let Some(reference) = attr(e, "ref")
                    && let Some((first, last)) = reference.split_once(':')
                {
                    let row_number = |s: &str| {
                        s.trim_start_matches(|c: char| c.is_ascii_alphabetic())
                            .parse::<u64>()
                            .ok()
                    };
                    if let (Some(top), Some(bottom)) = (row_number(first), row_number(last)) {
                        merges.push((top, bottom, column(first), column(last)));
                    }
                }
            }
            Xml::Start("sheetData", _) => in_data = true,
            Xml::End("sheetData") => in_data = false,
            Xml::Start("row", e) if in_data => {
                let number = attr(e, "r");
                let parsed = number.as_ref().and_then(|s| s.parse::<u64>().ok());
                declared_row = number.map(|_| parsed.unwrap_or(0));
                row = parsed.unwrap_or(row.saturating_add(1));
                col = 0;
                if set(e, "hidden") || set(e, "customHeight") && zero(e, "ht") && sized {
                    view.rows.insert(row);
                }
            }
            Xml::Start("c", e) if in_data => {
                let reference = attr(e, "r");
                let explicit = reference.as_deref().map(column).filter(|v| *v > 0);
                let c = explicit.unwrap_or(col.saturating_add(1));
                col = c;
                // Preserve fallback ordering in the text, but a missing or
                // contradictory cell reference cannot support a native jump.
                let address = reference
                    .as_deref()
                    .filter(|_| explicit.is_some())
                    .and_then(|s| {
                        let digits = s.trim_start_matches(|c: char| c.is_ascii_alphabetic());
                        if !digits.bytes().all(|b| b.is_ascii_digit()) {
                            return None;
                        }
                        digits.parse().ok()
                    })
                    .filter(|&n| (1..=1_048_576).contains(&n) && c <= 16_384);
                // Check the declarations before filtering and inserting into
                // Rows, which keeps only the last value at a position.
                if let Some(n) = address {
                    view.ambiguous |= (n, c) <= previous;
                    previous = (n, c);
                }
                let address = address.filter(|&n| declared_row.is_none_or(|r| r == n));
                cell = Some(Cell {
                    address,
                    kind: attr(e, "t").unwrap_or_default(),
                    style: attr(e, "s"),
                    col: c,
                    ..Cell::default()
                });
            }
            Xml::Start("f", _) => {
                if let Some(c) = &mut cell {
                    c.formula = true;
                }
                capture = "f";
            }
            Xml::Start("v", _) => {
                capture = "v";
                if let Some(c) = &mut cell {
                    c.cache = true;
                }
            }
            Xml::Start("t", _) => capture = "t",
            Xml::Start("rPh", _) => phonetic = true,
            Xml::End("rPh") => phonetic = false,
            Xml::End("f" | "v" | "t") => capture = "",
            Xml::Text(s) => {
                if let Some(c) = &mut cell {
                    if capture == "v" {
                        c.value.push_str(s);
                    } else if capture == "t" && !phonetic {
                        c.inline.push_str(s);
                    }
                } else if !header_name.is_empty() {
                    header_value.push_str(s);
                }
            }
            Xml::End("c") => {
                if let Some(mut c) = cell.take() {
                    if let Some(s) = c.style.as_ref()
                        && s.parse::<usize>()
                            .ok()
                            .and_then(|i| styles.get(i))
                            .is_none()
                    {
                        w.push(format!("sheet: invalid style reference {s}; using General"));
                        c.style = None;
                    }
                    if c.kind == "s"
                        && c.value
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| shared.get(i))
                            .is_none()
                    {
                        w.push(format!(
                            "sheet: invalid shared-string reference {}",
                            c.value
                        ));
                        c.value.clear();
                    }
                    if (!c.formula || c.cache) && (!c.value.is_empty() || !c.inline.is_empty()) {
                        rows.entry(row).or_default().insert(c.col, c);
                    }
                }
            }
            Xml::Start(n, _)
                if [
                    "oddHeader",
                    "evenHeader",
                    "firstHeader",
                    "oddFooter",
                    "evenFooter",
                    "firstFooter",
                ]
                .contains(&n) =>
            {
                header_name = n.into();
                header_value.clear();
            }
            Xml::End(n) if n == header_name => {
                headers.push(decode(&header_value));
                header_name.clear();
            }
            _ => {}
        }
        Ok(())
    })?;
    for &(top, bottom, left, right) in &merges {
        if top > bottom || left > right {
            continue;
        }
        for (&r, cells) in rows.range_mut(top..=bottom) {
            crate::xml::past(l.deadline)?;
            cells.retain(|&c, _| c < left || c > right || (r == top && c == left));
        }
    }
    view.merges = merges;
    Ok((rows, headers, view))
}
pub(crate) fn column(s: &str) -> u64 {
    s.bytes()
        .take_while(u8::is_ascii_alphabetic)
        .fold(0u64, |n, c| {
            n.saturating_mul(26)
                .saturating_add((c.to_ascii_uppercase() - b'A' + 1) as u64)
        })
}
fn value(
    c: &Cell,
    shared: &[String],
    styles: &[Arc<str>],
    epoch: bool,
    w: &mut Vec<String>,
    max: usize,
) -> String {
    if c.formula && !c.cache {
        return String::new();
    }
    let code = c
        .style
        .as_ref()
        .map(|s| {
            s.parse::<usize>()
                .ok()
                .and_then(|i| styles.get(i))
                .map(|s| s.as_ref())
                .unwrap_or_else(|| {
                    w.push(format!("sheet: invalid style reference {s}; using General"));
                    "General"
                })
        })
        .unwrap_or("General");
    match c.kind.as_str() {
        "s" => {
            let result = c
                .value
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| shared.get(i));
            match result {
                Some(s) => format::text(s, code, max),
                None => {
                    w.push(format!(
                        "sheet: invalid shared-string reference {}",
                        c.value
                    ));
                    String::new()
                }
            }
        }
        "inlineStr" => format::text(&decode(&c.inline), code, max),
        "str" => format::text(&decode(&c.value), code, max),
        "b" => {
            if c.value.trim() == "1" || c.value.trim() == "true" {
                "TRUE".into()
            } else {
                "FALSE".into()
            }
        }
        "e" => decode(&c.value),
        "d" => format::iso(&c.value, code, epoch),
        _ => c
            .value
            .trim()
            .parse::<f64>()
            .ok()
            .map(|x| format::number(x, code, epoch))
            .unwrap_or_default(),
    }
}
pub(crate) fn decode(s: &str) -> String {
    let mut units = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        if rest.starts_with("_x")
            && rest.as_bytes().get(6) == Some(&b'_')
            && let Some(hex) = rest.get(2..6)
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && let Ok(n) = u16::from_str_radix(hex, 16)
        {
            units.push(n);
            rest = rest.get(7..).unwrap_or("");
            continue;
        }
        if let Some(c) = rest.chars().next() {
            units.extend(c.encode_utf16(&mut [0u16; 2]).iter().copied());
            rest = &rest[c.len_utf8()..];
        } else {
            break;
        }
    }
    char::decode_utf16(units)
        .map(|c| c.unwrap_or('\u{fffd}'))
        .collect()
}
fn comments(xml: &str, l: &Limits) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    let mut capture = false;
    let mut phonetic = false;
    let mut text = String::new();
    walk(xml, l, |e| {
        match e {
            Xml::Start("comment" | "threadedComment", _) => text.clear(),
            Xml::Start("rPh", _) => phonetic = true,
            Xml::End("rPh") => phonetic = false,
            Xml::Start("t" | "text", _) => capture = true,
            Xml::End("t" | "text") => capture = false,
            Xml::Text(s) if capture && !phonetic => text.push_str(s),
            Xml::End("comment" | "threadedComment") => out.push(decode(&text)),
            _ => {}
        }
        Ok(())
    })?;
    Ok(out)
}
/// Words that, beside a page, sheet or file field, only label it ("Page &P of &N").
const FIELD_LABELS: &[&str] = &[
    "page", "pages", "of", "seite", "von", "sheet", "blatt", "tabelle", "página", "pagina", "de",
    "di", "sur", "pag", "pg", "p", "s", "-", "/",
];
/// Whether every word only labels a field: such a header or footer is left out.
pub(crate) fn only_field_labels(s: &str) -> bool {
    s.split_whitespace()
        .all(|w| FIELD_LABELS.contains(&w.to_lowercase().trim_end_matches([':', '.'])))
}
pub(crate) fn header(s: &str) -> String {
    let mut out = String::new();
    let mut field = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => out.push('&'),
            Some('"') => {
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                }
            }
            Some('[') => {
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                }
            }
            Some(c) if c.is_ascii_digit() => {
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    chars.next();
                }
            }
            Some('K') => {
                for _ in 0..6 {
                    chars.next();
                }
            }
            Some('L' | 'C' | 'R') => out.push(' '),
            Some('P' | 'N' | 'A' | 'F' | 'Z' | 'D' | 'T' | 'G') => field = true,
            _ => {}
        }
    }
    // A field's label alone says nothing a person searches for.
    if field
        && crate::format::chosen()
        && only_field_labels(&out)
        && !crate::hidden::plant("sheet-page-footer-kept")
    {
        return String::new();
    }
    out.trim().into()
}
