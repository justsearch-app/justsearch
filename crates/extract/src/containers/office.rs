//! Payload recognition is independent of the file extension table.
use super::{Context, Dispatch, read};
use crate::{Extracted, Failure, Kind, Limits};
use jsr_office::{
    CompoundFault, Document, Error, PackageFamily,
    cfb::{self, Compound, Storage},
    embedding::{EmbeddedReader, Reader, Reading, Route},
};
use std::io::Cursor;

pub(super) enum Content {
    Storage,
    Kind(Kind),
    Unknown,
}

#[derive(Clone, Copy)]
pub(super) enum Probe {
    Office,
    Native,
    Legacy,
}

pub(super) fn recognize(
    bytes: &[u8],
    a: EmbeddedReader<'_>,
    deadline: std::time::Instant,
    probe: Probe,
) -> Result<Content, Error> {
    let native = matches!(probe, Probe::Native);
    let legacy = matches!(probe, Probe::Legacy);
    if std::time::Instant::now() >= deadline {
        return Err(Error::TimeLimit);
    }
    if bytes.starts_with(cfb::MAGIC) {
        return Ok(Content::Storage);
    }
    if bytes.starts_with(b"%PDF-") {
        #[cfg(feature = "planted")]
        if std::env::var("JSR_PLANT").as_deref() == Ok("office-route-unversioned") {
            return Ok(Content::Kind(Kind::Text));
        }
        return Ok(Content::Kind(Kind::Pdf));
    }
    if bytes.starts_with(b"PK")
        && let Some(family) = jsr_office::package_family(bytes, a, deadline, native, legacy)?
    {
        return Ok(Content::Kind(match family {
            PackageFamily::Docx => Kind::Docx,
            PackageFamily::Xlsx => Kind::Xlsx,
            PackageFamily::Pptx => Kind::Pptx,
            PackageFamily::Odt => Kind::Odt,
            PackageFamily::Ods => Kind::Ods,
            PackageFamily::Odp => Kind::Odp,
            PackageFamily::Epub => Kind::Epub,
            PackageFamily::Zip => Kind::Zip,
        }));
    }
    if native || legacy {
        let head = bytes
            .strip_prefix(&[0xef, 0xbb, 0xbf])
            .unwrap_or(bytes)
            .trim_ascii_start();
        if (native && head.starts_with(b"{\\rtf"))
            || (legacy && bytes.trim_ascii_start().starts_with(b"{\\rtf"))
        {
            return Ok(Content::Kind(Kind::Rtf));
        }
        if head
            .get(..14)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"<!doctype html"))
            || head
                .get(..5)
                .is_some_and(|s| s.eq_ignore_ascii_case(b"<html"))
        {
            return Ok(Content::Kind(Kind::Html));
        }
    }
    // A PDF header can follow a preamble. A leading signature for another
    // format takes precedence over PDF-like text somewhere in its contents.
    if legacy
        && !matches!(bytes.get(..4), Some(b"PK\x03\x04" | b"PK\x05\x06"))
        && bytes[..bytes.len().min(1024)]
            .windows(5)
            .any(|w| w == b"%PDF-")
    {
        return Ok(Content::Kind(Kind::Pdf));
    }
    Ok(Content::Unknown)
}

impl Dispatch<'_> {
    pub(crate) fn legacy(
        &self,
        bytes: &[u8],
        kind: Kind,
        limits: &Limits,
        level: u64,
    ) -> Result<Option<Extracted>, Failure> {
        #[cfg(feature = "planted")]
        if std::env::var("JSR_PLANT").as_deref() == Ok("misnamed-fallback-ignored") {
            return Ok(None);
        }
        let bound = format!("{}-inner", kind.name());
        let content = recognize(bytes, self.access(level), self.deadline, Probe::Legacy);
        let mut reading = match (kind, content) {
            (
                Kind::Doc,
                Ok(Content::Kind(reader @ (Kind::Rtf | Kind::Html | Kind::Docx | Kind::Pdf))),
            )
            | (Kind::Xls, Ok(Content::Kind(reader @ (Kind::Html | Kind::Xlsx)))) => {
                crate::extract_input(Cursor::new(bytes), reader, limits, self, level, false)
                    .map_err(|e| Failure {
                        kind: Some(kind),
                        reason: e.reason,
                    })?
            }
            (_, Err(Error::TooLarge(name))) => {
                return Ok(Some(Extracted {
                    kind,
                    title: None,
                    author: None,
                    text: String::new(),
                    truncated: true,
                    bounds: vec![(bound.clone(), 1)],
                    marks: Vec::new(),
                    to_recognize: Vec::new(),
                    attachments: String::new(),
                    outcome: format!("cut {bound}"),
                    warnings: vec![format!("reading incomplete: {name} bound reached")],
                    locations: String::new(),
                    messages: String::new(),
                    newest_mails: false,
                    event_location: None,
                    photo: None,
                    heif: false,
                    evidence: None,
                }));
            }
            (_, Err(Error::TimeLimit)) => {
                return Err(Failure {
                    kind: Some(kind),
                    reason: "time limit reached".into(),
                });
            }
            _ => return Ok(None),
        };
        reading.kind = kind;
        reading.to_recognize.clear();
        reading
            .marks
            .retain(|m| !matches!(m.kind, jsr_record::MarkKind::AfterPages));
        let has_inner = reading
            .bounds
            .iter()
            .any(|(name, _)| !matches!(name.as_str(), "chars" | "file-bytes"));
        reading
            .bounds
            .retain(|(name, _)| matches!(name.as_str(), "chars" | "file-bytes"));
        if has_inner {
            reading.bounds.push((bound.clone(), 1));
            if !matches!(
                reading.outcome.as_str(),
                "cut chars" | "cut file-bytes" | "over file-bytes"
            ) {
                reading.outcome = format!("cut {bound}");
            }
        }
        if reading.outcome == "cut chars" && !reading.bounds.iter().any(|(n, _)| n == "chars") {
            reading
                .bounds
                .push(("chars".into(), limits.max_chars as u64));
        }
        Ok(Some(reading))
    }

    pub(crate) fn access(&self, level: u64) -> EmbeddedReader<'_> {
        EmbeddedReader {
            reader: self,
            budget: &self.budget,
            level,
            prefix: self.kind.name(),
            max_input_bytes: self.limits.max_input_bytes,
            top: false,
        }
    }

    fn kind(&self, kind: Kind, bytes: &[u8], level: u64, room: usize) -> Result<Reading, Error> {
        if kind == Kind::Picture {
            return Ok(Reading::Warning(
                "unsupported embedded raster picture".into(),
            ));
        }
        let limits = Limits {
            max_chars: room,
            ..self.limits.clone()
        };
        let result = if kind.is_container() {
            read(bytes, kind, &limits, self, level, false)
        } else {
            crate::extract_input(Cursor::new(bytes), kind, &limits, self, level, false)
        };
        match result {
            Ok(d) => Ok(Reading::text(document(d, kind))),
            Err(e) if e.reason == "time limit reached" => Err(Error::TimeLimit),
            Err(e) => Ok(Reading::Warning(format!(
                "embedded {}: {}",
                kind.name(),
                e.reason
            ))),
        }
    }

    fn storage_content(
        &self,
        cfb: &mut Compound<'_>,
        level: u64,
        room: usize,
        route: Route<'_>,
    ) -> Result<Reading, Error> {
        let root = cfb.root();
        if let Some(ole) = stream(cfb, "\u{1}Ole")? {
            let flags = ole
                .get(4..8)
                .and_then(|b| b.try_into().ok())
                .map(u32::from_le_bytes)
                .ok_or_else(|| Error::Office("OLE", "short OLEStream".into()))?;
            if flags & 1 != 0 {
                return Ok(Reading::Linked);
            }
        }
        let has = |name| cfb.has_stream(root, name);
        if has("EncryptedPackage") || has("EncryptionInfo") {
            return Ok(Reading::Warning("encrypted Office package".into()));
        }
        if matches!(route, Route::Package) {
            return Ok(Reading::Warning("unsupported OLE Package stream".into()));
        }
        let l = jsr_office::Limits {
            max_chars: room,
            max_input_bytes: self.limits.max_input_bytes,
            deadline: Some(self.deadline),
            ..Default::default()
        };
        let access = self.access(level);
        let is_equation = has("Equation Native");
        let reading = if has("WordDocument") {
            jsr_office::doc::read_storage(cfb, &l, access)
        } else if has("Workbook") || has("Book") {
            jsr_office::xls::read_storage(cfb, &l, access)
        } else if has("PowerPoint Document") {
            jsr_office::ppt::read_storage(cfb, &l, access)
        } else if jsr_office::msg::is_message(cfb, root) {
            let limits = Limits {
                max_chars: room,
                ..self.limits.clone()
            };
            let mut context = Context::new(&limits, self);
            return match context.msg_storage(
                cfb,
                root,
                jsr_office::msg::Header::Message,
                level,
                false,
                None,
            ) {
                Ok(()) => Ok(Reading::text(document(context.finish(), Kind::Msg))),
                Err(e) if e == "time limit reached" => Err(Error::TimeLimit),
                Err(e) => Ok(Reading::Warning(format!("embedded msg: {e}"))),
            };
        } else if let Some(bytes) = stream(cfb, "Package")? {
            return self.bytes(&bytes, Route::Package, level, room);
        } else if let Some(bytes) = stream(cfb, "\u{1}Ole10Native")? {
            let (name, content) = native(&bytes)
                .ok_or_else(|| Error::Office("OLE", "invalid Ole10Native package".into()))?;
            let level = if matches!(route, Route::Native(_)) {
                let next = level + 1;
                if let Err((name, value)) = self.budget.enter(next) {
                    return Ok(Reading::text(Document {
                        bounds: vec![(format!("{}-{name}", self.kind.name()), value)],
                        ..Default::default()
                    }));
                }
                next
            } else {
                level
            };
            return self.bytes(content, Route::Native(name.as_deref()), level, room);
        } else if let Some(bytes) = stream(cfb, "CONTENTS")? {
            return self.bytes(&bytes, Route::Pdf, level, room);
        } else if is_equation {
            return Ok(Reading::Warning(
                "unsupported embedded Equation Native object".into(),
            ));
        } else {
            return Ok(Reading::Warning(
                "unknown or unsupported embedded OLE object".into(),
            ));
        };
        match reading {
            Ok(d) => Ok(Reading::text(d)),
            Err(e @ Error::Office(_, _))
                if e.to_string().contains("unsupported") || e.to_string().contains("password") =>
            {
                Ok(Reading::Warning(format!("embedded object: {e}")))
            }
            Err(e) => Err(e),
        }
    }
}

impl Reader for Dispatch<'_> {
    fn bytes(
        &self,
        bytes: &[u8],
        route: Route<'_>,
        level: u64,
        room: usize,
    ) -> Result<Reading, Error> {
        if bytes.len() as u64 > self.limits.max_input_bytes {
            return Err(Error::TooLarge("embedded input size"));
        }
        if let Route::AltChunk(ty) = route {
            let kind = match ty {
                "text/html" => Kind::Html,
                "text/rtf" | "application/rtf" => Kind::Rtf,
                "text/plain" => Kind::Text,
                _ => return Ok(Reading::Ignored),
            };
            return self.kind(kind, bytes, level, room);
        }
        let content = if matches!(route, Route::Pdf) {
            if bytes.starts_with(b"%PDF-") {
                Content::Kind(Kind::Pdf)
            } else {
                Content::Unknown
            }
        } else {
            recognize(
                bytes,
                self.access(level),
                self.deadline,
                if matches!(route, Route::Native(_)) {
                    Probe::Native
                } else {
                    Probe::Office
                },
            )?
        };
        match content {
            Content::Storage => {
                let mut compound = Compound::open(bytes).map_err(fault)?;
                let root = compound.root();
                compound.with_storage(root, Some(self.budget.clone()), |cfb| {
                    self.storage_content(cfb, level, room, route)
                })
            }
            Content::Kind(kind)
                if !matches!(route, Route::Compound)
                    && (!matches!(route, Route::Package)
                        || matches!(kind, Kind::Docx | Kind::Xlsx | Kind::Pptx)) =>
            {
                self.kind(kind, bytes, level, room)
            }
            _ => {
                if let Route::Native(name) = route
                    && let Some(kind) = name.and_then(|n| Kind::named(std::path::Path::new(n)))
                {
                    return self.kind(kind, bytes, level, room);
                }
                Ok(Reading::Warning(
                    "unknown or unsupported embedded object".into(),
                ))
            }
        }
    }

    fn storage(
        &self,
        cfb: &mut Compound<'_>,
        root: Storage,
        level: u64,
        room: usize,
    ) -> Result<Reading, Error> {
        cfb.with_storage(root, Some(self.budget.clone()), |cfb| {
            self.storage_content(cfb, level, room, Route::Object)
        })
    }
}

fn fault(error: CompoundFault) -> Error {
    match error {
        CompoundFault::Damage(reason) => Error::Office("OLE", reason),
        CompoundFault::Time => Error::TimeLimit,
        CompoundFault::Bound(name, _) => Error::TooLarge(name),
    }
}

fn stream(cfb: &mut Compound<'_>, name: &str) -> Result<Option<Vec<u8>>, Error> {
    cfb.open_stream(cfb.root(), name).map_err(fault)
}

fn document(d: Extracted, reader: Kind) -> Document {
    let chars_cut = d.outcome == "cut chars";
    let bounds = if reader.is_container() {
        let cut = d.outcome.strip_prefix("cut ");
        d.bounds
            .into_iter()
            .filter(|(n, _)| {
                Some(n.as_str()) == cut || matches!(n.as_str(), "file-bytes" | "chars")
            })
            .collect()
    } else {
        d.bounds
    };
    Document {
        text: d.text,
        marks: d.marks,
        chars_cut,
        bounds,
        warnings: d
            .warnings
            .into_iter()
            .filter(|w| !w.starts_with("reading incomplete: chars="))
            .collect(),
        ..Document::default()
    }
}

fn native(bytes: &[u8]) -> Option<(Option<String>, &[u8])> {
    fn dword(data: &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize)
    }
    fn cstring(data: &[u8]) -> Option<(&[u8], &[u8])> {
        let end = data.iter().position(|&b| b == 0)?;
        Some((&data[..end], &data[end + 1..]))
    }
    let len = dword(bytes)?;
    let data = bytes.get(4..4usize.checked_add(len)?)?;
    let packaged = || {
        let (label, data) = cstring(data.strip_prefix(&[2, 0])?)?;
        let (source, rest) = cstring(data)?;
        let rest = rest.get(4..)?;
        let temp_len = dword(rest)?;
        let rest = rest.get(4usize.checked_add(temp_len)?..)?;
        let payload_len = dword(rest)?;
        let payload = rest.get(4..4usize.checked_add(payload_len)?)?;
        let name = if label.is_empty() { source } else { label };
        Some((
            crate::plain::decode(name).filter(|n| !n.is_empty()),
            payload,
        ))
    };
    packaged().or(Some((None, data)))
}
