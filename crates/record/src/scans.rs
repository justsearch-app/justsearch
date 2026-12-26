//! Kind-specific validation for the scans step's lasting forms.
use crate::{Damage, Key, NotInForm, Part, Record, encode, hex, lower_hex, name_ok, version};

fn decimal(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s.len() == 1 || !s.starts_with('0'))
}
fn page(s: &str) -> bool {
    decimal(s) && s != "0"
}
pub(crate) fn pages(bytes: &[u8]) -> Result<(), NotInForm> {
    let s = std::str::from_utf8(bytes).map_err(|_| NotInForm("page list UTF-8"))?;
    if !s.is_empty() && !s.ends_with('\n') {
        return Err(NotInForm("page line not terminated"));
    }
    let mut previous = "";
    for n in s.split_terminator('\n') {
        if !page(n) || (n.len(), n) <= (previous.len(), previous) {
            return Err(NotInForm(
                "page numbers not canonical, distinct and ascending",
            ));
        }
        previous = n;
    }
    Ok(())
}

fn recognized_maker(s: &str) -> bool {
    let mut fields = s.split(';');
    if fields.next() != Some("ppocr6-small") {
        return false;
    }
    for name in [
        "line-finder=",
        "line-reader=",
        "text-line-orientation=",
        "dictionary=",
    ] {
        if !fields
            .next()
            .and_then(|s| s.strip_prefix(name))
            .is_some_and(|s| s.len() == 64 && hex(s.as_bytes()))
        {
            return false;
        }
    }
    if !fields
        .next()
        .and_then(|s| s.strip_prefix("recognize="))
        .is_some_and(version)
    {
        return false;
    }
    let mut previous = "";
    for field in fields {
        let Some((name, value)) = field.split_once('=') else {
            return false;
        };
        if !name.starts_with("setting-")
            || !name_ok(name.as_bytes())
            || name <= previous
            || !value.len().is_multiple_of(2)
            || !hex(value.as_bytes())
        {
            return false;
        }
        previous = name;
    }
    true
}

/// A drawn record's `size` part: `<width> <height>`, canonical decimals, both at least 1.
fn drawn_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let s = std::str::from_utf8(bytes).ok()?;
    let (w, h) = s.split_once(' ')?;
    if !page(w) || !page(h) {
        return None;
    }
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// The maker of a cheap first reading (`recognized` form 2):
/// `tesseract <version>;program=<token>;language=<lang>[+<lang>]...;data=<64 hex>[+<64 hex>]...;oem=<n>;psm=<n>`,
/// one data hash per language in order.
pub fn cheap_maker(s: &str) -> bool {
    let mut fields = s.split(';');
    let Some(version) = fields.next().and_then(|f| f.strip_prefix("tesseract ")) else {
        return false;
    };
    let field =
        |f: Option<&str>, name: &str| f.and_then(|f| f.strip_prefix(name)).map(str::to_owned);
    let (Some(program), Some(language), Some(data), Some(oem), Some(psm)) = (
        field(fields.next(), "program="),
        field(fields.next(), "language="),
        field(fields.next(), "data="),
        field(fields.next(), "oem="),
        field(fields.next(), "psm="),
    ) else {
        return false;
    };
    let languages: Vec<&str> = language.split('+').collect();
    let hashes: Vec<&str> = data.split('+').collect();
    fields.next().is_none()
        && crate::version(version)
        && crate::version(&program)
        && languages
            .iter()
            .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
        && hashes.len() == languages.len()
        && hashes.iter().all(|h| h.len() == 64 && hex(h.as_bytes()))
        && decimal(&oem)
        && decimal(&psm)
}
/// A model of two readers, `adaptive <version> | <cheap maker> | <heavy maker>`, as earlier
/// programs wrote it: such a composition's text is served, and nothing is composed under it.
fn two_readers(s: &str) -> bool {
    let mut f = s.split(" | ");
    f.next()
        .and_then(|route| route.strip_prefix("adaptive "))
        .is_some_and(version)
        && f.next().is_some_and(cheap_maker)
        && f.next().is_some_and(recognized_maker)
        && f.next().is_none()
}
/// Whether this program composes under this model: one reader's maker.
pub fn one_reader(model: &str) -> bool {
    recognized_maker(model) || cheap_maker(model)
}
/// A composition's form by its model: the heavy reader's maker (form 1), or the cheap
/// reader's or an earlier program's two readers (form 2).
fn composition_model(s: &str) -> Option<u32> {
    if recognized_maker(s) {
        Some(1)
    } else if cheap_maker(s) || two_readers(s) {
        Some(2)
    } else {
        None
    }
}

// Attached and standalone renderings can carry the fitted DPI.
fn dpi_notes(maker: &[u8]) -> bool {
    if maker.starts_with(b"pictures attachments-1-")
        || maker.starts_with(b"pictures attachments-check-")
    {
        return true;
    }
    maker.strip_prefix(b"render ").is_some_and(|version| {
        let significant = version
            .iter()
            .position(|b| *b != b'0')
            .unwrap_or(version.len());
        version.iter().all(u8::is_ascii_digit) && !matches!(&version[significant..], b"" | b"1")
    })
}

impl Record<'_> {
    /// Validates a supported kind/form. False means an opaque unknown kind or later form.
    pub fn validate(&self) -> Result<bool, NotInForm> {
        if self.kind == "vectors" {
            return self.vectors().map(|vectors| vectors.is_some());
        }
        if self.kind == "look" {
            return self.look().map(|look| look.is_some());
        }
        if self.kind == "heard" {
            return self.heard().map(|heard| heard.is_some());
        }
        if self.known() {
            self.text()?;
            return Ok(true);
        }
        if matches!(self.form, 1 | 2) && self.kind == "composed" {
            // Another composing version is not judged: the next run that can makes it again.
            let maker = Composed::parse(self.maker).ok_or(NotInForm("composed maker"))?;
            if composition_model(&maker.model) != Some(self.form) {
                return Err(NotInForm("composed form and model disagree"));
            }
            return Ok(false);
        }
        let cheap = self.kind == "recognized" && self.form == 2;
        if !cheap && (self.form != 1 || !matches!(self.kind, "recognized" | "drawn")) {
            return Ok(false);
        }
        let maker = std::str::from_utf8(self.maker).map_err(|_| NotInForm("maker UTF-8"))?;
        let bounds = std::str::from_utf8(self.bounds).map_err(|_| NotInForm("bounds UTF-8"))?;
        if self.kind == "recognized" {
            if !bounds.is_empty() {
                return Err(NotInForm("recognized bounds must be empty"));
            }
            let maker_ok = if cheap {
                cheap_maker(maker)
            } else {
                recognized_maker(maker)
            };
            if self.given.len() != 32 || !maker_ok {
                return Err(NotInForm("recognized given or maker"));
            }
        } else {
            let mut fields = bounds.split(';');
            if !["file-bytes=", "memory-bytes=", "pixels="]
                .into_iter()
                .all(|name| {
                    fields
                        .next()
                        .and_then(|s| s.strip_prefix(name))
                        .is_some_and(decimal)
                })
                || fields.next().is_some()
            {
                return Err(NotInForm("expected canonical drawing bounds"));
            }
            let given = std::str::from_utf8(self.given).map_err(|_| NotInForm("page UTF-8"))?;
            let drawing_maker = maker
                .strip_prefix("render ")
                .or_else(|| maker.strip_prefix("pictures "))
                .is_some_and(version);
            if !page(given) || !drawing_maker {
                return Err(NotInForm("drawn page or maker"));
            }
        }
        let part = |name| self.parts.iter().find(|p| p.name == name).map(|p| p.bytes);
        let outcome = std::str::from_utf8(part("outcome").ok_or(NotInForm("missing outcome"))?)
            .map_err(|_| NotInForm("outcome UTF-8"))?;
        let full = outcome == "full";
        if self.kind == "recognized" {
            if !matches!(outcome, "full" | "no-text" | "died") {
                return Err(NotInForm("recognized outcome"));
            }
            if full != part("text").is_some() || full != part("lines").is_some() {
                return Err(NotInForm("recognized text/lines presence"));
            }
            if let Some(notes) = part("notes") {
                std::str::from_utf8(notes).map_err(|_| NotInForm("notes UTF-8"))?;
            }
            if full {
                let text = std::str::from_utf8(part("text").ok_or(NotInForm("missing text"))?)
                    .map_err(|_| NotInForm("text UTF-8"))?;
                let lines = part("lines").ok_or(NotInForm("missing lines"))?;
                if (!text.is_empty() && !text.ends_with('\n'))
                    || text.contains('\r')
                    || !lines.len().is_multiple_of(36)
                    || text.bytes().filter(|b| *b == b'\n').count() != lines.len() / 36
                {
                    return Err(NotInForm("recognized line framing or count"));
                }
                for line in lines.as_chunks::<36>().0 {
                    let confidence = f32::from_le_bytes(
                        line[32..36]
                            .try_into()
                            .map_err(|_| NotInForm("confidence"))?,
                    );
                    if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
                        return Err(NotInForm("confidence outside [0,1]"));
                    }
                }
            }
        } else {
            let failed = outcome
                .strip_prefix("failed ")
                .is_some_and(|s| !s.is_empty() && !s.contains(['\r', '\n']));
            if !matches!(outcome, "full" | "over pixels" | "died") && !failed {
                return Err(NotInForm("drawn outcome"));
            }
            if dpi_notes(self.maker)
                && let Some(notes) = part("notes")
            {
                let valid = notes.strip_prefix(b"dpi ").is_some_and(|dpi| {
                    dpi.len() == 3
                        && dpi.iter().all(u8::is_ascii_digit)
                        && (b"150".as_slice()..=b"299".as_slice()).contains(&dpi)
                });
                if !full || !valid {
                    return Err(NotInForm("drawn dpi note"));
                }
            }
            if full != part("pixels").is_some()
                || part("pixels").is_some_and(|s| s.len() != 64 || !hex(s))
            {
                return Err(NotInForm("drawn pixels presence or hex"));
            }
            if let Some(size) = part("size")
                && (!full || drawn_size(size).is_none())
            {
                return Err(NotInForm("drawn size"));
            }
        }
        Ok(true)
    }

    /// Parts understood by this record's kind/form; unknown parts remain opaque.
    pub fn known_part(&self, name: &str) -> bool {
        self.form == 1
            && match self.kind {
                "text" => crate::known_part(name),
                "composed" => crate::known_part(name) || name == "sources",
                "recognized" => matches!(name, "outcome" | "text" | "lines" | "notes"),
                _ => false,
            }
            || self.form == 2
                && match self.kind {
                    "recognized" => matches!(name, "outcome" | "text" | "lines" | "notes"),
                    "composed" => crate::known_part(name) || name == "sources",
                    _ => false,
                }
            || self.form == 1
                && match self.kind {
                    "vectors" => {
                        matches!(name, "notes" | "numbers" | "sources" | "tokens" | "vectors")
                    }
                    "look" => matches!(name, "none" | "values"),
                    "heard" => matches!(name, "none" | "words"),
                    "drawn" => {
                        matches!(name, "outcome" | "pixels" | "size")
                            || name == "notes" && dpi_notes(self.maker)
                    }
                    _ => false,
                }
    }
}

/// Bounds as `name=value` pairs, in their written order. A piece without `=` is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bounds(pub Vec<(String, String)>);
impl Bounds {
    pub fn parse(text: &str) -> Self {
        Self(
            text.split(';')
                .filter_map(|pair| pair.split_once('='))
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
        )
    }
    /// The last value of that name that is a number.
    pub fn number(&self, name: &str) -> Option<u64> {
        self.0
            .iter()
            .rev()
            .filter(|(n, _)| n == name)
            .find_map(|(_, value)| value.parse().ok())
    }
    /// Every numbered bound here is also in `limits`, and not above it there.
    pub fn within(&self, limits: &Bounds) -> bool {
        self.0.iter().all(|(name, _)| {
            self.number(name)
                .is_none_or(|n| limits.number(name).is_some_and(|limit| n <= limit))
        })
    }
    /// The pairs of these names, in their order.
    pub fn only(&self, names: &[&str]) -> Self {
        Self(
            self.0
                .iter()
                .filter(|(name, _)| names.contains(&name.as_str()))
                .cloned()
                .collect(),
        )
    }
    /// One pair per name, ascending by name; a later pair and `other`'s pairs win.
    pub fn with(&self, other: &Bounds) -> Self {
        let mut pairs = std::collections::BTreeMap::new();
        for (name, value) in self.0.iter().chain(&other.0) {
            pairs.insert(name.clone(), value.clone());
        }
        Self(pairs.into_iter().collect())
    }
}
impl std::fmt::Display for Bounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, (name, value)) in self.0.iter().enumerate() {
            write!(f, "{}{name}={value}", if i == 0 { "" } else { ";" })?;
        }
        Ok(())
    }
}

/// The outcome of drawing one page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drawing {
    /// Pixels by their SHA-256; `dpi` when a fitted PDF page was drawn below 300 dpi.
    Full {
        pixels: [u8; 32],
        dpi: Option<u16>,
    },
    OverPixels,
    Failed(String),
    Died,
}
impl Drawing {
    /// The `outcome` part.
    pub fn outcome(&self) -> String {
        match self {
            Self::Full { .. } => "full".into(),
            Self::OverPixels => "over pixels".into(),
            Self::Failed(reason) => format!("failed {reason}"),
            Self::Died => "died".into(),
        }
    }
    /// The dpi a drawing helper's notes name: none, or `dpi <150..299>`.
    pub fn dpi_note(notes: &str) -> Result<Option<u16>, NotInForm> {
        if notes.is_empty() {
            return Ok(None);
        }
        notes
            .strip_prefix("dpi ")
            .filter(|dpi| dpi.len() == 3 && dpi.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|dpi| dpi.parse().ok())
            .filter(|dpi| (150..=299).contains(dpi))
            .map(Some)
            .ok_or(NotInForm("drawn dpi note"))
    }
}
/// A `drawn` record of form 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub page: String,
    pub maker: String,
    pub bounds: Bounds,
    pub drawing: Drawing,
}
impl Drawn {
    pub fn encode(&self, fingerprint: [u8; 32]) -> Result<Vec<u8>, Damage> {
        self.encode_sized(fingerprint, None)
    }
    /// With the drawn pixels' width and height (`size`, only with `full`), for evidence.
    pub fn encode_sized(
        &self,
        fingerprint: [u8; 32],
        size: Option<(u32, u32)>,
    ) -> Result<Vec<u8>, Damage> {
        let outcome = self.drawing.outcome();
        let (notes, pixels) = match &self.drawing {
            Drawing::Full { pixels, dpi } => {
                (dpi.map(|d| format!("dpi {d}")), Some(lower_hex(pixels)))
            }
            _ => (None, None),
        };
        let mut parts = Vec::new();
        if let Some(notes) = &notes {
            parts.push(Part {
                name: "notes",
                bytes: notes.as_bytes(),
            });
        }
        parts.push(Part {
            name: "outcome",
            bytes: outcome.as_bytes(),
        });
        if let Some(pixels) = &pixels {
            parts.push(Part {
                name: "pixels",
                bytes: pixels.as_bytes(),
            });
        }
        let size = size
            .filter(|_| pixels.is_some())
            .map(|(w, h)| format!("{w} {h}"));
        if let Some(size) = &size {
            parts.push(Part {
                name: "size",
                bytes: size.as_bytes(),
            });
        }
        encode(
            &Key {
                fingerprint,
                kind: "drawn",
                form: 1,
                given: self.page.as_bytes(),
                maker: self.maker.as_bytes(),
                bounds: self.bounds.to_string().as_bytes(),
            },
            &parts,
        )
    }
}

/// The outcome of recognizing one page's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recognition {
    Full,
    NoText,
    Died,
}
impl Recognition {
    pub fn outcome(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::NoText => "no-text",
            Self::Died => "died",
        }
    }
}
/// A `recognized` record of form 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recognized {
    pub pixels: [u8; 32],
    pub maker: String,
    pub outcome: Recognition,
}
impl Recognized {
    /// `text` and `lines` are written only with the outcome `Full`.
    pub fn encode(
        &self,
        fingerprint: [u8; 32],
        text: &str,
        lines: &[u8],
    ) -> Result<Vec<u8>, Damage> {
        let mut parts = Vec::new();
        let full = self.outcome == Recognition::Full;
        if full {
            parts.push(Part {
                name: "lines",
                bytes: lines,
            });
        }
        parts.push(Part {
            name: "outcome",
            bytes: self.outcome.outcome().as_bytes(),
        });
        if full {
            parts.push(Part {
                name: "text",
                bytes: text.as_bytes(),
            });
        }
        encode(
            &Key {
                fingerprint,
                kind: "recognized",
                form: 1,
                given: &self.pixels,
                maker: self.maker.as_bytes(),
                bounds: b"",
            },
            &parts,
        )
    }
}

impl Recognized {
    /// A cheap reading (form 2): its lines as form 1 keeps them, with `notes` (one remark per
    /// line): why a `died` reading died.
    pub fn encode_cheap(
        &self,
        fingerprint: [u8; 32],
        text: &str,
        lines: &[u8],
        notes: Option<&str>,
    ) -> Result<Vec<u8>, Damage> {
        let full = self.outcome == Recognition::Full;
        let mut parts = Vec::new();
        if full {
            parts.push(Part {
                name: "lines",
                bytes: lines,
            });
        }
        if let Some(notes) = notes {
            parts.push(Part {
                name: "notes",
                bytes: notes.as_bytes(),
            });
        }
        parts.push(Part {
            name: "outcome",
            bytes: self.outcome.outcome().as_bytes(),
        });
        if full {
            parts.push(Part {
                name: "text",
                bytes: text.as_bytes(),
            });
        }
        encode(
            &Key {
                fingerprint,
                kind: "recognized",
                form: 2,
                given: &self.pixels,
                maker: self.maker.as_bytes(),
                bounds: b"",
            },
            &parts,
        )
    }
}

/// The version of the composing rule. `1` could join the last typed word to the first recognized
/// one; `2-lf` and `attachments-2` left recognized lines as they were read, across columns and
/// with words broken at their ends.
pub const COMPOSE: &str = "3";
const COMPOSE_ATTACHED: &str = "attachments-3";

/// The maker of a `composed` record: `<reader> + <drawing> + <model> + compose <version>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composed {
    pub reader: String,
    pub drawing: String,
    pub model: String,
    pub compose: String,
}
impl Composed {
    /// Older programs must not try to rebuild these headings as ordinary page marks.
    pub fn attachment_text(&self) -> bool {
        matches!(
            self.compose.as_str(),
            "attachments-1" | "attachments-2" | COMPOSE_ATTACHED
        ) && self.drawing.starts_with("pictures attachments-")
    }
    /// Made by an earlier version of the rule, which this program still reads and can check.
    pub fn earlier(&self) -> bool {
        matches!(self.compose.as_str(), "1" | "2-lf")
            || self.attachment_text() && self.compose != COMPOSE_ATTACHED
    }
    /// Lines recognized on a page follow each other as a person reads them.
    pub fn arranged(&self) -> bool {
        matches!(self.compose.as_str(), COMPOSE | COMPOSE_ATTACHED)
    }
    /// This program's composing version.
    pub fn new(reader: &str, drawing: &str, model: &str) -> Self {
        Self {
            reader: reader.into(),
            drawing: drawing.into(),
            model: model.into(),
            compose: if drawing.starts_with("pictures attachments-") {
                COMPOSE_ATTACHED
            } else {
                COMPOSE
            }
            .into(),
        }
    }
    /// None when the maker does not name the four stages in form.
    pub fn parse(maker: &[u8]) -> Option<Self> {
        let maker = std::str::from_utf8(maker).ok()?;
        let mut stages = maker.split(" + ");
        let (reader, drawing, model, compose) = (
            stages.next()?,
            stages.next()?,
            stages.next()?,
            stages.next()?,
        );
        let compose = compose.strip_prefix("compose ")?;
        (stages.next().is_none()
            && !reader.is_empty()
            && drawing
                .strip_prefix("render ")
                .or_else(|| drawing.strip_prefix("pictures "))
                .is_some_and(version)
            && composition_model(model).is_some()
            && version(compose))
        .then(|| Self {
            reader: reader.into(),
            drawing: drawing.into(),
            model: model.into(),
            compose: compose.into(),
        })
    }
    /// The record's bytes: `given` the SHA-256 of `sources`, bounds `chars=<n>`, the parts
    /// given (a text record's) and `sources`.
    pub fn encode(
        &self,
        fingerprint: [u8; 32],
        chars: u64,
        sources: &Sources,
        parts: &std::collections::BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<u8>, Damage> {
        let sources = sources.to_string();
        let mut all: Vec<Part<'_>> = parts
            .iter()
            .filter(|(name, _)| name.as_str() != "sources")
            .map(|(name, bytes)| Part { name, bytes })
            .collect();
        all.push(Part {
            name: "sources",
            bytes: sources.as_bytes(),
        });
        all.sort_by_key(|p| p.name);
        encode(
            &Key {
                fingerprint,
                kind: "composed",
                form: composition_model(&self.model).unwrap_or(1),
                given: &crate::checksum(sources.as_bytes()),
                maker: self.to_string().as_bytes(),
                bounds: format!("chars={chars}").as_bytes(),
            },
            &all,
        )
    }
}
impl std::fmt::Display for Composed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} + {} + {} + compose {}",
            self.reader, self.drawing, self.model, self.compose
        )
    }
}

/// What one page of a composition was made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageSource {
    /// The recognition of these pixels by the composition's model.
    Pixels([u8; 32]),
    OverPixels,
    Died,
    Failed(String),
}
impl From<&Drawing> for PageSource {
    fn from(drawing: &Drawing) -> Self {
        match drawing {
            Drawing::Full { pixels, .. } => Self::Pixels(*pixels),
            Drawing::OverPixels => Self::OverPixels,
            Drawing::Died => Self::Died,
            Drawing::Failed(reason) => Self::Failed(reason.clone()),
        }
    }
}
impl PageSource {
    /// The drawing outcome a `drawn` record of this page holds.
    pub fn drawn(&self, drawing: &Drawing) -> bool {
        match (self, drawing) {
            (Self::Pixels(a), Drawing::Full { pixels, .. }) => a == pixels,
            (Self::OverPixels, Drawing::OverPixels) | (Self::Died, Drawing::Died) => true,
            (Self::Failed(a), Drawing::Failed(b)) => a == b,
            _ => false,
        }
    }
}
/// A composition's `sources` part: its reader record (the SHA-256 of its key) and, per page
/// of `to-recognize` in its order, what the page was made from. In a composition of the cheap
/// reader (form 2) every line of pixels ends in ` first`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sources {
    pub reader: [u8; 32],
    pub pages: Vec<(String, PageSource)>,
    pub cheap: bool,
}
impl Sources {
    pub fn parse(bytes: &[u8]) -> Result<Self, NotInForm> {
        Self::parse_form(bytes, false)
    }
    /// `cheap`: a form 2 composition's sources.
    pub fn parse_form(bytes: &[u8], cheap: bool) -> Result<Self, NotInForm> {
        let bad = NotInForm("composition sources");
        let s = std::str::from_utf8(bytes).map_err(|_| NotInForm("composition sources UTF-8"))?;
        let body = s
            .strip_suffix('\n')
            .ok_or(NotInForm("composition sources line"))?;
        let mut lines = body.split('\n');
        let reader = lines
            .next()
            .and_then(|l| l.strip_prefix("reader "))
            .filter(|h| hex(h.as_bytes()))
            .and_then(|h| unhex(h.as_bytes()))
            .ok_or(NotInForm("composition sources reader"))?;
        let mut pages: Vec<(String, PageSource)> = Vec::new();
        for line in lines {
            let (n, rest) = line
                .split_once(' ')
                .ok_or(NotInForm("composition sources page"))?;
            let previous = pages.last().map_or("", |(p, _)| p.as_str());
            if !page(n) || (n.len(), n) <= (previous.len(), previous) {
                return Err(NotInForm("composition sources pages not ascending"));
            }
            let source = match rest {
                "over pixels" => PageSource::OverPixels,
                "died" => PageSource::Died,
                _ => {
                    if let Some(h) = rest.strip_prefix("pixels ") {
                        let h = if cheap {
                            h.strip_suffix(" first")
                                .ok_or(NotInForm("composition sources reading"))?
                        } else {
                            h
                        };
                        PageSource::Pixels(
                            unhex(h.as_bytes())
                                .filter(|_| hex(h.as_bytes()))
                                .ok_or(NotInForm("composition sources pixels"))?,
                        )
                    } else if let Some(reason) = rest
                        .strip_prefix("failed ")
                        .filter(|r| !r.is_empty() && !r.contains('\r'))
                    {
                        PageSource::Failed(reason.into())
                    } else {
                        return Err(bad);
                    }
                }
            };
            pages.push((n.into(), source));
        }
        Ok(Self {
            reader,
            pages,
            cheap,
        })
    }
}
impl std::fmt::Display for Sources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "reader {}", lower_hex(&self.reader))?;
        for (page, source) in &self.pages {
            match source {
                PageSource::Pixels(p) => {
                    let first = if self.cheap { " first" } else { "" };
                    writeln!(f, "{page} pixels {}{first}", lower_hex(p))?;
                }
                PageSource::OverPixels => writeln!(f, "{page} over pixels")?,
                PageSource::Died => writeln!(f, "{page} died")?,
                PageSource::Failed(reason) => writeln!(f, "{page} failed {reason}")?,
            }
        }
        Ok(())
    }
}
/// A validated `composed` record of form 1 and this composing version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition {
    pub maker: Composed,
    pub chars: u64,
    pub sources: Sources,
}
/// The key of a `composed` record: maker, `chars` alone, `given` the SHA-256 of `sources`.
/// None for an earlier program's composition of two readers, whose sources are not judged.
pub(crate) fn composition(r: &Record<'_>) -> Result<Option<Composition>, NotInForm> {
    let maker = Composed::parse(r.maker).ok_or(NotInForm("composed maker"))?;
    let chars = std::str::from_utf8(r.bounds)
        .ok()
        .and_then(|b| b.strip_prefix("chars="))
        .filter(|n| decimal(n))
        .and_then(|n| n.parse().ok())
        .ok_or(NotInForm("composed bounds must be exactly chars=<n>"))?;
    let bytes = r
        .parts
        .iter()
        .find(|p| p.name == "sources")
        .ok_or(NotInForm("composed sources missing"))?
        .bytes;
    if r.given != crate::checksum(bytes) {
        return Err(NotInForm(
            "composed given is not the SHA-256 of its sources",
        ));
    }
    if two_readers(&maker.model) {
        return Ok(None);
    }
    let sources = Sources::parse_form(bytes, r.form == 2)?;
    Ok(Some(Composition {
        maker,
        chars,
        sources,
    }))
}

fn unhex(s: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if s.len() != 64 {
        return None;
    }
    for (o, pair) in out.iter_mut().zip(s.chunks(2)) {
        *o = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

impl Record<'_> {
    /// The validated `composed` record of one reader and this composing version; None
    /// otherwise.
    pub fn composition(&self) -> Result<Option<Composition>, NotInForm> {
        if self.kind != "composed" || !self.known() {
            return Ok(None);
        }
        self.text()?;
        composition(self)
    }
    fn utf8_part(&self, name: &str) -> Result<Option<&str>, NotInForm> {
        self.parts
            .iter()
            .find(|p| p.name == name)
            .map(|p| std::str::from_utf8(p.bytes).map_err(|_| NotInForm("page record part UTF-8")))
            .transpose()
    }
    /// The validated `drawn` record of form 1; None for another kind or form.
    pub fn drawn(&self) -> Result<Option<Drawn>, NotInForm> {
        if self.kind != "drawn" || self.form != 1 {
            return Ok(None);
        }
        self.validate()?;
        let text = |b: &[u8]| {
            std::str::from_utf8(b)
                .map(str::to_owned)
                .map_err(|_| NotInForm("drawn key UTF-8"))
        };
        let outcome = self.utf8_part("outcome")?.unwrap_or_default();
        let drawing = match outcome {
            "full" => Drawing::Full {
                pixels: self
                    .parts
                    .iter()
                    .find(|p| p.name == "pixels")
                    .and_then(|p| unhex(p.bytes))
                    .ok_or(NotInForm("drawn pixels presence or hex"))?,
                dpi: if self.known_part("notes") {
                    Drawing::dpi_note(self.utf8_part("notes")?.unwrap_or_default())?
                } else {
                    None
                },
            },
            "over pixels" => Drawing::OverPixels,
            "died" => Drawing::Died,
            failed => Drawing::Failed(
                failed
                    .strip_prefix("failed ")
                    .ok_or(NotInForm("drawn outcome"))?
                    .into(),
            ),
        };
        Ok(Some(Drawn {
            page: text(self.given)?,
            maker: text(self.maker)?,
            bounds: Bounds::parse(&text(self.bounds)?),
            drawing,
        }))
    }
    /// The drawn pixels' width and height a `drawn` record of form 1 keeps; None when it keeps
    /// none (a drawing made before sizes were kept, or not `full`).
    pub fn drawn_size(&self) -> Result<Option<(u32, u32)>, NotInForm> {
        if self.drawn()?.is_none() {
            return Ok(None);
        }
        Ok(self
            .parts
            .iter()
            .find(|p| p.name == "size")
            .and_then(|p| drawn_size(p.bytes)))
    }
    /// The validated `recognized` record of form 1 (the heavy reader) or 2 (a cheap reader);
    /// None for another kind or form.
    pub fn recognized(&self) -> Result<Option<Recognized>, NotInForm> {
        if self.kind != "recognized" || !matches!(self.form, 1 | 2) {
            return Ok(None);
        }
        self.validate()?;
        Ok(Some(Recognized {
            pixels: self
                .given
                .try_into()
                .map_err(|_| NotInForm("recognized given"))?,
            maker: std::str::from_utf8(self.maker)
                .map_err(|_| NotInForm("maker UTF-8"))?
                .into(),
            outcome: match self.utf8_part("outcome")?.unwrap_or_default() {
                "full" => Recognition::Full,
                "no-text" => Recognition::NoText,
                "died" => Recognition::Died,
                _ => return Err(NotInForm("recognized outcome")),
            },
        }))
    }
}
