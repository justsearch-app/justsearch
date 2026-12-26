//! Bounded text-oriented HTML tokenizer: data, tags/attributes, comments, raw text and RCDATA.
//! No tree, resource loading, recursion, or DTD interpretation.
use crate::web_entities::decode;
use crate::{Error, Limits};
use std::collections::BTreeMap;
pub(super) const MAX_TOKEN: usize = 1024 * 1024;
pub(super) const MAX_TOKENS: usize = 500_000;
pub(super) const MAX_ATTRIBUTES: usize = 4096;
pub(super) fn space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}
#[derive(Default)]
pub(super) struct Tag {
    pub name: String,
    pub namespace: String,
    pub attrs: BTreeMap<String, String>,
    pub end: bool,
    pub empty: bool,
    pub unknown_entities: usize,
}
impl Tag {
    pub fn get(&self, n: &str) -> Option<&str> {
        self.attrs.get(n).map(String::as_str)
    }
}
pub(super) enum Token<'a> {
    Tag(Tag),
    Text(&'a str, bool),
}
pub(super) struct Tokens<'a> {
    s: &'a str,
    pos: usize,
    raw: Option<String>,
    count: usize,
    all_attrs: bool,
}
impl<'a> Tokens<'a> {
    /// Small static mail alternatives need to reject *all* unknown presentation attributes.
    /// The ordinary document reader still retains only its established metadata attributes.
    pub fn with_all_attrs(s: &'a str) -> Self {
        Self {
            all_attrs: true,
            ..Self::new(s)
        }
    }
    pub fn new(s: &'a str) -> Self {
        Self {
            s,
            pos: 0,
            raw: None,
            count: 0,
            all_attrs: false,
        }
    }
    pub fn next(&mut self, l: &Limits) -> Result<Option<Token<'a>>, Error> {
        self.count += 1;
        if self.count > MAX_TOKENS {
            return Err(Error::TooLarge("html tokens"));
        }
        crate::xml::past(l.deadline)?;
        if self.pos >= self.s.len() {
            return Ok(None);
        }
        let s = self.s;
        let b = s.as_bytes();
        let start = self.pos;
        if let Some(name) = self.raw.clone() {
            let mut p = start;
            let mut found = None;
            while p < b.len() {
                if b[p] == b'<'
                    && b.get(p + 1) == Some(&b'/')
                    && b.get(p + 2..p + 2 + name.len())
                        .is_some_and(|x| x.eq_ignore_ascii_case(name.as_bytes()))
                    && b.get(p + 2 + name.len())
                        .is_some_and(|x| space(*x) || matches!(x, b'/' | b'>'))
                {
                    found = Some(p);
                    break;
                }
                p += 1;
                if p - start > MAX_TOKEN {
                    return Err(Error::TooLarge("html token bytes"));
                }
            }
            let end = found.unwrap_or(b.len());
            self.raw = None;
            if end > start {
                self.pos = end;
                return Ok(Some(Token::Text(
                    &s[start..end],
                    name == "title" || name == "textarea",
                )));
            }
        }
        if b[start] != b'<' {
            let end = s[start..]
                .find('<')
                .map_or(b.len(), |i| start + i)
                .min(start + MAX_TOKEN);
            let mut end = end;
            while !s.is_char_boundary(end) {
                end -= 1;
            }
            // Keep character references and CRLF pairs within one text chunk. The
            // output already retains pending whitespace across successive chunks.
            if end < b.len() && b[end] != b'<' {
                if b[end - 1] == b'\r' && b[end] == b'\n' {
                    end -= 1;
                }
                if let Some(amp) = s[start..end].rfind('&') {
                    let amp = start + amp;
                    if s[amp + 1..end]
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'#')
                    {
                        end = amp;
                    }
                }
                if end == start {
                    return Err(Error::TooLarge("html token bytes"));
                }
            }
            self.pos = end;
            return Ok(Some(Token::Text(&s[start..end], true)));
        }
        if s[start..].starts_with("<!--") {
            let rest = &s[start + 4..];
            let len = rest.find("-->").map_or(rest.len(), |n| n + 3);
            if len > MAX_TOKEN {
                return Err(Error::TooLarge("html token bytes"));
            }
            self.pos = start + 4 + len;
            return Ok(Some(Token::Text("", false)));
        }
        if b.get(start + 1).is_some_and(|x| matches!(x, b'!' | b'?')) {
            let len = s[start..].find('>').map_or(b.len() - start, |n| n + 1);
            if len > MAX_TOKEN {
                return Err(Error::TooLarge("html token bytes"));
            }
            self.pos = start + len;
            return Ok(Some(Token::Text("", false)));
        }
        let mut p = start + 1;
        let end = b.get(p) == Some(&b'/');
        if end {
            p += 1;
        }
        if !b.get(p).is_some_and(u8::is_ascii_alphabetic) {
            self.pos = start + 1;
            return Ok(Some(Token::Text("<", false)));
        }
        let name_start = p;
        while p < b.len() && !space(b[p]) && !matches!(b[p], b'/' | b'>') {
            p += 1;
            if p - start > MAX_TOKEN {
                return Err(Error::TooLarge("html token bytes"));
            }
        }
        let mut tag = Tag {
            name: s[name_start..p].to_ascii_lowercase(),
            end,
            ..Tag::default()
        };
        let mut attrs = 0;
        loop {
            if p - start > MAX_TOKEN {
                return Err(Error::TooLarge("html token bytes"));
            }
            while p < b.len() && space(b[p]) {
                p += 1;
            }
            match b.get(p) {
                None => {
                    self.pos = b.len();
                    return Ok(None);
                }
                Some(b'>') => {
                    p += 1;
                    break;
                }
                Some(b'/') => {
                    p += 1;
                    if b.get(p) == Some(&b'>') {
                        tag.empty = true;
                        p += 1;
                        break;
                    }
                    continue;
                }
                _ => {}
            }
            attrs += 1;
            if attrs > MAX_ATTRIBUTES {
                return Err(Error::TooLarge("html attributes"));
            }
            let a = p;
            while p < b.len() && !space(b[p]) && !matches!(b[p], b'=' | b'>' | b'/') {
                p += 1;
            }
            if a == p {
                p += 1;
                continue;
            }
            let key = s[a..p].to_ascii_lowercase();
            while p < b.len() && space(b[p]) {
                p += 1;
            }
            let mut value = "";
            if b.get(p) == Some(&b'=') {
                p += 1;
                while p < b.len() && space(b[p]) {
                    p += 1;
                }
                if let Some(&quote @ (b'\'' | b'"')) = b.get(p) {
                    p += 1;
                    let v = p;
                    while p < b.len() && b[p] != quote {
                        p += 1;
                        if p - start > MAX_TOKEN {
                            return Err(Error::TooLarge("html token bytes"));
                        }
                    }
                    value = &s[v..p];
                    if p == b.len() {
                        self.pos = p;
                        return Ok(None);
                    }
                    p += 1;
                } else {
                    let v = p;
                    while p < b.len() && !space(b[p]) && b[p] != b'>' {
                        p += 1;
                        if p - start > MAX_TOKEN {
                            return Err(Error::TooLarge("html token bytes"));
                        }
                    }
                    value = &s[v..p];
                }
            }
            // Only attributes used by text/charset/metadata are retained, first occurrence wins.
            if self.all_attrs
                || ["charset", "http-equiv", "content", "name", "encoding"].contains(&key.as_str())
            {
                tag.attrs
                    .entry(key)
                    .or_insert_with(|| decode(value, false, true).0);
            }
        }
        self.pos = p;
        if !tag.end && ["script", "style", "title", "textarea"].contains(&tag.name.as_str()) {
            self.raw = Some(tag.name.clone());
        }
        Ok(Some(Token::Tag(tag)))
    }
}
