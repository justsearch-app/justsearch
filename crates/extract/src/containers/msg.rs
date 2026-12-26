//! Outlook message composition on the shared container output and budgets.
use super::{Context, DEPTH, EXPANDED, encoding, office, route};
use crate::Kind;
use jsr_office::{
    CompoundFault, Document, Error,
    cfb::{Compound, Storage},
    embedding::{Reader, Reading, Route},
    msg::{self, BINARY, Header, Properties, STRING8, UNICODE},
};

const PLAIN: u16 = 0x1000;
const RTF: u16 = 0x1009;
const HTML: u16 = 0x1013;

// Keep picture reads off the native CFB sector counter, opened-stream
// set and mini-stream state. Open at most one extra view of these same
// immutable bytes, shared by every embedded message in this compound.
pub(super) struct PictureStreams<'a> {
    bytes: &'a [u8],
    view: Option<Compound<'a>>,
}

impl Context<'_> {
    pub(super) fn msg(&mut self, bytes: &[u8], level: u64, fields: bool) -> Result<(), String> {
        let mut cfb = match Compound::open(bytes) {
            Ok(cfb) => cfb,
            Err(CompoundFault::Bound(name, value)) => {
                self.cfb_cut(name, value);
                return Ok(());
            }
            Err(CompoundFault::Damage(e)) => return Err(e),
            Err(CompoundFault::Time) => return Err("time limit reached".into()),
        };
        let root = cfb.root();
        let mut pictures = PictureStreams { bytes, view: None };
        self.msg_storage(
            &mut cfb,
            root,
            Header::Message,
            level,
            fields,
            self.attachments.as_ref().map(|_| &mut pictures),
        )
    }

    pub(super) fn msg_storage(
        &mut self,
        cfb: &mut Compound<'_>,
        root: Storage,
        header: Header,
        level: u64,
        fields: bool,
        pictures: Option<&mut PictureStreams<'_>>,
    ) -> Result<(), String> {
        let budget = self.dispatch.budget.clone();
        budget.message(|| self.msg_storage_at(cfb, root, header, level, fields, pictures))
    }

    fn msg_storage_at(
        &mut self,
        cfb: &mut Compound<'_>,
        root: Storage,
        header: Header,
        level: u64,
        fields: bool,
        mut pictures: Option<&mut PictureStreams<'_>>,
    ) -> Result<(), String> {
        self.time()?;
        if level > DEPTH {
            self.own("depth");
            return Ok(());
        }
        if self.chars_cut {
            return Ok(());
        }
        let properties = match self.msg_properties(cfb, root, header) {
            Ok(p) => p,
            Err(CompoundFault::Damage(e)) => return Err(e),
            Err(e) => {
                self.msg_fault::<()>(Err(e), "MSG properties")?;
                return Ok(());
            }
        };
        let internet = properties.integer(0x3fde).map(i64::from);
        let page = properties
            .integer(0x3ffd)
            .map(i64::from)
            .or(internet)
            .unwrap_or(1252);
        let subject = self.msg_string(cfb, &properties, 0x0037, page)?;
        let subject = if subject.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            subject
        } else if let Some(normalized) = self.msg_string(cfb, &properties, 0x0e1d, page)? {
            let prefix = self
                .msg_string(cfb, &properties, 0x003d, page)?
                .unwrap_or_default();
            Some(prefix + &normalized)
        } else {
            None
        };
        if let Some(subject) = subject
            .map(|s| encoding::clean(&s))
            .filter(|s| !s.is_empty())
        {
            self.heading(&subject);
            if fields {
                self.title = Some(subject);
            }
        }
        if fields {
            self.author = self.msg_first(cfb, &properties, &[0x0c1a, 0x0042, 0x5d01], page)?;
            if self.author.is_none()
                && self
                    .msg_string(cfb, &properties, 0x0c1e, page)?
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case("SMTP"))
            {
                self.author = self.msg_first(cfb, &properties, &[0x0c1f], page)?;
            }
            self.author = self.author.take().map(|s| encoding::clean(&s));
        }
        if !self.chars_cut {
            self.msg_body(cfb, &properties, page, internet)?;
        }
        drop(properties);
        for (_, attachment) in msg::attachments(cfb, root) {
            self.time()?;
            if self.chars_cut || !self.entry() {
                break;
            }
            self.msg_attachment(cfb, attachment, level, page, pictures.as_deref_mut())?;
        }
        Ok(())
    }

    fn msg_properties(
        &mut self,
        cfb: &mut Compound<'_>,
        root: Storage,
        header: Header,
    ) -> Result<Properties, CompoundFault> {
        let expanded = &self.dispatch.expanded;
        Properties::read(
            cfb,
            root,
            header,
            EXPANDED - expanded.get(),
            |n| expanded.set(expanded.get() + n as u64),
            |w| self.warnings.add("MSG properties", w),
        )
    }

    fn msg_bytes(
        &mut self,
        cfb: &mut Compound<'_>,
        properties: &Properties,
        id: u16,
        ty: u16,
    ) -> Result<Option<Vec<u8>>, CompoundFault> {
        let expanded = &self.dispatch.expanded;
        properties.bytes(
            cfb,
            id,
            ty,
            EXPANDED - expanded.get(),
            |n| expanded.set(expanded.get() + n as u64),
            |w| self.warnings.add("MSG properties", w),
        )
    }

    fn cfb_cut(&mut self, name: &str, value: usize) {
        self.limit(name, value as u64);
    }

    fn msg_fault<T>(
        &mut self,
        result: Result<T, CompoundFault>,
        name: &str,
    ) -> Result<Option<T>, String> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(CompoundFault::Time) => Err("time limit reached".into()),
            Err(CompoundFault::Damage(reason)) => {
                self.warnings
                    .add("MSG reading", format!("{name}: {reason}"));
                Ok(None)
            }
            Err(CompoundFault::Bound("expanded", _)) => {
                self.own("expanded");
                Ok(None)
            }
            Err(CompoundFault::Bound(bound, value)) => {
                self.cfb_cut(bound, value);
                Ok(None)
            }
        }
    }

    fn msg_string(
        &mut self,
        cfb: &mut Compound<'_>,
        properties: &Properties,
        id: u16,
        page: i64,
    ) -> Result<Option<String>, String> {
        for ty in [UNICODE, STRING8] {
            let bytes = self.msg_bytes(cfb, properties, id, ty);
            if let Some(Some(bytes)) = self.msg_fault(bytes, &format!("MSG property {id:04X}"))? {
                match decode(&bytes, ty, page, usize::MAX) {
                    Ok(text) => return Ok(Some(text)),
                    Err(reason) => self.warnings.add("MSG charset", reason),
                }
            }
        }
        Ok(None)
    }

    fn msg_first(
        &mut self,
        cfb: &mut Compound<'_>,
        properties: &Properties,
        ids: &[u16],
        page: i64,
    ) -> Result<Option<String>, String> {
        for &id in ids {
            if let Some(text) = self
                .msg_string(cfb, properties, id, page)?
                .filter(|s| !s.chars().all(|c| c.is_control() || c.is_whitespace()))
            {
                return Ok(Some(text));
            }
        }
        Ok(None)
    }

    fn msg_body(
        &mut self,
        cfb: &mut Compound<'_>,
        properties: &Properties,
        page: i64,
        internet: Option<i64>,
    ) -> Result<(), String> {
        let native = match properties.integer(0x1016) {
            Some(1) => Some(PLAIN),
            Some(2) => Some(RTF),
            Some(3) => Some(HTML),
            _ => None,
        };
        for id in native.into_iter().chain(
            [HTML, RTF, PLAIN]
                .into_iter()
                .filter(|id| Some(*id) != native),
        ) {
            let types: &[u16] = match id {
                HTML => &[BINARY, UNICODE, STRING8],
                RTF => &[BINARY],
                _ => &[UNICODE, STRING8],
            };
            let tag = types.iter().find(|&&ty| properties.has(id, ty));
            if tag.is_none() && Some(id) != native {
                continue;
            }
            if let Some(&ty) = tag {
                let bytes = self.msg_bytes(cfb, properties, id, ty);
                let bounded = matches!(bytes, Err(CompoundFault::Bound(..)));
                let bytes = self.msg_fault(bytes, "MSG body")?.flatten();
                if bounded {
                    return Ok(());
                }
                if let Some(bytes) = bytes {
                    let limits = jsr_office::Limits {
                        max_chars: self.remaining(),
                        deadline: Some(self.deadline),
                        ..Default::default()
                    };
                    let read = match id {
                        PLAIN => decode(&bytes, ty, page, limits.max_chars.saturating_add(1))
                            .map(|text| {
                                let chars_cut = text.chars().nth(limits.max_chars).is_some();
                                Document {
                                    text,
                                    chars_cut,
                                    truncated: chars_cut,
                                    ..Default::default()
                                }
                            })
                            .map_err(|reason| Error::Office("msg", reason)),
                        HTML => match (ty, internet) {
                            (BINARY, None) => jsr_office::html::read_message(&bytes, &limits),
                            (BINARY, Some(1200 | 1201)) => {
                                let charset = if internet == Some(1200) {
                                    jsr_office::html::Charset::Utf16Le
                                } else {
                                    jsr_office::html::Charset::Utf16Be
                                };
                                jsr_office::html::read_bytes(&bytes, charset, &limits)
                            }
                            _ => decode(
                                &bytes,
                                ty,
                                if ty == BINARY {
                                    internet.unwrap_or(page)
                                } else {
                                    page
                                },
                                jsr_office::html::MAX_INPUT_BYTES as usize + 1,
                            )
                            .map_err(|reason| Error::Office("msg", reason))
                            .and_then(|text| jsr_office::html::read_unicode(&text, &limits)),
                        },
                        _ => {
                            let expanded = &self.dispatch.expanded;
                            let rtf = msg::decompress_rtf(
                                &bytes,
                                EXPANDED - expanded.get(),
                                self.deadline,
                                |n| expanded.set(expanded.get() + n as u64),
                                |w| self.warnings.add("MSG RTF", w),
                            );
                            let bounded = matches!(rtf, Err(CompoundFault::Bound(..)));
                            let Some(rtf) = self.msg_fault(rtf, "MSG body")? else {
                                if bounded {
                                    return Ok(());
                                }
                                continue;
                            };
                            jsr_office::rtf::read_message(&rtf, &limits)
                        }
                    };
                    match read {
                        Ok(d) if !d.text.trim().is_empty() || d.truncated => {
                            self.msg_document(d);
                            return Ok(());
                        }
                        Ok(_) => {}
                        Err(Error::TimeLimit) => return Err("time limit reached".into()),
                        Err(e) => self.warnings.add("MSG body", e.to_string()),
                    }
                }
            }
            self.warnings.add(
                "MSG body",
                format!("MSG body {id:04X} missing, empty or unreadable"),
            );
        }
        Ok(())
    }

    fn msg_attachment(
        &mut self,
        cfb: &mut Compound<'_>,
        root: Storage,
        level: u64,
        page: i64,
        pictures: Option<&mut PictureStreams<'_>>,
    ) -> Result<(), String> {
        let properties = self.msg_properties(cfb, root, Header::Attachment);
        let Some(properties) = self.msg_fault(properties, "MSG attachment")? else {
            return Ok(());
        };
        if properties.boolean(0x7ffe) {
            return Ok(());
        }
        let name = self.msg_first(cfb, &properties, &[0x3707, 0x3704, 0x3001], page)?;
        let clean_name = name.as_deref().map(encoding::clean);
        let label = clean_name.as_deref().unwrap_or("unnamed attachment");
        if let Some(name) = &name {
            self.heading(name);
        }
        if self.chars_cut {
            return Ok(());
        }

        match properties.integer(0x3705) {
            Some(1) => {
                let mime = self.msg_string(cfb, &properties, 0x370e, page)?;
                let mime = mime
                    .as_deref()
                    .map(|s| s.split(';').next().unwrap_or("").trim());
                let kind = route(name.as_deref().map(str::trim), mime);
                let picture = kind == Some(Kind::Picture)
                    || (kind.is_none()
                        && mime.is_some_and(|s| {
                            s.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("image/"))
                        }));
                if picture {
                    if let Some(streams) = pictures {
                        self.msg_picture(streams, &properties, clean_name.as_deref(), mime)?;
                    }
                    return Ok(());
                }
                let data = self.msg_bytes(cfb, &properties, 0x3701, BINARY);
                match self.msg_fault(data, label)? {
                    Some(Some(data)) => {
                        self.msg_value(&data, kind, clean_name.as_deref(), level)?
                    }
                    Some(None) => self.warnings.add(
                        "MSG attachment",
                        format!("{label}: missing MSG attachment data"),
                    ),
                    None => {}
                }
            }
            Some(method @ (5 | 6)) => {
                if level >= DEPTH {
                    self.own("depth");
                    return Ok(());
                }
                if !self.entry() {
                    return Ok(());
                }
                let Some(storage) = self.msg_fault(properties.attached_storage(cfb), label)? else {
                    return Ok(());
                };
                if method == 5 {
                    match self.msg_storage(
                        cfb,
                        storage,
                        Header::Embedded,
                        level + 1,
                        false,
                        pictures,
                    ) {
                        Err(e) if e != "time limit reached" => {
                            self.warnings.add("MSG attachment", format!("{label}: {e}"))
                        }
                        result => result?,
                    }
                } else {
                    let reading = self
                        .dispatch
                        .storage(cfb, storage, level + 1, self.remaining());
                    self.msg_object(reading, label)?;
                }
            }
            Some(2 | 3 | 4 | 7) => {}
            method => self.warnings.add(
                "MSG attachment",
                match method {
                    Some(method) => format!("{label}: unknown MSG attachment method {method}"),
                    None => format!("{label}: missing MSG attachment method"),
                },
            ),
        }
        Ok(())
    }

    fn msg_picture(
        &mut self,
        streams: &mut PictureStreams<'_>,
        properties: &Properties,
        name: Option<&str>,
        mime: Option<&str>,
    ) -> Result<(), String> {
        let label = name.unwrap_or("unnamed attachment");
        let view = match &mut streams.view {
            Some(view) => view,
            None => {
                let Some(view) = self.msg_fault(Compound::open(streams.bytes), label)? else {
                    self.own("inner");
                    return Ok(());
                };
                streams.view.insert(view)
            }
        };
        let Some(list) = &mut self.attachments else {
            return Ok(());
        };
        let data = properties.bytes(
            view,
            0x3701,
            BINARY,
            EXPANDED - list.expanded,
            |n| list.expanded += n as u64,
            |w| self.warnings.add("MSG properties", w),
        );
        match data {
            Ok(Some(data)) => self.picture(&data, name, mime),
            Err(CompoundFault::Bound("expanded", _)) => self.limit("scan-bytes", EXPANDED),
            Ok(None) => {
                self.own("inner");
                self.warnings.add(
                    "MSG attachment",
                    format!("{label}: missing MSG attachment data"),
                );
            }
            Err(e) => {
                self.msg_fault::<()>(Err(e), label)?;
                self.own("inner");
            }
        }
        Ok(())
    }

    fn msg_value(
        &mut self,
        data: &[u8],
        kind: Option<Kind>,
        name: Option<&str>,
        level: u64,
    ) -> Result<(), String> {
        if let Some(kind) = kind {
            return self.inner_kind(data, kind, name, false, level);
        }
        let label = name.unwrap_or("unnamed attachment");
        match office::recognize(
            data,
            self.dispatch.access(level),
            self.deadline,
            office::Probe::Native,
        ) {
            Ok(office::Content::Kind(kind)) => self.inner_kind(data, kind, name, false, level),
            Ok(office::Content::Storage) => {
                if level >= DEPTH {
                    self.own("depth");
                    return Ok(());
                }
                let reading = self
                    .dispatch
                    .bytes(data, Route::Object, level + 1, self.remaining());
                self.msg_object(reading, label)
            }
            Ok(office::Content::Unknown) => {
                self.warnings.add(
                    "unsupported",
                    format!("{label}: unsupported inner file type"),
                );
                Ok(())
            }
            Err(e) => self.msg_object(Err(e), label),
        }
    }

    fn msg_object(&mut self, reading: Result<Reading, Error>, label: &str) -> Result<(), String> {
        match reading {
            Ok(Reading::Text(document)) => self.msg_document(*document),
            Ok(Reading::Warning(w)) => self.warnings.add("MSG attachment", format!("{label}: {w}")),
            Ok(Reading::Linked | Reading::Ignored) => {}
            Err(Error::TimeLimit) => return Err("time limit reached".into()),
            Err(Error::TooLarge("embedded input size")) => self.file_cut(),
            Err(Error::TooLarge("embed-bytes")) => self.own("expanded"),
            Err(Error::TooLarge(_)) => self.own("inner"),
            Err(e) => self.warnings.add("MSG attachment", format!("{label}: {e}")),
        }
        Ok(())
    }

    fn msg_document(&mut self, document: Document) {
        for warning in document.warnings {
            self.warnings.add("inner reader", warning);
        }
        for (name, value) in document.bounds {
            self.reader_bound(&name, value);
        }
        self.append(&document.text, &document.marks, document.chars_cut);
    }
}

fn decode(bytes: &[u8], ty: u16, page: i64, limit: usize) -> Result<String, String> {
    if ty == UNICODE {
        let (pairs, tail) = bytes.as_chunks::<2>();
        return Ok(
            char::decode_utf16(pairs.iter().copied().map(u16::from_le_bytes))
                .map(|c| c.unwrap_or('\u{fffd}'))
                .chain((!tail.is_empty()).then_some('\u{fffd}'))
                .collect(),
        );
    }
    if page == 65001 {
        return Ok(bytes
            .utf8_chunks()
            .flat_map(|chunk| {
                chunk
                    .valid()
                    .chars()
                    .chain((!chunk.invalid().is_empty()).then_some('\u{fffd}'))
            })
            .take(limit)
            .collect());
    }
    let page = if matches!(page, 20127 | 28591) {
        1252
    } else {
        page
    };
    if jsr_office::rtf_encoding::decode(page, 128).is_none() {
        return Err(format!("unsupported MSG code page {page}"));
    }
    Ok(encoding::page_chars(bytes, page).take(limit).collect())
}
