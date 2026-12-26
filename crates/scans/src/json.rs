//! A small JSON writer: objects of strings, numbers, booleans and string arrays (RFC 8259).

use std::fmt::Write;

pub struct Obj {
    out: String,
    first: bool,
}

impl Obj {
    pub fn new() -> Self {
        Obj {
            out: String::from("{"),
            first: true,
        }
    }

    fn key(&mut self, k: &str) {
        if !self.first {
            self.out.push(',');
        }
        self.first = false;
        string(&mut self.out, k);
        self.out.push(':');
    }

    pub fn str(mut self, k: &str, v: &str) -> Self {
        self.key(k);
        string(&mut self.out, v);
        self
    }

    pub fn opt_str(mut self, k: &str, v: Option<&str>) -> Self {
        self.key(k);
        match v {
            Some(v) => string(&mut self.out, v),
            None => self.out.push_str("null"),
        }
        self
    }

    pub fn num(mut self, k: &str, v: f64) -> Self {
        self.key(k);
        if v.is_finite() {
            let _ = write!(self.out, "{v}");
        } else {
            self.out.push_str("null");
        }
        self
    }

    pub fn int(mut self, k: &str, v: u64) -> Self {
        self.key(k);
        let _ = write!(self.out, "{v}");
        self
    }

    pub fn ints(mut self, k: &str, v: impl IntoIterator<Item = u64>) -> Self {
        self.key(k);
        self.out.push('[');
        for (i, n) in v.into_iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            let _ = write!(self.out, "{n}");
        }
        self.out.push(']');
        self
    }

    /// A value already written as JSON (an array of objects, say).
    pub fn raw(mut self, k: &str, json: &str) -> Self {
        self.key(k);
        self.out.push_str(json);
        self
    }

    pub fn bool(mut self, k: &str, v: bool) -> Self {
        self.key(k);
        self.out.push_str(if v { "true" } else { "false" });
        self
    }

    pub fn strs<'a>(mut self, k: &str, v: impl IntoIterator<Item = &'a str>) -> Self {
        self.key(k);
        self.out.push('[');
        for (i, s) in v.into_iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            string(&mut self.out, s);
        }
        self.out.push(']');
        self
    }

    pub fn finish(mut self) -> String {
        self.out.push('}');
        self.out
    }
}

pub fn string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

impl Default for Obj {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_and_shapes() {
        assert_eq!(
            Obj::new().int("i", 2).raw("o", "{}").finish(),
            r#"{"i":2,"o":{}}"#
        );
        let s = Obj::new()
            .str("a", "q\"\\\n\u{1}é")
            .bool("b", false)
            .opt_str("t", None)
            .strs("w", ["x", "y"])
            .ints("i", [1, 2])
            .finish();
        assert_eq!(
            s,
            r#"{"a":"q\"\\\n\u0001é","b":false,"t":null,"w":["x","y"],"i":[1,2]}"#
        );
        assert_eq!(Obj::new().num("f", f64::NAN).finish(), r#"{"f":null}"#);
    }
}
