//! Bounded handoff of live Office objects to the application's reader dispatch.
use crate::{
    Document, Error,
    cfb::{Compound, Storage},
    readers::Output,
};
use jsr_record::MarkKind;
use std::{cell::Cell, collections::HashSet, rc::Rc};

pub const DEPTH: u64 = 8;
pub const OBJECTS: u64 = 10_000;
pub const BYTES: u64 = 1 << 30;

#[derive(Default)]
pub struct Budget {
    objects: Cell<u64>,
    bytes: Cell<u64>,
    message: Cell<bool>,
    entries: Rc<Cell<u64>>,
    expanded: Rc<Cell<u64>>,
}
impl Budget {
    pub fn with_container_counters(entries: Rc<Cell<u64>>, expanded: Rc<Cell<u64>>) -> Self {
        Self {
            entries,
            expanded,
            ..Self::default()
        }
    }

    pub fn in_message(&self) -> bool {
        self.message.get()
    }

    pub fn message<T>(&self, read: impl FnOnce() -> T) -> T {
        struct Restore<'a>(&'a Cell<bool>, bool);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let _restore = Restore(&self.message, self.message.replace(true));
        read()
    }

    pub fn enter(&self, level: u64) -> Result<(), (&'static str, u64)> {
        if level > DEPTH {
            return Err(("embed-depth", DEPTH));
        }
        let counter = if self.in_message() {
            &*self.entries
        } else {
            &self.objects
        };
        let n = counter.get();
        if n >= OBJECTS {
            return Err(("embeds", OBJECTS));
        }
        counter.set(n + 1);
        Ok(())
    }

    pub fn allow(&self, bytes: u64) -> Result<(), Error> {
        if self.byte_counter().get().saturating_add(bytes) > BYTES {
            return Err(Error::TooLarge("embed-bytes"));
        }
        Ok(())
    }
    pub fn charge(&self, bytes: u64) -> Result<(), Error> {
        self.allow(bytes)?;
        let counter = self.byte_counter();
        counter.set(counter.get() + bytes);
        Ok(())
    }

    fn byte_counter(&self) -> &Cell<u64> {
        if self.in_message() {
            &self.expanded
        } else {
            &self.bytes
        }
    }
}

#[derive(Clone, Copy)]
pub enum Route<'a> {
    Object,
    Compound,
    Package,
    Native(Option<&'a str>),
    AltChunk(&'a str),
    Pdf,
}

pub enum Reading {
    Text(Box<Document>),
    Warning(String),
    Linked,
    Ignored,
}

impl Reading {
    pub fn text(document: Document) -> Self {
        Self::Text(Box::new(document))
    }
}

pub trait Reader {
    fn bytes(
        &self,
        bytes: &[u8],
        route: Route<'_>,
        level: u64,
        room: usize,
    ) -> Result<Reading, Error>;
    fn storage(
        &self,
        compound: &mut Compound<'_>,
        root: Storage,
        level: u64,
        room: usize,
    ) -> Result<Reading, Error>;
}

#[derive(Clone, Copy)]
pub struct EmbeddedReader<'a> {
    pub reader: &'a dyn Reader,
    pub budget: &'a Rc<Budget>,
    pub level: u64,
    pub prefix: &'a str,
    pub max_input_bytes: u64,
    /// The file the person chose, read on its own (not inside a mail, archive or other
    /// document): only its reading may change without changing the embedded identity.
    pub top: bool,
}
impl EmbeddedReader<'_> {
    pub fn child(self) -> Self {
        Self {
            level: self.level + 1,
            top: false,
            ..self
        }
    }
}

#[derive(Default)]
pub(crate) struct Objects<'a> {
    pub access: Option<EmbeddedReader<'a>>,
    seen: HashSet<String>,
    warnings: crate::html::Warnings,
    bounds: Vec<(String, u64)>,
}
impl<'a> Objects<'a> {
    pub fn new(access: Option<EmbeddedReader<'a>>) -> Self {
        Self {
            access,
            ..Self::default()
        }
    }

    pub fn warning(&mut self, kind: &'static str, warning: impl Into<String>) {
        self.warnings.add(kind, warning);
    }

    pub fn own(&mut self, name: &str, value: u64) {
        let Some(access) = self.access else { return };
        let name = if access.budget.in_message() {
            match name {
                "embed-depth" => "depth",
                "embeds" => "entries",
                "embed-bytes" => "expanded",
                name => name,
            }
        } else {
            name
        };
        let name = format!("{}-{name}", access.prefix);
        if !self.bounds.iter().any(|(n, _)| *n == name) {
            self.warnings.add(
                "embedded bound",
                format!("reading incomplete: {name}={value} bound reached"),
            );
            self.bounds.push((name, value));
        }
    }

    pub fn read(
        &mut self,
        key: String,
        out: &mut Output,
        load: impl FnOnce(EmbeddedReader<'a>, usize) -> Result<Reading, Error>,
    ) -> Result<bool, Error> {
        let Some(access) = self.access.map(EmbeddedReader::child) else {
            return Ok(true);
        };
        if !self.seen.insert(key) {
            return Ok(false);
        }
        if out.cut {
            return Ok(false);
        }
        if let Err((bound, value)) = access.budget.enter(access.level) {
            self.own(bound, value);
            return Ok(true);
        }
        let room = out.remaining().saturating_sub(usize::from(
            !out.text.is_empty() && !out.text.ends_with('\n'),
        ));
        match load(access, room) {
            Ok(Reading::Linked) => Ok(false),
            Ok(Reading::Ignored) => Ok(true),
            Ok(Reading::Warning(w)) => {
                self.warnings.add("embedded object", w);
                Ok(true)
            }
            Ok(Reading::Text(d)) => {
                for w in d.warnings {
                    self.warnings.add("embedded reader", w);
                }
                for (n, v) in d.bounds {
                    if n == "file-bytes" {
                        if !self.bounds.iter().any(|(b, _)| *b == n) {
                            self.bounds.push((n, v));
                        }
                    } else if let Some(suffix) = n
                        .strip_prefix(access.prefix)
                        .and_then(|s| s.strip_prefix('-'))
                        && (matches!(
                            suffix,
                            "embed-depth" | "embeds" | "embed-bytes" | "inner" | "depth"
                        ) || (access.budget.in_message()
                            && matches!(
                                suffix,
                                "entries"
                                    | "expanded"
                                    | "properties"
                                    | "cfb-entries"
                                    | "cfb-sectors"
                            )))
                    {
                        self.own(suffix, v);
                    } else if n != "chars" {
                        self.own("inner", 1);
                    }
                }
                let text = d.text.trim_end();
                if !text.trim().is_empty() {
                    if !out.text.is_empty() && !out.text.ends_with('\n') {
                        out.push("\n");
                    }
                    let base = out.text.len();
                    out.push(text);
                    out.marks.extend(d.marks.into_iter().filter_map(|mut m| {
                        if matches!(m.kind, MarkKind::Heading(_))
                            && m.offset < out.text.len() - base
                        {
                            m.offset += base;
                            Some(m)
                        } else {
                            None
                        }
                    }));
                    out.push("\n");
                }
                out.cut |= d.chars_cut;
                Ok(text.trim().is_empty() && !d.chars_cut)
            }
            Err(Error::TimeLimit) => Err(Error::TimeLimit),
            Err(Error::TooLarge("embed-bytes")) => {
                self.own("embed-bytes", BYTES);
                Ok(true)
            }
            Err(Error::TooLarge("embedded input size")) => {
                if !self.bounds.iter().any(|(n, _)| n == "file-bytes") {
                    self.bounds
                        .push(("file-bytes".into(), access.max_input_bytes));
                }
                Ok(true)
            }
            Err(Error::TooLarge(_)) => {
                self.own("inner", 1);
                Ok(true)
            }
            Err(e) => {
                self.warnings
                    .add("embedded object", format!("damaged embedded object: {e}"));
                Ok(true)
            }
        }
    }

    pub fn finish(self, warnings: &mut Vec<String>, bounds: &mut Vec<(String, u64)>) {
        warnings.extend(self.warnings.finish());
        bounds.extend(self.bounds);
    }
}

/// Restore a host's preexisting layout around anchors and shift its marks by bytes, logging
/// each insertion: its offset in `text` and its length in bytes.
pub(crate) fn splice_logged<T>(
    text: &str,
    marks: Vec<jsr_record::Mark>,
    anchors: impl IntoIterator<Item = (usize, T)>,
    l: &crate::Limits,
    mut insert: impl FnMut(T, &mut Output) -> Result<(), Error>,
    log: &mut Vec<(usize, usize)>,
) -> Result<Output, Error> {
    let mut at = 0;
    let mut marks = marks.into_iter().peekable();
    let mut out = Output::new(l.max_chars);
    for (offset, item) in anchors {
        if out.cut || offset > text.len() {
            break;
        }
        transfer(text, &mut at, offset, &mut marks, &mut out);
        let before = out.text.len();
        insert(item, &mut out)?;
        log.push((offset, out.text.len() - before));
    }
    if !out.cut {
        transfer(text, &mut at, text.len(), &mut marks, &mut out);
        out.marks.extend(marks.map(|mut m| {
            m.offset = out.text.len();
            m
        }));
    }
    Ok(out)
}
fn transfer(
    text: &str,
    at: &mut usize,
    end: usize,
    marks: &mut std::iter::Peekable<impl Iterator<Item = jsr_record::Mark>>,
    out: &mut Output,
) {
    let base = out.text.len();
    out.push(&text[*at..end]);
    let copied = out.text.len() - base;
    while let Some(mut m) = marks.next_if(|m| m.offset < end) {
        if m.offset - *at <= copied {
            m.offset = base + m.offset - *at;
            out.marks.push(m);
        }
    }
    *at = end;
}

/// A lying size never causes an allocation proportional to the claim or an unbounded inflation.
pub(crate) fn inflate(
    bytes: &[u8],
    size: usize,
    a: EmbeddedReader<'_>,
    l: &crate::Limits,
) -> Result<Vec<u8>, Error> {
    use std::io::Read;
    a.budget.allow(size as u64)?;
    let mut reader = flate2::read::ZlibDecoder::new(bytes);
    let mut buffer = [0; 32 * 1024];
    let mut out = Vec::new();
    loop {
        crate::xml::past(l.deadline)?;
        let cap = buffer.len().min(size - out.len() + 1);
        let n = reader.read(&mut buffer[..cap])?;
        if n == 0 {
            break;
        }
        if n > size - out.len() {
            return Err(Error::Office(
                "ppt",
                "inflated object or picture exceeds its declared size".into(),
            ));
        }
        a.budget.charge(n as u64)?;
        out.extend_from_slice(&buffer[..n]);
    }
    if out.len() != size {
        return Err(Error::Office(
            "ppt",
            "inflated object or picture is shorter than its declared size".into(),
        ));
    }
    Ok(out)
}
