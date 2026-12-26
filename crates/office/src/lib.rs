//! Office OOXML readers (ECMA-376 / ISO/IEC 29500). The original Word entry returns the
//! document's text (headings marked with `#`, table rows one per line), its title and author, and
//! a list of the files embedded in it (not read).
//!
//! The input is untrusted: the package is opened before anything is unpacked, only the parts
//! needed for text are unpacked, each under a size and compression-ratio limit, XML nesting is
//! bounded, no DTD or external entity is resolved, and the output is capped.

mod binary;
pub use binary::Fault as CompoundFault;
pub mod cfb;
pub mod charsets;
mod charts;
mod compound;
pub mod doc;
pub mod embedding;
pub mod epub;
pub mod form;
mod format;
mod hidden;
pub mod html;
pub mod invoice;
pub mod iwork;
mod metafile;
pub mod msg;
mod odf;
pub mod odp;
pub mod ods;
pub mod odt;
mod ooxml_objects;
mod package;
pub mod paper;
mod pictures;
pub mod ppt;
pub mod pptx;
mod props;
pub mod pst;
mod readers;
pub mod rtf;
pub mod rtf_encoding;
pub mod shapes;
pub mod sheet;
pub mod slide_picture;
pub mod slides;
mod story;
mod styles;
mod units;
mod web_encoding;
mod web_entities;
mod web_named;
mod web_tokens;
mod web_xml;
pub mod xls;
pub mod xlsx;
mod xml;

use jsr_record::Mark;
use std::cell::RefCell;

/// Word stories omit all descendants of a tracked deletion, including DrawingML picture text.
pub const VERSION: &str = "4";

/// The package families recognised by their internal structure.
#[derive(Clone, Copy)]
pub enum PackageFamily {
    Docx,
    Xlsx,
    Pptx,
    Odt,
    Ods,
    Odp,
    Epub,
    Zip,
}

/// Whether an Office file is an encrypted Office package (a compound file holding
/// `EncryptionInfo` and `EncryptedPackage`, as Word, Excel and PowerPoint save one with a password).
pub fn password_protected(bytes: &[u8], limits: &Limits) -> bool {
    compound::encrypted(bytes, limits)
}

pub fn package_family(
    bytes: &[u8],
    access: embedding::EmbeddedReader<'_>,
    deadline: Instant,
    generic: bool,
    legacy: bool,
) -> Result<Option<PackageFamily>, Error> {
    let limits = Limits {
        deadline: Some(deadline),
        ..Limits::default()
    };
    let package = match Package::open(std::io::Cursor::new(bytes), &limits) {
        Ok(package) => package,
        Err(e @ Error::TooLarge(_)) if legacy => return Err(e),
        Err(_) => return Ok(None),
    };
    let mut package = package.embedded(Some(access));
    for (part, family) in [
        ("word/document.xml", PackageFamily::Docx),
        ("xl/workbook.xml", PackageFamily::Xlsx),
        ("ppt/presentation.xml", PackageFamily::Pptx),
    ] {
        if package.has(part) {
            return Ok(Some(family));
        }
    }
    if generic
        && let Some(stored) = package.stored_name("mimetype").cloned()
        && package.claimed_size(&stored) <= 128
    {
        match package.part("mimetype") {
            Ok(Some(name)) => {
                let name = name.trim().trim_end_matches("-template");
                let family = match name {
                    "application/vnd.oasis.opendocument.text" => Some(PackageFamily::Odt),
                    "application/vnd.oasis.opendocument.spreadsheet" => Some(PackageFamily::Ods),
                    "application/vnd.oasis.opendocument.presentation" => Some(PackageFamily::Odp),
                    "application/epub+zip" => Some(PackageFamily::Epub),
                    _ => None,
                };
                if family.is_some() {
                    return Ok(family);
                }
            }
            Err(e @ (Error::TimeLimit | Error::TooLarge("embed-bytes"))) => return Err(e),
            _ => {}
        }
    }
    // A valid OOXML package may put its main part outside the conventional path.
    let main = match package.rels("") {
        Ok(links) => links
            .into_iter()
            .find(|r| r.kind.ends_with("/officeDocument")),
        Err(e @ (Error::TimeLimit | Error::TooLarge("embed-bytes"))) => return Err(e),
        Err(e @ Error::TooLarge(_)) if legacy => return Err(e),
        _ => None,
    };
    if let Some(main) = main {
        let (types, _) = package.content_types();
        xml::past(Some(deadline))?;
        if package.reached.contains("embed-bytes") {
            return Err(Error::TooLarge("embed-bytes"));
        }
        if legacy && let Some(bound) = package.reached.first() {
            return Err(Error::TooLarge(bound));
        }
        if let Some(declaration) = types.get(&format!("/{}", main.target.to_ascii_lowercase())) {
            let family = if declaration.contains("wordprocessingml")
                || declaration.contains("ms-word")
            {
                Some(PackageFamily::Docx)
            } else if declaration.contains("spreadsheetml") || declaration.contains("ms-excel") {
                Some(PackageFamily::Xlsx)
            } else if declaration.contains("presentationml")
                || declaration.contains("ms-powerpoint")
            {
                Some(PackageFamily::Pptx)
            } else {
                None
            };
            if family.is_some() {
                return Ok(family);
            }
        }
        if legacy && let Some(part) = package.part(&main.target)? {
            let mut reader = quick_xml::Reader::from_str(&part);
            loop {
                match reader.read_event() {
                    Ok(
                        quick_xml::events::Event::Start(tag) | quick_xml::events::Event::Empty(tag),
                    ) => {
                        return Ok(match tag.local_name().as_ref() {
                            "document" => Some(PackageFamily::Docx),
                            "workbook" => Some(PackageFamily::Xlsx),
                            "presentation" => Some(PackageFamily::Pptx),
                            _ => None,
                        });
                    }
                    Ok(quick_xml::events::Event::Eof) | Err(_) => break,
                    _ => xml::past(Some(deadline))?,
                }
            }
        }
    }
    Ok(generic.then_some(PackageFamily::Zip))
}
use std::fmt;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;
use std::time::Instant;

use package::Package;
use story::{Ctx, Embed, Writer, text_of};

/// Limits, defaulting to the values JustSearch's current reader uses where it has one.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Largest .docx file accepted (the app's Office input limit: 30 MiB).
    pub max_input_bytes: u64,
    /// Most entries the package directory may list.
    pub max_entries: usize,
    /// Largest size one unpacked part may reach.
    pub max_part_bytes: u64,
    /// Sum of all unpacked parts.
    pub max_total_bytes: u64,
    /// Unpacked size may exceed packed size by this factor (the app's: 100) ...
    pub max_ratio: u64,
    /// ... once the part is larger than this.
    pub ratio_floor_bytes: u64,
    /// Deepest XML nesting accepted.
    pub max_depth: usize,
    /// Text beyond this many characters is cut and the result marked truncated.
    pub max_chars: usize,
    /// After this moment reading stops with `Error::TimeLimit` (checked while unpacking and every
    /// 4,096 XML events). `None`: no time limit; callers reading untrusted files set one.
    pub deadline: Option<Instant>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_input_bytes: 30 * 1024 * 1024,
            max_entries: 20_000,
            max_part_bytes: 256 * 1024 * 1024,
            max_total_bytes: 512 * 1024 * 1024,
            max_ratio: 100,
            ratio_floor_bytes: 1024 * 1024,
            max_depth: 10_000,
            max_chars: 10 * 1024 * 1024,
            deadline: None,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Document {
    /// Real slide numbers containing a visible native picture eligible for OCR.
    pub pictured_slides: Vec<usize>,
    /// Sheet and cell spans in the stored text, in reading order.
    pub locations: String,
    pub text: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub truncated: bool,
    pub chars_cut: bool,
    pub bounds: Vec<(String, u64)>,
    pub marks: Vec<Mark>,
    /// Secondary parts (properties, styles, numbering, notes, headers, footers, comments,
    /// pictures) that were damaged and skipped. Damage to the main text is an error instead.
    pub warnings: Vec<String>,
    /// Files carried inside the document (embedded objects, imported chunks); listed, not read.
    pub embedded: Vec<Embedded>,
    /// The text the file hides in its default view (Word, Excel and PowerPoint's XML formats).
    pub hidden: Vec<jsr_record::Hidden>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Embedded {
    pub name: String,
    pub content_type: String,
    /// The size the archive claims.
    pub size: u64,
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    TooLarge(&'static str),
    NotDocx(String),
    Office(&'static str, String),
    Xml(String),
    TimeLimit,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::TooLarge(what) => write!(f, "limit exceeded: {what}"),
            Error::NotDocx(why) => write!(f, "not a readable docx: {why}"),
            Error::Office(kind, why) => write!(f, "not a readable {kind}: {why}"),
            Error::Xml(why) => write!(f, "bad xml: {why}"),
            Error::TimeLimit => write!(f, "time limit reached"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub fn read_path(path: &Path, limits: &Limits) -> Result<Document, Error> {
    let file = File::open(path)?;
    if file.metadata()?.len() > limits.max_input_bytes {
        return Err(Error::TooLarge("input file size"));
    }
    read(BufReader::new(file), limits)
}

/// Damage to a secondary part (bad XML, a broken entry) becomes a warning; a crossed limit or
/// an I/O error stays an error.
fn soft(warnings: &RefCell<Vec<String>>, what: &str, r: Result<(), Error>) -> Result<(), Error> {
    match r {
        Err(e @ (Error::Xml(_) | Error::NotDocx(_))) => {
            warnings.borrow_mut().push(format!("{what}: {e}"));
            Ok(())
        }
        other => other,
    }
}

pub fn read<R: Read + Seek>(input: R, limits: &Limits) -> Result<Document, Error> {
    read_with(input, limits, None)
}

pub fn read_with<R: Read + Seek>(
    input: R,
    limits: &Limits,
    access: Option<embedding::EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    match read_inner(input, limits, access) {
        Err(Error::TooLarge(what)) => Ok(Document {
            bounds: vec![own_bound(what, limits)],
            warnings: vec![format!("reading incomplete: {what} bound reached")],
            truncated: true,
            ..Document::default()
        }),
        other => other,
    }
}
fn own_bound(what: &str, l: &Limits) -> (String, u64) {
    let (name, value) = match what {
        "package entry count" => ("docx-entries", l.max_entries as u64),
        "unpacked total size" => ("docx-total-bytes", l.max_total_bytes),
        "unpacked part size" => ("docx-part-bytes", l.max_part_bytes),
        "compression ratio" => ("docx-ratio", l.max_ratio),
        "xml depth" => ("docx-xml-depth", l.max_depth as u64),
        "embed-bytes" => ("docx-embed-bytes", embedding::BYTES),
        _ => ("file-bytes", l.max_input_bytes),
    };
    (name.into(), value)
}
fn read_inner<R: Read + Seek>(
    input: R,
    limits: &Limits,
    access: Option<embedding::EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    let mut pkg = Package::open(input, limits)?.embedded(access);
    let warnings = RefCell::new(Vec::new());
    let (mut title, mut author) = (None, None);
    let mut out = Writer::new(limits.max_chars);
    let mut embeds = embedding::Objects::new(access);
    let mut types = Default::default();
    let mut inactive_stories = std::collections::HashSet::new();
    let mut background = false;
    let result = (|| -> Result<Vec<Embedded>, Error> {
        // The main document part, through the package relationships (Part 2, 9.3); damaged
        // relationship parts fall back to the conventional part names.
        let mut root_rels = Vec::new();
        soft(
            &warnings,
            "package relationships",
            pkg.rels("").map(|r| root_rels = r),
        )?;
        let main = root_rels
            .iter()
            .find(|r| r.kind.ends_with("/officeDocument"))
            .map(|r| r.target.clone())
            .or_else(|| {
                pkg.has("word/document.xml")
                    .then(|| "word/document.xml".to_string())
            })
            .ok_or_else(|| Error::NotDocx("no main document part".into()))?;
        let core = root_rels
            .iter()
            .find(|r| r.kind.ends_with("/core-properties"))
            .map(|r| r.target.clone())
            .unwrap_or_else(|| "docProps/core.xml".to_string());

        let mut doc_rels = Vec::new();
        soft(
            &warnings,
            "document relationships",
            pkg.rels(&main).map(|r| doc_rels = r),
        )?;
        let target = |suffix: &str| -> Vec<String> {
            doc_rels
                .iter()
                .filter(|r| r.kind.ends_with(suffix))
                .map(|r| r.target.clone())
                .collect()
        };

        let mut ctx = Ctx::default();
        ctx.headers = access.is_some_and(|a| a.top);
        if let Some(p) = target("/styles").first() {
            let r = pkg
                .part(p)
                .and_then(|x| x.map(|x| styles::parse_styles(&x, limits)).transpose());
            soft(
                &warnings,
                "styles",
                r.map(|s| ctx.styles = s.unwrap_or_default()),
            )?;
        }
        if let Some(p) = target("/numbering").first() {
            let r = pkg
                .part(p)
                .and_then(|x| x.map(|x| styles::parse_numbering(&x, limits)).transpose());
            soft(
                &warnings,
                "numbering",
                r.map(|n| ctx.numbering = n.unwrap_or_default()),
            )?;
        }
        let r = pkg
            .part(&core)
            .and_then(|x| x.map(|x| props::core_properties(&x, limits)).transpose());
        soft(
            &warnings,
            "core properties",
            r.map(|p| (title, author) = p.unwrap_or_default()),
        )?;

        // Notes are read first so the body can place them in the order it cites them.
        let mut scratch = Writer::new(limits.max_chars);
        for suffix in ["/footnotes", "/endnotes"] {
            if let Some(p) = target(suffix).first() {
                soft(
                    &warnings,
                    suffix,
                    story(
                        &mut pkg,
                        p,
                        &mut ctx,
                        limits,
                        &mut scratch,
                        &warnings,
                        access.is_some(),
                    ),
                )?;
            }
        }
        // As JustSearch does today, the document title comes first.
        if let Some(t) = title.as_deref().filter(|t| !t.trim().is_empty()) {
            out.block(t.trim());
        }
        // Headers, the body, footers, cited notes, comments. Each story part is read with its own
        // relationships, so that drawings in it can point at their SmartArt, pictures and charts.
        for p in target("/header") {
            soft(
                &warnings,
                &p,
                story(
                    &mut pkg,
                    &p,
                    &mut ctx,
                    limits,
                    &mut out,
                    &warnings,
                    access.is_some(),
                ),
            )?;
        }
        if !pkg.has(&main) {
            return Err(Error::NotDocx(format!("missing {main}")));
        }
        ctx.section_refs.clear();
        story(
            &mut pkg,
            &main,
            &mut ctx,
            limits,
            &mut out,
            &warnings,
            access.is_some(),
        )?;
        let mut live = std::collections::HashSet::new();
        for rel in &doc_rels {
            if rel.kind.ends_with("/header") || rel.kind.ends_with("/footer") {
                if ctx.section_refs.contains(&rel.id) {
                    live.insert(&rel.target);
                } else {
                    inactive_stories.insert(rel.target.clone());
                }
            }
        }
        inactive_stories.retain(|p| !live.contains(p));
        for p in target("/footer") {
            soft(
                &warnings,
                &p,
                story(
                    &mut pkg,
                    &p,
                    &mut ctx,
                    limits,
                    &mut out,
                    &warnings,
                    access.is_some(),
                ),
            )?;
        }
        for note in std::mem::take(&mut ctx.cited) {
            out.marked_block(&note);
        }
        for p in target("/comments") {
            soft(
                &warnings,
                &p,
                story(
                    &mut pkg,
                    &p,
                    &mut ctx,
                    limits,
                    &mut out,
                    &warnings,
                    access.is_some(),
                ),
            )?;
        }
        background = ctx.background;
        let embedded = if access.is_none() {
            embedded_files(&mut pkg, &target("/aFChunk"))
        } else {
            types = pkg.content_types();
            Vec::new()
        };
        Ok(embedded)
    })();
    let embedded = match result {
        Ok(v) => v,
        Err(Error::TooLarge(what)) => {
            pkg.reached.insert(what);
            warnings
                .borrow_mut()
                .push(format!("reading incomplete: {what} bound reached"));
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    let mut text = out.text().to_owned();
    let mut marks = out.marks;
    let mut chars_cut = out.truncated;
    let mut hidden = out.hidden;
    // A page background may lie under white text: it is not judged then.
    if background {
        for h in &mut hidden {
            h.2 &= !hidden::SAME_COLOUR;
        }
    }
    if !out.anchors.is_empty() {
        let mut links = std::collections::HashMap::new();
        let mut log = Vec::new();
        let composed = embedding::splice_logged(
            &text,
            marks,
            out.anchors,
            limits,
            |item, output| {
                if inactive_stories.contains(&item.part) {
                    return Ok(());
                }
                if !links.contains_key(&item.part) {
                    let mut rels = Vec::new();
                    soft(
                        &warnings,
                        &item.part,
                        pkg.rels(&item.part).map(|r| rels = r),
                    )?;
                    links.insert(item.part.clone(), rels);
                }
                let rels = &links[&item.part];
                let ty = if item.alt {
                    let Some(rel) = rels.iter().find(|r| r.id == item.reference.id) else {
                        return Ok(());
                    };
                    let target = rel.target.to_ascii_lowercase();
                    let ext = target.rsplit('.').next().unwrap_or_default();
                    let declared = types
                        .0
                        .get(&format!("/{target}"))
                        .or_else(|| types.1.get(ext));
                    let Some(declared) = declared.filter(|t| {
                        matches!(
                            t.as_str(),
                            "text/html" | "text/plain" | "text/rtf" | "application/rtf"
                        )
                    }) else {
                        return Ok(());
                    };
                    Some(declared.as_str())
                } else {
                    None
                };
                ooxml_objects::object(
                    &mut pkg,
                    rels,
                    item.reference,
                    output,
                    limits,
                    &mut embeds,
                    ty,
                )
            },
            &mut log,
        )?;
        hidden = hidden::through_insertions(&hidden, &log, composed.text.len());
        text = composed.text;
        marks = composed.marks;
        chars_cut |= composed.cut;
    }
    let mut bounds: Vec<_> = pkg
        .reached
        .iter()
        .map(|what| own_bound(what, limits))
        .collect();
    let mut warnings = warnings.into_inner();
    embeds.finish(&mut warnings, &mut bounds);
    let truncated = chars_cut || !bounds.is_empty();
    let hidden = hidden::lines(hidden, &text);
    Ok(Document {
        text,
        title,
        author,
        truncated,
        chars_cut,
        warnings,
        embedded,
        marks,
        bounds,
        hidden,
        locations: String::new(),
        pictured_slides: Vec::new(),
    })
}

/// Read one story part with a loader for the parts its drawings point at. Problems with those
/// (a damaged picture, a missing chart) never stop the document: they become warnings.
fn story<R: Read + Seek>(
    pkg: &mut Package<R>,
    part: &str,
    ctx: &mut Ctx,
    limits: &Limits,
    out: &mut Writer,
    warnings: &RefCell<Vec<String>>,
    embedded: bool,
) -> Result<(), Error> {
    let Some(xml) = pkg.part(part)? else {
        return Ok(());
    };
    let mut rels = Vec::new();
    soft(
        warnings,
        &format!("{part} relationships"),
        pkg.rels(part).map(|r| rels = r),
    )?;
    let mut load = |kind: Embed, rid: &str| -> Option<String> {
        let rel = rels.iter().find(|r| r.id == rid)?;
        let lower = rel.target.to_ascii_lowercase();
        let result = match kind {
            Embed::Diagram if rel.kind.ends_with("/diagramData") => pkg
                .part(&rel.target)
                .and_then(|x| x.map(|x| pictures::diagram_text(&x, limits)).transpose()),
            Embed::Chart if rel.kind.ends_with("/chart") => pkg
                .part(&rel.target)
                .and_then(|x| x.map(|x| pictures::chart_text(&x, limits)).transpose()),
            Embed::Picture if lower.ends_with(".emf") => pkg
                .part_bytes(&rel.target)
                .map(|b| b.map(|b| pictures::emf_text(&b, limits))),
            Embed::Picture if lower.ends_with(".wmf") => pkg
                .part_bytes(&rel.target)
                .map(|b| b.map(|b| pictures::wmf_text(&b, limits))),
            _ => Ok(None),
        };
        result.unwrap_or_else(|e| {
            if let Error::TooLarge(what) = &e {
                pkg.reached.insert(*what);
            }
            warnings.borrow_mut().push(format!("{}: {e}", rel.target));
            None
        })
    };
    text_of(&xml, ctx, limits, out, &mut load, embedded.then_some(part))?;
    Ok(())
}

/// Everything under an `embeddings/` folder plus imported chunks (`w:altChunk`, 17.17.2.1), with
/// the content type the package declares for it. Listed only.
fn embedded_files<R: Read + Seek>(pkg: &mut Package<R>, alt_chunks: &[String]) -> Vec<Embedded> {
    let (over, def) = pkg.content_types();
    let mut names = pkg.names_where(|n| n.to_ascii_lowercase().contains("/embeddings/"));
    for a in alt_chunks {
        if let Some(stored) = pkg.stored_name(a).cloned()
            && !names.contains(&stored)
        {
            names.push(stored);
        }
    }
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let lower = name.to_ascii_lowercase();
            let ext = lower.rsplit('.').next().unwrap_or("");
            let content_type = over
                .get(&format!("/{lower}"))
                .or_else(|| def.get(ext))
                .cloned()
                .unwrap_or_default();
            let size = pkg.claimed_size(&name);
            Embedded {
                name,
                content_type,
                size,
            }
        })
        .collect()
}
