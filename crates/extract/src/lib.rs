//! From a file path to its text; the only place that knows which reader serves which file.
//! See README.md.

mod containers;
pub use containers::{
    Attachment, Inside, LIST_MISMATCH, MailFile, Pictured, attachments, pdf_in, pictures_in,
};
mod notebook;
mod onenote;
mod organizer;
mod photo;
mod plain;
pub mod routing;
pub mod slide_image;
mod tabular;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};

// Return the header through the comma. "Data:Windermere, May" is prose.
// Stop at another colon so scanning many candidate prefixes stays linear.
fn data_header(s: &str) -> Option<&str> {
    if !s.get(..5)?.eq_ignore_ascii_case("data:") {
        return None;
    }
    let rest = &s[5..];
    let end = rest.find(|c: char| matches!(c, ',' | ':') || c.is_whitespace())?;
    if rest.as_bytes()[end] != b',' {
        return None;
    }
    // A calendar may escape the comma separating the payload.
    let mut fields = rest[..end].trim_end_matches('\\').split(';');
    let media = fields.next()?;
    let token = |v: &str| {
        !v.is_empty()
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&b))
    };
    let typed = media
        .split_once('/')
        .is_some_and(|(a, b)| token(a) && token(b));
    (typed || fields.any(|f| f.eq_ignore_ascii_case("base64"))).then_some(&s[..6 + end])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mail,
    Msg,
    Mbox,
    Zip,
    Doc,
    Xls,
    Ppt,
    Docx,
    Xlsx,
    Pptx,
    Odt,
    Ods,
    Odp,
    Html,
    Epub,
    Rtf,
    Pdf,
    Picture,
    Text,
    Code,
    Csv,
    Tsv,
    Json,
    Calendar,
    Contact,
    Notebook,
    WebArchive,
    Unlabelled,
    /// A OneNote section, read only as a file of its own (`routing::TOP_LEVEL_KINDS`).
    OneNote,
    /// Apple Pages, Numbers and Keynote (2013 and later), read only as files of their own.
    Pages,
    Numbers,
    Keynote,
    /// An Outlook data file, read only as a file of its own, as a mailbox.
    Pst,
}

impl Kind {
    pub fn version(self) -> &'static str {
        #[cfg(feature = "planted")]
        if self == Self::Html
            && std::env::var("JSR_PLANT").as_deref() == Ok("shared-html-only-version-changed")
        {
            return "3";
        }
        #[cfg(feature = "planted")]
        if self == Self::Odt
            && std::env::var("JSR_PLANT").as_deref() == Ok("shared-odt-only-version-changed")
        {
            return "3";
        }
        #[cfg(feature = "planted")]
        if self == Self::Doc && std::env::var("JSR_PLANT").as_deref() == Ok("cfb-change-one-maker")
        {
            return "4";
        }
        match self {
            // 13: ISO and KOI8 character sets beyond Latin-1.
            Self::Mail => "13",
            // 13: a mailbox over the text bound keeps its newest mails. 14: ISO and KOI8
            // character sets beyond Latin-1. 15: read on its own, it is read from the file up to
            // 4 GiB, and mails Thunderbird deleted are left out.
            Self::Mbox => "15",
            Self::Zip => "10",
            Self::Msg => "7",
            Self::Pdf => jsr_pdf::VERSION,
            // 2: read on its own, it keeps when and near which town it was taken.
            Self::Picture => "2",
            Self::Doc => jsr_office::doc::VERSION,
            Self::Docx => jsr_office::VERSION,
            Self::Xls => jsr_office::xls::VERSION,
            Self::Xlsx => jsr_office::xlsx::VERSION,
            Self::Ppt => jsr_office::ppt::VERSION,
            Self::Pptx => jsr_office::pptx::VERSION,
            Self::Odt => jsr_office::odt::VERSION,
            Self::Ods => jsr_office::ods::VERSION,
            Self::Odp => jsr_office::odp::VERSION,
            Self::Calendar | Self::Notebook => "4",
            Self::Contact => "5",
            Self::WebArchive => "3",
            Self::Unlabelled => "1",
            Self::OneNote => onenote::VERSION,
            Self::Pages | Self::Numbers | Self::Keynote => jsr_office::iwork::VERSION,
            Self::Pst => jsr_office::pst::VERSION,
            Self::Text => plain::TEXT_VERSION,
            Self::Code => plain::VERSION,
            Self::Html => jsr_office::html::VERSION,
            Self::Epub => jsr_office::epub::VERSION,
            Self::Rtf => jsr_office::rtf::VERSION,
            Self::Csv => tabular::CSV_VERSION,
            Self::Tsv => tabular::TSV_VERSION,
            Self::Json => plain::JSON_VERSION,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Mail => "mail",
            Self::Msg => "msg",
            Self::Mbox => "mbox",
            Self::Zip => "zip",
            Self::Pdf => "pdf",
            Self::Picture => "picture",
            Self::Doc => "doc",
            Self::Docx => "docx",
            Self::Xls => "xls",
            Self::Xlsx => "xlsx",
            Self::Ppt => "ppt",
            Self::Pptx => "pptx",
            Self::Odt => "odt",
            Self::Ods => "ods",
            Self::Odp => "odp",
            Self::Calendar => "calendar",
            Self::Contact => "contact",
            Self::Notebook => "notebook",
            Self::WebArchive => "mhtml",
            Self::Unlabelled => "plain-note",
            Self::OneNote => "onenote",
            Self::Pages => "pages",
            Self::Numbers => "numbers",
            Self::Keynote => "keynote",
            Self::Pst => "pst",
            Self::Text => "text",
            Self::Code => "code",
            Self::Html => "html",
            Self::Epub => "epub",
            Self::Rtf => "rtf",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Json => "json",
        }
    }
    /// The identity of an embedded reading of this kind, as the container and Office host
    /// makers' closure names it: name and version, and a PDF's embedded revision
    /// (`jsr_pdf::EMBEDDED_REVISION`), which may change its text.
    pub fn embedded(self) -> String {
        match self {
            // Only top-level containers list attachments. Their embedded
            // readings are unchanged, including those reached from Office.
            Self::Mail | Self::Mbox => format!("{} 10", self.name()),
            Self::Zip => "zip 9".into(),
            Self::Msg => "msg 6".into(),
            Self::Pdf => format!(
                "{} {}.{}",
                self.name(),
                self.version(),
                jsr_pdf::EMBEDDED_REVISION
            ),
            // Telephone labels of old vCards are read only in a top-level contact.
            Self::Contact => "contact 4".into(),
            // The day and town of a photo are kept only for a top-level picture.
            Self::Picture => "picture 1".into(),
            // UTF-16 without a mark and Cyrillic pages are guessed only in a top-level file.
            Self::Text | Self::Code => format!("{} 2", self.name()),
            _ => format!("{} {}", self.name(), self.version()),
        }
    }
    /// The identity of a top-level reading. A reader whose top-level readings carry an
    /// evidence part adds `-e<evidence version>` to its version: an embedded reading (inside a
    /// container or an Office file) keeps no evidence: `embedded` names it.
    pub fn maker(self) -> String {
        // An Outlook data file reads its attachments with every other reader, as a mailbox does.
        if self.is_container() || self.is_office_host() || self == Self::Pst {
            let m = containers::maker(self);
            let m = if self.evidence() {
                // An Excel reading also names the revision of its hidden ranges.
                let revision = match self {
                    Kind::Xlsx => format!(".{}", jsr_office::xlsx::REVISION),
                    // Pictures on slides add work only to a top-level native reading.
                    // An embedded presentation still returns the exact same native text.
                    Kind::Pptx => ".1".into(),
                    // A top-level Word file keeps header cells no answer repeats.
                    Kind::Docx => ".1".into(),
                    _ => String::new(),
                };
                format!("{m}-e{}{revision}", jsr_record::EVIDENCE)
            } else {
                m
            };
            // Only top-level readings store the source map. Embedded text is unchanged.
            // `-d2`: a workbook read on its own shows Excel's built-in dates, and dates written with
            // dots (DD.MM.YYYY), as dates.
            // `-s1`: a spreadsheet read on its own reads large sheets whole (rows as they close).
            match self {
                Self::Zip => format!("{m}-l1"),
                Self::Xlsx | Self::Xls => format!("{m}-d2-l2"),
                Self::Ods => format!("{m}-s1-l2"),
                _ => m,
            }
        } else if self == Self::Html && !containers::plant("web-older-charsets-unnamed") {
            // Only a page of its own is read in the character sets of mails and text files.
            format!("{} {}-c1", self.name(), self.version())
        } else if self == Self::Calendar {
            // Only a standalone calendar stores the optional authored event location.
            format!("{} {}-l1", self.name(), self.version())
        } else if self.evidence() {
            // A PDF reading also names its revision.
            let revision = match self {
                Kind::Pdf => format!(".{}", jsr_pdf::REVISION),
                _ => String::new(),
            };
            format!(
                "{} {}-e{}{revision}",
                self.name(),
                self.version(),
                jsr_record::EVIDENCE
            )
        } else {
            format!("{} {}", self.name(), self.version())
        }
    }
    /// Whether a top-level reading of this kind may carry an evidence part.
    pub fn evidence(self) -> bool {
        matches!(
            self,
            Self::Pdf | Self::Pptx | Self::Docx | Self::Xlsx | Self::Ods
        )
    }
    pub fn is_office_host(self) -> bool {
        matches!(
            self,
            Self::Doc
                | Self::Xls
                | Self::Ppt
                | Self::Docx
                | Self::Xlsx
                | Self::Pptx
                | Self::Odt
                | Self::Ods
                | Self::Odp
        )
    }
    /// A file of many mails, each read as a message of its own (README, "Mails in a mailbox").
    pub fn is_mailbox(self) -> bool {
        matches!(self, Self::Mbox | Self::Pst)
    }
    pub fn is_container(self) -> bool {
        matches!(
            self,
            Self::Mail | Self::Mbox | Self::Zip | Self::Msg | Self::WebArchive
        )
    }
    /// Only explicit source names/extensions, for a container that may supply its own MIME type.
    fn named(path: &Path) -> Option<Kind> {
        path.file_name()
            .and_then(|name| name.to_str())
            .and_then(routing::whole_name)
            .or_else(|| routing::extension(path.extension()?.to_str()?))
    }
    /// A small suffixless *physical* file may also be tried as an ordinary note.
    pub fn of(path: &Path) -> Option<Kind> {
        Self::named(path)
            .or_else(|| routing::top_level(path.extension()?.to_str()?))
            .or_else(|| routing::extensionless(path.file_name()?.to_str()?))
    }
}

#[derive(Clone, Debug)]
pub struct Limits {
    pub max_input_bytes: u64,
    pub max_chars: usize,
    /// Time for one file; expiration is a circumstance ("time limit reached"), not a
    /// lasting content result. Plain text has no loop that needs it.
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_input_bytes: 100 * 1024 * 1024,
            max_chars: 10_485_760,
            time: Duration::from_secs(60),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Extracted {
    pub kind: Kind,
    pub title: Option<String>,
    pub author: Option<String>,
    pub text: String,
    pub truncated: bool,
    pub bounds: Vec<(String, u64)>,
    pub marks: Vec<jsr_record::Mark>,
    pub to_recognize: Vec<usize>,
    pub attachments: String,
    pub outcome: String,
    pub warnings: Vec<String>,
    /// The `evidence` part of a top-level reading (README); embedded readings keep none.
    pub evidence: Option<String>,
    pub locations: String,
    /// A top-level mailbox's message map, the `field-messages` part (README).
    pub messages: String,
    /// The mails of a top-level mailbox were chosen newest first, by their own dates (README).
    pub newest_mails: bool,
    /// Separate source information for a single complete top-level calendar event; not index text.
    pub event_location: Option<String>,
    /// When and near which town a top-level picture was taken, the `field-photo` part (README).
    pub photo: Option<String>,
    /// A HEIC or HEIF photo, whose pixels only a program of the system can read (README,
    /// "iPhone photos").
    pub heif: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub kind: Option<Kind>,
    pub reason: String,
}

pub fn extract(path: &Path, limits: &Limits) -> Result<Extracted, Failure> {
    let kind = Kind::of(path).ok_or_else(|| Failure {
        kind: None,
        reason: "not a served file type".into(),
    })?;
    let fail = |reason: String| Failure {
        kind: Some(kind),
        reason,
    };
    let mut file = std::fs::File::open(path).map_err(|e| fail(format!("io: {e}")))?;
    let kind = by_content(kind, &mut file).map_err(|e| fail(format!("io: {e}")))?;
    extract_file(file, kind, limits)
}

/// The reason a document read on its own gives when it cannot be read without its password;
/// the window and the PDF reader use the same words.
pub(crate) const PASSWORD: &str = "encrypted with a password";
/// Whether an Office or OpenDocument file that could not be read is saved with a password: an
/// encrypted Office package, or an OpenDocument package whose one part is an encrypted package
/// (LibreOffice since 7.5).
fn password_protected<R: std::io::Read + std::io::Seek>(
    file: &mut R,
    limits: &jsr_office::Limits,
) -> bool {
    use std::io::{Read, SeekFrom};
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(0)).is_err()
        || file
            .take(limits.max_input_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .is_err()
        || bytes.len() as u64 > limits.max_input_bytes
    {
        return false;
    }
    jsr_office::password_protected(&bytes, limits)
        || containers::zip_names(&bytes)
            .is_some_and(|names| names.iter().any(|n| n == "encrypted-package"))
}
/// The kind of an opened file named as `kind`: a file without an extension that begins as a
/// mailbox (`routing::mailbox_head`) is read as one. The file is left at its beginning.
pub fn by_content(kind: Kind, file: &mut std::fs::File) -> std::io::Result<Kind> {
    use std::io::{Read, Seek, SeekFrom};
    if kind != Kind::Unlabelled {
        return Ok(kind);
    }
    let mut head = Vec::new();
    file.take(routing::HEAD_BYTES as u64)
        .read_to_end(&mut head)?;
    file.seek(SeekFrom::Start(0))?;
    Ok(if routing::mailbox_head(&head) {
        Kind::Mbox
    } else {
        kind
    })
}

/// Read only the already-opened input. The helper uses this entry and opens no paths.
pub fn extract_file(
    file: std::fs::File,
    kind: Kind,
    limits: &Limits,
) -> Result<Extracted, Failure> {
    read_file(file, kind, limits, false)
}

/// A fresh, independently bounded fallback when attachment discovery could
/// not finish. Do not spend any of the native reader's resources on scans.
pub fn extract_native_file(
    file: std::fs::File,
    kind: Kind,
    limits: &Limits,
) -> Result<Extracted, Failure> {
    read_file(file, kind, limits, true)
}

fn read_file(
    mut file: std::fs::File,
    kind: Kind,
    limits: &Limits,
    native_only: bool,
) -> Result<Extracted, Failure> {
    use std::io::{Seek, SeekFrom};
    let fail = |reason: String| Failure {
        kind: Some(kind),
        reason,
    };
    let size = file.metadata().map_err(|e| fail(format!("io: {e}")))?.len();
    let bound = routing::input_bound(kind, limits.max_input_bytes);
    if size > bound {
        return Err(fail(format!("over file-bytes: {bound}")));
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|e| fail(format!("io: {e}")))?;
    let deadline = Instant::now() + limits.time;
    let mut dispatch = containers::Dispatch::new(kind, limits, deadline);
    dispatch.native_only = native_only;
    extract_input(file, kind, limits, &dispatch, 1, false)
}

/// Read from an input already positioned at the beginning (the long-lived helper's frame).
/// The caller checks the input size if it is known up front. The readers still enforce their
/// bounds while reading; `deadline` is the file's own time bound.
pub fn extract_stream<R: std::io::Read + std::io::Seek>(
    file: R,
    kind: Kind,
    limits: &Limits,
    deadline: Instant,
) -> Result<Extracted, Failure> {
    let dispatch = containers::Dispatch::new(kind, limits, deadline);
    extract_input(file, kind, limits, &dispatch, 1, false)
}

/// The right-to-left letters a mostly right-to-left page of fewer than ten words has at least
/// when it is not recognized. Until revision 12 of the PDF reader such words fell to pieces, and
/// these pages passed the ten; whole, one line of a picture book does not.
const RIGHT_TO_LEFT_LETTERS: usize = 14;

/// Whether a page is mostly right-to-left and has text enough without ten words.
fn lettered_right_to_left(paragraphs: &[String]) -> bool {
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("pdf-recognize-short-rtl-pages") {
        return false;
    }
    let (own, other) = paragraphs
        .iter()
        .map(|p| jsr_pdf::letters_by_direction(p))
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    own >= RIGHT_TO_LEFT_LETTERS && own > other
}

fn extract_input<R: std::io::Read + std::io::Seek>(
    mut file: R,
    kind: Kind,
    limits: &Limits,
    dispatch: &containers::Dispatch<'_>,
    level: u64,
    unicode: bool,
) -> Result<Extracted, Failure> {
    use std::io::{Read, SeekFrom};
    let deadline = dispatch.deadline;
    let fail = |reason: String| Failure {
        kind: Some(kind),
        reason,
    };
    let run = || -> Result<Extracted, Failure> {
        if matches!(kind, Kind::Doc | Kind::Xls) {
            let mut magic = [0; 8];
            let n = (&mut file)
                .take(8)
                .read(&mut magic)
                .map_err(|e| fail(format!("io: {e}")))?;
            file.seek(SeekFrom::Start(0))
                .map_err(|e| fail(format!("io: {e}")))?;
            if &magic[..n] != jsr_office::cfb::MAGIC {
                let mut bytes = Vec::new();
                (&mut file)
                    .take(limits.max_input_bytes.saturating_add(1))
                    .read_to_end(&mut bytes)
                    .map_err(|e| fail(format!("io: {e}")))?;
                if bytes.len() as u64 > limits.max_input_bytes {
                    return Err(fail(format!("over file-bytes: {}", limits.max_input_bytes)));
                }
                if let Some(result) = dispatch.legacy(&bytes, kind, limits, level)? {
                    return Ok(result);
                }
                file.seek(SeekFrom::Start(0))
                    .map_err(|e| fail(format!("io: {e}")))?;
            }
        }
        let mut to_recognize = Vec::new();
        let mut evidence = jsr_record::Evidence::default();
        // Whether white space alone is a PDF's own replacement text.
        let mut replaced = false;
        let mut locations = String::new();
        let mut event_location = None;
        let mut photo = None;
        let mut heif = false;
        let (title, author, text, truncated, mut warnings, mut bounds, mut marks, reader_chars_cut) =
            match kind {
                // A mailbox read on its own is read from the file, one mail at a time.
                Kind::Mbox
                    if level == 1
                        && dispatch.first_kind() == kind
                        && !containers::plant("mailbox-read-whole") =>
                {
                    return containers::read_mailbox(file, limits, dispatch);
                }
                Kind::Pst => return containers::read_mailbox(file, limits, dispatch),
                Kind::Mail | Kind::Mbox | Kind::Zip | Kind::Msg | Kind::WebArchive => {
                    let mut bytes = Vec::new();
                    (&mut file)
                        .take(limits.max_input_bytes.saturating_add(1))
                        .read_to_end(&mut bytes)
                        .map_err(|e| fail(format!("io: {e}")))?;
                    if bytes.len() as u64 > limits.max_input_bytes {
                        return Err(fail(format!("over file-bytes: {}", limits.max_input_bytes)));
                    }
                    return containers::read(&bytes, kind, limits, dispatch, level, level == 1);
                }
                Kind::Doc
                | Kind::Xls
                | Kind::Ppt
                | Kind::Docx
                | Kind::Xlsx
                | Kind::Pptx
                | Kind::Html
                | Kind::Rtf
                | Kind::Epub
                | Kind::Odt
                | Kind::Ods
                | Kind::Odp
                | Kind::Pages
                | Kind::Numbers
                | Kind::Keynote => {
                    let l = jsr_office::Limits {
                        max_chars: limits.max_chars,
                        max_input_bytes: if matches!(
                            kind,
                            Kind::Rtf
                                | Kind::Odt
                                | Kind::Ods
                                | Kind::Odp
                                | Kind::Doc
                                | Kind::Xls
                                | Kind::Ppt
                                // Only the small text archives are unpacked, not the pictures.
                                | Kind::Pages
                                | Kind::Numbers
                                | Kind::Keynote
                        ) {
                            limits.max_input_bytes
                        } else {
                            jsr_office::Limits::default().max_input_bytes
                        },
                        deadline: Some(deadline),
                        ..jsr_office::Limits::default()
                    };
                    let d = match kind {
                        Kind::Doc => {
                            jsr_office::doc::read_with(&mut file, &l, Some(dispatch.access(level)))
                        }
                        // A page of its own is read in the older character sets, too.
                        Kind::Html
                            if level == 1 && dispatch.first_kind() == kind
                                || containers::plant("web-older-charsets-embedded") =>
                        {
                            jsr_office::html::read_alone(&mut file, &l)
                        }
                        Kind::Html => jsr_office::html::read(&mut file, &l),
                        Kind::Epub => jsr_office::epub::read(&mut file, &l),
                        Kind::Pages => jsr_office::iwork::read(&mut file, &l, "pages"),
                        Kind::Numbers => jsr_office::iwork::read(&mut file, &l, "numbers"),
                        Kind::Keynote => jsr_office::iwork::read(&mut file, &l, "keynote"),
                        Kind::Rtf => jsr_office::rtf::read(&mut file, &l),
                        Kind::Xls | Kind::Xlsx => {
                            let mut access = dispatch.access(level);
                            // A workbook read on its own shows Excel's built-in dates as dates.
                            access.top = level == 1
                                && dispatch.first_kind() == kind
                                && !containers::plant("spreadsheet-dates-unread")
                                || containers::plant("spreadsheet-dates-embedded");
                            if kind == Kind::Xls {
                                jsr_office::xls::read_with(&mut file, &l, Some(access))
                            } else {
                                jsr_office::xlsx::read_with(&mut file, &l, Some(access))
                            }
                        }
                        Kind::Ppt => {
                            jsr_office::ppt::read_with(&mut file, &l, Some(dispatch.access(level)))
                        }
                        Kind::Pptx => {
                            jsr_office::pptx::read_with(&mut file, &l, Some(dispatch.access(level)))
                        }
                        Kind::Odt => {
                            jsr_office::odt::read_with(&mut file, &l, Some(dispatch.access(level)))
                        }
                        Kind::Ods => {
                            let mut access = dispatch.access(level);
                            // A spreadsheet read on its own reads its rows as they close.
                            access.top = level == 1
                                && dispatch.first_kind() == kind
                                && !containers::plant("ods-stream-unread")
                                || containers::plant("ods-stream-embedded");
                            jsr_office::ods::read_with(&mut file, &l, Some(access))
                        }
                        Kind::Odp => {
                            jsr_office::odp::read_with(&mut file, &l, Some(dispatch.access(level)))
                        }
                        _ => {
                            let mut access = dispatch.access(level);
                            // A top-level Word file keeps the header cells no answer follows.
                            access.top = level == 1 && dispatch.first_kind() == kind
                                || containers::plant("docx-headers-embedded");
                            jsr_office::read_with(&mut file, &l, Some(access))
                        }
                    }
                    .map_err(|e| {
                        // A document read on its own that has a password says so, as a PDF does.
                        let reason = e.to_string();
                        let top = level == 1
                            && dispatch.first_kind() == kind
                            && !containers::plant("password-said-unreadable");
                        if top
                            && kind != Kind::Html
                            && kind != Kind::Rtf
                            && kind != Kind::Epub
                            && (reason.contains("password-protected")
                                || password_protected(&mut file, &l))
                        {
                            fail(PASSWORD.into())
                        } else {
                            fail(reason)
                        }
                    })?;
                    if level == 1 && matches!(kind, Kind::Xls | Kind::Xlsx | Kind::Ods) {
                        locations = d.locations;
                    }
                    if level == 1 && kind == Kind::Pptx {
                        to_recognize = d.pictured_slides;
                    }
                    evidence.hidden = d.hidden;
                    (
                        d.title,
                        d.author,
                        d.text,
                        d.truncated,
                        d.warnings,
                        d.bounds,
                        d.marks,
                        d.chars_cut,
                    )
                }
                Kind::Pdf => {
                    let mut bytes = Vec::new();
                    (&mut file)
                        .take(limits.max_input_bytes.saturating_add(1))
                        .read_to_end(&mut bytes)
                        .map_err(|e| fail(format!("io: {e}")))?;
                    if bytes.len() as u64 > limits.max_input_bytes {
                        return Err(fail(format!("over file-bytes: {}", limits.max_input_bytes)));
                    }
                    let d = jsr_pdf::extract_bytes_in(
                        bytes,
                        deadline.saturating_duration_since(Instant::now()),
                        level == 1 && dispatch.first_kind() == kind,
                    )
                    .or_else(|e| match e {
                        jsr_pdf::Error::TooLarge => Ok(jsr_pdf::Extracted {
                            truncated: true,
                            bounds: vec![("pdf-input-bytes".into(), jsr_pdf::MAX_INPUT)],
                            warnings: vec![
                                "reading incomplete: PDF input bytes bound reached".into(),
                            ],
                            ..jsr_pdf::Extracted::default()
                        }),
                        other => Err(other),
                    })
                    .map_err(|e| fail(e.to_string()))?;
                    if d.truncated && d.bounds.is_empty() {
                        return Err(fail("time limit reached".into()));
                    }
                    replaced = d.replaced;
                    for (number, paragraphs) in &d.page_text {
                        let mut words = 0;
                        // The earlier count: which pages are recognized does not change with
                        // the words the index stores (tokenize README).
                        for paragraph in paragraphs {
                            #[cfg(feature = "planted")]
                            if std::env::var("JSR_PLANT").as_deref() == Ok("page-words-split") {
                                jsr_tokenize::for_each(paragraph, |_, _| words += 1);
                                continue;
                            }
                            words += jsr_tokenize::count_in_runs(paragraph);
                        }
                        if words == 0 {
                            evidence.bare.push(*number as u64);
                        }
                        let sparse = words < 10
                            && (words == 0
                                || level != 1
                                || dispatch.first_kind() != kind
                                || !lettered_right_to_left(paragraphs));
                        #[cfg(feature = "planted")]
                        let sparse = sparse
                            || std::env::var("JSR_PLANT").as_deref()
                                == Ok("pdf-recognize-wordy-pages");
                        if sparse {
                            to_recognize.push(*number);
                        }
                    }
                    #[cfg(feature = "planted")]
                    if std::env::var("JSR_PLANT").as_deref() == Ok("pdf-recognition-list-dropped") {
                        to_recognize.clear();
                    }
                    (
                        d.title,
                        d.author,
                        d.text,
                        d.truncated,
                        d.warnings,
                        d.bounds,
                        d.marks,
                        false,
                    )
                }
                Kind::Picture
                | Kind::Text
                | Kind::Code
                | Kind::Json
                | Kind::Calendar
                | Kind::Contact
                | Kind::Notebook
                | Kind::OneNote
                | Kind::Unlabelled => {
                    let bound = if kind == Kind::Unlabelled {
                        limits.max_input_bytes.min(routing::NOTE_BYTES)
                    } else {
                        limits.max_input_bytes
                    };
                    let mut bytes = Vec::new();
                    (&mut file)
                        .take(bound.saturating_add(1))
                        .read_to_end(&mut bytes)
                        .map_err(|e| fail(format!("io: {e}")))?;
                    if bytes.len() as u64 > bound {
                        if kind == Kind::Unlabelled && bound == routing::NOTE_BYTES {
                            return Err(fail(
                                "suffixless file exceeds the 1 MiB plain-note limit".into(),
                            ));
                        }
                        return Err(fail(format!("over file-bytes: {}", limits.max_input_bytes)));
                    }
                    let mut visible_title = None;
                    let mut notes = Vec::new();
                    let mut incomplete_picture = false;
                    let text = if matches!(kind, Kind::Calendar | Kind::Contact) {
                        let reading = organizer::read(
                            &bytes,
                            kind,
                            limits.max_chars,
                            deadline,
                            // The file itself, not one attached to a mail or held in an
                            // archive (those are read at level 1 as well).
                            level == 1 && dispatch.first_kind() == kind,
                        )
                        .map_err(fail)?;
                        visible_title = reading.title;
                        notes = reading.notes;
                        event_location = reading.event_location;
                        reading.text
                    } else if kind == Kind::Unlabelled {
                        match plain::unlabelled(&bytes) {
                            Some(text) => text,
                            None => {
                                notes.push(
                                    "No extension and not plain Unicode text: filename only."
                                        .into(),
                                );
                                String::new()
                            }
                        }
                    } else if kind == Kind::Notebook {
                        let (body, warnings) =
                            notebook::read(&bytes, limits.max_chars, deadline).map_err(fail)?;
                        notes = warnings;
                        body
                    } else if kind == Kind::OneNote {
                        let (body, warnings) =
                            onenote::read(&bytes, limits.max_chars, deadline).map_err(fail)?;
                        notes = warnings;
                        body
                    } else if kind == Kind::Picture {
                        let pages = jsr_pictures::page_count(&bytes).map_err(|e| match e {
                            jsr_pictures::Error::Failed(reason) => fail(reason),
                            other => fail(other.to_string()),
                        })?;
                        #[cfg(feature = "planted")]
                        let pages = if std::env::var("JSR_PLANT").as_deref()
                            == Ok("picture-page-count-wrong")
                        {
                            pages.saturating_sub(1)
                        } else {
                            pages
                        };
                        heif = jsr_pictures::is_heif(&bytes);
                        let cut_photo = heif
                            && jsr_pictures::heif_incomplete(&bytes)
                            && !containers::plant("cut-photo-not-told");
                        let warning = cut_photo.then_some("incomplete HEIC: picture data missing");
                        if let Some(warning) = warning.or_else(|| jpeg_warning(&bytes)) {
                            notes.push(warning.into());
                            incomplete_picture = true;
                        }
                        to_recognize.extend(1..=pages);
                        if level == 1 && dispatch.first_kind() == kind {
                            photo = photo::told(&bytes);
                        }
                        String::new()
                    } else {
                        // A text file read on its own may be UTF-16 without a mark or Cyrillic.
                        let guess = matches!(kind, Kind::Text | Kind::Code)
                            && level == 1
                            && dispatch.first_kind() == kind
                            && !containers::plant("text-guess-unread")
                            || containers::plant("text-guess-embedded");
                        let text = if guess {
                            plain::decode_guessed(&bytes)
                        } else {
                            plain::decode(&bytes)
                        }
                        .ok_or_else(|| fail("binary content".into()))?;
                        if kind == Kind::Json {
                            plain::unescape_json(&text)
                        } else if let Some(invoice) = (kind == Kind::Text
                            && guess
                            && !containers::plant("invoice-read-as-xml"))
                        .then(|| {
                            // An electronic invoice read on its own reads like an invoice.
                            let l = jsr_office::Limits {
                                max_chars: limits.max_chars,
                                deadline: Some(deadline),
                                ..jsr_office::Limits::default()
                            };
                            jsr_office::invoice::read(&text, &l)
                        })
                        .flatten()
                        {
                            visible_title = Some(invoice.title);
                            invoice.text
                        } else {
                            text
                        }
                    };
                    (
                        visible_title,
                        None,
                        text,
                        incomplete_picture,
                        notes,
                        Vec::new(),
                        Vec::new(),
                        false,
                    )
                }
                Kind::Csv | Kind::Tsv => {
                    let mut bytes = Vec::new();
                    (&mut file)
                        .take(limits.max_input_bytes.saturating_add(1))
                        .read_to_end(&mut bytes)
                        .map_err(|e| fail(format!("io: {e}")))?;
                    if bytes.len() as u64 > limits.max_input_bytes {
                        return Err(fail(format!("over file-bytes: {}", limits.max_input_bytes)));
                    }
                    let d = tabular::read(&bytes, kind, limits, deadline, unicode)?;
                    (
                        None,
                        None,
                        d.text,
                        d.truncated,
                        d.warnings,
                        d.bounds,
                        d.marks,
                        d.chars_cut,
                    )
                }
            };
        #[cfg(feature = "planted")]
        let text = if kind == Kind::Rtf
            && std::env::var("JSR_PLANT").as_deref() == Ok("rtf-reading-changed")
        {
            format!("{text} changed")
        } else {
            text
        };
        if kind.is_office_host() {
            for (name, _) in &mut bounds {
                if name.ends_with("-embed-bytes") {
                    *name = format!("{}-embed-bytes", dispatch.access(level).prefix);
                }
            }
        }
        for (name, value) in &bounds {
            warnings.push(format!("reading incomplete: {name}={value} bound reached"));
        }
        let (text, cut) = cap(text, limits.max_chars);
        let chars_cut = cut || reader_chars_cut;
        let outcome = if chars_cut {
            warnings.push(format!(
                "reading incomplete: chars={} bound reached",
                limits.max_chars
            ));
            "cut chars".to_string()
        } else if kind == Kind::Picture && truncated {
            // A cut carries a text part, even when empty. Give composition
            // the page mark where it must insert the recognized lines.
            bounds.push(("picture-incomplete".into(), 1));
            marks.push(jsr_record::Mark {
                offset: 0,
                kind: jsr_record::MarkKind::Page(1),
            });
            #[cfg(feature = "planted")]
            if std::env::var("JSR_PLANT").as_deref() == Ok("picture-cut-loses-ocr") {
                marks.clear();
            }
            "cut picture-incomplete".into()
        } else if kind.is_office_host()
            && bounds.iter().any(|(name, _)| name == "file-bytes")
            && !text.is_empty()
        {
            "cut file-bytes".into()
        } else if let Some((name, _)) = bounds.first() {
            format!("{} {name}", if text.is_empty() { "over" } else { "cut" })
        } else if text.trim().is_empty() && (text.is_empty() || !replaced) {
            "no-text".into()
        } else {
            "full".into()
        };
        if chars_cut
            && matches!(
                kind,
                Kind::Html
                    | Kind::Rtf
                    | Kind::Epub
                    | Kind::Odt
                    | Kind::Ods
                    | Kind::Odp
                    | Kind::Doc
                    | Kind::Xls
                    | Kind::Ppt
            )
        {
            bounds.push(("chars".into(), limits.max_chars as u64));
            bounds.sort();
        }
        marks.retain(|m| {
            m.offset <= text.len()
                && (!matches!(kind, Kind::Html | Kind::Rtf | Kind::Epub) || m.offset < text.len())
        });
        if outcome == "no-text" || outcome.starts_with("over ") {
            marks.clear();
        }
        // Only a top-level reading keeps evidence; its offsets index the text as stored.
        let stored = if outcome == "full" || outcome.starts_with("cut ") {
            text.as_str()
        } else {
            ""
        };
        let evidence = (level == 1).then(|| evidence.encode(stored)).flatten();
        Ok(Extracted {
            kind,
            title,
            author,
            text,
            truncated: truncated || cut,
            warnings,
            bounds,
            marks,
            to_recognize,
            attachments: String::new(),
            event_location: event_location.filter(|_| level == 1 && outcome == "full"),
            photo,
            heif,
            outcome,
            evidence,
            locations,
            messages: String::new(),
            newest_mails: false,
        })
    };
    // The one place a reader's panic is caught: it is a defect, reported as a failure.
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Err(fail("panic".into())))
}

/// After a successful header probe. The tolerant decoder can fill missing
/// rows with grey. Skip length-delimited headers (including EXIF thumbnails)
/// and look for the end marker anywhere after the start of the first scan.
/// Unfamiliar framing gets the decoder's usual treatment. Never reject pixels.
fn jpeg_warning(bytes: &[u8]) -> Option<&'static str> {
    let mut rest = bytes.strip_prefix(b"\xff\xd8")?;
    if rest.ends_with(b"\xff\xd9") {
        return None;
    }
    loop {
        rest = rest.strip_prefix(&[0xff])?;
        while let Some(tail) = rest.strip_prefix(&[0xff]) {
            rest = tail;
        }
        let (&marker, segment) = rest.split_first()?;
        let length = usize::from(u16::from_be_bytes(segment.get(..2)?.try_into().ok()?));
        if length < 2 {
            return None;
        }
        rest = segment.get(length..)?;
        if marker == 0xda {
            return (!rest.windows(2).rev().any(|pair| pair == b"\xff\xd9"))
                .then_some("incomplete JPEG: missing end marker");
        }
    }
}

fn cap(text: String, max: usize) -> (String, bool) {
    match text.char_indices().nth(max) {
        Some((i, _)) => (text.get(..i).unwrap_or("").to_string(), true),
        None => (text, false),
    }
}

/// The text of a file read on its own, as the index decodes it; none for binary contents.
pub fn decode_text(bytes: &[u8]) -> Option<String> {
    plain::decode_guessed(bytes)
}

fn plant(_name: &str) -> bool {
    #[cfg(feature = "planted")]
    return std::env::var("JSR_PLANT").as_deref() == Ok(_name);
    #[cfg(not(feature = "planted"))]
    false
}

/// A calendar, contacts or a notebook laid out to be read. Only for looking at: what the search
/// knows of such a file stays what `extract` says. Nothing when it can't be laid out.
pub fn laid_out(
    kind: &str,
    bytes: &[u8],
    limits: &jsr_office::Limits,
) -> Option<jsr_office::form::Form> {
    match kind {
        "calendar" => organizer::shown::calendar(bytes, limits.deadline),
        "contact" => organizer::shown::contacts(bytes, limits.deadline),
        "notebook" => notebook::shown(bytes, limits),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_file_entry_preserves_path_results_and_cuts() {
        let path =
            std::env::temp_dir().join(format!("jsr-opened-extract-{}.txt", std::process::id()));
        for bytes in [
            b"alpha beta".as_slice(),
            b"\xff\xfea\0b\0".as_slice(),
            b"binary\0bad".as_slice(),
        ] {
            std::fs::write(&path, bytes).unwrap();
            for chars in [2, 100] {
                let limits = Limits {
                    max_chars: chars,
                    ..Limits::default()
                };
                assert_eq!(
                    extract(&path, &limits),
                    extract_file(std::fs::File::open(&path).unwrap(), Kind::Text, &limits)
                );
            }
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn kinds_by_extension() {
        assert_eq!(Kind::of(Path::new("a/B.PDF")), Some(Kind::Pdf));
        assert_eq!(Kind::of(Path::new("x.docx")), Some(Kind::Docx));
        assert_eq!(Kind::of(Path::new("notes.md")), Some(Kind::Text));
        for (ext, kind) in [
            ("doc", Kind::Doc),
            ("DOT", Kind::Doc),
            ("xls", Kind::Xls),
            ("XLT", Kind::Xls),
            ("ppt", Kind::Ppt),
            ("POT", Kind::Ppt),
            ("PPS", Kind::Ppt),
        ] {
            assert_eq!(Kind::of(Path::new(&format!("x.{ext}"))), Some(kind));
        }
        assert_eq!(Kind::of(Path::new("README")), Some(Kind::Text));
    }

    #[test]
    fn output_is_capped_on_a_character_boundary() {
        assert_eq!(cap("ääää".into(), 2), ("ää".to_string(), true));
        assert_eq!(cap("ab".into(), 2), ("ab".to_string(), false));
    }

    #[test]
    fn no_time_left_stops_the_docx_reader() {
        let dir = std::env::temp_dir().join(format!("jsr-extract-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let docx = dir.join("a.docx");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&docx).unwrap());
        z.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        let body = "<w:p><w:r><w:t>word</w:t></w:r></w:p>".repeat(20_000);
        let xml = format!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
        );
        std::io::Write::write_all(&mut z, xml.as_bytes()).unwrap();
        z.finish().unwrap();
        let stopped = extract(
            &docx,
            &Limits {
                time: Duration::ZERO,
                ..Limits::default()
            },
        );
        let full = extract(&docx, &Limits::default());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(stopped.unwrap_err().reason, "time limit reached");
        assert!(full.unwrap().text.starts_with("word"));
    }
}
