//! A reader for the text of PDF files (ISO 32000); see README.md.

mod cff;
mod cmap;
mod cmapdata;
mod content;
mod crypt;
mod doc;
mod enc;
mod extras;
mod filters;
mod font;
mod meta;
mod obj;
mod pages;
mod rtl;
mod truetype;

use jsr_record::{Mark, MarkKind};
pub use rtl::letters_by_direction;
use std::fmt;

pub const VERSION: &str = "4";
/// The revision of this reader's readings within `VERSION`: a reading made under another
/// revision is read again. A top-level reading's maker names it after the evidence format
/// (`pdf 4-e5.8`), and so does the closure of embedded readings the container and Office host
/// makers name (`pdf 4.8`), since a revision may change text. 1: ActualText replacements are
/// never placed nor assessed. 2: a replacement wrapping no drawn glyph keeps its text, and no
/// run of a reordered line covers a replacement. 3: a replacement is an opaque segment of the
/// text, written as it is; ordering and hyphen joining stop at it. 4: a replacement keeps its
/// tabs and carriage returns and may be a paragraph of white space alone; an embedded reading
/// is the same as a top-level one. 5: a replacement of white space alone is written where it
/// falls, in place of a separating space, and breaks no line; a file whose text is such a
/// replacement alone is read in full, not empty. 6: no position of the text is kept; what was
/// painted under a replacement without glyphs is followed more simply, to order it.
/// 7: separately painted spacing accents over their base are read as accented letters.
/// 8: plain visible letterpress words retain their physical spacing when the producer
/// cancels a single literal space completely; uncertain ink and layers keep their spelled boundary.
/// 10: selected display captions of directly addressed single-choice form widgets, in a
/// top-level reading only. 11: letter-spaced (tracked) words read as words, in a top-level
/// reading only. 12: lines of right-to-left scripts are put in reading order from where their
/// letters stand, in a top-level reading only.
pub const REVISION: &str = "12";
/// The revision of an embedded reading (`extract_bytes_in` with `top` false), whose text has
/// not changed since revision 8.
pub const EMBEDDED_REVISION: &str = "8";
use std::time::{Duration, Instant};

/// Largest input accepted (the app's: 100 MiB).
pub const MAX_INPUT: u64 = 100 << 20;
/// Output beyond this many characters is cut (the app's: 10,485,760).
pub const MAX_CHARS: usize = 10_485_760;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Extracted {
    pub text: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub pages: usize,
    /// Reached physical pages (some content may have been skipped at a bound), after
    /// header/footer removal and before output cuts.
    /// Each entry holds the one-based physical page number and its paragraphs.
    pub page_text: Vec<(usize, Vec<String>)>,
    pub truncated: bool,
    pub warnings: Vec<String>,
    pub bounds: Vec<(String, u64)>,
    pub marks: Vec<Mark>,
    /// Names of attached files; listed, not read.
    pub attachments: Vec<String>,
    /// Whether replacement text (ActualText) was read: then a `text` of white space alone is text.
    pub replaced: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    TooLarge,
    NotPdf,
    NeedsPassword,
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooLarge => write!(f, "larger than {MAX_INPUT} bytes"),
            Error::NotPdf => write!(f, "not a PDF"),
            Error::NeedsPassword => write!(f, "encrypted with a password"),
            Error::Io(e) => write!(f, "io: {e}"),
        }
    }
}

impl std::error::Error for Error {}

pub fn extract_file(path: &std::path::Path, budget: Duration) -> Result<Extracted, Error> {
    let md = std::fs::metadata(path).map_err(|e| Error::Io(e.to_string()))?;
    if md.len() > MAX_INPUT {
        return Err(Error::TooLarge);
    }
    let buf = std::fs::read(path).map_err(|e| Error::Io(e.to_string()))?;
    extract_bytes(buf, budget)
}

/// Text of a PDF given as bytes. `budget` bounds the time spent: from that moment no object is
/// loaded, no stream decoded and no content operator run, so every remaining step ends; what was
/// read so far is returned, marked truncated.
pub fn extract_bytes(buf: Vec<u8>, budget: Duration) -> Result<Extracted, Error> {
    extract_bytes_in(buf, budget, true)
}

/// As `extract_bytes`; `top` is false for a PDF read inside a container or an Office file,
/// which then reads as `EMBEDDED_REVISION`: no captions of chosen form options.
pub fn extract_bytes_in(buf: Vec<u8>, budget: Duration, top: bool) -> Result<Extracted, Error> {
    #[cfg(feature = "planted")]
    let top = top || std::env::var("JSR_PLANT").ok().as_deref() == Some("pdf-captions-embedded");
    let deadline = Instant::now() + budget;
    if buf.len() as u64 > MAX_INPUT {
        return Err(Error::TooLarge);
    }
    let head = buf.get(..buf.len().min(1024)).unwrap_or(&[]);
    if !head.windows(5).any(|w| w == b"%PDF-") {
        return Err(Error::NotPdf);
    }
    let d = doc::Doc::load(buf, deadline);
    if d.needs_password {
        return Err(Error::NeedsPassword);
    }
    let mut warnings = Vec::new();
    let (title, author) = meta::title_author(&d);
    let pages = d.pages();
    let mut it = content::Interp::new(&d, deadline);
    it.nameless = top;
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("pdf-nameless-marks-dropped") {
        it.nameless = false;
    }
    let mut truncated = false;
    let mut per_page: Vec<Vec<String>> = Vec::new();
    let mut replaced = false;
    let mut total = 0usize;
    let mut complete_pages = Vec::new();
    for (i, p) in pages.iter().enumerate() {
        it.glyphs.clear();
        it.run_page(p);
        let arrange = top;
        #[cfg(feature = "planted")]
        let arrange =
            arrange || std::env::var("JSR_PLANT").as_deref() == Ok("pdf-rtl-lines-embedded");
        if arrange {
            rtl::arrange(&mut it.glyphs);
        }
        let (raw, segs) = content::layout_segments(&it.glyphs, top);
        let mut paras = Vec::with_capacity(raw.len());
        for (raw, segs) in raw.iter().zip(&segs) {
            let (text, replacement) = content::paragraph(raw, segs, &it.glyphs);
            paras.push(text);
            replaced |= replacement;
        }
        let extra = extras::annotations(&d, p);
        if !extra.is_empty() {
            paras.push(extra.join("\n"));
        }
        total += paras.iter().map(|p| p.len()).sum::<usize>();
        per_page.push(paras);
        complete_pages.push(false);
        if total > MAX_CHARS * 4 {
            d.cap("page text bytes (41943040)");
            truncated = true;
            break;
        }
        if it.stopped {
            let why = if it.capped {
                "content bound"
            } else {
                "time budget"
            };
            warnings.push(format!(
                "stopped at page {} of {} ({why})",
                i + 1,
                pages.len()
            ));
            truncated = true;
            break;
        }
        complete_pages[i] = !d.over();
    }
    pages::remove_headers_footers(&mut per_page, pages.len());
    let title_bytes = title.as_ref().map_or(0, |t| t.len() + 2);
    let mut marks = Vec::new();
    let mut body = String::new();
    let mut had_page = false;
    for (i, paras) in per_page.iter().enumerate() {
        if !paras.is_empty() && had_page {
            body.push_str("\n\n");
        }
        marks.push(Mark {
            offset: title_bytes + body.len(),
            kind: MarkKind::Page(i + 1),
        });
        if !paras.is_empty() {
            body.push_str(&paras.join("\n\n"));
            had_page = true;
        }
    }
    let after_pages = title_bytes + body.len();
    let (fields, captions) = extras::form_fields(&d, top);
    if !fields.is_empty() {
        body.push_str("\n\n");
        body.push_str(
            &fields
                .iter()
                .enumerate()
                .map(|(i, f)| format!("{}. {f}", i + 1))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    let attachments = extras::attachment_names(&d, &pages);
    let outline = extras::outline_titles(&d);
    if !outline.is_empty() {
        body.push_str("\n\n");
        body.push_str(
            &outline
                .iter()
                .map(|t| format!("- {t}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    // Keep every original field and outline line in place. In particular a
    // caption must not run into the number of the next form field.
    if !captions.is_empty() {
        body.push_str("\n\n");
        body.push_str(&captions.join("\n"));
    }
    if !fields.is_empty() || !outline.is_empty() {
        marks.push(Mark {
            offset: after_pages,
            kind: MarkKind::AfterPages,
        });
    }
    let mut text = String::new();
    if let Some(t) = &title {
        text.push_str(t);
        text.push_str("\n\n");
    }
    text.push_str(&body);
    if let Some((cut, _)) = text.char_indices().nth(MAX_CHARS) {
        text.truncate(cut);
        d.cap("output characters (10485760)");
        truncated = true;
    }
    if d.over() && !it.stopped {
        warnings.push("time budget spent: the file was not read to the end".into());
        truncated = true;
    }
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").ok().as_deref() == Some("pdf-caps-reported-full") {
        d.caps.borrow_mut().clear();
    }
    for bound in d.caps.borrow().iter() {
        warnings.push(format!("reading cut short: {bound} bound reached"));
        truncated = true;
    }
    let bounds = d
        .caps
        .borrow()
        .iter()
        .filter_map(|s| {
            let (name, value) = s.rsplit_once(" (")?;
            let lowercase = true;
            #[cfg(feature = "planted")]
            let lowercase = lowercase
                && std::env::var("JSR_PLANT").as_deref() != Ok("pdf-uppercase-bound-names");
            let name = if lowercase {
                name.to_ascii_lowercase()
            } else {
                name.to_string()
            };
            Some((
                format!("pdf-{}", name.replace(' ', "-")),
                value.trim_end_matches(')').parse().ok()?,
            ))
        })
        .collect();
    marks.retain(|m| m.offset <= text.len());
    // White space alone is no text, unless a page's replacement text (ActualText) is it.
    if text.trim().is_empty() && (text.is_empty() || !replaced) {
        marks.clear();
    }
    if d.recovered.get() {
        warnings.push("pages recovered by scanning; page numbers are in recovery order".into());
    }
    let page_text = per_page
        .into_iter()
        .zip(complete_pages)
        .enumerate()
        .filter_map(|(i, (paragraphs, complete))| complete.then_some((i + 1, paragraphs)))
        .collect();
    Ok(Extracted {
        text,
        title,
        author,
        pages: pages.len(),
        page_text,
        truncated,
        warnings,
        attachments,
        bounds,
        marks,
        replaced,
    })
}
