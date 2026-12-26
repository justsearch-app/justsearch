//! Shared bounded traversal for the spreadsheet and presentation readers.
use crate::{
    Document, Embedded, Error, Limits,
    package::{Package, Rel},
    xml::{Clock, attr, push_ref, xml_err},
};
use jsr_record::{Mark, MarkKind};
use quick_xml::{
    NsReader,
    events::Event,
    name::{Namespace, ResolveResult},
};
use std::io::{Read, Seek, SeekFrom};

pub(crate) enum Xml<'a> {
    Start(&'a str, &'a quick_xml::events::BytesStart<'a>),
    Text(&'a str),
    End(&'a str),
}
/// Streaming, nonrecursive XML with explicit EOF/depth checks and one MC alternative.
pub(crate) fn walk(
    xml: &str,
    l: &Limits,
    visit: impl FnMut(Xml<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    walk_xml(xml, l, true, visit)
}

pub(crate) fn walk_all(
    xml: &str,
    l: &Limits,
    visit: impl FnMut(Xml<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    walk_xml(xml, l, false, visit)
}

fn walk_xml(
    xml: &str,
    l: &Limits,
    select_alternative: bool,
    mut visit: impl FnMut(Xml<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut r = NsReader::from_str(xml);
    let mut clock = Clock::new(l);
    let mut depth = 0usize;
    let mut alternatives: Vec<(usize, bool)> = Vec::new();
    let mut skipped = None;
    let mut root = false;
    loop {
        clock.tick()?;
        let event = r.read_event().map_err(xml_err)?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                depth += 1;
                root = true;
                if depth > l.max_depth {
                    return Err(Error::TooLarge("xml depth"));
                }
                let name = e.local_name();
                let name = name.as_ref();
                if skipped.is_none() {
                    if select_alternative && name == "AlternateContent" {
                        alternatives.push((depth, false));
                    } else if (name == "Choice" || name == "Fallback")
                        && let Some((_, chosen)) = alternatives.last_mut()
                    {
                        let supported = name == "Fallback"
                            || attr(&e, "Requires").is_some_and(|s| {
                                s.split_whitespace().all(|prefix| {
                                    let qualified = format!("{prefix}:x");
                                    let (ns, _) = r
                                        .resolver()
                                        .resolve_element(quick_xml::name::QName(&qualified));
                                    matches!(ns, ResolveResult::Bound(Namespace(ns)) if [
                                    "http://schemas.openxmlformats.org/drawingml/2006/main",
                                    "http://purl.oclc.org/ooxml/drawingml/main",
                                    "http://schemas.openxmlformats.org/presentationml/2006/main",
                                    "http://purl.oclc.org/ooxml/presentationml/main",
                                ].contains(&ns))
                                })
                            });
                        if *chosen || !supported {
                            skipped = Some(depth);
                        } else {
                            *chosen = true;
                        }
                    }
                    if skipped.is_none() {
                        visit(Xml::Start(name, &e))?;
                        if empty {
                            visit(Xml::End(name))?;
                        }
                    }
                }
                if empty {
                    if skipped == Some(depth) {
                        skipped = None;
                    }
                    if alternatives.last().is_some_and(|(d, _)| *d == depth) {
                        alternatives.pop();
                    }
                    depth -= 1;
                }
            }
            Event::End(e) => {
                let local = e.local_name();
                let name = local.as_ref();
                if skipped.is_none() {
                    visit(Xml::End(name))?;
                }
                if skipped == Some(depth) {
                    skipped = None;
                }
                if alternatives.last().is_some_and(|(d, _)| *d == depth) {
                    alternatives.pop();
                }
                depth = depth.saturating_sub(1);
            }
            Event::Text(t) if skipped.is_none() => visit(Xml::Text(&t.xml10_content()))?,
            Event::CData(t) if skipped.is_none() => visit(Xml::Text(&t.xml10_content()))?,
            Event::GeneralRef(e) if skipped.is_none() => {
                let mut s = String::new();
                push_ref(&mut s, &e);
                visit(Xml::Text(&s))?;
            }
            Event::Eof => {
                if depth != 0 || !root {
                    return Err(Error::Xml("incomplete XML part".into()));
                }
                break;
            }
            _ => {}
        }
    }
    Ok(())
}
pub(crate) fn root(xml: &str, name: &str, namespace: &str, l: &Limits) -> Result<(), Error> {
    let mut r = NsReader::from_str(xml);
    loop {
        match r.read_resolved_event().map_err(xml_err)? {
            (ns, Event::Start(e) | Event::Empty(e)) => {
                if e.local_name().as_ref() != name
                    || !matches!(ns,ResolveResult::Bound(Namespace(s)) if s==namespace || s==namespace.replace("http://schemas.openxmlformats.org/","http://purl.oclc.org/ooxml/").replace("/2006/","/"))
                {
                    return Err(Error::Xml(format!("expected {name} main part")));
                }
                break;
            }
            (_, Event::Eof) => return Err(Error::Xml(format!("missing {name} main part"))),
            _ => {}
        }
    }
    walk(xml, l, |_| Ok(()))
}
/// A slide transform as the file states it (DrawingML, EMU): offset, extent, a group's child
/// offset and extent, whether it is turned, and its flips.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Xfrm {
    pub off: Option<(i64, i64)>,
    pub ext: Option<(i64, i64)>,
    pub ch_off: Option<(i64, i64)>,
    pub ch_ext: Option<(i64, i64)>,
    pub turned: bool,
    pub flip_h: bool,
    pub flip_v: bool,
}
/// The text one slide shape gave, and what says where the shape lies.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SlideShape {
    pub start: usize,
    pub end: usize,
    pub xfrm: Option<Xfrm>,
    /// A placeholder may take its place from the layout.
    pub placeholder: bool,
    /// The enclosing groups' transforms, outermost first.
    pub groups: Vec<Xfrm>,
    /// The text body's own layout (`a:bodyPr`): unwrapped, vertical, its anchor.
    pub wrap_none: bool,
    pub vertical: bool,
    pub anchor: Option<String>,
}

// Count declared sheets, including those with no surviving cells.
// A duplicate cannot be detected from the extracted text alone.
pub(crate) fn unique_sheets<S: AsRef<str>>(mut names: impl Iterator<Item = S>) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut bytes = 0;
    crate::hidden::plant("accept-ambiguous-sheets")
        || names.all(|name| {
            let name = name.as_ref();
            bytes += name.len();
            !name.is_empty()
                && name.len() <= 512
                && bytes <= 1_048_576
                && seen.insert(name.to_lowercase())
        })
}

#[derive(Default)]
pub(crate) struct Output {
    pub pictured_slides: Vec<usize>,
    pub locations: String,
    pub text: String,
    pub marks: Vec<Mark>,
    pub cut: bool,
    pub anchors: Vec<(usize, usize)>,
    /// The shapes of one slide that gave text.
    pub shapes: Vec<SlideShape>,
    /// Text the file hides in its default view.
    pub hidden: crate::hidden::Spans,
    chars: usize,
    max: usize,
}
impl Output {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            ..Self::default()
        }
    }
    // Reference the sheet name once in the text. Keep a bounded prefix of
    // complete records even on huge, densely populated sheets.
    pub fn cell(&mut self, sheet: (usize, usize), row: u64, column: u64, start: usize, end: usize) {
        use std::fmt::Write;
        let (a, b) = sheet;
        let end = end.min(self.text.len());
        if a < b && b <= start && start < end && self.locations.len() < 1_048_400 {
            let _ = writeln!(self.locations, "{a} {b} {start} {end} {row} {column}");
        }
    }
    /// A line read before, with what it held when it was read.
    pub fn restore(max: usize, text: String, chars: usize, cut: bool) -> Self {
        Self {
            text,
            chars,
            cut,
            max,
            ..Self::default()
        }
    }
    pub fn chars(&self) -> usize {
        self.chars
    }
    pub fn remaining(&self) -> usize {
        self.max.saturating_sub(self.chars)
    }
    pub fn push(&mut self, s: &str) {
        let room = self.max.saturating_sub(self.chars);
        let n = s.chars().count();
        if n > room {
            self.text.extend(s.chars().take(room));
            self.chars = self.max;
            self.cut = true;
        } else {
            self.text.push_str(s);
            self.chars += n;
        }
    }
    pub fn line(&mut self, s: &str, heading: bool) {
        if s.is_empty() || self.cut {
            return;
        }
        let start = self.text.len();
        if heading {
            self.marks.push(Mark {
                offset: start,
                kind: MarkKind::Heading(1),
            });
        }
        self.push(s);
        self.push("\n");
    }
    pub fn append(&mut self, other: &Output) {
        if self.cut {
            return;
        }
        let start = self.text.len();
        let remaining = self.max.saturating_sub(self.chars);
        self.push(&other.text);
        self.marks.extend(
            other
                .marks
                .iter()
                .filter(|m| m.offset <= self.text.len() - start)
                .cloned()
                .map(|mut m| {
                    m.offset += start;
                    m
                }),
        );
        self.anchors.extend(
            other
                .anchors
                .iter()
                .filter(|(offset, _)| *offset <= self.text.len() - start)
                .map(|&(offset, item)| (start + offset, item)),
        );
        let len = self.text.len();
        self.hidden
            .extend(crate::hidden::moved(&other.hidden, 0, len - start, start));
        self.cut |= other.cut && remaining <= other.chars;
    }
    pub fn page(&mut self, n: usize) {
        if !self.cut {
            self.marks.push(Mark {
                offset: self.text.len(),
                kind: MarkKind::Page(n),
            });
        }
    }
    pub fn finish(mut self) -> (String, Vec<Mark>, bool) {
        #[cfg(feature = "planted")]
        if std::env::var("JSR_PLANT").as_deref() == Ok("office-final-line-dropped")
            && self.text.ends_with('\n')
        {
            self.text.pop();
        }
        if !self.cut && self.text.trim().is_empty() {
            self.text.clear();
            self.marks.clear();
        }
        for m in &mut self.marks {
            m.offset = m.offset.min(self.text.len());
        }
        self.marks.sort_by_key(|m| m.offset);
        (self.text, self.marks, self.cut)
    }
}
pub(crate) fn optional<T>(
    warnings: &mut Vec<String>,
    name: &str,
    r: Result<T, Error>,
) -> Result<Option<T>, Error> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e @ (Error::NotDocx(_) | Error::Xml(_))) => {
            warnings.push(format!("{name}: {e}"));
            Ok(None)
        }
        Err(e) => Err(e),
    }
}
pub(crate) fn load<R: Read + Seek>(pkg: &mut Package<R>, name: &str) -> Result<String, Error> {
    pkg.part(name)?
        .ok_or_else(|| Error::Xml(format!("missing {name}")))
}
pub(crate) fn rels<R: Read + Seek>(
    pkg: &mut Package<R>,
    name: &str,
    w: &mut Vec<String>,
) -> Result<Vec<Rel>, Error> {
    Ok(optional(w, &format!("{name} relationships"), pkg.rels(name))?.unwrap_or_default())
}
fn encrypted<R: Read + Seek>(input: &mut R, l: &Limits) -> Result<bool, Error> {
    let mut magic = [0u8; 8];
    let n = input.read(&mut magic)?;
    input.seek(SeekFrom::Start(0))?;
    if n != 8 || magic != [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1] {
        return Ok(false);
    }
    let mut b = Vec::new();
    input
        .take(l.max_input_bytes.saturating_add(1))
        .read_to_end(&mut b)?;
    input.seek(SeekFrom::Start(0))?;
    crate::xml::past(l.deadline)?;
    let encrypted = crate::compound::encrypted(&b, l);
    crate::xml::past(l.deadline)?;
    Ok(encrypted)
}
pub(crate) fn read<R: Read + Seek>(
    mut input: R,
    l: &Limits,
    kind: &'static str,
    access: Option<crate::embedding::EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    // Built-in dates and footers read as a person sees them only in a workbook they chose.
    let _dates = crate::format::Chosen::enter(kind == "xlsx" && access.is_some_and(|a| a.top));
    if encrypted(&mut input, l)? {
        return Err(Error::Office(kind, "password-protected Office file".into()));
    }
    let mut pkg = match Package::open(input, l) {
        Ok(p) => p.embedded(access),
        Err(Error::TooLarge(what)) => {
            return Ok(Document {
                truncated: true,
                bounds: vec![bound(kind, what, l)],
                warnings: vec![format!("reading incomplete: {what} bound reached")],
                ..Document::default()
            });
        }
        Err(e) => return Err(Error::Office(kind, format!("not a zip package: {e}"))),
    };
    let mut out = Output::new(l.max_chars);
    let mut warnings = Vec::new();
    let mut embeds = crate::embedding::Objects::new(access);
    let (mut title, mut author) = (None, None);
    let mut body_start = 0;
    let result = (|| -> Result<Vec<Embedded>, Error> {
        let root_rels = rels(&mut pkg, "", &mut warnings)?;
        let default = if kind == "xlsx" {
            "xl/workbook.xml"
        } else {
            "ppt/presentation.xml"
        };
        let main = root_rels
            .iter()
            .find(|r| r.kind.ends_with("/officeDocument"))
            .map(|r| r.target.as_str())
            .unwrap_or(default);
        let xml = load(&mut pkg, main)
            .map_err(|e| Error::Office(kind, format!("missing main {main}: {e}")))?;
        root(
            &xml,
            if kind == "xlsx" {
                "workbook"
            } else {
                "presentation"
            },
            if kind == "xlsx" {
                "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
            } else {
                "http://schemas.openxmlformats.org/presentationml/2006/main"
            },
            l,
        )
        .map_err(|e| match e {
            Error::TooLarge(_) | Error::TimeLimit => e,
            _ => Error::Office(kind, format!("main {main}: {e}")),
        })?;
        let core = root_rels
            .iter()
            .find(|r| r.kind.ends_with("/core-properties"))
            .map(|r| r.target.as_str())
            .unwrap_or("docProps/core.xml");
        // Properties do not own the document's text. Keep their bound, skip that metadata,
        // and continue into the sheets/slides so a simultaneous character cut is truthful.
        let properties = pkg.part(core).and_then(|xml| {
            xml.map(|xml| {
                walk(&xml, l, |_| Ok(()))?;
                crate::props::core_properties(&xml, l)
            })
            .transpose()
        });
        match properties {
            Err(Error::TooLarge(what)) => {
                #[cfg(feature = "planted")]
                if std::env::var("JSR_PLANT").as_deref() == Ok("office-properties-stop-at-bound") {
                    return Err(Error::TooLarge(what));
                }
                pkg.reached.insert(what);
                warnings.push(format!("{core}: reading incomplete: {what} bound reached"));
            }
            other => {
                if let Some(Some(p)) = optional(&mut warnings, core, other)? {
                    (title, author) = p;
                }
            }
        }
        // A core title belongs to the file, before any sheet or slide mark.
        if let Some(t) = title.as_deref() {
            out.line(t.trim(), false);
            body_start = out.text.len();
        }
        if kind == "xlsx" {
            crate::xlsx::workbook(
                &mut pkg,
                main,
                &xml,
                l,
                &mut out,
                &mut warnings,
                &mut embeds,
            )?;
        } else {
            crate::pptx::presentation(
                &mut pkg,
                main,
                &xml,
                l,
                &mut out,
                &mut warnings,
                &mut embeds,
            )?;
        }
        Ok(if access.is_none() {
            crate::embedded_files(&mut pkg, &[])
        } else {
            let _ = pkg.content_types();
            Vec::new()
        })
    })();
    let embedded = match result {
        Ok(v) => v,
        Err(Error::TooLarge(what)) => {
            pkg.reached.insert(what);
            warnings.push(format!("reading incomplete: {what} bound reached"));
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    // Metadata alone must not turn a wordless or refused body into a
    // successful reading. Keep the title field and the slide inventory.
    if body_start > 0 && !out.cut && out.text[body_start..].trim().is_empty() {
        out.text.clear();
    }
    let mut bounds: Vec<_> = pkg.reached.iter().map(|s| bound(kind, s, l)).collect();
    embeds.finish(&mut warnings, &mut bounds);
    let hidden = std::mem::take(&mut out.hidden);
    let locations = std::mem::take(&mut out.locations);
    let pictured_slides = std::mem::take(&mut out.pictured_slides);
    let (text, marks, chars_cut) = out.finish();
    #[cfg(feature = "planted")]
    let text =
        if std::env::var("JSR_PLANT").ok().as_deref() == Some(&format!("{kind}-reading-changed")) {
            format!("{text} changed")
        } else {
            text
        };
    let hidden = crate::hidden::lines(hidden, &text);
    Ok(Document {
        text,
        locations,
        pictured_slides,
        title,
        author,
        truncated: chars_cut || !bounds.is_empty(),
        chars_cut,
        bounds,
        marks,
        warnings,
        embedded,
        hidden,
    })
}
fn bound(kind: &str, what: &str, l: &Limits) -> (String, u64) {
    if what == "number format bytes" {
        return (
            format!("{kind}-format-bytes"),
            crate::xlsx::MAX_FORMAT_BYTES as u64,
        );
    }
    if what == "number format digits" {
        return (
            format!("{kind}-format-digits"),
            crate::xlsx::MAX_FORMAT_DIGITS as u64,
        );
    }
    let (name, value) = crate::own_bound(what, l);
    (
        name.strip_prefix("docx-")
            .map(|s| format!("{kind}-{s}"))
            .unwrap_or(name),
        value,
    )
}

pub(crate) fn rel_id(e: &quick_xml::events::BytesStart<'_>) -> String {
    e.attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.local_name().as_ref() == "id" && a.key.as_ref().contains(':'))
        .and_then(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
        .unwrap_or_default()
}

/// Drawing relationships are local to their part. Diagram data and vector-picture text use
/// the existing Word loaders. Chart caches follow the shapes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drawing_part<R: Read + Seek>(
    pkg: &mut Package<R>,
    part: &str,
    xml: &str,
    l: &Limits,
    notes: bool,
    slide: bool,
    warnings: &mut Vec<String>,
    object_previews: &[crate::ooxml_objects::Reference],
) -> Result<Output, Error> {
    let links = rels(pkg, part, warnings)?;
    let mut seen = std::collections::HashSet::new();
    let mut charts = Vec::new();
    let mut out = crate::pptx::drawing(
        xml,
        l,
        notes,
        slide,
        !object_previews.is_empty(),
        &mut charts,
        &mut |kind, id| {
            if kind == crate::story::Embed::Picture
                && object_previews
                    .iter()
                    .any(|r| r.preview.as_deref() == Some(id))
            {
                return Ok(None);
            }
            let Some(rel) = links.iter().find(|r| r.id == id) else {
                return Ok(None);
            };
            if !seen.insert(rel.target.clone()) {
                return Ok(None);
            }
            let lower = rel.target.to_ascii_lowercase();
            let result = match kind {
                crate::story::Embed::Diagram if rel.kind.ends_with("/diagramData") => {
                    load(pkg, &rel.target)
                        .and_then(|xml| {
                            walk(&xml, l, |_| Ok(()))?;
                            crate::pictures::diagram_text(&xml, l)
                        })
                        .map(Some)
                }
                crate::story::Embed::Picture
                    if rel.kind.ends_with("/image")
                        && (lower.ends_with(".emf") || lower.ends_with(".wmf")) =>
                {
                    pkg.part_bytes(&rel.target).map(|b| {
                        b.map(|b| {
                            if lower.ends_with(".emf") {
                                crate::pictures::emf_text(&b, l)
                            } else {
                                crate::pictures::wmf_text(&b, l)
                            }
                        })
                    })
                }
                _ => Ok(None),
            };
            Ok(optional(warnings, &rel.target, result)?.flatten())
        },
    )?;
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("office-charts-ignored") {
        charts.clear();
    }
    for id in charts {
        let Some(rel) = links
            .iter()
            .find(|r| r.id == id && r.kind.ends_with("/chart"))
        else {
            warnings.push(format!("{part}: missing chart relationship {id}"));
            continue;
        };
        if !seen.insert(rel.target.clone()) {
            continue;
        }
        let result = load(pkg, &rel.target).and_then(|xml| crate::charts::read(&xml, l));
        if let Err(Error::TooLarge(what)) = result {
            #[cfg(feature = "planted")]
            if std::env::var("JSR_PLANT").as_deref() == Ok("office-chart-bound-loses-shapes") {
                return Err(Error::TooLarge(what));
            }
            pkg.reached.insert(what);
            warnings.push(format!(
                "{}: reading incomplete: {what} bound reached",
                rel.target
            ));
            break;
        }
        if let Some(chart) = optional(warnings, &rel.target, result)? {
            out.append(&chart);
        }
    }
    Ok(out)
}
