//! The lasting form, independent of filesystems. See the part's README.
mod evidence;
mod heard;
mod look;
mod scans;
mod vectors;
pub use evidence::{EVIDENCE, Evidence, Hidden, MAX_EVIDENCE_BYTES};
pub use heard::{Heard, MAX_WORD_BYTES};
pub use look::Look;
pub use scans::{
    Bounds, COMPOSE, Composed, Composition, Drawing, Drawn, PageSource, Recognition, Recognized,
    Sources, cheap_maker, one_reader,
};
pub use vectors::Vectors;

use sha2::{Digest, Sha256};
use std::fmt;

pub const MARKER: &[u8] = b"justsearch index folder\n";
pub const FILE_HEADER: &[u8; 8] = b"JSRECS01";
pub const DEFAULT_BOUND: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Damage(pub &'static str);
impl fmt::Display for Damage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Damage {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotInForm(pub &'static str);
impl fmt::Display for NotInForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for NotInForm {}

#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
}

pub struct Key<'a> {
    pub fingerprint: [u8; 32],
    pub kind: &'a str,
    pub form: u32,
    pub given: &'a [u8],
    pub maker: &'a [u8],
    pub bounds: &'a [u8],
}

#[derive(Debug)]
pub struct Record<'a> {
    pub bytes: &'a [u8],
    pub key: &'a [u8],
    pub fingerprint: &'a [u8],
    pub kind: &'a str,
    pub form: u32,
    pub given: &'a [u8],
    pub maker: &'a [u8],
    pub bounds: &'a [u8],
    pub parts: Vec<Part<'a>>,
}

pub fn checksum(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
/// Two lowercase digits per byte, including leading zeroes.
pub fn lower_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[usize::from(b >> 4)] as char);
        out.push(DIGITS[usize::from(b & 15)] as char);
    }
    out
}
fn name_ok(s: &[u8]) -> bool {
    (1..=64).contains(&s.len())
        && s.iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}
fn hex(s: &[u8]) -> bool {
    s.iter()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}
fn version(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}
/// Read the kind and form from a lasting record key without opening its record.
pub fn key_kind(key: &[u8]) -> Result<(&str, u32), Damage> {
    let mut cursor = Cursor { bytes: key, pos: 0 };
    cursor.take(32)?;
    Ok((cursor.name()?, cursor.u32()?))
}
/// Rebuild older single-reader compositions from their saved decisions. A
/// scheduled walk already has the key and need not open the record.
pub fn needs_recomposition(key: &[u8]) -> bool {
    fn legacy(key: &[u8]) -> Result<bool, Damage> {
        let mut c = Cursor { bytes: key, pos: 0 };
        c.take(32)?;
        if c.name()? != "composed" || !matches!(c.u32()?, 1 | 2) {
            return Ok(false);
        }
        c.bytes()?; // given
        Ok(Composed::parse(c.bytes()?)
            .is_some_and(|maker| maker.earlier() && one_reader(&maker.model)))
    }
    legacy(key).unwrap_or(false)
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Damage> {
        let end = self.pos.checked_add(n).ok_or(Damage("length overflow"))?;
        let value = self
            .bytes
            .get(self.pos..end)
            .ok_or(Damage("field runs past record"))?;
        self.pos = end;
        Ok(value)
    }
    fn u32(&mut self) -> Result<u32, Damage> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| Damage("u32"))?,
        ))
    }
    fn u64(&mut self) -> Result<u64, Damage> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().map_err(|_| Damage("u64"))?,
        ))
    }
    fn bytes(&mut self) -> Result<&'a [u8], Damage> {
        let n = self.u32()?;
        self.take(n as usize)
    }
    fn name(&mut self) -> Result<&'a str, Damage> {
        let n = self.take(1)?[0] as usize;
        let b = self.take(n)?;
        if !name_ok(b) {
            return Err(Damage("invalid name"));
        }
        std::str::from_utf8(b).map_err(|_| Damage("invalid name"))
    }
}
impl<'a> Record<'a> {
    /// Checks length, checksum, framing, then requested key, in that order.
    pub fn read(bytes: &'a [u8], bound: usize, key: Option<&[u8]>) -> Result<Self, Damage> {
        let mut c = Cursor { bytes, pos: 0 };
        let len = c.u64()?;
        if len > bound as u64 || len > bytes.len().saturating_sub(8) as u64 || len < 32 {
            return Err(Damage("record length"));
        }
        let end = 8 + len as usize;
        let sum_at = end - 32;
        let verify = true;
        #[cfg(feature = "planted")]
        let verify =
            verify && std::env::var("JSR_PLANT").as_deref() != Ok("record-checksum-unchecked");
        if verify && checksum(&bytes[..sum_at]) != bytes[sum_at..end] {
            return Err(Damage("record checksum"));
        }
        c.bytes = &bytes[..sum_at];
        let fingerprint = c.take(32)?;
        let kind = c.name()?;
        let form = c.u32()?;
        let given = c.bytes()?;
        let maker = c.bytes()?;
        let bounds = c.bytes()?;
        let record_key = &bytes[8..c.pos];
        let mut parts = Vec::new();
        let mut previous = "";
        while c.pos < sum_at {
            let name = c.name()?;
            if name <= previous {
                return Err(Damage("parts out of order or repeated"));
            }
            previous = name;
            let n = c.u64()?;
            if n > (sum_at - c.pos) as u64 {
                return Err(Damage("part length"));
            }
            let content = c.take(n as usize)?;
            // Planted: a decoder that hands out other content than the record holds.
            #[cfg(feature = "planted")]
            let content =
                if std::env::var("JSR_PLANT").as_deref() == Ok("record-reads-other-content") {
                    &content[..content.len().saturating_sub(1)]
                } else {
                    content
                };
            parts.push(Part {
                name,
                bytes: content,
            });
        }
        if key.is_some_and(|k| k != record_key) {
            return Err(Damage("record key mismatch"));
        }
        Ok(Self {
            bytes: &bytes[..end],
            key: record_key,
            fingerprint,
            kind,
            form,
            given,
            maker,
            bounds,
            parts,
        })
    }
    /// Whether this record holds text this program reads: a `text` record of form 1, or a
    /// composition (`composed`, form 1 or 2, a supported composing version). The one view of stored text.
    pub fn known(&self) -> bool {
        self.form == 1 && self.kind == "text"
            || matches!(self.form, 1 | 2)
                && self.kind == "composed"
                && Composed::parse(self.maker)
                    .is_some_and(|m| m.earlier() || m.compose == COMPOSE || m.attachment_text())
    }
    /// The text of a record `known` names, validated; None for other kinds and forms.
    pub fn text(&self) -> Result<Option<&'a str>, NotInForm> {
        if !self.known() {
            return Ok(None);
        }
        let composed = self.kind == "composed";
        let mut outcome = None;
        let mut text = None;
        for p in &self.parts {
            if known_part(p.name) {
                let s = std::str::from_utf8(p.bytes).map_err(|_| NotInForm("text is not UTF-8"))?;
                match p.name {
                    "outcome" => outcome = Some(s),
                    "text" => text = Some(s),
                    _ => {}
                }
            }
        }
        let maker = std::str::from_utf8(self.maker).map_err(|_| NotInForm("maker is not UTF-8"))?;
        // A composition is its own kind; a reader's maker never holds " + ".
        if !composed && maker.contains(" + ") && !plant("record-composed-maker-unchecked") {
            return Err(NotInForm(
                "a text record's maker holds \" + \": a composed text is not in this form",
            ));
        }
        let reader = maker.split([' ', ':']).next().unwrap_or(maker);
        let bounds =
            std::str::from_utf8(self.bounds).map_err(|_| NotInForm("bounds are not UTF-8"))?;
        let mut bound_names = Vec::new();
        let mut previous = "";
        if composed {
            scans::composition(self)?;
            bound_names.push("chars");
        } else if !bounds.is_empty() {
            for pair in bounds.split(';') {
                let (name, value) = pair
                    .split_once('=')
                    .ok_or(NotInForm("bounds must be name=value pairs"))?;
                if !name_ok(name.as_bytes())
                    || name <= previous
                    || value.is_empty()
                    || !value.bytes().all(|b| b.is_ascii_digit())
                    || (value.len() > 1 && value.starts_with('0'))
                {
                    return Err(NotInForm("bounds names or values are not canonical"));
                }
                let owned = name.starts_with(&format!("{reader}-"));
                #[cfg(feature = "planted")]
                let owned = owned
                    || std::env::var("JSR_PLANT").as_deref() == Ok("record-reader-bound-unowned");
                let program = ["chars", "file-bytes", "memory-bytes"].contains(&name);
                if !program && !owned {
                    return Err(NotInForm("bound does not belong to reader"));
                }
                previous = name;
                bound_names.push(name);
            }
        }
        if !composed && !self.given.is_empty() {
            return Err(NotInForm("text given must be empty"));
        }
        let outcome = outcome.ok_or(NotInForm("missing outcome"))?;
        // A composition names the cut of its reader, its drawings or its own `chars`.
        let named_bound = |prefix: &str| {
            outcome.strip_prefix(prefix).is_some_and(|name| {
                bound_names.contains(&name)
                    || composed && prefix == "cut " && name_ok(name.as_bytes())
            })
        };
        let has_text = outcome == "full" || named_bound("cut ");
        let no_text = outcome == "no-text"
            || !composed
                && (outcome == "died"
                    || outcome
                        .strip_prefix("failed ")
                        .is_some_and(|s| !s.is_empty() && !s.contains(['\r', '\n']))
                    || named_bound("over "));
        if !has_text && !no_text {
            return Err(NotInForm("unknown outcome"));
        }
        if has_text != text.is_some() {
            return Err(NotInForm("text presence disagrees with outcome"));
        }
        if let Some(p) = self.parts.iter().find(|p| p.name == "marks") {
            let text = text.ok_or(NotInForm("marks without text"))?;
            let check = true;
            #[cfg(feature = "planted")]
            let check =
                check && std::env::var("JSR_PLANT").as_deref() != Ok("record-marks-unchecked");
            if check {
                parse_marks(
                    std::str::from_utf8(p.bytes).map_err(|_| NotInForm("marks UTF-8"))?,
                    text,
                )?;
            }
        }
        if let Some(p) = self.parts.iter().find(|p| p.name == "to-recognize") {
            scans::pages(p.bytes)?;
        }
        Ok(text)
    }
}
#[cfg(feature = "planted")]
fn plant(name: &str) -> bool {
    std::env::var("JSR_PLANT").as_deref() == Ok(name)
}
#[cfg(not(feature = "planted"))]
fn plant(_: &str) -> bool {
    false
}
/// The serving rule of a `text` record (README, "Serving"): a full result, an empty one and a
/// failure of the content serve under any bounds. A result that a bound shaped (cut at one,
/// over one, or a death under them) serves only while none of the program's bounds `chars`,
/// `file-bytes` and `memory-bytes` is larger than the one the record was made under; one cut at
/// the reader's own bound serves while its maker is unchanged.
pub fn serves(
    maker: &str,
    outcome: &str,
    old_bounds: &str,
    chars: u64,
    file_bytes: u64,
    memory_bytes: u64,
) -> bool {
    let named = outcome
        .strip_prefix("cut ")
        .or_else(|| outcome.strip_prefix("over "));
    if outcome != "died" && named.is_none() {
        return true;
    }
    if outcome == "died" && plant("died-requires-equal-bounds") {
        return old_bounds
            == format!("chars={chars};file-bytes={file_bytes};memory-bytes={memory_bytes}");
    }
    if outcome != "died" && plant("cut-served-under-larger-bound") {
        return true;
    }
    if !plant("own-bound-compares-program")
        && named.is_some_and(|n| {
            n.starts_with(&format!(
                "{}-",
                maker.split([' ', ':']).next().unwrap_or(maker)
            ))
        })
    {
        return true;
    }
    let Some(old) = old_bounds
        .split(';')
        .map(|pair| {
            let (name, value) = pair.split_once('=')?;
            Some((name, value.parse::<u64>().ok()?))
        })
        .collect::<Option<std::collections::BTreeMap<_, _>>>()
    else {
        return false;
    };
    [
        ("chars", chars),
        ("file-bytes", file_bytes),
        ("memory-bytes", memory_bytes),
    ]
    .iter()
    .filter(|(name, _)| !plant("cut-compares-one-bound") || named.is_none_or(|n| n == *name))
    .all(|(name, value)| old.get(name).is_some_and(|n| *value <= *n))
        && named.is_none_or(|n| ["chars", "file-bytes", "memory-bytes"].contains(&n))
}
pub fn known_part(name: &str) -> bool {
    matches!(
        name,
        "outcome" | "text" | "notes" | "marks" | "to-recognize" | "evidence"
    ) || name.starts_with("field-")
}

pub fn encode(key: &Key<'_>, parts: &[Part<'_>]) -> Result<Vec<u8>, Damage> {
    fn name(out: &mut Vec<u8>, n: &str) -> Result<(), Damage> {
        if !name_ok(n.as_bytes()) {
            return Err(Damage("invalid name"));
        }
        out.push(n.len() as u8);
        out.extend_from_slice(n.as_bytes());
        Ok(())
    }
    fn bytes(out: &mut Vec<u8>, b: &[u8]) -> Result<(), Damage> {
        out.extend_from_slice(
            &u32::try_from(b.len())
                .map_err(|_| Damage("field too large"))?
                .to_le_bytes(),
        );
        out.extend_from_slice(b);
        Ok(())
    }
    let mut out = vec![0; 8];
    out.extend_from_slice(&key.fingerprint);
    name(&mut out, key.kind)?;
    out.extend_from_slice(&key.form.to_le_bytes());
    bytes(&mut out, key.given)?;
    bytes(&mut out, key.maker)?;
    bytes(&mut out, key.bounds)?;
    let mut previous = "";
    for p in parts {
        if p.name <= previous {
            return Err(Damage("parts out of order or repeated"));
        }
        previous = p.name;
        name(&mut out, p.name)?;
        out.extend_from_slice(&(p.bytes.len() as u64).to_le_bytes());
        out.extend_from_slice(p.bytes);
    }
    let len = (out.len() - 8 + 32) as u64;
    out[..8].copy_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&checksum(&out));
    Ok(out)
}

pub fn file<'a>(records: impl IntoIterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut out = FILE_HEADER.to_vec();
    for r in records {
        out.extend_from_slice(r);
    }
    out
}
pub struct RecordFile<'a> {
    bytes: &'a [u8],
    pub offset: usize,
    bound: usize,
    failed: bool,
}
impl<'a> RecordFile<'a> {
    pub fn read(bytes: &'a [u8], bound: usize) -> Result<Self, Damage> {
        if !bytes.starts_with(FILE_HEADER) {
            return Err(Damage("record file header"));
        }
        Ok(Self {
            bytes,
            offset: 8,
            bound,
            failed: false,
        })
    }
}
impl<'a> Iterator for RecordFile<'a> {
    type Item = Result<Record<'a>, Damage>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.offset == self.bytes.len() {
            return None;
        }
        let result = Record::read(&self.bytes[self.offset..], self.bound, None);
        match &result {
            Ok(r) => self.offset += r.bytes.len(),
            Err(_) => self.failed = true,
        }
        Some(result)
    }
}

/// A position in the stored UTF-8 text. Unknown mark kinds are skipped on reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub offset: usize,
    pub kind: MarkKind,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Page(usize),
    Heading(u8),
    AfterPages,
}

/// The beginning of this minute as a player shows it: `7:00`, `1:12:00`.
pub fn clock(minute: usize) -> String {
    match minute / 60 {
        0 => format!("{minute}:00"),
        hours => format!("{hours}:{:02}:00", minute % 60),
    }
}

pub fn marks_text(marks: &[Mark]) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for m in marks {
        match m.kind {
            MarkKind::Page(n) => {
                let _ = writeln!(s, "{} page {n}", m.offset);
            }
            MarkKind::Heading(n) => {
                let _ = writeln!(s, "{} heading {n}", m.offset);
            }
            MarkKind::AfterPages => {
                let _ = writeln!(s, "{} after-pages", m.offset);
            }
        }
    }
    s
}
pub fn parse_marks(s: &str, text: &str) -> Result<Vec<Mark>, NotInForm> {
    let mut marks = Vec::new();
    let mut previous = 0;
    if !s.is_empty() && !s.ends_with('\n') {
        return Err(NotInForm("mark line not terminated"));
    }
    for line in s.lines() {
        let mut fields = line.split(' ');
        let number = |s: &str| -> Result<usize, NotInForm> {
            if s.is_empty()
                || !s.bytes().all(|b| b.is_ascii_digit())
                || (s.len() > 1 && s.starts_with('0'))
            {
                return Err(NotInForm("mark number"));
            }
            s.parse().map_err(|_| NotInForm("mark number"))
        };
        let offset = number(fields.next().ok_or(NotInForm("mark offset"))?)?;
        if offset < previous || offset > text.len() || !text.is_char_boundary(offset) {
            return Err(NotInForm(
                "mark offset out of order or outside text boundary",
            ));
        }
        previous = offset;
        let name = fields.next().ok_or(NotInForm("mark kind"))?;
        if !name_ok(name.as_bytes()) {
            return Err(NotInForm("mark kind"));
        }
        let kind = match name {
            "page" => {
                let n = number(fields.next().ok_or(NotInForm("page number"))?)?;
                if n == 0 {
                    return Err(NotInForm("page number"));
                }
                MarkKind::Page(n)
            }
            "heading" => {
                let n = number(fields.next().ok_or(NotInForm("heading level"))?)?;
                if !(1..=6).contains(&n) {
                    return Err(NotInForm("heading level"));
                }
                MarkKind::Heading(n as u8)
            }
            "after-pages" => MarkKind::AfterPages,
            _ => continue,
        };
        if fields.next().is_some() {
            return Err(NotInForm("extra mark fields"));
        }
        marks.push(Mark { offset, kind });
    }
    Ok(marks)
}
