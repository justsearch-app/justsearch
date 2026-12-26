//! Bounded source-order HTML/XHTML text reading; intentionally no browser layout or resources.
use crate::web_encoding::Known;
pub use crate::web_encoding::{Charset, choose_charset, decode};
use crate::{
    Document, Error, Limits, web_entities,
    web_tokens::{Tag, Token, Tokens, space},
};
use jsr_record::{Mark, MarkKind};
use quick_xml::{
    NsReader,
    events::Event,
    name::{Namespace, ResolveResult},
};
use std::io::Read;
pub const VERSION: &str = "2";
pub const MAX_INPUT_BYTES: u64 = 16 * 1024 * 1024;
pub(super) const MAX_MARKS: usize = 20_000;
/// One warning kind retains twenty examples and one exact count of further examples.
#[derive(Default)]
pub(super) struct Warnings {
    lines: Vec<String>,
    counts: std::collections::BTreeMap<&'static str, usize>,
}
impl Warnings {
    pub fn add(&mut self, kind: &'static str, text: impl Into<String>) {
        let count = self.counts.entry(kind).or_default();
        *count += 1;
        if *count <= 20 {
            let text = text.into();
            let mut capped: String = text.chars().take(512).collect();
            if capped.len() < text.len() {
                capped.push('…');
            }
            self.lines.push(capped);
        }
    }
    pub fn unknown_entities(&mut self, n: usize) {
        for _ in 0..n {
            self.add("unknown entity", "unknown XML entity retained literally");
        }
    }
    pub fn suppressed(&mut self, kind: &'static str, count: usize) {
        #[cfg(feature = "planted")]
        if std::env::var("JSR_PLANT").as_deref() == Ok("epub-warning-count-lost") {
            return;
        }
        *self.counts.entry(kind).or_default() += count;
    }
    pub fn finish(mut self) -> Vec<String> {
        for (kind, n) in self.counts {
            if n > 20 {
                self.lines
                    .push(format!("{kind}: {} further warnings ({} total)", n - 20, n));
            }
        }
        self.lines
    }
}
/// Pending separators avoid final newlines, empty lines and whitespace at ordinary line edges.
pub(super) struct Output {
    pub text: String,
    pub marks: Vec<Mark>,
    pub cut: bool,
    max: usize,
    chars: usize,
    pending: Option<char>,
    heading: Option<u8>,
    tabs: usize,
}
impl Output {
    pub fn new(max: usize) -> Self {
        Self {
            text: String::new(),
            marks: Vec::new(),
            cut: false,
            max,
            chars: 0,
            pending: None,
            heading: None,
            tabs: 0,
        }
    }
    pub fn line(&mut self) {
        self.heading = None;
        self.tabs = 0;
        if !self.text.is_empty() {
            self.pending = Some('\n');
        }
    }
    fn separator(&mut self, c: char) {
        if !self.text.is_empty() && self.pending.is_none() && self.tabs == 0 {
            self.pending = Some(c);
        }
    }
    fn literal(&mut self, c: char) {
        if self.chars < self.max {
            self.text.push(c);
            self.chars += 1;
        } else {
            self.cut = true;
        }
    }
    pub fn push(&mut self, s: &str, pre: bool) {
        for c in s.chars() {
            if !pre && c.is_ascii() && space(c as u8) {
                self.separator(' ');
                continue;
            }
            for _ in 0..std::mem::take(&mut self.tabs) {
                self.literal('\t');
            }
            if let Some(sep) = self.pending.take() {
                self.literal(sep);
            }
            if let Some(h) = self.heading.take()
                && self.chars < self.max
                && self.marks.len() < MAX_MARKS
            {
                self.marks.push(Mark {
                    offset: self.text.len(),
                    kind: MarkKind::Heading(h),
                });
            }
            self.literal(if c == '\0' { '\u{fffd}' } else { c });
        }
    }
    pub fn append(&mut self, text: &str, marks: &[Mark]) {
        if text.is_empty() {
            return;
        }
        if let Some(sep) = self.pending.take() {
            self.literal(sep);
        }
        let start = self.text.len();
        self.push(text, true);
        for m in marks {
            if start + m.offset < self.text.len() && self.marks.len() < MAX_MARKS {
                self.marks.push(Mark {
                    offset: start + m.offset,
                    kind: m.kind.clone(),
                });
            }
        }
    }
}
fn block(n: &str) -> bool {
    matches!(
        n,
        "p" | "div"
            | "li"
            | "dt"
            | "dd"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "tr"
            | "table"
            | "ul"
            | "ol"
            | "blockquote"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "nav"
            | "aside"
            | "main"
            | "figure"
            | "form"
            | "address"
            | "pre"
            | "hr"
    )
}
fn heading(n: &str) -> Option<u8> {
    let b = n.as_bytes();
    if b.len() == 2 && b[0] == b'h' && (b'1'..=b'6').contains(&b[1]) {
        Some(b[1] - b'0')
    } else {
        None
    }
}
struct Text {
    out: Output,
    title: Output,
    author: Option<String>,
    title_seen: bool,
    author_seen: bool,
    capture_title: bool,
    in_title: bool,
    head: bool,
    template: usize,
    raw: Option<String>,
    pre: bool,
    pre_first: bool,
    previous_cr: bool,
    row: bool,
    cell: bool,
    cells: usize,
    row_start: usize,
    warnings: Warnings,
    include_title: bool,
}
impl Text {
    fn new(l: &Limits, include_title: bool) -> Self {
        Self {
            out: Output::new(l.max_chars),
            title: Output::new(l.max_chars.max(512)),
            author: None,
            title_seen: false,
            author_seen: false,
            capture_title: false,
            in_title: false,
            head: false,
            template: 0,
            raw: None,
            pre: false,
            pre_first: false,
            previous_cr: false,
            row: false,
            cell: false,
            cells: 0,
            row_start: 0,
            warnings: Warnings::default(),
            include_title,
        }
    }
    fn tag(&mut self, t: Tag) {
        self.warnings.unknown_entities(t.unknown_entities);
        let n = t.name.as_str();
        let end = t.end;
        if n == "template" {
            if end {
                self.template = self.template.saturating_sub(1);
            } else {
                self.template += 1;
            }
            return;
        }
        if self.template > 0 {
            return;
        }
        if n == "script" || n == "style" {
            self.raw = if end { None } else { Some(n.into()) };
            return;
        }
        if self.raw.is_some() {
            return;
        }
        if n == "title" {
            if end {
                self.in_title = false;
            } else {
                self.in_title = true;
                self.capture_title = !self.title_seen;
                self.title_seen = true;
            }
            return;
        }
        if n == "head" {
            self.head = !end;
            return;
        }
        if n == "body" && !end {
            self.head = false;
        }
        if n == "meta"
            && !end
            && !self.author_seen
            && t.get("name")
                .is_some_and(|s| s.eq_ignore_ascii_case("author"))
        {
            self.author_seen = true;
            self.author = t.get("content").map(|s| s.chars().take(512).collect());
        }
        if self.head || self.in_title {
            return;
        }
        if n == "tr" {
            self.cell = false;
            self.out.line();
            self.row = !end;
            self.cells = 0;
            self.row_start = self.out.text.len();
            return;
        }
        if self.row && (n == "td" || n == "th") {
            self.cell = !end;
            if !end {
                if self.cells > 0 && self.out.text.len() > self.row_start {
                    self.out.pending = None;
                    self.out.tabs += 1;
                }
                self.cells += 1;
            }
            return;
        }
        if block(n) || n == "br" {
            if self.cell {
                self.out.separator(' ');
            } else {
                self.out.line();
            }
            if !end {
                self.out.heading = heading(n);
            }
        }
        if n == "pre" {
            self.pre = !end;
            self.pre_first = !end;
        }
    }
    fn text(&mut self, s: &str, refs: bool, xml: bool) {
        if self.template > 0 || self.raw.is_some() {
            return;
        }
        let (s, unknown) = if refs {
            web_entities::decode(s, xml, false)
        } else {
            (s.to_owned(), 0)
        };
        self.warnings.unknown_entities(unknown);
        // A CRLF pair can span tokens (notably two XML character references).
        let mut normalized = String::with_capacity(s.len());
        for c in s.chars() {
            if c != '\n' || !self.previous_cr {
                normalized.push(if c == '\r' { '\n' } else { c });
            }
            self.previous_cr = c == '\r';
        }
        let s = normalized;
        if self.in_title {
            if self.capture_title {
                self.title.push(&s, false);
            }
            return;
        }
        if self.head {
            return;
        }
        let mut s = s.as_str();
        if self.pre_first && !s.is_empty() {
            self.pre_first = false;
            s = s.strip_prefix('\n').unwrap_or(s);
        }
        self.out.push(s, self.pre && !self.cell);
    }
    fn finish(self) -> Document {
        let mut combined = Output::new(self.out.max);
        if self.include_title {
            combined.append(&self.title.text, &[]);
            combined.line();
        }
        combined.append(&self.out.text, &self.out.marks);
        let chars_cut = combined.cut || self.out.cut || (self.include_title && self.title.cut);
        Document {
            text: combined.text,
            marks: combined.marks,
            title: self
                .title_seen
                .then(|| self.title.text.chars().take(512).collect()),
            author: self.author,
            truncated: chars_cut,
            chars_cut,
            warnings: self.warnings.finish(),
            ..Document::default()
        }
    }
}
pub(super) fn bound(what: &str, l: &Limits, kind: &str) -> (String, u64) {
    let (name, n) = match what {
        "input file size" => ("input-bytes", l.max_input_bytes),
        "html input bytes" => ("input-bytes", MAX_INPUT_BYTES),
        "html token bytes" => ("token-bytes", crate::web_tokens::MAX_TOKEN as u64),
        "html tokens" => ("tokens", crate::web_tokens::MAX_TOKENS as u64),
        "html attributes" => ("attributes", crate::web_tokens::MAX_ATTRIBUTES as u64),
        "html marks" => ("marks", MAX_MARKS as u64),
        "package entry count" => ("entries", l.max_entries as u64),
        "unpacked total size" => ("total-bytes", l.max_total_bytes),
        "unpacked part size" => ("part-bytes", l.max_part_bytes),
        "compression ratio" => ("ratio", l.max_ratio),
        "xml depth" => ("xml-depth", l.max_depth as u64),
        _ => ("input-bytes", MAX_INPUT_BYTES),
    };
    (format!("{kind}-{name}"), n)
}
/// A page inside another file. It is read as it always has been, so no archive and no mail has
/// to be read again.
pub fn read<R: Read>(input: R, l: &Limits) -> Result<Document, Error> {
    read_known(input, l, |bytes| {
        crate::web_encoding::sniff_charset(bytes, Known::Unicode)
    })
}
/// A page that is a file of its own, in any character set known here.
pub fn read_alone<R: Read>(input: R, l: &Limits) -> Result<Document, Error> {
    read_known(input, l, choose_charset)
}
fn read_known<R: Read>(
    mut input: R,
    l: &Limits,
    charset: impl Fn(&[u8]) -> Result<Charset, Error>,
) -> Result<Document, Error> {
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Ok(Document {
            truncated: true,
            bounds: vec![bound("html input bytes", l, "html")],
            ..Document::default()
        });
    }
    read_bytes(&bytes, charset(&bytes)?, l)
}
pub fn read_bytes(bytes: &[u8], charset: Charset, l: &Limits) -> Result<Document, Error> {
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Ok(Document {
            truncated: true,
            bounds: vec![bound("html input bytes", l, "html")],
            ..Document::default()
        });
    }
    let (text, bad) = decode(bytes, charset);
    let mut d = read_text(&text, l, false, true)?;
    if bad {
        d.warnings
            .push("malformed charset bytes replaced by U+FFFD".into());
    }
    Ok(d)
}
/// Evidence for choosing between two mail alternatives, not another HTML reader.
/// Accept only uncomplicated, visibly readable local markup. Unknown presentation
/// rules, hidden previews, external styles and image-only notices cannot justify
/// replacing the plain alternative. The normal HTML reader is deliberately unchanged.
pub fn unambiguous_mail_body(s: &str, l: &Limits) -> Option<String> {
    if s.len() > 32768 {
        return None;
    }
    let mut stream = Tokens::with_all_attrs(s);
    let mut text = Text::new(l, false);
    while let Some(tok) = stream.next(l).ok()? {
        match tok {
            Token::Tag(tag) => {
                if !matches!(
                    tag.name.as_str(),
                    "html"
                        | "head"
                        | "title"
                        | "meta"
                        | "body"
                        | "div"
                        | "span"
                        | "p"
                        | "br"
                        | "hr"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "b"
                        | "strong"
                        | "em"
                        | "i"
                        | "u"
                        | "a"
                        | "table"
                        | "thead"
                        | "tbody"
                        | "tfoot"
                        | "tr"
                        | "th"
                        | "td"
                        | "ul"
                        | "ol"
                        | "li"
                        | "blockquote"
                ) {
                    return None;
                }
                for (key, value) in &tag.attrs {
                    let allowed = match (key.as_str(), tag.name.as_str()) {
                        ("lang", _) | ("href", "a") | ("charset", "meta") => true,
                        ("colspan" | "rowspan", "th" | "td") => {
                            value.parse::<u8>().is_ok_and(|n| n > 0)
                        }
                        ("style", _) => {
                            // A positive ordinary type size and a generic font family only;
                            // no CSS layout engine, hidden text or networked font lookup.
                            let (size, family) = value
                                .trim()
                                .trim_end_matches(';')
                                .strip_prefix("font:")?
                                .trim()
                                .split_once(' ')?;
                            size.strip_suffix("px")?
                                .parse::<u16>()
                                .is_ok_and(|n| (9..=96).contains(&n))
                                && matches!(family.trim(), "sans-serif" | "serif" | "monospace")
                        }
                        _ => false,
                    };
                    if !allowed {
                        return None;
                    }
                }
                text.tag(tag);
            }
            Token::Text(s, refs) => text.text(s, refs, false),
        }
    }
    let d = text.finish();
    (!d.truncated && d.warnings.is_empty()).then_some(d.text)
}

pub fn read_message(bytes: &[u8], l: &Limits) -> Result<Document, Error> {
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Ok(Document {
            truncated: true,
            bounds: vec![bound("html input bytes", l, "html")],
            ..Document::default()
        });
    }
    let charset = crate::web_encoding::sniff_charset(bytes, Known::Pages)?;
    read_bytes(bytes, charset, l)
}
pub fn read_unicode(text: &str, l: &Limits) -> Result<Document, Error> {
    if text.len() as u64 > MAX_INPUT_BYTES {
        return Ok(Document {
            truncated: true,
            bounds: vec![bound("html input bytes", l, "html")],
            ..Document::default()
        });
    }
    read_text(text, l, false, true)
}
pub(super) fn read_text(
    s: &str,
    l: &Limits,
    force_xml: bool,
    include_title: bool,
) -> Result<Document, Error> {
    let xml = force_xml
        || s.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n'])
            .starts_with("<?xml");
    let mut t = Text::new(l, include_title);
    let mut result = if xml {
        xml_tokens(s, l, |tok| {
            match tok {
                Token::Tag(tag) => t.tag(tag),
                Token::Text(s, refs) => t.text(s, refs, true),
            }
            if t.out.marks.len() >= MAX_MARKS {
                return Err(Error::TooLarge("html marks"));
            }
            Ok(())
        })
    } else {
        html_tokens(s, l, &mut t)
    };
    if matches!(result, Err(Error::Xml(_))) && xml {
        t = Text::new(l, include_title);
        t.warnings
            .add("XML fallback", "malformed XML; read again as HTML");
        result = html_tokens(s, l, &mut t);
    }
    let mut d = t.finish();
    match result {
        Err(Error::TooLarge(what)) => {
            d.bounds.push(bound(what, l, "html"));
            d.truncated = true;
        }
        Err(e) => return Err(e),
        Ok(()) => {}
    }
    #[cfg(feature = "planted")]
    if ["html-reading-changed", "shared-html-only-version-changed"]
        .iter()
        .any(|p| std::env::var("JSR_PLANT").as_deref() == Ok(*p))
    {
        d.text.push_str(" changed");
    }
    Ok(d)
}
fn html_tokens(s: &str, l: &Limits, t: &mut Text) -> Result<(), Error> {
    let mut tokens = Tokens::new(s);
    let mut depth = 0usize;
    while let Some(tok) = tokens.next(l)? {
        match tok {
            Token::Tag(tag) => {
                if tag.end {
                    depth = depth.saturating_sub(1);
                } else if !tag.empty
                    && !matches!(
                        tag.name.as_str(),
                        "area"
                            | "base"
                            | "br"
                            | "col"
                            | "embed"
                            | "hr"
                            | "img"
                            | "input"
                            | "link"
                            | "meta"
                            | "param"
                            | "source"
                            | "track"
                            | "wbr"
                    )
                {
                    depth += 1;
                }
                if depth > l.max_depth {
                    return Err(Error::TooLarge("xml depth"));
                }
                t.tag(tag);
            }
            Token::Text(s, refs) => t.text(s, refs, false),
        }
        if t.out.marks.len() >= MAX_MARKS {
            return Err(Error::TooLarge("html marks"));
        }
    }
    Ok(())
}
/// Strict complete XML walk, including at zero output budget. Namespace names are resolved;
/// no entity loader exists. Callers discard the whole reading on malformed XML.
pub(super) fn xml_tokens(
    s: &str,
    l: &Limits,
    mut visit: impl FnMut(Token<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut reader = NsReader::from_str(s.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']));
    reader.config_mut().check_comments = true;
    let mut depth = 0usize;
    let mut doctype = false;
    let mut root = false;
    let mut events = 0usize;
    loop {
        events += 1;
        if events > crate::web_tokens::MAX_TOKENS {
            return Err(Error::TooLarge("html tokens"));
        }
        crate::xml::past(l.deadline)?;
        let (ns, event) = reader.read_resolved_event().map_err(crate::xml::xml_err)?;
        use crate::web_xml::{self, malformed};
        if !event.chars().all(web_xml::character) {
            return Err(malformed("invalid XML character"));
        }
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                if depth == 0 {
                    if root {
                        return Err(Error::Xml("multiple roots".into()));
                    }
                    root = true;
                }
                depth += 1;
                if depth > l.max_depth {
                    return Err(Error::TooLarge("xml depth"));
                }
                if e.len() > crate::web_tokens::MAX_TOKEN {
                    return Err(Error::TooLarge("html token bytes"));
                }
                if !web_xml::name(e.name().as_ref()) {
                    return Err(malformed("invalid XML name"));
                }
                let local = e.local_name();
                let valid = matches!(ns, ResolveResult::Unbound)
                    || matches!(ns,ResolveResult::Bound(Namespace(n)) if n=="http://www.w3.org/1999/xhtml");
                let name = if valid {
                    local.as_ref().to_owned()
                } else {
                    format!("other:{}", local.as_ref())
                };
                let namespace = match ns {
                    ResolveResult::Bound(Namespace(n)) => n.to_owned(),
                    _ => String::new(),
                };
                let mut tag = Tag {
                    name,
                    namespace,
                    ..Tag::default()
                };
                for (i, a) in e.attributes().enumerate() {
                    if i >= crate::web_tokens::MAX_ATTRIBUTES {
                        return Err(Error::TooLarge("html attributes"));
                    }
                    let a = a.map_err(|e| Error::Xml(e.to_string()))?;
                    if !web_xml::name(a.key.as_ref()) {
                        return Err(malformed("invalid XML attribute name"));
                    }
                    web_xml::attribute(&a.value)?;
                    let (value, unknown) = web_entities::decode(&a.value, true, true);
                    tag.unknown_entities += unknown;
                    tag.attrs
                        .entry(a.key.local_name().as_ref().to_owned())
                        .or_insert(value);
                }
                let name = tag.name.clone();
                visit(Token::Tag(tag))?;
                if empty {
                    visit(Token::Tag(Tag {
                        name,
                        end: true,
                        ..Tag::default()
                    }))?;
                    depth -= 1;
                }
            }
            Event::End(e) => {
                let local = e.local_name();
                let valid = matches!(ns, ResolveResult::Unbound)
                    || matches!(ns, ResolveResult::Bound(Namespace(n)) if n == "http://www.w3.org/1999/xhtml");
                let name = if valid {
                    local.as_ref().to_owned()
                } else {
                    format!("other:{}", local.as_ref())
                };
                visit(Token::Tag(Tag {
                    name,
                    end: true,
                    ..Tag::default()
                }))?;
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| Error::Xml("stray close".into()))?;
            }
            Event::Text(t) => {
                if t.contains("]]>") {
                    return Err(malformed("]]> in XML text"));
                }
                if depth == 0 && !t.chars().all(web_xml::whitespace) {
                    return Err(Error::Xml("text outside root".into()));
                }
                visit(Token::Text(&t, true))?;
            }
            Event::CData(t) => {
                if depth == 0 {
                    return Err(malformed("CDATA outside root"));
                }
                visit(Token::Text(&t, false))?;
            }
            Event::GeneralRef(r) => {
                if depth == 0 {
                    return Err(malformed("reference outside root"));
                }
                web_xml::reference(&r)?;
                visit(Token::Text(&format!("&{};", r.as_ref()), true))?;
            }
            Event::Decl(d) => {
                if events != 1 {
                    return Err(malformed("XML declaration not at start"));
                }
                web_xml::declaration(&d)?;
            }
            Event::DocType(d) => {
                if root
                    || doctype
                    || !d
                        .split(|c| web_xml::whitespace(c) || c == '[')
                        .next()
                        .is_some_and(web_xml::name)
                {
                    return Err(malformed("invalid XML doctype"));
                }
                doctype = true;
            }
            Event::PI(p) => {
                if !web_xml::name(p.target()) || p.target().eq_ignore_ascii_case("xml") {
                    return Err(malformed("invalid XML processing instruction"));
                }
            }
            Event::Eof => {
                if depth != 0 || !root {
                    return Err(Error::Xml("incomplete XML".into()));
                }
                return Ok(());
            }
            _ => {}
        }
    }
}
