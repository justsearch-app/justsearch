//! Shared metadata, diagnostics and output for the binary Office readers.
use crate::embedding::{EmbeddedReader, Objects};
use crate::{Document, Error, Limits, cfb::Compound, html::Warnings, readers::Output};
use jsr_record::{Mark, MarkKind};
use std::io::Read;

pub const MARKS: usize = 100_000;

pub type Result<T> = std::result::Result<T, Fault>;

#[derive(Debug)]
pub enum Fault {
    Damage(String),
    Bound(&'static str, usize),
    Time,
}

impl Fault {
    pub fn bad(message: impl Into<String>) -> Self {
        Self::Damage(message.into())
    }

    pub fn context(self, label: &str) -> Self {
        match self {
            Self::Damage(message) => Self::Damage(format!("{label}: {message}")),
            other => other,
        }
    }
}

pub fn slice(data: &[u8], offset: usize, len: usize) -> Result<&[u8]> {
    data.get(offset..offset.saturating_add(len))
        .ok_or_else(|| Fault::bad("data range outside stream or record"))
}

fn fixed<const N: usize>(data: &[u8], offset: usize) -> Result<[u8; N]> {
    slice(data, offset, N)?
        .try_into()
        .map_err(|_| Fault::bad("invalid integer width"))
}

pub fn u16le(data: &[u8], offset: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(fixed(data, offset)?))
}

pub fn u32le(data: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(fixed(data, offset)?))
}

pub fn u64le(data: &[u8], offset: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(fixed(data, offset)?))
}

pub fn wide(data: &[u8]) -> impl Iterator<Item = u16> + '_ {
    data.as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
}

pub fn embed_error(e: Error) -> Fault {
    match e {
        Error::TimeLimit => Fault::Time,
        Error::TooLarge("embed-bytes") => {
            Fault::Bound("embed-bytes", crate::embedding::BYTES as usize)
        }
        e => Fault::bad(e.to_string()),
    }
}

pub fn required(cfb: &mut Compound<'_>, name: &str) -> Result<Vec<u8>> {
    cfb.open_stream(cfb.root(), name)?
        .ok_or_else(|| Fault::bad(format!("missing root stream {name}")))
}

pub fn read(
    input: impl Read,
    limits: &Limits,
    kind: &'static str,
    access: Option<EmbeddedReader<'_>>,
    extract: impl FnOnce(&mut Compound<'_>, &mut Output, &Limits, &mut Objects<'_>) -> Result<()>,
) -> std::result::Result<Document, Error> {
    // Built-in dates and footers read as a person sees them only in a workbook they chose.
    let _dates = crate::format::Chosen::enter(kind == "xls" && access.is_some_and(|a| a.top));
    let mut bytes = Vec::new();
    input
        .take(limits.max_input_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limits.max_input_bytes {
        return Ok(Document {
            bounds: vec![("file-bytes".into(), limits.max_input_bytes)],
            truncated: true,
            ..Document::default()
        });
    }
    if !bytes.starts_with(crate::cfb::MAGIC) {
        return Err(Error::Office(
            kind,
            format!("expected a compound file, found {}", looks_like(&bytes)),
        ));
    }
    let mut cfb = Compound::open(&bytes).map_err(|e| error(kind, e))?;
    let root = cfb.root();
    let budget = access.filter(|a| a.level > 1).map(|a| a.budget.clone());
    cfb.with_storage(root, budget, |cfb| {
        read_storage(cfb, limits, kind, access, extract)
    })
}

pub(crate) fn error(kind: &'static str, e: Fault) -> Error {
    match e {
        Fault::Damage(reason) => Error::Office(kind, reason),
        Fault::Time => Error::TimeLimit,
        Fault::Bound("embed-bytes", _) => Error::TooLarge("embed-bytes"),
        Fault::Bound(name, _) => Error::TooLarge(name),
    }
}

pub(crate) fn read_storage(
    cfb: &mut Compound<'_>,
    limits: &Limits,
    kind: &'static str,
    access: Option<EmbeddedReader<'_>>,
    extract: impl FnOnce(&mut Compound<'_>, &mut Output, &Limits, &mut Objects<'_>) -> Result<()>,
) -> std::result::Result<Document, Error> {
    let mut out = Output::new(limits.max_chars);
    let mut warnings = Warnings::default();
    let mut embeds = Objects::new(access);
    let (mut title, mut author) = (None, None);
    let result = (|| {
        let root = cfb.root();
        if cfb.has_stream(root, "EncryptionInfo") && cfb.has_stream(root, "EncryptedPackage") {
            return Err(Fault::bad("password-protected Office file"));
        }
        let identify = match kind {
            "doc" => cfb.has_stream(root, "WordDocument"),
            "xls" => cfb.has_stream(root, "Workbook") || cfb.has_stream(root, "Book"),
            "ppt" => cfb.has_stream(root, "PowerPoint Document"),
            _ => return Err(Fault::bad("unknown Office binary format")),
        };
        if !identify {
            for (stream, format) in [
                ("WordDocument", "Word"),
                ("Workbook", "Excel"),
                ("Book", "Excel"),
                ("PowerPoint Document", "PowerPoint"),
            ] {
                if cfb.has_stream(root, stream) {
                    return Err(Fault::bad(format!(
                        "format mismatch: contains the {format} root stream {stream}"
                    )));
                }
            }
        }
        match cfb.open_stream(root, "\u{5}SummaryInformation") {
            Ok(Some(data)) => (title, author) = properties(&data, &mut warnings),
            Ok(None) => {}
            Err(Fault::Damage(reason)) => warnings.add("summary information", reason),
            Err(e) => return Err(e),
        }
        if let Some(value) = &title {
            line(&mut out, value, None);
        }
        extract(cfb, &mut out, limits, &mut embeds)
    })();
    crate::xml::past(limits.deadline)?;
    let mut bounds = Vec::new();
    match result {
        Ok(()) => {}
        Err(Fault::Damage(reason)) => return Err(Error::Office(kind, reason)),
        Err(Fault::Time) => return Err(Error::TimeLimit),
        Err(Fault::Bound("embed-bytes", value)) => embeds.own("embed-bytes", value as u64),
        Err(Fault::Bound(name, value)) => {
            let name = if name == "file-bytes" {
                name.to_owned()
            } else {
                format!("{kind}-{name}")
            };
            bounds.push((name, value as u64));
        }
    }
    if out.marks.len() > MARKS {
        out.marks.truncate(MARKS);
        bounds.push((format!("{kind}-marks"), MARKS as u64));
    }
    let locations = std::mem::take(&mut out.locations);
    let (text, marks, chars_cut) = out.finish();
    #[cfg(feature = "planted")]
    let text =
        if std::env::var("JSR_PLANT").ok().as_deref() == Some(&format!("{kind}-reading-changed")) {
            format!("{text} changed")
        } else {
            text
        };
    let mut warnings = warnings.finish();
    embeds.finish(&mut warnings, &mut bounds);
    Ok(Document {
        text,
        locations,
        title,
        author,
        marks,
        chars_cut,
        truncated: chars_cut || !bounds.is_empty(),
        bounds,
        warnings,
        ..Document::default()
    })
}

fn looks_like(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        "a ZIP package"
    } else {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
        let head = head
            .trim_start_matches('\u{feff}')
            .trim_start()
            .to_ascii_lowercase();
        if head.starts_with("{\\rtf") {
            "RTF"
        } else if head.starts_with('<') {
            "HTML or XML markup"
        } else if !bytes.is_empty() && bytes.iter().take(512).all(|&b| b != 0) {
            "plain text"
        } else {
            "unrecognized data"
        }
    }
}

/// Marks point to the next line, whose separator is committed only when text is emitted.
pub fn mark(out: &mut Output, kind: MarkKind) {
    if !out.cut && out.marks.len() <= MARKS {
        out.marks.push(Mark {
            offset: out.text.len() + usize::from(!out.text.is_empty()),
            kind,
        });
    }
}

pub fn line(out: &mut Output, text: &str, heading: Option<u8>) {
    raw_line(out, text.trim_matches(['\n', '\r', '\t', ' ']), heading);
}

pub fn raw_line(out: &mut Output, text: &str, heading: Option<u8>) {
    if text.is_empty() || out.cut {
        return;
    }
    if let Some(level) = heading {
        mark(out, MarkKind::Heading(level));
    }
    if !out.text.is_empty() {
        out.push("\n");
    }
    out.push(text);
}

fn properties(data: &[u8], warnings: &mut Warnings) -> (Option<String>, Option<String>) {
    let parsed = (|| {
        let format = b"\xe0\x85\x9f\xf2\xf9\x4f\x68\x10\xab\x91\x08\x00\x2b\x27\xb3\xd9";
        if u16le(data, 0)? != 0xfffe || u32le(data, 24)? == 0 || slice(data, 28, 16)? != format {
            return Err(Fault::bad("invalid SummaryInformation property set header"));
        }
        let offset = u32le(data, 44)? as usize;
        let data = data
            .get(offset..)
            .ok_or_else(|| Fault::bad("invalid SummaryInformation offset"))?;
        let data = slice(data, 0, u32le(data, 0)? as usize)?;
        let rows = slice(data, 8, (u32le(data, 4)? as usize).saturating_mul(8))?;
        let mut selected = [None; 3];
        for row in rows.as_chunks::<8>().0 {
            let slot = match u32le(row, 0)? {
                1 => 0,
                2 => 1,
                4 => 2,
                _ => continue,
            };
            selected[slot] = Some(u32le(row, 4)? as usize);
        }
        let value = |offset: usize| -> Result<&[u8]> {
            if offset < 8 + rows.len() || offset >= data.len() || !offset.is_multiple_of(4) {
                return Err(Fault::bad("invalid SummaryInformation property offset"));
            }
            let end = rows
                .as_chunks::<8>()
                .0
                .iter()
                .map(|r| u32::from_le_bytes([r[4], r[5], r[6], r[7]]) as usize)
                .filter(|&other| other > offset)
                .min()
                .unwrap_or(data.len());
            slice(data, offset, end - offset)
        };
        let page = selected[0]
            .map(|offset| {
                let p = value(offset)?;
                if u32le(p, 0)? != 2 {
                    return Err(Fault::bad("invalid SummaryInformation code page property"));
                }
                u16le(p, 4)
            })
            .transpose();
        let page = match page {
            Ok(page) => page.or(Some(1252)),
            Err(_) => {
                warnings.add(
                    "summary information",
                    "invalid SummaryInformation code page",
                );
                None
            }
        };
        let mut read = |slot: usize, label: &str| match selected[slot]
            .map(|offset| value(offset).and_then(|p| property_string(p, page)))
        {
            Some(Ok(prop)) => prop,
            Some(Err(Fault::Damage(reason))) => {
                warnings.add(
                    "summary information",
                    format!("SummaryInformation {label}: {reason}"),
                );
                None
            }
            _ => None,
        };
        Ok((read(1, "title"), read(2, "author")))
    })();
    match parsed {
        Ok(fields) => fields,
        Err(_) => {
            warnings.add(
                "summary information",
                "damaged SummaryInformation property set",
            );
            (None, None)
        }
    }
}

fn property_string(p: &[u8], page: Option<u16>) -> Result<Option<String>> {
    let ty = u32le(p, 0)?;
    if !matches!(ty, 0x1e | 0x1f) {
        return Ok(None);
    }
    let len = u32le(p, 4)? as usize;
    let bytes = slice(
        p,
        8,
        if ty == 0x1f {
            len.saturating_mul(2)
        } else {
            len
        },
    )?;
    let unsupported = || Fault::bad("unsupported code page");
    let mut text: String = if ty == 0x1f || page == Some(1200) {
        if !bytes.len().is_multiple_of(2) || !bytes.ends_with(&[0, 0]) {
            return Err(Fault::bad("malformed UTF-16 property string"));
        }
        decode_chars(
            char::decode_utf16(wide(bytes))
                .map(|c| c.map_err(|_| Fault::bad("malformed UTF-16 property string"))),
        )?
    } else if page == Some(65001) {
        let raw = bytes
            .strip_suffix(&[0])
            .ok_or_else(|| Fault::bad("unterminated property string"))?;
        std::str::from_utf8(raw)
            .map_err(|_| Fault::bad("malformed UTF-8 property string"))?
            .chars()
            .take(512)
            .collect()
    } else {
        let page = i64::from(page.ok_or_else(unsupported)?);
        if crate::rtf_encoding::decode(page, 128).is_none() {
            return Err(unsupported());
        }
        let raw = bytes
            .strip_suffix(&[0])
            .ok_or_else(|| Fault::bad("unterminated property string"))?;
        raw.iter()
            .take(512)
            .filter_map(|&b| crate::rtf_encoding::decode(page, b))
            .collect()
    };
    if let Some(end) = text.find('\0') {
        text.truncate(end);
    }
    Ok((!text.is_empty()).then_some(text))
}

fn decode_chars(chars: impl Iterator<Item = Result<char>>) -> Result<String> {
    let mut text = String::new();
    for (i, c) in chars.enumerate() {
        let c = c?;
        if i < 512 {
            text.push(c);
        }
    }
    Ok(text)
}
