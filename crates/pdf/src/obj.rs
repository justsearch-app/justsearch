//! PDF objects and the tokenizer shared by file objects and content streams (ISO 32000-1, 7.2-7.3).
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum Obj {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Dict),
    Stream(Rc<Stream>),
    #[expect(
        dead_code,
        reason = "generation numbers are parsed; objects are looked up by number only"
    )]
    Ref(u32, u16),
}

#[derive(Clone, Debug, Default)]
pub struct Dict(Rc<DictData>);

#[derive(Clone, Debug, Default)]
struct DictData {
    entries: Vec<(Vec<u8>, Obj)>,
    lookup: OnceCell<HashMap<Vec<u8>, usize>>,
}

impl Dict {
    pub fn new(entries: Vec<(Vec<u8>, Obj)>) -> Self {
        Self(Rc::new(DictData {
            entries,
            lookup: OnceCell::new(),
        }))
    }

    pub fn entries(&self) -> &[(Vec<u8>, Obj)] {
        &self.0.entries
    }

    pub fn entries_mut(&mut self) -> &mut Vec<(Vec<u8>, Obj)> {
        let data = Rc::make_mut(&mut self.0);
        data.lookup.take();
        &mut data.entries
    }

    pub fn get(&self, k: &[u8]) -> Option<&Obj> {
        // Share both the entries and their index across resolved objects and inherited resources.
        // Inserting in file order preserves the last-duplicate-key-wins lookup rule.
        let lookup = self.0.lookup.get_or_init(|| {
            self.0
                .entries
                .iter()
                .enumerate()
                .map(|(i, (key, _))| (key.clone(), i))
                .collect()
        });
        lookup.get(k).map(|&i| &self.0.entries[i].1)
    }
    pub fn name(&self, k: &[u8]) -> Option<&[u8]> {
        self.get(k).and_then(|o| o.as_name())
    }
}

#[derive(Debug)]
pub struct Stream {
    pub dict: Dict,
    pub start: usize,
    pub end: usize,
    pub id: (u32, u16),
}

impl Obj {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Obj::Int(i) => Some(*i),
            // Only a value an i64 holds; truncated toward zero, as before.
            Obj::Real(f) if f.is_finite() && f.abs() < 9.2e18 => Some(*f as i64),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Obj::Int(i) => Some(*i as f64),
            Obj::Real(f) if f.is_finite() => Some(*f),
            _ => None,
        }
    }
    pub fn as_name(&self) -> Option<&[u8]> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&[u8]> {
        match self {
            Obj::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Obj]> {
        match self {
            Obj::Array(a) => Some(a),
            _ => None,
        }
    }
    /// A dictionary, or a stream's dictionary.
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) => Some(d),
            Obj::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }
}

pub fn is_ws(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
pub fn is_delim(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tok<'a> {
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    DictStart,
    DictEnd,
    ArrStart,
    ArrEnd,
    Kw(&'a [u8]),
    Eof,
}

pub struct Lexer<'a> {
    pub capped: bool,
    pub b: &'a [u8],
    pub pos: usize,
}

/// Most digits of one number read, leading zeros counted; a longer number has no value (NaN).
pub const MAX_NUMBER_DIGITS: usize = 1024;

fn hexval(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

impl<'a> Lexer<'a> {
    pub fn new(b: &'a [u8], pos: usize) -> Self {
        Lexer {
            b,
            pos,
            capped: false,
        }
    }

    pub fn skip_ws(&mut self) {
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            if is_ws(c) {
                self.pos += 1;
            } else if c == b'%' {
                while self.pos < self.b.len()
                    && self.b[self.pos] != b'\n'
                    && self.b[self.pos] != b'\r'
                {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    pub fn next(&mut self) -> Tok<'a> {
        self.skip_ws();
        let b = self.b;
        if self.pos >= b.len() {
            return Tok::Eof;
        }
        let c = b[self.pos];
        match c {
            b'[' => {
                self.pos += 1;
                Tok::ArrStart
            }
            b']' => {
                self.pos += 1;
                Tok::ArrEnd
            }
            b'{' | b'}' => {
                self.pos += 1;
                Tok::Kw(&b[self.pos - 1..self.pos])
            }
            b'<' => {
                if b.get(self.pos + 1) == Some(&b'<') {
                    self.pos += 2;
                    Tok::DictStart
                } else {
                    self.pos += 1;
                    Tok::Str(self.hex_string())
                }
            }
            b'>' => {
                self.pos += 1;
                if b.get(self.pos) == Some(&b'>') {
                    self.pos += 1;
                    Tok::DictEnd
                } else {
                    Tok::Kw(&b[self.pos - 1..self.pos])
                }
            }
            b'(' => {
                self.pos += 1;
                Tok::Str(self.literal_string())
            }
            b')' => {
                self.pos += 1;
                Tok::Kw(&b[self.pos - 1..self.pos])
            }
            b'/' => {
                self.pos += 1;
                let mut n = Vec::new();
                while self.pos < b.len() && !is_ws(b[self.pos]) && !is_delim(b[self.pos]) {
                    let ch = b[self.pos];
                    if ch == b'#'
                        && self.pos + 2 < b.len()
                        && let (Some(h), Some(l)) =
                            (hexval(b[self.pos + 1]), hexval(b[self.pos + 2]))
                    {
                        n.push(h * 16 + l);
                        self.pos += 3;
                        continue;
                    }
                    n.push(ch);
                    self.pos += 1;
                }
                Tok::Name(n)
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => self.number(),
            _ => {
                let s = self.pos;
                while self.pos < b.len() && !is_ws(b[self.pos]) && !is_delim(b[self.pos]) {
                    self.pos += 1;
                }
                if self.pos == s {
                    self.pos += 1;
                }
                Tok::Kw(&b[s..self.pos])
            }
        }
    }

    /// A number token. An integer is `Int` only when it fits `i64` exactly; any other
    /// number is `Real`, read from all its digits and correctly rounded. Text that is no whole
    /// number of PDF's grammar still reads as one: "--5" as 5, "1.2.3" as 1.2, a lone sign as 0.
    fn number(&mut self) -> Tok<'a> {
        let b = self.b;
        let s = self.pos;
        let mut neg = false;
        while self.pos < b.len() && (b[self.pos] == b'+' || b[self.pos] == b'-') {
            if b[self.pos] == b'-' {
                neg = !neg;
            }
            self.pos += 1;
        }
        let digits_from = |lx: &mut Self| {
            let start = lx.pos;
            while lx.pos < b.len() && b[lx.pos].is_ascii_digit() {
                lx.pos += 1;
            }
            &b[start..lx.pos]
        };
        let whole = digits_from(self);
        let mut real = false;
        let mut fraction: &[u8] = &[];
        if self.pos < b.len() && b[self.pos] == b'.' {
            real = true;
            self.pos += 1;
            fraction = digits_from(self);
        }
        // Tolerate junk such as "1.2.3" or "5-3": swallow the rest of the regular run; the
        // leading part is kept as the value.
        while self.pos < b.len()
            && (b[self.pos].is_ascii_digit() || b[self.pos] == b'.' || b[self.pos] == b'-')
        {
            self.pos += 1;
            real = true;
        }
        let digits = whole.len() + fraction.len();
        if digits == 0 {
            // Lone sign or dot: treat as keyword-ish junk, value 0.
            if self.pos == s {
                self.pos += 1;
            }
            return Tok::Real(0.0);
        }
        if digits > MAX_NUMBER_DIGITS {
            return Tok::Real(f64::NAN);
        }
        if !real {
            let exact = whole.iter().try_fold(0i64, |v, d| {
                v.checked_mul(10)?.checked_add(i64::from(d - b'0'))
            });
            if let Some(v) = exact {
                return Tok::Int(if neg { -v } else { v });
            }
        }
        let mut text = String::with_capacity(digits + 3);
        if neg {
            text.push('-');
        }
        text.push_str(if whole.is_empty() {
            "0"
        } else {
            std::str::from_utf8(whole).unwrap_or("0")
        });
        if !fraction.is_empty() {
            text.push('.');
            text.push_str(std::str::from_utf8(fraction).unwrap_or("0"));
        }
        Tok::Real(text.parse().unwrap_or(f64::NAN))
    }

    fn hex_string(&mut self) -> Vec<u8> {
        let b = self.b;
        let mut out = Vec::new();
        let mut hi: Option<u8> = None;
        while self.pos < b.len() {
            let c = b[self.pos];
            self.pos += 1;
            if c == b'>' {
                break;
            }
            if let Some(v) = hexval(c) {
                match hi {
                    None => hi = Some(v),
                    Some(h) => {
                        out.push(h * 16 + v);
                        hi = None;
                    }
                }
            }
        }
        if let Some(h) = hi {
            out.push(h * 16);
        }
        out
    }

    fn literal_string(&mut self) -> Vec<u8> {
        let b = self.b;
        let mut out = Vec::new();
        let mut depth = 1;
        while self.pos < b.len() {
            let c = b[self.pos];
            self.pos += 1;
            match c {
                b'(' => {
                    depth += 1;
                    out.push(c);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                b'\\' => {
                    if self.pos >= b.len() {
                        break;
                    }
                    let e = b[self.pos];
                    self.pos += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                if self.pos < b.len() && (b'0'..=b'7').contains(&b[self.pos]) {
                                    v = v * 8 + (b[self.pos] - b'0') as u32;
                                    self.pos += 1;
                                } else {
                                    break;
                                }
                            }
                            out.push(v as u8);
                        }
                        b'\r' => {
                            if self.pos < b.len() && b[self.pos] == b'\n' {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        _ => out.push(e),
                    }
                }
                b'\r' => {
                    if self.pos < b.len() && b[self.pos] == b'\n' {
                        self.pos += 1;
                    }
                    out.push(b'\n');
                }
                _ => out.push(c),
            }
        }
        out
    }
}

pub const MAX_DEPTH: u32 = 64;

/// Parse one object whose first token is `t`. `refs` allows "n g R".
pub fn parse_from<'a>(lx: &mut Lexer<'a>, t: Tok<'a>, refs: bool, depth: u32) -> Obj {
    match t {
        Tok::Int(i) => {
            if refs && i >= 0 && i < u32::MAX as i64 {
                let save = lx.pos;
                if let Tok::Int(g) = lx.next()
                    && (0..=65535).contains(&g)
                    && let Tok::Kw(k) = lx.next()
                    && k == b"R"
                {
                    return Obj::Ref(i as u32, g as u16);
                }
                lx.pos = save;
            }
            Obj::Int(i)
        }
        Tok::Real(f) => Obj::Real(f),
        Tok::Str(s) => Obj::Str(s),
        Tok::Name(n) => Obj::Name(n),
        Tok::ArrStart => {
            let mut v = Vec::new();
            if depth > MAX_DEPTH {
                lx.capped = true;
                skip_nested(lx);
                return Obj::Array(v);
            }
            loop {
                let t = lx.next();
                match t {
                    Tok::ArrEnd | Tok::Eof => break,
                    Tok::DictEnd => continue,
                    Tok::Kw(k) if k == b"endobj" || k == b"stream" || k == b"endstream" => {
                        lx.pos -= k.len();
                        break;
                    }
                    t => v.push(parse_from(lx, t, refs, depth + 1)),
                }
            }
            Obj::Array(v)
        }
        Tok::DictStart => {
            let mut d = Vec::new();
            if depth > MAX_DEPTH {
                lx.capped = true;
                skip_nested(lx);
                return Obj::Dict(Dict::new(d));
            }
            loop {
                let t = lx.next();
                match t {
                    Tok::DictEnd | Tok::Eof => break,
                    Tok::Name(k) => {
                        let save = lx.pos;
                        let v = lx.next();
                        match v {
                            Tok::DictEnd | Tok::Eof => {
                                d.push((k, Obj::Null));
                                break;
                            }
                            Tok::Name(_) if false => {}
                            Tok::Kw(kw) if kw == b"endobj" || kw == b"stream" => {
                                lx.pos = save;
                                d.push((k, Obj::Null));
                                break;
                            }
                            v => {
                                let o = parse_from(lx, v, refs, depth + 1);
                                d.push((k, o));
                            }
                        }
                    }
                    Tok::Kw(kw) if kw == b"endobj" || kw == b"stream" => {
                        lx.pos -= kw.len();
                        break;
                    }
                    _ => {}
                }
            }
            Obj::Dict(Dict::new(d))
        }
        Tok::Kw(k) => match k {
            b"true" => Obj::Bool(true),
            b"false" => Obj::Bool(false),
            _ => Obj::Null,
        },
        Tok::ArrEnd | Tok::DictEnd | Tok::Eof => Obj::Null,
    }
}

/// Skip to the end of a too-deeply nested array or dictionary without recursion.
fn skip_nested(lx: &mut Lexer) {
    let mut depth = 1usize;
    loop {
        match lx.next() {
            Tok::ArrStart | Tok::DictStart => depth += 1,
            Tok::ArrEnd | Tok::DictEnd => {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
            Tok::Eof => return,
            _ => {}
        }
    }
}

/// Decode a PDF text string (UTF-16BE/LE with BOM, UTF-8 with BOM, else PDFDocEncoding).
pub fn text_string(s: &[u8]) -> String {
    if s.len() >= 2 && s[0] == 0xFE && s[1] == 0xFF {
        let u: Vec<u16> = s[2..]
            .chunks(2)
            .map(|c| ((c[0] as u16) << 8) | *c.get(1).unwrap_or(&0) as u16)
            .collect();
        return String::from_utf16_lossy(&u);
    }
    if s.len() >= 2 && s[0] == 0xFF && s[1] == 0xFE {
        let u: Vec<u16> = s[2..]
            .chunks(2)
            .map(|c| (c[0] as u16) | ((*c.get(1).unwrap_or(&0) as u16) << 8))
            .collect();
        return String::from_utf16_lossy(&u);
    }
    if s.len() >= 3 && s[0] == 0xEF && s[1] == 0xBB && s[2] == 0xBF {
        return String::from_utf8_lossy(&s[3..]).into_owned();
    }
    s.iter().map(|&c| crate::enc::pdfdoc(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum N {
        Int(i64),
        Real(f64),
        Other,
    }

    /// The one token of `s`.
    fn one(s: &str) -> N {
        let mut lx = Lexer::new(s.as_bytes(), 0);
        let t = match lx.next() {
            Tok::Int(v) => N::Int(v),
            Tok::Real(v) => N::Real(v),
            _ => N::Other,
        };
        assert_eq!(lx.next(), Tok::Eof, "{s}");
        t
    }

    #[test]
    fn numbers_stand_for_their_written_value() {
        let int = |s: &str| match one(s) {
            N::Int(v) => v,
            other => panic!("{s}: {other:?}"),
        };
        let real = |s: &str| match one(s) {
            N::Real(v) => v,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(int("42"), 42);
        assert_eq!(int("-17"), -17);
        assert_eq!(int("+5"), 5);
        assert_eq!(int("-0"), 0);
        assert_eq!(int("007"), 7);
        // Up to the digit cap, leading zeros counted, a number is read.
        assert_eq!(
            int(&format!("{}140", "0".repeat(MAX_NUMBER_DIGITS - 3))),
            140
        );
        assert_eq!(int("9223372036854775807"), i64::MAX);
        // Beyond i64: a real, read from every digit (the old reader kept 5000000000000000000).
        assert_eq!(real("50000000000000000000."), 5e19);
        assert_eq!(real("9223372036854775808"), 9223372036854775808.0);
        assert_eq!(real("-50000000000000000000"), -5e19);
        assert_eq!(real("8000000000000000000."), 8e18);
        // Fractions correctly rounded.
        assert_eq!(real("0.1"), 0.1);
        assert_eq!(real(".00000000000000001"), 1e-17);
        assert_eq!(real("12.345"), 12.345);
        assert_eq!(real("-.5"), -0.5);
        assert_eq!(real("3."), 3.0);
        assert_eq!(real("+.25"), 0.25);
        assert_eq!(real("-120.25"), -120.25);
        assert_eq!(real(&format!("0.{}1", "0".repeat(300))), 1e-301);
        // Integer-only callers refuse what an i64 does not hold.
        assert_eq!(Obj::Real(5e19).as_i64(), None);
        assert_eq!(Obj::Real(3.7).as_i64(), Some(3));
        assert_eq!(Obj::Real(f64::NAN).as_f64(), None);
    }

    #[test]
    fn numbers_out_of_form_still_read_as_text() {
        // Beyond f64.
        let huge = format!("1{}", "0".repeat(400));
        assert!(matches!(one(&huge), N::Real(v) if v.is_infinite()));
        // Too long to read, leading zeros counted, for integers as for reals.
        let long = format!("0.{}", "1".repeat(MAX_NUMBER_DIGITS + 1));
        assert!(matches!(one(&long), N::Real(v) if v.is_nan()));
        let padded = format!("{}140", "0".repeat(1024));
        assert!(matches!(one(&padded), N::Real(v) if v.is_nan()));
        // Malformed: a recovered value is kept for the text.
        assert_eq!(one("--140"), N::Int(140));
        assert_eq!(one("+-5"), N::Int(-5));
        assert_eq!(one("1.2.3"), N::Real(1.2));
        assert_eq!(one("5-3"), N::Real(5.0));
        assert_eq!(one("-"), N::Real(0.0));
        assert_eq!(one("."), N::Real(0.0));
        // Not ended where a token may end.
        let mut lx = Lexer::new(b"140a 7", 0);
        assert_eq!(lx.next(), Tok::Int(140));
        assert_eq!(lx.next(), Tok::Kw(b"a"));
        assert_eq!(lx.next(), Tok::Int(7));
    }
}
