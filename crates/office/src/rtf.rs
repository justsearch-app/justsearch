//! Bounded RTF tokenizer and story reader. Only the supplied bytes are read; links,
//! pictures, field instructions and embedded object data are never followed.
use crate::{Document, Error, Limits, rtf_encoding};
use jsr_record::{Mark, MarkKind};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    time::Instant,
};

pub const VERSION: &str = "1";
const DEPTH: usize = 1_000;
const DECLARATIONS: usize = 10_000;
const STORIES: usize = 100_000;
const MARKS: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dest {
    Text,
    Skip,
    Fonts,
    Styles,
    Info,
    Title,
    Author,
    Container,
    Upr,
    Choice,
}
#[derive(Clone)]
struct State {
    dest: Dest,
    story: usize,
    font: Option<i64>,
    uc: usize,
    hidden: bool,
    deleted: bool,
    outline: Option<i64>,
    style: Option<i64>,
    table: bool,
    table_depth: i64,
    star: bool,
    declaration: Option<i64>,
    style_name: String,
    upr_child: usize,
    html_rtf: bool,
    html_tag: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            dest: Dest::Text,
            story: 1,
            font: None,
            uc: 1,
            hidden: false,
            deleted: false,
            outline: None,
            style: None,
            table: false,
            table_depth: 1,
            star: false,
            declaration: None,
            style_name: String::new(),
            upr_child: 0,
            html_rtf: false,
            html_tag: false,
        }
    }
}
#[derive(Default)]
struct Font {
    charset: i64,
    page: Option<i64>,
}
/// Each order class retains at most max_chars+1 characters. The extra character
/// distinguishes an exact fit. Final assembly spends a single shared budget, so
/// a header discovered after a full body can still displace that body.
#[derive(Default)]
struct Text {
    text: String,
    chars: usize,
    pending: String,
    paragraph: bool,
    marks: Vec<Mark>,
}
impl Text {
    fn break_at(&mut self, c: char, max: usize, paragraph: bool) {
        if paragraph {
            self.paragraph = false;
        }
        if c == '\n' {
            self.pending.clear();
            if !self.text.is_empty() {
                self.pending.push(c);
            }
        } else if self.pending.len() < max.saturating_add(1)
            && (c != ' ' || !self.pending.ends_with(' '))
        {
            self.pending.push(c);
        }
    }
    fn put(&mut self, c: char, max: usize, heading: Option<u8>) {
        for c in std::mem::take(&mut self.pending).chars() {
            if self.chars >= max {
                break;
            }
            self.text.push(c);
            self.chars += 1;
        }
        if !self.paragraph {
            if self.chars < max
                && let Some(n) = heading
            {
                self.marks.push(Mark {
                    offset: self.text.len(),
                    kind: MarkKind::Heading(n),
                });
            }
            self.paragraph = true;
        }
        if self.chars < max {
            self.text.push(c);
            self.chars += 1;
        }
    }
}
struct Parser<'a> {
    limits: &'a Limits,
    state: State,
    stack: Vec<State>,
    fonts: BTreeMap<i64, Font>,
    styles: BTreeMap<i64, u8>,
    declarations: [usize; 2],
    default_font: i64,
    page: i64,
    explicit_page: bool,
    text: [Text; 7], // headers, body, footers, cited notes, annotations, title, author
    stories: usize,
    marks: usize,
    fallback: usize,
    surrogate: Option<(u16, usize, Option<u8>)>,
    warnings: BTreeMap<String, usize>,
    unsupported: BTreeSet<i64>,
    bound: Option<(&'static str, usize)>,
    message_header: bool,
    html: Option<String>,
}
impl<'a> Parser<'a> {
    fn new(limits: &'a Limits) -> Self {
        Self {
            limits,
            state: State::default(),
            stack: Vec::new(),
            fonts: BTreeMap::new(),
            styles: BTreeMap::new(),
            declarations: [0, 0],
            default_font: 0,
            page: 1252,
            explicit_page: false,
            text: std::array::from_fn(|_| Text::default()),
            stories: 0,
            marks: 0,
            fallback: 0,
            surrogate: None,
            warnings: BTreeMap::new(),
            unsupported: BTreeSet::new(),
            bound: None,
            message_header: false,
            html: None,
        }
    }
    fn warn(&mut self, s: &str) {
        *self.warnings.entry(s.to_owned()).or_default() += 1;
    }
    fn hit(&mut self, name: &'static str, value: usize) {
        self.bound = Some((name, value));
    }
    fn target(&self) -> Option<usize> {
        if self.html.is_some() {
            return (self.state.dest == Dest::Text
                && (self.state.html_tag || !self.state.html_rtf))
                .then_some(1);
        }
        match self.state.dest {
            Dest::Title => Some(5),
            Dest::Author => Some(6),
            Dest::Text if !self.state.hidden && !self.state.deleted => Some(self.state.story),
            _ => None,
        }
    }
    fn heading(&self) -> Option<u8> {
        match self.state.outline {
            Some(n @ 0..=5) => Some(n as u8 + 1),
            Some(_) => None,
            None => self.state.style.and_then(|s| self.styles.get(&s).copied()),
        }
    }
    fn put(&mut self, c: char, target: usize, heading: Option<u8>) {
        if let Some(html) = &mut self.html {
            if html.len() + c.len_utf8() > crate::html::MAX_INPUT_BYTES as usize {
                self.hit("html-input-bytes", crate::html::MAX_INPUT_BYTES as usize);
            } else {
                html.push(c);
            }
            return;
        }
        if target < 5 && !self.text[target].paragraph && heading.is_some() {
            if self.marks == MARKS {
                self.hit("rtf-marks", MARKS);
                return;
            }
            self.marks += 1;
        }
        let max = if target < 5 {
            self.limits.max_chars.saturating_add(1)
        } else {
            512
        };
        self.text[target].put(c, max, heading);
    }
    fn flush_surrogate(&mut self) {
        if let Some((_, t, h)) = self.surrogate.take() {
            self.put('\u{fffd}', t, h);
        }
    }
    fn character(&mut self, c: char) {
        self.flush_surrogate();
        if let Some(t) = self.target() {
            self.put(c, t, if t < 5 { self.heading() } else { None });
        } else if self.state.dest == Dest::Styles && self.state.declaration.is_some() {
            if c == ';' {
                let name = self.state.style_name.trim().to_ascii_lowercase();
                if let Some(n) = name
                    .strip_prefix("heading ")
                    .and_then(|n| n.parse::<u8>().ok())
                    && (1..=6).contains(&n)
                    && let Some(id) = self.state.declaration
                {
                    self.styles.insert(id, n);
                }
                self.state.declaration = None;
            } else if self.state.style_name.len() < 512 {
                self.state.style_name.push(c);
            }
        }
    }
    fn unicode(&mut self, n: i64) {
        if let Some(t) = self.target() {
            let u = n as u16;
            let h = if t < 5 { self.heading() } else { None };
            if (0xdc00..=0xdfff).contains(&u)
                && let Some((hi, prev, ph)) = self.surrogate.take()
            {
                if prev == t {
                    let scalar = 0x10000 + ((hi as u32 - 0xd800) << 10) + (u as u32 - 0xdc00);
                    self.put(char::from_u32(scalar).unwrap_or('\u{fffd}'), t, ph);
                    return;
                }
                self.put('\u{fffd}', prev, ph);
            }
            self.flush_surrogate();
            if (0xd800..=0xdbff).contains(&u) {
                self.surrogate = Some((u, t, h));
            } else {
                self.put(char::from_u32(u as u32).unwrap_or('\u{fffd}'), t, h);
            }
        }
    }
    fn codepage(&self) -> i64 {
        if self.state.html_tag {
            return self.page;
        }
        self.fonts
            .get(&self.state.font.unwrap_or(self.default_font))
            .map_or(self.page, |f| {
                f.page.unwrap_or(match f.charset {
                    2 => 1252,
                    77 => 10000,
                    128 => 932,
                    129 => 949,
                    130 => 1361,
                    134 => 936,
                    136 => 950,
                    161 => 1253,
                    162 => 1254,
                    163 => 1258,
                    177 => 1255,
                    178 => 1256,
                    186 => 1257,
                    204 => 1251,
                    222 => 874,
                    238 => 1250,
                    254 => 437,
                    255 => 437,
                    _ => self.page,
                })
            })
    }
    fn byte(&mut self, b: u8) {
        if self.fallback > 0 {
            self.fallback -= 1;
            return;
        }
        if self.target().is_none() && self.state.dest != Dest::Styles {
            return;
        }
        let cp = self.codepage();
        let c = rtf_encoding::decode(cp, b).unwrap_or_else(|| {
            if self.unsupported.insert(cp) {
                self.warn(&format!("unsupported RTF code page {cp}"));
            }
            '\u{fffd}'
        });
        self.character(c);
    }
    fn separator(&mut self, c: char, paragraph: bool) {
        self.flush_surrogate();
        if let Some(t) = self.target() {
            if self.html.is_some() {
                // [MS-OXRTFEX] 2.1.3.1.4.2: `\par` and `\line` are CRLF inside `\htmltag` groups too.
                if c == '\n' {
                    self.put('\r', t, None);
                    self.put('\n', t, None);
                }
            } else {
                self.text[t].break_at(c, self.limits.max_chars, paragraph);
            }
        }
    }
    fn declaration(&mut self, id: i64, which: usize) {
        if self.declarations[which] == DECLARATIONS {
            self.hit("rtf-declarations", DECLARATIONS);
            return;
        }
        self.declarations[which] += 1;
        self.state.declaration = Some(id);
        self.state.style_name.clear();
        if which == 0 {
            self.fonts.insert(id, Font::default());
        }
    }
    fn word(&mut self, word: &str, n: Option<i64>) {
        let star = std::mem::take(&mut self.state.star);
        // Skip inheritance is irreversible: nested fields and stories cannot escape it.
        if self.state.dest == Dest::Skip {
            return;
        }
        if word == "fromhtml" && n == Some(1) && self.message_header && self.stack.len() == 1 {
            self.html = Some(String::new());
            return;
        }
        if self.html.is_some() {
            match word {
                "htmltag" => {
                    self.state.html_tag = true;
                    self.state.dest = Dest::Text;
                    return;
                }
                "mhtmltag" => {
                    self.state.dest = Dest::Skip;
                    return;
                }
                "htmlrtf" => {
                    self.state.html_rtf = n != Some(0);
                    return;
                }
                _ => {}
            }
        }
        let dest = match word {
            "fonttbl" => Some(Dest::Fonts),
            "stylesheet" => Some(Dest::Styles),
            "info" => Some(Dest::Info),
            "title" if self.state.dest == Dest::Info => Some(Dest::Title),
            "author" if self.state.dest == Dest::Info => Some(Dest::Author),
            "field" | "object" | "shp" | "shpinst" | "nesttableprops" => Some(Dest::Container),
            "fldrslt" | "result" | "shptxt" | "ud" => Some(Dest::Text),
            "upr" => Some(Dest::Upr),
            "colortbl" | "listtable" | "listoverridetable" | "revtbl" | "pict" | "shppict"
            | "nonshppict" | "objdata" | "fldinst" | "bkmkstart" | "bkmkend" | "generator"
            | "themedata" | "datastore" | "shprslt" | "sp" | "sn" | "sv" | "htmltag"
            | "xmlnstbl" | "rsidtbl" | "filetbl" | "latentstyles" | "colorschememapping"
            | "datafield" | "pntext" | "listtext" => Some(Dest::Skip),
            _ => None,
        };
        // Declaration/info tables never admit nested readable destinations.
        if matches!(self.state.dest, Dest::Fonts | Dest::Styles | Dest::Info)
            && dest.is_some()
            && !matches!(word, "title" | "author")
        {
            self.state.dest = Dest::Skip;
            return;
        }
        if let Some(d) = dest {
            self.state.dest = d;
            if d == Dest::Upr {
                self.state.upr_child = 0;
            }
            self.state.declaration = None;
            return;
        }
        let story = match word {
            "header" | "headerl" | "headerr" | "headerf" => Some(0),
            "footer" | "footerl" | "footerr" | "footerf" => Some(2),
            "footnote" | "endnote" => Some(3),
            "annotation" => Some(4),
            _ => None,
        };
        if let Some(t) = story {
            if self.state.dest != Dest::Text {
                self.state.dest = Dest::Skip;
                return;
            }
            if self.stories == STORIES {
                self.hit("rtf-stories", STORIES);
                return;
            }
            self.stories += 1;
            self.flush_surrogate();
            self.state.story = t;
            self.text[t].break_at('\n', self.limits.max_chars, true);
            return;
        }
        if star {
            self.state.dest = Dest::Skip;
            return;
        }
        match word {
            "ansi" | "mac" | "pc" | "pca" if !self.explicit_page => {
                self.page = match word {
                    "mac" => 10000,
                    "pc" => 437,
                    "pca" => 850,
                    _ => 1252,
                };
            }
            "ansicpg" => {
                if let Some(n) = n {
                    self.page = n;
                    self.explicit_page = true;
                }
            }
            "deff" => {
                if let Some(n) = n {
                    self.default_font = n;
                }
            }
            "f" if self.state.dest == Dest::Fonts => {
                if let Some(n) = n {
                    self.declaration(n, 0);
                }
            }
            "s" if self.state.dest == Dest::Styles => {
                if let Some(n) = n {
                    self.declaration(n, 1);
                }
            }
            "fcharset" | "cpg" if self.state.dest == Dest::Fonts => {
                if let Some(f) = self
                    .state
                    .declaration
                    .and_then(|id| self.fonts.get_mut(&id))
                {
                    if word == "cpg" {
                        f.page = n;
                    } else {
                        f.charset = n.unwrap_or(0);
                    }
                }
            }
            "f" => self.state.font = n,
            "s" => self.state.style = n,
            "outlinelevel" => self.state.outline = n,
            "uc" => self.state.uc = n.unwrap_or(1).max(0) as usize,
            "u" => {
                if let Some(n) = n {
                    self.unicode(n);
                    self.fallback = self.state.uc;
                }
            }
            "v" => self.state.hidden = n != Some(0),
            "deleted" => self.state.deleted = n != Some(0),
            "plain" => {
                self.state.font = None;
                self.state.hidden = false;
                self.state.deleted = false;
            }
            "pard" => {
                self.state.outline = None;
                self.state.style = None;
                self.state.table = false;
                self.state.table_depth = 1;
            }
            "intbl" => self.state.table = n != Some(0),
            "itap" => self.state.table_depth = n.unwrap_or(1),
            "par" | "sect" => self.separator(
                if self.state.table && self.html.is_none() {
                    ' '
                } else {
                    '\n'
                },
                true,
            ),
            "line" | "page" | "column" => self.separator('\n', false),
            "tab" => self.character('\t'),
            "cell" | "nestcell" => self.separator('\t', true),
            "row" | "nestrow" => {
                if let Some(t) = self.target() {
                    if self.text[t].pending.ends_with('\t') {
                        self.text[t].pending.pop();
                    }
                    if word == "row" || self.state.table_depth <= 1 {
                        self.separator('\n', true);
                    }
                }
            }
            "emdash" => self.character('—'),
            "endash" => self.character('–'),
            "bullet" => self.character('•'),
            "lquote" => self.character('‘'),
            "rquote" => self.character('’'),
            "ldblquote" => self.character('“'),
            "rdblquote" => self.character('”'),
            "emspace" | "enspace" | "qmspace" => self.character(' '),
            _ => {}
        }
    }
    fn parse(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let mut i = 0;
        let mut clock_at = 0;
        while i < bytes.len() && self.bound.is_none() {
            if i >= clock_at && self.limits.deadline.is_some_and(|d| Instant::now() >= d) {
                return Err(Error::TimeLimit);
            }
            if i >= clock_at {
                clock_at = i.saturating_add(4096);
            }
            let b = bytes[i];
            i += 1;
            match b {
                b'{' => {
                    self.fallback = 0;
                    if !self.stack.is_empty() {
                        self.message_header = false;
                    }
                    if self.stack.len() == DEPTH {
                        self.hit("rtf-depth", DEPTH);
                        break;
                    }
                    let choice = if self.state.dest == Dest::Upr {
                        self.state.upr_child += 1;
                        Some(if self.state.upr_child == 1 {
                            Dest::Skip
                        } else {
                            Dest::Choice
                        })
                    } else {
                        None
                    };
                    self.stack.push(self.state.clone());
                    self.state.star = false;
                    if let Some(dest) = choice {
                        self.state.dest = dest;
                    }
                }
                b'}' => {
                    self.fallback = 0;
                    if let Some(s) = self.stack.pop() {
                        if s.story != self.state.story {
                            self.flush_surrogate();
                            self.text[self.state.story].break_at('\n', self.limits.max_chars, true);
                        }
                        self.state = s;
                    } else {
                        self.warn("extra RTF closing brace");
                    }
                    if self.stack.is_empty() {
                        if bytes[i..].contains(&b'}') {
                            self.warn("extra RTF closing brace");
                        }
                        break;
                    }
                }
                b'\r' | b'\n' => {}
                b'\\' => {
                    if i == bytes.len() {
                        self.warn("truncated RTF control");
                        break;
                    }
                    let b = bytes[i];
                    i += 1;
                    if b.is_ascii_alphabetic() {
                        let start = i - 1;
                        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let end = i;
                        let negative = bytes.get(i) == Some(&b'-');
                        if negative {
                            i += 1;
                        }
                        let digits = i;
                        let mut n = 0i64;
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            n = n
                                .saturating_mul(10)
                                .saturating_add((bytes[i] - b'0') as i64);
                            i += 1;
                        }
                        let count = i - digits;
                        if bytes.get(i) == Some(&b' ') {
                            i += 1;
                        }
                        if end - start > 32 || count > 10 {
                            self.warn(
                                "RTF control word or parameter too long (32 letters, 10 digits)",
                            );
                            continue;
                        }
                        let word = std::str::from_utf8(&bytes[start..end]).unwrap_or("");
                        if i == bytes.len() {
                            self.warn("truncated RTF control word");
                        }
                        let parameter = (count > 0).then_some(if negative { -n } else { n });
                        if word == "bin" {
                            let n = parameter.unwrap_or(0).max(0) as usize;
                            if n > bytes.len() - i {
                                self.warn("RTF binary data past end of input");
                            }
                            i = i.saturating_add(n).min(bytes.len());
                            if self.fallback > 0 {
                                self.fallback -= 1;
                            }
                        } else if self.fallback > 0 {
                            self.fallback -= 1;
                        } else {
                            self.word(word, parameter);
                        }
                    } else {
                        match b {
                            b'\'' => {
                                if let Some(pair) = bytes.get(i..i.saturating_add(2))
                                    && pair.iter().all(u8::is_ascii_hexdigit)
                                {
                                    let hex = |b: u8| {
                                        if b <= b'9' {
                                            b - b'0'
                                        } else {
                                            b.to_ascii_lowercase() - b'a' + 10
                                        }
                                    };
                                    self.byte(hex(pair[0]) * 16 + hex(pair[1]));
                                    i += 2;
                                } else {
                                    self.warn("truncated or invalid RTF hex escape");
                                    i = (i + 2).min(bytes.len());
                                }
                            }
                            b'*' => self.state.star = true,
                            _ if self.fallback > 0 => self.fallback -= 1,
                            b'{' | b'}' | b'\\' => self.character(b as char),
                            b'~' => self.character('\u{a0}'),
                            b'_' => self.character('-'),
                            b'-' => {}
                            b'\n' | b'\r' => self.separator('\n', false),
                            _ => {}
                        }
                    }
                }
                _ => {
                    if !b.is_ascii_whitespace() {
                        self.message_header = false;
                    }
                    self.byte(b);
                }
            }
        }
        if !self.stack.is_empty() && self.bound.is_none() {
            self.warn("missing RTF closing brace");
        }
        self.flush_surrogate();
        Ok(())
    }
    fn finish(self) -> Document {
        let field = |t: &Text| {
            let s = t.text.trim();
            (!s.is_empty()).then(|| s.to_string())
        };
        let title = field(&self.text[5]);
        let author = field(&self.text[6]);
        let mut out = Text::default();
        let max = self.limits.max_chars.saturating_add(1);
        if let Some(t) = &title {
            for c in t.chars() {
                out.put(c, max, None);
            }
        }
        for t in &self.text[..5] {
            if t.text.is_empty() {
                continue;
            }
            if !out.text.is_empty() {
                out.put('\n', max, None);
            }
            let base = out.text.len();
            for c in t.text.chars() {
                out.put(c, max, None);
            }
            out.marks.extend(
                t.marks
                    .iter()
                    .filter(|m| m.offset < out.text.len() - base)
                    .cloned()
                    .map(|mut m| {
                        m.offset += base;
                        m
                    }),
            );
        }
        let chars_cut = out.chars > self.limits.max_chars;
        if chars_cut {
            let end = out
                .text
                .char_indices()
                .nth(self.limits.max_chars)
                .map(|(i, _)| i)
                .unwrap_or(out.text.len());
            out.text.truncate(end);
        }
        out.marks.retain(|m| m.offset < out.text.len());
        let mut warnings = Vec::new();
        for (s, n) in self.warnings {
            for _ in 0..n.min(20) {
                warnings.push(s.clone());
            }
            if n > 20 {
                warnings.push(format!("{s}: {} additional warnings ({} total)", n - 20, n));
            }
        }
        Document {
            text: out.text,
            title,
            author,
            chars_cut,
            truncated: chars_cut || self.bound.is_some(),
            bounds: self
                .bound
                .into_iter()
                .map(|(n, v)| (n.into(), v as u64))
                .collect(),
            marks: out.marks,
            warnings,
            ..Document::default()
        }
    }
}
/// Read RTF bytes independently of their file name. Source CR/LF are formatting,
/// not text. Input and all parser/output allocations have explicit bounds.
pub fn read<R: Read>(mut input: R, limits: &Limits) -> Result<Document, Error> {
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take(limits.max_input_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limits.max_input_bytes {
        return Err(Error::TooLarge("input file size"));
    }
    read_slice(&bytes, limits, false)
}

/// Message RTF has already been charged to the container's expansion budget.
pub fn read_message(bytes: &[u8], limits: &Limits) -> Result<Document, Error> {
    read_slice(bytes, limits, true)
}

fn read_slice(bytes: &[u8], limits: &Limits, message: bool) -> Result<Document, Error> {
    let bytes = bytes.trim_ascii_start();
    if !bytes.starts_with(b"{\\rtf") {
        return Err(Error::Office("rtf", "not RTF".into()));
    }
    let mut parser = Parser::new(limits);
    parser.message_header = message;
    parser.parse(bytes)?;
    if message && !parser.stack.is_empty() && parser.bound.is_none() {
        return Err(Error::Office("rtf", "missing RTF closing brace".into()));
    }
    if let Some(html) = parser.html.take() {
        let mut document = crate::html::read_text(&html, limits, false, true)?;
        let recovered = parser.finish();
        document.bounds.extend(recovered.bounds);
        document.warnings.extend(recovered.warnings);
        document.truncated |= recovered.truncated;
        return Ok(document);
    }
    Ok(parser.finish())
}
pub fn read_path(path: &std::path::Path, limits: &Limits) -> Result<Document, Error> {
    read(std::io::BufReader::new(std::fs::File::open(path)?), limits)
}
