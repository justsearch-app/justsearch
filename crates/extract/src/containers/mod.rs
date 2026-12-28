//! Recursive composition lives here, beside extract's only reader dispatch.
//! Parsers expose bytes and metadata; this layer owns budgets, outcomes, joins and marks.
mod alternative;
mod attachments;
pub use attachments::{
    Attachment, Inside, LIST_MISMATCH, Pictured, attachments, pdf_in, pictures_in,
};
pub(super) mod encoding;
mod mime;
mod msg;
mod office;
mod one_mail;
pub use one_mail::MailFile;
mod pst;
#[cfg(test)]
mod visible;
mod zip;
use crate::{Extracted, Failure, Kind, Limits};
use jsr_office::embedding::Budget;
use jsr_record::{Mark, MarkKind};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::time::Instant;
const DEPTH: u64 = jsr_office::embedding::DEPTH;
const ENTRIES: u64 = 10_000;
const PARTS: u64 = 10_000;
const HEADER: u64 = 1_048_576;
const EXPANDED: u64 = 1_073_741_824;
const MESSAGES: u64 = 1_000_000;
const MAX_MARKS: usize = 100_000;
pub(crate) fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").as_deref() == Ok(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}
// Office objects can reach every served kind through Ole10Native and the container routes.
// Embedded identities only (`Kind::embedded`): never recurse through extended makers.
pub fn maker(kind: Kind) -> String {
    let mut bases: Vec<_> = crate::routing::KINDS.iter().map(|k| k.embedded()).collect();
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("container-maker-misses-reader") {
        bases.retain(|s| !s.starts_with("html "));
    }
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("msg-maker-misses-reader") {
        bases.retain(|s| !s.starts_with("msg "));
    }
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("container-maker-ignores-version") {
        for s in &mut bases {
            if s.starts_with("html ") {
                *s = "html 0".into();
            }
        }
    }
    #[cfg(feature = "planted")]
    if kind.is_office_host() {
        match std::env::var("JSR_PLANT").as_deref() {
            Ok("office-maker-missing-reader") => bases.retain(|s| !s.starts_with("pdf ")),
            Ok("office-maker-ignores-version") => {
                if let Some(s) = bases.iter_mut().find(|s| s.starts_with("pdf ")) {
                    *s = "pdf 0".into();
                }
            }
            _ => {}
        }
    }
    bases.sort();
    let hash = Sha256::digest(bases.join("\n").as_bytes());
    format!(
        "{} {}-r{:02x}{:02x}{:02x}{:02x}",
        kind.name(),
        kind.version(),
        hash[0],
        hash[1],
        hash[2],
        hash[3]
    )
}
#[derive(Default)]
struct Warnings {
    lines: Vec<String>,
    counts: BTreeMap<&'static str, usize>,
}
impl Warnings {
    fn add(&mut self, kind: &'static str, text: impl AsRef<str>) {
        let n = self.counts.entry(kind).or_default();
        *n += 1;
        if *n <= 20 {
            self.lines.push(encoding::clean(text.as_ref()));
        }
    }
    fn finish(mut self) -> Vec<String> {
        for (kind, n) in self.counts {
            if n > 20 {
                self.lines
                    .push(format!("{kind}: {} further warnings ({n} total)", n - 20));
            }
        }
        self.lines
    }
}
pub(crate) struct Dispatch<'a> {
    kind: Kind,
    limits: &'a Limits,
    pub(crate) deadline: Instant,
    pub(crate) native_only: bool,
    budget: Rc<Budget>,
    entries: Rc<Cell<u64>>,
    parts: Cell<u64>,
    expanded: Rc<Cell<u64>>,
    messages: Cell<u64>,
}
impl<'a> Dispatch<'a> {
    /// The kind of the file this reading began with.
    pub(crate) fn first_kind(&self) -> Kind {
        self.kind
    }
    pub(crate) fn new(kind: Kind, limits: &'a Limits, deadline: Instant) -> Self {
        let entries = Rc::new(Cell::new(0));
        let expanded = Rc::new(Cell::new(0));
        let budget = Rc::new(Budget::with_container_counters(
            entries.clone(),
            expanded.clone(),
        ));
        Self {
            kind,
            limits,
            deadline,
            native_only: false,
            budget,
            entries,
            parts: Cell::default(),
            expanded,
            messages: Cell::default(),
        }
    }
}

struct Context<'a> {
    kind: Kind,
    limits: &'a Limits,
    deadline: Instant,
    text: String,
    chars: usize,
    marks: Vec<Mark>,
    locations: String,
    /// The message map of a top-level mailbox (`field-messages`).
    messages: String,
    /// The depth of the top-level reading: only its own messages get a sender line.
    top: u64,
    /// The mails were chosen newest first by their dates (`newest_mails`), not read in order.
    newest: bool,
    attachments: Option<attachments::List>,
    title: Option<String>,
    author: Option<String>,
    warnings: Warnings,
    bounds: BTreeMap<String, u64>,
    own_cut: Option<String>,
    chars_cut: bool,
    file_cut: bool,
    dispatch: &'a Dispatch<'a>,
}
impl<'a> Context<'a> {
    fn new(limits: &'a Limits, dispatch: &'a Dispatch<'a>) -> Self {
        let kind = dispatch.kind;
        let mut bounds: BTreeMap<_, _> = [
            ("depth", DEPTH),
            ("entries", ENTRIES),
            ("parts", PARTS),
            ("header", HEADER),
            ("expanded", EXPANDED),
            ("messages", MESSAGES),
            ("marks", MAX_MARKS as u64),
        ]
        .into_iter()
        .map(|(s, n)| (format!("{}-{s}", kind.name()), n))
        .collect();
        if kind == Kind::Msg {
            bounds.insert("msg-properties".into(), jsr_office::msg::PROPERTIES as u64);
        }
        Self {
            kind,
            limits,
            deadline: dispatch.deadline,
            text: String::new(),
            chars: 0,
            marks: Vec::new(),
            locations: String::new(),
            messages: String::new(),
            top: 0,
            newest: false,
            attachments: None,
            title: None,
            author: None,
            warnings: Warnings::default(),
            bounds,
            own_cut: None,
            chars_cut: false,
            file_cut: false,
            dispatch,
        }
    }
    fn time(&self) -> Result<(), String> {
        if Instant::now() >= self.deadline {
            Err("time limit reached".into())
        } else {
            Ok(())
        }
    }
    fn own(&mut self, s: &str) {
        let name = format!("{}-{s}", self.kind.name());
        self.own_cut.get_or_insert(name.clone());
        if s == "inner" {
            self.bounds.insert(name.clone(), 1);
        }
        self.warnings
            .add("bound", format!("reading incomplete: {name} bound reached"));
    }
    fn limit(&mut self, suffix: &str, value: u64) {
        self.own(suffix);
        self.bounds
            .insert(format!("{}-{suffix}", self.kind.name()), value);
    }
    fn reader_bound(&mut self, name: &str, value: u64) {
        if name == "chars" {
            return;
        }
        if name == "file-bytes" {
            self.file_cut();
            return;
        }
        if let Some(suffix) = name
            .strip_prefix(self.kind.name())
            .and_then(|s| s.strip_prefix('-'))
        {
            let message = self.dispatch.budget.in_message();
            let suffix = match (message, suffix) {
                (true, "embed-depth") => "depth",
                (true, "embeds") => "entries",
                (true, "embed-bytes") => "expanded",
                (_, suffix) => suffix,
            };
            if matches!(
                suffix,
                "embed-depth" | "embeds" | "embed-bytes" | "inner" | "depth"
            ) || (message
                && matches!(
                    suffix,
                    "entries" | "expanded" | "properties" | "cfb-entries" | "cfb-sectors"
                ))
            {
                let name = format!("{}-{suffix}", self.kind.name());
                self.own_cut.get_or_insert_with(|| name.clone());
                self.bounds.insert(name, value);
                return;
            }
        }
        let inner = format!("{}-inner", self.kind.name());
        if !self.bounds.contains_key(&inner) {
            self.own("inner");
        }
    }
    fn file_cut(&mut self) {
        self.file_cut = true;
        self.bounds
            .insert("file-bytes".into(), self.limits.max_input_bytes);
        self.warnings.add(
            "bound",
            format!(
                "reading incomplete: file-bytes={} bound reached",
                self.limits.max_input_bytes
            ),
        );
    }
    fn cut_chars(&mut self) {
        self.chars_cut = true;
        self.bounds
            .insert("chars".into(), self.limits.max_chars as u64);
    }
    fn separator(&self) -> usize {
        usize::from(!self.text.is_empty() && !self.text.ends_with('\n'))
    }
    fn remaining(&self) -> usize {
        self.limits
            .max_chars
            .saturating_sub(self.chars + self.separator())
    }
    fn append(&mut self, s: &str, marks: &[Mark], omitted: bool) {
        if s.is_empty() && !omitted {
            return;
        }
        if self.separator() > 0 {
            if self.chars >= self.limits.max_chars {
                self.cut_chars();
                return;
            }
            self.text.push('\n');
            self.chars += 1;
        }
        let room = self.limits.max_chars.saturating_sub(self.chars);
        let end = s.char_indices().nth(room).map_or(s.len(), |(i, _)| i);
        let base = self.text.len();
        let kept = &s[..end];
        let mut marks_cut = false;
        for m in marks {
            if matches!(m.kind, MarkKind::Heading(_)) && m.offset < kept.len() {
                if self.marks.len() < MAX_MARKS {
                    self.marks.push(Mark {
                        offset: base + m.offset,
                        kind: m.kind.clone(),
                    });
                } else {
                    marks_cut = true;
                }
            }
        }
        if marks_cut {
            self.own("marks");
        }
        self.text.push_str(kept);
        self.chars += kept.chars().count();
        if end < s.len() || omitted {
            self.cut_chars();
        }
    }
    fn heading(&mut self, name: &str) {
        let clean = encoding::clean(name);
        self.append(
            &clean,
            &[Mark {
                offset: 0,
                kind: MarkKind::Heading(1),
            }],
            false,
        );
    }
    fn entry(&mut self) -> bool {
        if self.dispatch.entries.get() >= ENTRIES {
            self.own("entries");
            false
        } else {
            self.dispatch.entries.set(self.dispatch.entries.get() + 1);
            true
        }
    }
    /// Which mails to read so that the newest fill the text bound: the mails ordered by the
    /// day in their own `Date` (undated ones as the oldest, ties and undated by place, later
    /// first), each one's text measured in a reading of its own that is thrown away, until the
    /// next would not fit. The newest is kept even when it alone does not fit. `None` (read
    /// every mail in order, as before) when the measuring takes more than a third of the time
    /// left or a mail cannot be measured.
    fn newest_mails<'m>(
        &self,
        days: &[Option<String>],
        mail: &mut dyn FnMut(usize) -> Option<std::borrow::Cow<'m, [u8]>>,
        depth: u64,
    ) -> Option<Vec<bool>> {
        #[cfg(test)]
        if tests::IN_ORDER.with(std::cell::Cell::get) {
            return None;
        }
        let now = Instant::now();
        // A third of the time left: the reading in order, should this run out, needs about as
        // long as the measuring would have and gets the other two thirds.
        let deadline = now + self.dispatch.deadline.saturating_duration_since(now) / 3;
        let mut dispatch = Dispatch::new(self.dispatch.kind, self.limits, deadline);
        dispatch.native_only = self.dispatch.native_only;
        let mut order: Vec<usize> = (0..days.len()).collect();
        if !plant("mailbox-newest-by-place") {
            order.sort_by(|&a, &b| (&days[b], b).cmp(&(&days[a], a)));
        } else {
            order.reverse();
        }
        let mut keep = vec![false; days.len()];
        let mut used = 0usize;
        for (n, &i) in order.iter().enumerate() {
            if Instant::now() >= deadline {
                return None;
            }
            let mut scratch = Context::new(self.limits, &dispatch);
            scratch.top = self.top;
            dispatch.parts.set(0);
            scratch.message(&mail(i)?, depth, false, false).ok()?;
            // One line feed may separate it from the mail before.
            used = used.saturating_add(scratch.chars + 1);
            if n > 0 && (used > self.limits.max_chars || scratch.chars_cut) {
                break;
            }
            keep[i] = true;
            if used > self.limits.max_chars || scratch.chars_cut {
                break;
            }
        }
        Some(keep)
    }
    /// Reads mail `i` (counted from 1 in the mailbox) of a mailbox; `true` when no further
    /// mail fits.
    fn mailbox_message(
        &mut self,
        i: usize,
        message: &[u8],
        depth: u64,
        fields: bool,
    ) -> Result<bool, String> {
        self.time()?;
        if self.dispatch.messages.get() >= MESSAGES {
            self.own("messages");
            return Ok(true);
        }
        self.dispatch.messages.set(self.dispatch.messages.get() + 1);
        // The shared budget counts nested mailboxes as well.
        // Label only by position in the original mailbox.
        if fields && let Some(list) = &mut self.attachments {
            list.message = Some(i + 1);
        }
        if self.kind.is_mailbox() {
            self.dispatch.parts.set(0);
        }
        let before = self.text.len();
        let separator = self.separator();
        let head = self.message(message, depth, false, false)?;
        if self.kind.is_mailbox()
            && depth == self.top
            && self.text.len() > before
            && !plant("mbox-without-message-map")
        {
            // Numbers only: ranges in the text, the position in the mailbox
            // and the date as the sender wrote it (README, field-messages).
            use std::fmt::Write;
            let start = before + separator;
            let (subject, from) = (head.subject, head.from);
            let _ = writeln!(
                self.messages,
                "{start} {} {} {} {} {} {} {}",
                self.text.len(),
                subject.start.max(start),
                subject.end.max(start),
                from.start.max(start),
                from.end.max(start),
                i + 1,
                head.date.as_deref().unwrap_or("-")
            );
        }
        Ok(self.chars_cut)
    }
    /// A top-level mailbox read from its file without holding it (README, "Mails in a
    /// mailbox"): one pass finds where each mail lies, its day and whether Thunderbird
    /// deleted it; then the mails are read one at a time, the newest first when the file
    /// is larger than the text bound. Deleted mails are left out. A mail larger than the
    /// file bound is left out as well.
    fn mailbox_file<R: std::io::Read + std::io::Seek>(
        &mut self,
        file: &mut R,
        size: u64,
        depth: u64,
        fields: bool,
    ) -> Result<(), String> {
        self.time()?;
        let deadline = self.deadline;
        let (places, more) = mime::mailbox_places(
            &mut *file,
            MESSAGES as usize,
            HEADER as usize,
            header_date,
            || {
                if Instant::now() >= deadline {
                    Err("time limit reached".into())
                } else {
                    Ok(())
                }
            },
        )?;
        let deleted = !plant("expunged-mail-read");
        let shown: Vec<usize> = (0..places.len())
            .filter(|&i| !(deleted && places[i].expunged))
            .collect();
        let max = self.limits.max_input_bytes;
        let mut keep = None;
        if size > self.limits.max_chars as u64 && !plant("mailbox-keeps-oldest") {
            let days: Vec<Option<String>> = shown.iter().map(|&i| places[i].day.clone()).collect();
            let mut failed = None;
            keep = self.newest_mails(
                &days,
                &mut |n| match mime::mail_at(file, &places[shown[n]], max) {
                    Ok(mail) => Some(std::borrow::Cow::Owned(mail.unwrap_or_default())),
                    Err(e) => {
                        failed = Some(e);
                        None
                    }
                },
                depth,
            );
            if let Some(e) = failed {
                return Err(e);
            }
            self.newest = keep.is_some() || plant("in-order-called-newest");
        }
        for (n, &i) in shown.iter().enumerate() {
            if keep.as_ref().is_some_and(|k: &Vec<bool>| !k[n]) {
                continue;
            }
            let Some(message) = mime::mail_at(file, &places[i], max)? else {
                if !self.file_cut {
                    self.file_cut();
                }
                continue;
            };
            if self.mailbox_message(i, &message, depth, fields)? {
                break;
            }
        }
        if more && !self.chars_cut {
            self.own("messages");
        }
        // Older mails were left out for the bound.
        if keep.is_some_and(|k| k.contains(&false)) {
            self.cut_chars();
        }
        Ok(())
    }
    fn container(
        &mut self,
        bytes: &[u8],
        kind: Kind,
        depth: u64,
        fields: bool,
    ) -> Result<(), String> {
        self.time()?;
        if depth > DEPTH {
            self.own("depth");
            return Ok(());
        }
        match kind {
            Kind::Mail => self.message(bytes, depth, fields, true).map(|_| ()),
            Kind::Msg => self.msg(bytes, depth, fields),
            Kind::WebArchive => self.saved_page(bytes, depth, fields),
            Kind::Mbox => {
                // A top-level mailbox with more text than the bound keeps its newest mails
                // (README, "Mails in a mailbox"); any other is read from its first mail.
                let newest = self.kind == Kind::Mbox
                    && depth == self.top
                    && bytes.len() > self.limits.max_chars
                    && !plant("mailbox-keeps-oldest");
                let mut keep = None;
                let messages: Box<dyn Iterator<Item = Vec<u8>>> = if newest {
                    let all: Vec<Vec<u8>> = mime::mailbox(bytes)?.collect();
                    let days: Vec<Option<String>> = all.iter().map(|m| header_date(m)).collect();
                    keep = self.newest_mails(
                        &days,
                        &mut |i| Some(std::borrow::Cow::Borrowed(all[i].as_slice())),
                        depth,
                    );
                    self.newest = keep.is_some() || plant("in-order-called-newest");
                    Box::new(all.into_iter())
                } else {
                    Box::new(mime::mailbox(bytes)?)
                };
                for (i, message) in messages.enumerate() {
                    if keep.as_ref().is_some_and(|k| !k[i]) {
                        continue;
                    }
                    if self.mailbox_message(i, &message, depth, fields)? {
                        break;
                    }
                }
                // Older mails were left out for the bound.
                if keep.is_some_and(|k| k.contains(&false)) {
                    self.cut_chars();
                }
                Ok(())
            }
            Kind::Zip => {
                let directory = zip::directory(
                    bytes,
                    ENTRIES.saturating_sub(self.dispatch.entries.get()) as usize,
                )?;
                if directory.cut {
                    self.own("entries");
                }
                let mut seen = HashSet::new();
                for (i, entry) in directory.entries.into_iter().enumerate() {
                    self.time()?;
                    if !self.entry() {
                        break;
                    }
                    if entry.directory {
                        continue;
                    }
                    let start = self.text.len() + self.separator();
                    self.heading(&entry.name);
                    let end = self.text.len();
                    if !seen.insert(entry.name.clone()) {
                        self.warnings
                            .add("zip entry", format!("{}: duplicate name", entry.name));
                        continue;
                    }
                    if let Err(e) = entry.readable() {
                        if entry.locked() {
                            self.locked(Some(&entry.name));
                        }
                        self.warnings
                            .add("zip entry", format!("{}: {e}", entry.name));
                        continue;
                    }
                    if entry.size > self.limits.max_input_bytes {
                        self.file_cut();
                        continue;
                    }
                    let (unpacked, n) = entry.unpack(
                        EXPANDED.saturating_sub(self.dispatch.expanded.get()),
                        self.deadline,
                    )?;
                    self.dispatch.expanded.set(self.dispatch.expanded.get() + n);
                    match unpacked {
                        zip::Unpack::Bytes(data) => {
                            let body = end + self.separator();
                            self.inner(&data, Some(&entry.name), None, false, depth)?;
                            // Children finish before their parents. The directory ordinal
                            // distinguishes even entries with the same displayed spelling.
                            if self.kind == Kind::Zip && start < end && body < self.text.len() {
                                use std::fmt::Write;
                                let _ = writeln!(
                                    self.locations,
                                    "{start} {end} {body} {} {}",
                                    self.text.len(),
                                    i + 1
                                );
                            }
                        }
                        zip::Unpack::Damaged(e) => self
                            .warnings
                            .add("zip entry", format!("{}: {e}", entry.name)),
                        zip::Unpack::Expanded => {
                            self.own("expanded");
                            break;
                        }
                    }
                }
                Ok(())
            }
            _ => Err("not a container".into()),
        }
    }
    fn mime_tree(&mut self, bytes: &[u8], unix_envelope: bool) -> Result<mime::Tree, String> {
        let tree = mime::parse(
            bytes,
            PARTS.saturating_sub(self.dispatch.parts.get()) as usize,
            HEADER as usize,
            self.deadline,
            unix_envelope,
        )?;
        self.dispatch
            .parts
            .set(self.dispatch.parts.get() + tree.parts.len() as u64);
        for warning in &tree.warnings {
            self.warnings.add("MIME structure", warning);
        }
        if tree.parts_cut {
            self.own("parts");
        }
        if tree.header_cut {
            self.own("header");
        }
        Ok(tree)
    }
    fn part_bytes<'b>(
        &mut self,
        bytes: &'b [u8],
        p: &mime::Part,
    ) -> Option<std::borrow::Cow<'b, [u8]>> {
        let room = EXPANDED
            .saturating_sub(self.dispatch.expanded.get())
            .min(self.limits.max_input_bytes);
        let (data, broken) = encoding::transfer(&bytes[p.body.clone()], &p.transfer, room as usize);
        if broken {
            self.warnings.add("transfer", "broken base64 tail dropped");
        }
        if data.len() as u64 > room {
            if self.limits.max_input_bytes <= EXPANDED.saturating_sub(self.dispatch.expanded.get())
            {
                self.file_cut();
            } else {
                self.own("expanded");
            }
            self.dispatch
                .expanded
                .set(self.dispatch.expanded.get() + room);
            return None;
        }
        self.dispatch
            .expanded
            .set(self.dispatch.expanded.get() + data.len() as u64);
        Some(data)
    }

    /// The original page, not stylesheets, previews, attachments or other HTML fragments
    /// that happen to be stored beside it. Nothing is fetched from Content-Location.
    fn saved_page(&mut self, bytes: &[u8], depth: u64, fields: bool) -> Result<(), String> {
        let tree = self.mime_tree(bytes, false)?;
        if tree.parts_cut || tree.header_cut {
            return Ok(());
        }
        let mut at = 0;
        for _ in 0..=DEPTH {
            let p = tree
                .parts
                .get(at)
                .ok_or("saved web page has no local HTML root")?;
            match p.ty.as_str() {
                "multipart/related" => {
                    at = if let Some(target) = p.start.as_deref() {
                        let mut matches = p
                            .children
                            .iter()
                            .copied()
                            .filter(|&j| tree.parts[j].id == target);
                        let child = matches
                            .next()
                            .ok_or("saved web page has no matching local HTML root")?;
                        if matches.next().is_some() {
                            return Err("saved web page has ambiguous local roots".into());
                        }
                        child
                    } else {
                        *p.children
                            .first()
                            .ok_or("saved web page has no local HTML root")?
                    };
                }
                "text/html" => {
                    if !matches!(
                        p.transfer.trim().to_ascii_lowercase().as_str(),
                        "" | "7bit" | "8bit" | "binary" | "quoted-printable" | "base64"
                    ) {
                        return Err("saved web page uses an unsupported transfer encoding".into());
                    }
                    let Some(data) = self.part_bytes(bytes, p) else {
                        return Ok(());
                    };
                    let start = self.text.len();
                    if let Some(charset) = p.charset.as_deref() {
                        let (unicode, warning) = encoding::text(&data, Some(charset));
                        if let Some(w) = warning {
                            self.warnings.add("charset", w);
                        }
                        self.inner_kind(unicode.as_bytes(), Kind::Html, None, true, depth)?;
                    } else {
                        self.inner_kind(&data, Kind::Html, None, false, depth)?;
                    }
                    // A nested page has no field of its own. Preserve a distinct
                    // title and the page address after the ordinary HTML, without
                    // following a link or exposing sibling resource locations.
                    let root = &tree.parts[0];
                    let subject = encoding::clean(&encoding::words(&root.subject));
                    if !subject.is_empty() {
                        if !self.text[start..].lines().any(|line| line == subject) {
                            self.heading(&subject);
                        }
                        if fields {
                            self.title = Some(subject);
                        }
                    }
                    let mut seen = HashSet::new();
                    for url in root.locations.iter().chain(&p.locations).flatten() {
                        if seen.insert(url)
                            && url.split_once("://").is_some_and(|(scheme, _)| {
                                scheme.eq_ignore_ascii_case("https")
                                    || scheme.eq_ignore_ascii_case("http")
                            })
                        {
                            self.append(url, &[], false);
                        }
                    }
                    return Ok(());
                }
                _ => return Err("saved web page has no supported local HTML root".into()),
            }
        }
        self.own("depth");
        Ok(())
    }

    fn message(
        &mut self,
        bytes: &[u8],
        depth: u64,
        fields: bool,
        unix_envelope: bool,
    ) -> Result<Head, String> {
        let mut head = Head::default();
        let tree = self.mime_tree(bytes, unix_envelope)?;
        let Some(root) = tree.parts.first() else {
            return Ok(head);
        };
        let subject = encoding::clean(&encoding::words(&root.subject));
        if fields {
            if !subject.is_empty() {
                self.title = Some(subject.clone());
            }
            let from = encoding::words(&root.from);
            let author = if let Some((name, tail)) = from.split_once('<') {
                let name = name.trim().trim_matches('"');
                if name.is_empty() {
                    tail.split('>').next().unwrap_or("")
                } else {
                    name
                }
            } else {
                from.trim().trim_matches('"')
            };
            let author = encoding::clean(author);
            if !author.is_empty() {
                self.author = Some(author);
            }
        }
        let at = self.text.len() + self.separator();
        self.heading(&subject);
        if self.text.len() > at {
            head.subject = at..self.text.len();
        }
        // A top-level mail names its sender and day in its own text, so that both
        // can be found and seen beside the words they belong to. Embedded mails
        // (in ZIP, Office or forwarded) keep their reading unchanged.
        if depth == self.top
            && matches!(self.kind, Kind::Mail | Kind::Mbox | Kind::Pst)
            && !plant("mail-without-sender-line")
        {
            let from = sender(&encoding::words(&root.from));
            head.date = date(&root.date);
            let line = match (from.is_empty(), &head.date) {
                (false, Some(day)) => format!("From: {from} · {day}"),
                (false, None) => format!("From: {from}"),
                (true, Some(day)) => format!("Date: {day}"),
                (true, None) => String::new(),
            };
            let at = self.text.len() + self.separator();
            self.append(&line, &[], false);
            if !from.is_empty() && self.text.len() > at {
                let start = at + "From: ".len();
                head.from = start..(start + from.len()).min(self.text.len());
            }
        }
        let mut ranks = vec![u8::MAX; tree.parts.len()];
        let mut first = vec![None; tree.parts.len()];
        for (id, p) in tree.parts.iter().enumerate().rev() {
            if p.ty == "multipart/encrypted" {
                continue;
            }
            if p.ty.starts_with("multipart/") {
                let children = selected(p, &tree.parts, &ranks);
                let root = related_root(p, &tree.parts);
                first[id] = if p.ty == "multipart/related" {
                    root.and_then(|i| first[i])
                        .or_else(|| children.iter().find_map(|&i| first[i]))
                } else {
                    children.iter().find_map(|&i| first[i])
                };
                ranks[id] = match first[id] {
                    Some(Kind::Text | Kind::Code) => 1,
                    Some(Kind::Html) if p.ty == "multipart/related" => 2,
                    Some(_) => 3,
                    None => u8::MAX,
                };
            } else {
                let kind = match p.ty.as_str() {
                    "text/plain" => Some(Kind::Text),
                    "text/html" => Some(Kind::Html),
                    _ => route(p.name.as_deref(), Some(&p.ty)),
                };
                first[id] = kind.filter(|k| *k != Kind::Picture);
                ranks[id] = match kind {
                    Some(Kind::Text | Kind::Code) => 1,
                    Some(Kind::Html) => 2,
                    Some(Kind::Picture) | None => u8::MAX,
                    Some(_) => 3,
                };
            }
        }
        let mut todo = vec![(0, true)];
        while let Some((id, can_choose)) = todo.pop() {
            self.time()?;
            let p = &tree.parts[id];
            if p.ty == "multipart/encrypted" {
                self.warnings
                    .add("encrypted", "multipart/encrypted: body not read");
                continue;
            }
            if p.ty.starts_with("multipart/") {
                // Only an already-selected plain/rich alternative is considered. Other
                // branches, attachments, signed bodies and skipped nested trees stay unread.
                let room = EXPANDED
                    .saturating_sub(self.dispatch.expanded.get())
                    .min(self.limits.max_input_bytes) as usize;
                if can_choose
                    && let Some(child) =
                        alternative::choose(p, &tree.parts, bytes, self.deadline, room)
                {
                    todo.push((child, false));
                } else {
                    let child_can_choose = can_choose
                        && !matches!(p.ty.as_str(), "multipart/alternative" | "multipart/signed");
                    todo.extend(
                        selected(p, &tree.parts, &ranks)
                            .into_iter()
                            .rev()
                            .map(|i| (i, child_can_choose)),
                    );
                }
                continue;
            }
            let attachment = p.attachment
                || p.name.is_some()
                || !matches!(p.ty.as_str(), "text/plain" | "text/html" | "message/rfc822");
            if attachment && !self.entry() {
                break;
            }
            if let Some(name) = &p.name {
                self.heading(name);
            }
            if is_picture(p) {
                self.mail_picture(bytes, p);
                continue;
            }
            let Some(data) = self.part_bytes(bytes, p) else {
                continue;
            };
            let kind = route(p.name.as_deref(), Some(&p.ty));
            let decode_mime = (matches!(kind, Some(Kind::Text | Kind::Code | Kind::Html))
                && matches!(p.ty.as_str(), "text/plain" | "text/html"))
                || (matches!(kind, Some(Kind::Csv | Kind::Tsv | Kind::Json))
                    && p.charset.is_some());
            // These names used to fall back to MIME text or JSON. Keep its
            // character decoding while applying the structured visibility rules.
            let decode_mime = decode_mime
                || (matches!(kind, Some(Kind::Calendar | Kind::Contact | Kind::Notebook))
                    && matches!(
                        p.ty.as_str(),
                        "text/plain"
                            | "text/calendar"
                            | "text/vcard"
                            | "text/x-vcard"
                            | "application/json"
                            | "application/x-ipynb+json"
                    ));
            if decode_mime {
                let (unicode, warning) = encoding::text(&data, p.charset.as_deref());
                if let Some(w) = warning {
                    self.warnings.add("charset", w);
                }
                self.inner(
                    unicode.as_bytes(),
                    p.name.as_deref(),
                    Some(&p.ty),
                    true,
                    depth,
                )?;
            } else {
                self.inner(&data, p.name.as_deref(), Some(&p.ty), false, depth)?;
            }
        }
        Ok(head)
    }
    fn inner(
        &mut self,
        bytes: &[u8],
        name: Option<&str>,
        ty: Option<&str>,
        unicode: bool,
        depth: u64,
    ) -> Result<(), String> {
        let Some(kind) = route(name, ty) else {
            self.warnings.add(
                "unsupported",
                format!(
                    "{}: unsupported inner file type {}",
                    name.unwrap_or("unnamed part"),
                    ty.unwrap_or("")
                ),
            );
            return Ok(());
        };
        self.inner_kind(bytes, kind, name, unicode, depth)
    }

    fn inner_kind(
        &mut self,
        bytes: &[u8],
        kind: Kind,
        name: Option<&str>,
        unicode: bool,
        depth: u64,
    ) -> Result<(), String> {
        if kind == Kind::Picture {
            self.picture(bytes, name, None);
            return Ok(());
        }
        if kind.is_container() {
            let previous = self.locations.len();
            let result = self.container(bytes, kind, depth + 1, false);
            if kind != Kind::Zip {
                // A ZIP inside mail cannot skip its attachment identity.
                // Keep the address of the outermost fully identified chain.
                self.locations.truncate(previous);
            }
            return match result {
                Err(reason) if reason != "time limit reached" => {
                    self.warnings.add(
                        "inner reader",
                        format!("{}: {reason}", name.unwrap_or("unnamed part")),
                    );
                    Ok(())
                }
                result => result,
            };
        }
        if self.chars_cut {
            return Ok(());
        }
        let limits = Limits {
            max_chars: self.remaining(),
            max_input_bytes: if unicode {
                self.limits.max_input_bytes.max(bytes.len() as u64)
            } else {
                self.limits.max_input_bytes
            },
            ..self.limits.clone()
        };
        let read = if unicode && kind == Kind::Html {
            let l = jsr_office::Limits {
                max_chars: limits.max_chars,
                deadline: Some(self.deadline),
                ..jsr_office::Limits::default()
            };
            jsr_office::html::read_bytes(bytes, jsr_office::html::Charset::Utf8, &l)
                .map(|d| Extracted {
                    kind,
                    title: d.title,
                    author: d.author,
                    text: d.text,
                    truncated: d.truncated,
                    outcome: if d.chars_cut {
                        "cut chars".into()
                    } else {
                        "full".into()
                    },
                    bounds: d.bounds,
                    marks: d.marks,
                    to_recognize: Vec::new(),
                    attachments: String::new(),
                    warnings: d.warnings,
                    locations: String::new(),
                    messages: String::new(),
                    newest_mails: false,
                    event_location: None,
                    photo: None,
                    heif: false,
                    evidence: None,
                })
                .map_err(|e| Failure {
                    kind: Some(kind),
                    reason: e.to_string(),
                })
        } else {
            crate::extract_input(
                std::io::Cursor::new(bytes),
                kind,
                &limits,
                self.dispatch,
                depth,
                unicode,
            )
        };
        match read {
            Ok(d) => {
                if kind == Kind::Pdf {
                    self.book(bytes, name);
                    self.list_pages(bytes, name, true, &d.to_recognize);
                }
                let chars = d.outcome == "cut chars" || d.bounds.iter().any(|(n, _)| n == "chars");
                for warning in d.warnings {
                    self.warnings.add("inner reader", warning);
                }
                for (n, v) in &d.bounds {
                    self.reader_bound(n, *v);
                }
                self.append(&d.text, &d.marks, chars);
            }
            Err(e) if e.reason == "time limit reached" => return Err(e.reason),
            Err(e) => {
                if e.reason.contains("password") {
                    self.locked(name);
                }
                self.warnings.add(
                    "inner reader",
                    format!("{}: {}", name.unwrap_or("unnamed part"), e.reason),
                );
            }
        }
        Ok(())
    }
    fn finish(mut self) -> Extracted {
        self.messages = word_positions(&self.text, &self.messages);
        let outcome = if self.chars_cut {
            self.warnings.add(
                "bound",
                format!(
                    "reading incomplete: chars={} bound reached",
                    self.limits.max_chars
                ),
            );
            "cut chars".into()
        } else if self.file_cut {
            "cut file-bytes".into()
        } else if let Some(n) = self.own_cut {
            format!("cut {n}")
        } else if self.text.trim().is_empty() {
            "no-text".into()
        } else {
            "full".into()
        };
        if outcome == "no-text" {
            self.marks.clear();
        }
        let list = self.attachments.unwrap_or_default();
        Extracted {
            kind: self.kind,
            title: self.title,
            author: self.author,
            text: self.text,
            truncated: outcome.starts_with("cut "),
            bounds: self.bounds.into_iter().collect(),
            marks: self.marks,
            to_recognize: (1..=list.count).collect(),
            attachments: list.manifest,
            outcome,
            warnings: self.warnings.finish(),
            locations: self.locations,
            messages: self.messages,
            newest_mails: self.newest,
            event_location: None,
            photo: None,
            heif: false,
            evidence: None,
        }
    }
}
/// Each map line gains where its mail's words stand in the index: the first position, the
/// position after its last word and its number of words, with the engine's breaks at every
/// mail (jsr_tokenize::for_each_spanned_between). The engine scores a mailbox by its best mail
/// from these and the positions of the asked words, without reading the text again.
fn word_positions(text: &str, map: &str) -> String {
    if map.is_empty() || plant("mail-words-unplaced") {
        return map.to_owned();
    }
    let starts: Vec<usize> = map
        .lines()
        .filter_map(|l| l.split(' ').next()?.parse().ok())
        .collect();
    let ends: Vec<usize> = map
        .lines()
        .filter_map(|l| l.split(' ').nth(1)?.parse().ok())
        .collect();
    let mut breaks = starts.clone();
    breaks.extend(ends.last());
    // First position, position after the last, number of words.
    let mut words: Vec<Option<(u32, u32, u64)>> = vec![None; starts.len()];
    jsr_tokenize::for_each_spanned_between(text, &breaks, |_, pos, span| {
        let at = starts.partition_point(|&s| s <= span.start);
        if at == 0 || span.start >= ends[at - 1] {
            return;
        }
        let w = words[at - 1].get_or_insert((pos, pos, 0));
        w.1 = pos + 1;
        w.2 += 1;
    });
    let mut out = String::with_capacity(map.len() + 24 * starts.len());
    let mut previous = 0;
    for (line, w) in map.lines().zip(words) {
        let (first, end, n) = w.unwrap_or((previous, previous, 0));
        previous = end;
        out.push_str(line);
        out.push_str(&format!(" {first} {end} {n}\n"));
    }
    out
}
/// Where a message's subject and sender stand in the text, and its day.
#[derive(Default)]
struct Head {
    subject: std::ops::Range<usize>,
    from: std::ops::Range<usize>,
    date: Option<String>,
}
/// `Name <address>` from a decoded From field, without quotes; the address alone
/// when no name is given.
fn sender(from: &str) -> String {
    let from = from.trim();
    let shown = if let Some((name, tail)) = from.split_once('<') {
        let name = name.trim().trim_matches('"').trim();
        let address = tail.split('>').next().unwrap_or("").trim();
        match (name.is_empty(), address.is_empty()) {
            (true, _) => address.to_owned(),
            (false, true) => name.to_owned(),
            (false, false) => format!("{name} <{address}>"),
        }
    } else {
        from.trim_matches('"').to_owned()
    };
    let shown = encoding::clean(&shown);
    let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    // A sender line is one line of reasonable length.
    match shown.char_indices().nth(320) {
        Some((at, _)) => shown[..at].to_owned(),
        None => shown,
    }
}
/// The day of a message's own `Date` header (unfolded), as [`date`] reads it.
fn header_date(message: &[u8]) -> Option<String> {
    let mut value: Option<String> = None;
    for line in message.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            break;
        }
        if line[0] == b' ' || line[0] == b'\t' {
            if let Some(v) = value.as_mut() {
                v.push(' ');
                v.push_str(String::from_utf8_lossy(line).trim());
            }
            continue;
        }
        if value.is_some() {
            break;
        }
        if line.len() > 5 && line[..5].eq_ignore_ascii_case(b"date:") {
            value = Some(String::from_utf8_lossy(&line[5..]).trim().to_owned());
        }
    }
    date(&value?)
}
/// The day of an RFC 5322 date as the sender wrote it (`2019-05-03`), ignoring the zone:
/// `[Day,] DD Mon YYYY ...`, with obsolete two-digit years. Anything else gives none.
fn date(field: &str) -> Option<String> {
    let field = field.trim();
    let field = field.split_once(',').map_or(field, |(_, rest)| rest);
    let mut words = field.split_whitespace();
    let day: u32 = words.next()?.parse().ok()?;
    let month = words.next()?.get(..3)?.to_ascii_lowercase();
    let year = words.next()?;
    let month = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|m| *m == month)?
        + 1;
    if !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: u32 = match (year.len(), year.parse::<u32>().ok()?) {
        (2, y) if y < 50 => 2000 + y,
        (2, y) => 1900 + y,
        (3, y) => 1900 + y,
        (4, y) => y,
        _ => return None,
    };
    let days = match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    ((1..=days).contains(&day) && (1900..=9999).contains(&year))
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}
fn route(name: Option<&str>, ty: Option<&str>) -> Option<Kind> {
    name.and_then(|s| Kind::named(std::path::Path::new(s)))
        .or_else(|| ty.and_then(crate::routing::content_type))
}
fn is_picture(p: &mime::Part) -> bool {
    match route(p.name.as_deref(), Some(&p.ty)) {
        Some(kind) => kind == Kind::Picture,
        None => p.ty.starts_with("image/"),
    }
}
fn related_root(p: &mime::Part, parts: &[mime::Part]) -> Option<usize> {
    p.start
        .as_ref()
        .and_then(|id| p.children.iter().find(|&&i| parts[i].id == *id))
        .or_else(|| p.children.first())
        .copied()
}
fn selected(p: &mime::Part, parts: &[mime::Part], ranks: &[u8]) -> Vec<usize> {
    match p.ty.as_str() {
        "multipart/alternative" => p
            .children
            .iter()
            .min_by_key(|&&i| ranks[i])
            .copied()
            .filter(|&i| ranks[i] != u8::MAX)
            .into_iter()
            .collect(),
        "multipart/signed" => p.children.first().copied().into_iter().collect(),
        "multipart/related" => {
            let root = related_root(p, parts);
            p.children
                .iter()
                .filter(|&&i| {
                    Some(i) == root || (parts[i].name.is_some() && !is_picture(&parts[i]))
                })
                .copied()
                .collect()
        }
        _ => p.children.clone(),
    }
}
pub fn read(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
    dispatch: &Dispatch<'_>,
    level: u64,
    fields: bool,
) -> Result<Extracted, Failure> {
    let mut ctx = Context::new(limits, dispatch);
    ctx.top = level;
    // Mail of a top-level mail or mailbox, also inside it, knows more character sets.
    let _more = encoding::More::enter(level == 1 && matches!(kind, Kind::Mail | Kind::Mbox));
    if fields && matches!(kind, Kind::Mail | Kind::Mbox | Kind::Zip | Kind::Msg) {
        if dispatch.native_only {
            ctx.limit("scan-pages", 0);
        } else {
            ctx.attachments = Some(attachments::List::default());
        }
    }
    ctx.container(bytes, kind, level, fields)
        .and_then(|()| ctx.time())
        .map_err(|reason| Failure {
            kind: Some(kind),
            reason,
        })?;
    let mut result = ctx.finish();
    result.kind = kind;
    Ok(result)
}

/// The names in a ZIP archive's directory, when it is one.
pub(crate) fn zip_names(bytes: &[u8]) -> Option<Vec<String>> {
    let directory = zip::directory(bytes, ENTRIES as usize).ok()?;
    Some(directory.entries.into_iter().map(|e| e.name).collect())
}
/// A top-level mailbox read from its file (`Context::mailbox_file`), at most
/// `routing::MAILBOX_BYTES` long.
pub fn read_mailbox<R: std::io::Read + std::io::Seek>(
    mut file: R,
    limits: &Limits,
    dispatch: &Dispatch<'_>,
) -> Result<Extracted, Failure> {
    let kind = dispatch.first_kind();
    let fail = |reason: String| Failure {
        kind: Some(kind),
        reason,
    };
    let size = file
        .seek(std::io::SeekFrom::End(0))
        .and_then(|size| file.seek(std::io::SeekFrom::Start(0)).map(|_| size))
        .map_err(|e| fail(format!("io: {e}")))?;
    let bound = crate::routing::input_bound(kind, limits.max_input_bytes);
    if size > bound {
        return Err(fail(format!("over file-bytes: {bound}")));
    }
    let mut ctx = Context::new(limits, dispatch);
    ctx.top = 1;
    let _more = encoding::More::enter(true);
    // Pictures attached to mails of an Outlook data file are not offered for recognition:
    // its attachments cannot be found again without the whole file.
    if dispatch.native_only {
        ctx.limit("scan-pages", 0);
    } else if kind != Kind::Pst {
        ctx.attachments = Some(attachments::List::default());
    }
    if kind == Kind::Pst {
        ctx.pst_file(&mut file)
    } else {
        ctx.mailbox_file(&mut file, size, 1, true)
    }
    .and_then(|()| ctx.time())
    .map_err(fail)?;
    let mut result = ctx.finish();
    result.kind = kind;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    thread_local! {
        /// Makes the measuring of a large mailbox give up, as when its time runs out.
        pub(super) static IN_ORDER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    #[test]
    fn a_mailbox_read_in_order_after_the_measuring_gives_up_is_not_called_newest() {
        let mut mbox = String::new();
        for i in 1..=30 {
            mbox.push_str(&format!(
                "From a Fri Mar  4 09:12:00 2016\nFrom: P <p@example.net>\nSubject: Note {i}\n\
                 Date: {i} Mar 2016 09:12:00 +0100\nX-Padding: {}\n\nbody word{i}\n\n",
                "x".repeat(200)
            ));
        }
        let limits = Limits {
            max_chars: 300,
            ..Limits::default()
        };
        let read = || {
            crate::extract_stream(
                std::io::Cursor::new(mbox.clone().into_bytes()),
                Kind::Mbox,
                &limits,
                Instant::now() + limits.time,
            )
            .unwrap()
        };
        let newest = read();
        assert!(newest.newest_mails && newest.truncated);
        assert!(newest.text.trim_end().ends_with("body word30"));
        IN_ORDER.with(|f| f.set(true));
        let in_order = read();
        IN_ORDER.with(|f| f.set(false));
        // Read as before: the first mails, cut, and not marked as the newest.
        assert!(in_order.truncated && in_order.text.starts_with("Note 1\n"));
        assert!(!in_order.newest_mails);
    }
    #[test]
    fn container_makers_cover_reachable_reader_versions() {
        check_makers([Kind::Mail, Kind::Mbox, Kind::Zip, Kind::Msg]);
    }
    #[test]
    fn office_makers_cover_reachable_reader_versions() {
        check_makers(
            crate::routing::KINDS
                .into_iter()
                .filter(|k| k.is_office_host()),
        );
    }
    fn check_makers(kinds: impl IntoIterator<Item = Kind>) {
        let mut served: Vec<_> = crate::routing::KINDS
            .iter()
            .chain(crate::routing::EXTENSIONS.iter().map(|(_, k)| k))
            .chain(crate::routing::CONTENT_TYPES.iter().map(|(_, k)| k))
            .chain(crate::routing::WHOLE_NAMES.iter().map(|(_, k)| k))
            .map(|k| k.embedded())
            .collect();
        served.sort();
        served.dedup();
        let hash = Sha256::digest(served.join("\n").as_bytes());
        for kind in kinds {
            // A top-level evidence suffix (`-e<n>`, with an Excel revision `.<r>`) names no
            // reading of embedded content.
            let maker = kind.maker();
            let maker = if matches!(kind, Kind::Zip | Kind::Xlsx | Kind::Xls | Kind::Ods) {
                let location = if kind == Kind::Zip { "-l1" } else { "-l2" };
                assert!(maker.ends_with(location));
                let maker = maker.strip_suffix(location).unwrap_or(&maker);
                // Built-in dates read as dates, and large sheets read whole, only at the top level.
                let maker = match kind {
                    Kind::Xlsx | Kind::Xls => maker.strip_suffix("-d2").unwrap_or(maker),
                    Kind::Ods => maker.strip_suffix("-s1").unwrap_or(maker),
                    _ => maker,
                };
                maker.to_owned()
            } else {
                maker
            };
            let suffix = match kind {
                Kind::Xlsx => format!("-e{}.{}", jsr_record::EVIDENCE, jsr_office::xlsx::REVISION),
                Kind::Pptx | Kind::Docx => format!("-e{}.1", jsr_record::EVIDENCE),
                _ => format!("-e{}", jsr_record::EVIDENCE),
            };
            let maker = if kind.evidence() {
                maker.strip_suffix(&suffix).unwrap_or(&maker).to_owned()
            } else {
                maker
            };
            assert_eq!(
                maker,
                format!(
                    "{} {}-r{:02x}{:02x}{:02x}{:02x}",
                    kind.name(),
                    kind.version(),
                    hash[0],
                    hash[1],
                    hash[2],
                    hash[3]
                ),
                "container-maker-misses-reader / container-maker-ignores-version: maker must cover all reachable base versions"
            );
        }
    }
    #[test]
    fn container_routes_are_versioned() {
        let mut routes = Vec::new();
        for &(ext, k) in crate::routing::EXTENSIONS {
            assert_eq!(
                crate::routing::extension(ext),
                Some(k),
                "container-route-unversioned: extension routing differs"
            );
            routes.push(format!("extension {ext} {}", k.name()));
        }
        for &(ty, k) in crate::routing::CONTENT_TYPES {
            assert_eq!(
                crate::routing::content_type(ty),
                Some(k),
                "container-route-unversioned: content-type routing differs"
            );
            routes.push(format!("content-type {ty} {}", k.name()));
        }
        for &(name, k) in crate::routing::WHOLE_NAMES {
            assert_eq!(crate::routing::whole_name(name), Some(k));
            routes.push(format!("filename {name} {}", k.name()));
        }
        routes.sort();
        let version = [
            Kind::Mail.version(),
            Kind::Mbox.version(),
            Kind::Zip.version(),
            Kind::Msg.version(),
        ]
        .join("-");
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/readings/container-routes-{version}.txt"));
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            routes.join("\n") + "\n",
            "container-route-unversioned: routing changed without a container version change"
        );
    }
}
