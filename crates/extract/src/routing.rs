//! Extension dispatch shared by indexing, direct reading and recursive containers.
use crate::Kind;
pub const KINDS: [Kind; 28] = [
    Kind::Doc,
    Kind::Xls,
    Kind::Ppt,
    Kind::Docx,
    Kind::Xlsx,
    Kind::Pptx,
    Kind::Odt,
    Kind::Ods,
    Kind::Odp,
    Kind::Html,
    Kind::Epub,
    Kind::Rtf,
    Kind::Pdf,
    Kind::Picture,
    Kind::Calendar,
    Kind::Contact,
    Kind::Notebook,
    Kind::WebArchive,
    Kind::Unlabelled,
    Kind::Text,
    Kind::Code,
    Kind::Csv,
    Kind::Tsv,
    Kind::Json,
    Kind::Mail,
    Kind::Msg,
    Kind::Mbox,
    Kind::Zip,
];
/// Kinds read only as files of their own, never inside an archive, mail or Office file:
/// adding one changes no container's reading, so nothing else is read again.
pub const TOP_LEVEL_KINDS: [Kind; 5] = [
    Kind::OneNote,
    Kind::Pages,
    Kind::Numbers,
    Kind::Keynote,
    Kind::Pst,
];
pub const TOP_LEVEL_EXTENSIONS: &[(&str, Kind)] = &[
    ("heic", Kind::Picture),
    ("heif", Kind::Picture),
    ("one", Kind::OneNote),
    ("pages", Kind::Pages),
    ("numbers", Kind::Numbers),
    // A walk hands over only the presentations among these files (`jsr_settings::is_keynote`).
    ("key", Kind::Keynote),
    ("pst", Kind::Pst),
];
/// Every kind this program reads: `KINDS` and `TOP_LEVEL_KINDS`.
pub fn read_kinds() -> impl Iterator<Item = Kind> {
    KINDS.into_iter().chain(TOP_LEVEL_KINDS)
}
/// The kind of a file of its own with this extension, beyond `extension`.
pub fn top_level(ext: &str) -> Option<Kind> {
    if crate::containers::plant("onenote-unrouted") {
        return None;
    }
    TOP_LEVEL_EXTENSIONS
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(ext))
        .map(|(_, k)| *k)
}
// Changing either table changes container output: raise the container base versions.
pub const EXTENSIONS: &[(&str, Kind)] = &[
    ("doc", Kind::Doc),
    ("dot", Kind::Doc),
    ("xls", Kind::Xls),
    ("xlt", Kind::Xls),
    ("ppt", Kind::Ppt),
    ("pot", Kind::Ppt),
    ("pps", Kind::Ppt),
    ("docx", Kind::Docx),
    ("docm", Kind::Docx),
    ("dotx", Kind::Docx),
    ("dotm", Kind::Docx),
    ("xlsx", Kind::Xlsx),
    ("xlsm", Kind::Xlsx),
    ("xltx", Kind::Xlsx),
    ("xltm", Kind::Xlsx),
    ("pptx", Kind::Pptx),
    ("pptm", Kind::Pptx),
    ("potx", Kind::Pptx),
    ("ppsx", Kind::Pptx),
    ("potm", Kind::Pptx),
    ("ppsm", Kind::Pptx),
    ("odt", Kind::Odt),
    ("ott", Kind::Odt),
    ("fodt", Kind::Odt),
    ("ods", Kind::Ods),
    ("ots", Kind::Ods),
    ("fods", Kind::Ods),
    ("odp", Kind::Odp),
    ("otp", Kind::Odp),
    ("fodp", Kind::Odp),
    ("html", Kind::Html),
    ("htm", Kind::Html),
    ("xhtml", Kind::Html),
    ("epub", Kind::Epub),
    ("rtf", Kind::Rtf),
    ("pdf", Kind::Pdf),
    ("jpg", Kind::Picture),
    ("jpeg", Kind::Picture),
    ("png", Kind::Picture),
    ("tif", Kind::Picture),
    ("tiff", Kind::Picture),
    ("webp", Kind::Picture),
    ("ics", Kind::Calendar),
    ("vcf", Kind::Contact),
    ("ipynb", Kind::Notebook),
    ("mhtml", Kind::WebArchive),
    ("mht", Kind::WebArchive),
    ("txt", Kind::Text),
    ("md", Kind::Text),
    ("csv", Kind::Csv),
    ("tsv", Kind::Tsv),
    ("json", Kind::Json),
    ("jsonl", Kind::Json),
    ("ndjson", Kind::Json),
    ("eml", Kind::Mail),
    ("msg", Kind::Msg),
    ("mbox", Kind::Mbox),
    ("zip", Kind::Zip),
    ("c", Kind::Code),
    ("h", Kind::Code),
    ("cc", Kind::Code),
    ("cpp", Kind::Code),
    ("cxx", Kind::Code),
    ("hpp", Kind::Code),
    ("cs", Kind::Code),
    ("go", Kind::Code),
    ("java", Kind::Code),
    ("js", Kind::Code),
    ("jsx", Kind::Code),
    ("mjs", Kind::Code),
    ("ts", Kind::Code),
    ("tsx", Kind::Code),
    ("kt", Kind::Code),
    ("kts", Kind::Code),
    ("lua", Kind::Code),
    ("m", Kind::Code),
    ("mm", Kind::Code),
    ("php", Kind::Code),
    ("pl", Kind::Code),
    ("pm", Kind::Code),
    ("py", Kind::Code),
    ("r", Kind::Code),
    ("rb", Kind::Code),
    ("rs", Kind::Code),
    ("scala", Kind::Code),
    ("sh", Kind::Code),
    ("bash", Kind::Code),
    ("zsh", Kind::Code),
    ("fish", Kind::Code),
    ("ps1", Kind::Code),
    ("bat", Kind::Code),
    ("cmd", Kind::Code),
    ("sql", Kind::Code),
    ("swift", Kind::Code),
    ("vb", Kind::Code),
    ("css", Kind::Code),
    ("scss", Kind::Code),
    ("sass", Kind::Code),
    ("less", Kind::Code),
    ("vue", Kind::Code),
    ("svelte", Kind::Code),
    ("dart", Kind::Code),
    ("ex", Kind::Code),
    ("exs", Kind::Code),
    ("erl", Kind::Code),
    ("hs", Kind::Code),
    ("clj", Kind::Code),
    ("groovy", Kind::Code),
    ("gradle", Kind::Code),
    ("cmake", Kind::Code),
    ("tf", Kind::Code),
    ("proto", Kind::Code),
    ("log", Kind::Text),
    ("ini", Kind::Text),
    ("cfg", Kind::Text),
    ("conf", Kind::Text),
    ("toml", Kind::Text),
    ("yaml", Kind::Text),
    ("yml", Kind::Text),
    ("xml", Kind::Text),
    ("tex", Kind::Text),
    ("bib", Kind::Text),
    ("rst", Kind::Text),
    ("org", Kind::Text),
    ("adoc", Kind::Text),
    ("srt", Kind::Text),
    ("vtt", Kind::Text),
    ("properties", Kind::Text),
];
pub const CONTENT_TYPES: &[(&str, Kind)] = &[
    ("application/msword", Kind::Doc),
    ("application/vnd.ms-excel", Kind::Xls),
    ("application/vnd.ms-powerpoint", Kind::Ppt),
    ("text/plain", Kind::Text),
    ("text/calendar", Kind::Calendar),
    ("text/vcard", Kind::Contact),
    ("text/x-vcard", Kind::Contact),
    ("application/x-ipynb+json", Kind::Notebook),
    ("text/csv", Kind::Csv),
    ("text/tab-separated-values", Kind::Tsv),
    ("application/json", Kind::Json),
    ("application/jsonl", Kind::Json),
    ("application/x-ndjson", Kind::Json),
    ("text/html", Kind::Html),
    ("message/rfc822", Kind::Mail),
    ("application/vnd.ms-outlook", Kind::Msg),
    ("application/pdf", Kind::Pdf),
    ("application/zip", Kind::Zip),
    ("application/rtf", Kind::Rtf),
    ("text/rtf", Kind::Rtf),
    ("application/epub+zip", Kind::Epub),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Kind::Docx,
    ),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.template",
        Kind::Docx,
    ),
    (
        "application/vnd.ms-word.document.macroenabled.12",
        Kind::Docx,
    ),
    (
        "application/vnd.ms-word.template.macroenabled.12",
        Kind::Docx,
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Kind::Xlsx,
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
        Kind::Xlsx,
    ),
    ("application/vnd.ms-excel.sheet.macroenabled.12", Kind::Xlsx),
    (
        "application/vnd.ms-excel.template.macroenabled.12",
        Kind::Xlsx,
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        Kind::Pptx,
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.template",
        Kind::Pptx,
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
        Kind::Pptx,
    ),
    (
        "application/vnd.ms-powerpoint.presentation.macroenabled.12",
        Kind::Pptx,
    ),
    (
        "application/vnd.ms-powerpoint.template.macroenabled.12",
        Kind::Pptx,
    ),
    (
        "application/vnd.ms-powerpoint.slideshow.macroenabled.12",
        Kind::Pptx,
    ),
    ("application/vnd.oasis.opendocument.text", Kind::Odt),
    (
        "application/vnd.oasis.opendocument.text-template",
        Kind::Odt,
    ),
    ("application/vnd.oasis.opendocument.spreadsheet", Kind::Ods),
    (
        "application/vnd.oasis.opendocument.spreadsheet-template",
        Kind::Ods,
    ),
    ("application/vnd.oasis.opendocument.presentation", Kind::Odp),
    (
        "application/vnd.oasis.opendocument.presentation-template",
        Kind::Odp,
    ),
];

// Keep whole-name routes in the same versioned inventory as extensions.
pub(crate) const WHOLE_NAMES: &[(&str, Kind)] = &[
    ("Makefile", Kind::Code),
    ("Dockerfile", Kind::Code),
    ("CMakeLists.txt", Kind::Code),
    ("README", Kind::Text),
    ("LICENSE", Kind::Text),
    ("COPYING", Kind::Text),
    ("NOTICE", Kind::Text),
    ("CHANGELOG", Kind::Text),
    ("AUTHORS", Kind::Text),
    ("TODO", Kind::Text),
];

pub fn whole_name(name: &str) -> Option<Kind> {
    WHOLE_NAMES
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, k)| *k)
}
pub fn extension(ext: &str) -> Option<Kind> {
    #[cfg(feature = "planted")]
    if ext == "msg" && std::env::var("JSR_PLANT").as_deref() == Ok("msg-route-unversioned") {
        return None;
    }
    let kind = EXTENSIONS
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(ext))
        .map(|(_, k)| *k);
    #[cfg(feature = "planted")]
    if kind == Some(Kind::Code) && std::env::var("JSR_PLANT").as_deref() == Ok("code-route-omitted")
    {
        return None;
    }
    kind
}
pub fn content_type(ty: &str) -> Option<Kind> {
    #[cfg(feature = "planted")]
    if ty == "text/plain"
        && std::env::var("JSR_PLANT").as_deref() == Ok("container-route-unversioned")
    {
        return Some(Kind::Html);
    }

    CONTENT_TYPES
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(ty))
        .map(|(_, k)| *k)
}

/// How many first bytes of a file without an extension tell whether it is a mailbox.
pub const HEAD_BYTES: usize = 4096;
/// Whether the first bytes of a file without an extension are those of a mailbox, as
/// Thunderbird keeps each mail folder ("Inbox", "Sent"): a first line `From ` and, after
/// it, at least two mail header lines, one of them a field every mail program writes.
pub fn mailbox_head(head: &[u8]) -> bool {
    const FIELDS: [&[u8]; 13] = [
        b"from",
        b"to",
        b"cc",
        b"subject",
        b"date",
        b"message-id",
        b"received",
        b"return-path",
        b"delivered-to",
        b"reply-to",
        b"mime-version",
        b"content-type",
        b"x-mozilla-status",
    ];
    if !head.starts_with(b"From ") {
        return false;
    }
    let (mut fields, mut known) = (0, false);
    for line in head.split(|&b| b == b'\n').skip(1).take(100) {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            break;
        }
        let Some(colon) = line.iter().position(|&b| b == b':') else {
            continue;
        };
        let name = &line[..colon];
        if name.is_empty() || !name.iter().all(|b| b.is_ascii_graphic()) {
            continue;
        }
        fields += 1;
        known |= FIELDS.iter().any(|f| name.eq_ignore_ascii_case(f));
    }
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("mailbox-by-first-line") {
        return true;
    }
    fields >= 2 && known
}
/// The largest mailbox read: it is read in a stream, one mail at a time, so its size costs
/// time, not memory. 4 GiB is Thunderbird's own long-standing folder limit, and one pass over
/// it from a slow disk (about 150 MB/s) still leaves most of the reading's time bound.
pub const MAILBOX_BYTES: u64 = 4 << 30;
/// The largest file of a kind that is read, under the file bound `file_bytes`.
pub fn input_bound(kind: Kind, file_bytes: u64) -> u64 {
    if kind.is_mailbox() {
        file_bytes.max(MAILBOX_BYTES)
    } else {
        file_bytes
    }
}

/// Whole-file validation remains inside the ordinary reader. Larger untitled binary archives,
/// executables and saves must not be fingerprinted or opened speculatively during every walk.
pub const NOTE_BYTES: u64 = 1 << 20;
pub fn extensionless(name: &str) -> Option<Kind> {
    (!name.is_empty() && !name.contains(['.', '/', '\\']) && !name.chars().any(char::is_control))
        .then_some(Kind::Unlabelled)
}
