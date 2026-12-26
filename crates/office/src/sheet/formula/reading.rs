//! A formula taken apart into what it is made of.
use super::{DEEP, PARTS, Place, Sign, Term, Value};
use crate::sheet::{MAX_COLUMNS, MAX_ROWS};

/// The name of a function and the least and most it is given.
pub const KNOWN: [(&str, usize, usize); 48] = [
    ("AND", 1, 255),
    ("OR", 1, 255),
    ("NOT", 1, 1),
    ("IF", 1, 3),
    ("IFERROR", 2, 2),
    ("TRUE", 0, 0),
    ("FALSE", 0, 0),
    ("ISBLANK", 1, 1),
    ("ISERROR", 1, 1),
    ("ISERR", 1, 1),
    ("ISNA", 1, 1),
    ("ISNUMBER", 1, 1),
    ("ISTEXT", 1, 1),
    ("ISEVEN", 1, 1),
    ("ISODD", 1, 1),
    ("LEN", 1, 1),
    ("TRIM", 1, 1),
    ("LOWER", 1, 1),
    ("UPPER", 1, 1),
    ("LEFT", 1, 2),
    ("RIGHT", 1, 2),
    ("MID", 3, 3),
    ("SEARCH", 2, 2),
    ("FIND", 2, 2),
    ("EXACT", 2, 2),
    ("VALUE", 1, 1),
    ("ROW", 0, 1),
    ("COLUMN", 0, 1),
    ("MOD", 2, 2),
    ("ABS", 1, 1),
    ("INT", 1, 1),
    ("ROUND", 2, 2),
    ("SUM", 1, 255),
    ("MIN", 1, 255),
    ("MAX", 1, 255),
    ("AVERAGE", 1, 255),
    ("MEDIAN", 1, 255),
    ("COUNT", 1, 255),
    ("COUNTA", 1, 255),
    ("COUNTBLANK", 1, 1),
    ("COUNTIF", 2, 2),
    ("TODAY", 0, 0),
    ("NOW", 0, 0),
    ("DATE", 3, 3),
    ("DAY", 1, 1),
    ("MONTH", 1, 1),
    ("YEAR", 1, 1),
    ("WEEKDAY", 1, 2),
];
pub struct Reader<'a> {
    pub rest: &'a str,
    pub names: &'a [String],
    /// The form OpenDocument writes: `[.A1]` and `;` between what a function is given.
    pub open: bool,
    pub parts: usize,
}

impl<'a> Reader<'a> {
    pub fn space(&mut self) {
        self.rest = self.rest.trim_start();
    }
    fn takes(&mut self, sign: &str) -> bool {
        self.space();
        let rest = self.rest.strip_prefix(sign);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }
    fn sign(&mut self) -> Option<(Sign, u8)> {
        use Sign::{Join, Least, Less, Minus, More, Most, Other, Plus, Power, Same, Times};
        self.space();
        // `=<` and `=>` are not written by any program but by hand in OpenDocument files.
        [
            ("<>", Other, 1),
            ("!=", Other, 1),
            ("<=", Most, 1),
            ("=<", Most, 1),
            (">=", Least, 1),
            ("=>", Least, 1),
            ("<", Less, 1),
            (">", More, 1),
            ("=", Same, 1),
            ("&", Join, 2),
            ("+", Plus, 3),
            ("-", Minus, 3),
            ("*", Times, 4),
            ("/", Sign::By, 4),
            ("^", Power, 5),
        ]
        .into_iter()
        .find(|(text, ..)| self.rest.starts_with(text))
        .map(|(_, sign, tight)| (sign, tight))
    }
    pub fn term(&mut self, tight: u8, deep: usize) -> Option<Term> {
        self.parts += 1;
        if deep > DEEP || self.parts > PARTS {
            return None;
        }
        let mut left = self.one(deep)?;
        loop {
            while self.takes("%") {
                left = Term::Share(Box::new(left));
            }
            let Some((sign, own)) = self.sign().filter(|(_, own)| *own > tight) else {
                return Some(left);
            };
            let two = ["<>", "!=", "<=", "=<", ">=", "=>"];
            let len = if two.iter().any(|s| self.rest.starts_with(s)) {
                2
            } else {
                1
            };
            self.rest = &self.rest[len..];
            self.parts += 1;
            left = Term::Two(sign, Box::new((left, self.term(own, deep + 1)?)));
        }
    }
    fn one(&mut self, deep: usize) -> Option<Term> {
        self.space();
        let first = self.rest.chars().next()?;
        match first {
            '-' | '+' => {
                self.rest = &self.rest[1..];
                // Tighter than everything but a share.
                let term = self.term(6, deep + 1)?;
                Some(if first == '-' {
                    Term::Minus(Box::new(term))
                } else {
                    term
                })
            }
            '(' => {
                self.rest = &self.rest[1..];
                let term = self.term(0, deep + 1)?;
                self.takes(")").then_some(term)
            }
            '"' => self.quoted('"').map(|t| Term::Is(Value::Text(t))),
            '0'..='9' | '.' => self.number(),
            '#' => {
                let end = self.rest[1..].find(|c: char| !c.is_ascii_alphanumeric() && c != '/');
                let rest = &self.rest[end.map_or(self.rest.len(), |n| n + 1)..];
                self.rest = rest.trim_start_matches(['!', '?']);
                Some(Term::Is(Value::Fault))
            }
            '[' if self.open => {
                self.rest = &self.rest[1..];
                let place = self.place(true, None)?;
                let area = if self.takes(":") {
                    Term::Area(place, self.place(true, place.sheet)?)
                } else {
                    Term::Cell(place)
                };
                self.takes("]").then_some(area)
            }
            _ => self.named(deep),
        }
    }
    fn number(&mut self) -> Option<Term> {
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        while let Some(b) = bytes.get(end) {
            let power = matches!(b, b'+' | b'-') && matches!(bytes[end - 1], b'e' | b'E');
            if !(b.is_ascii_digit() || *b == b'.' || matches!(b, b'e' | b'E') && end > 0 || power) {
                break;
            }
            end += 1;
        }
        let x: f64 = self.rest[..end].parse().ok()?;
        self.rest = &self.rest[end..];
        x.is_finite().then_some(Term::Is(Value::Number(x)))
    }
    /// What stands between two such signs; a doubled one stands for itself.
    fn quoted(&mut self, sign: char) -> Option<String> {
        let mut text = String::new();
        let mut chars = self.rest.char_indices().skip(1).peekable();
        while let Some((at, c)) = chars.next() {
            if c != sign {
                text.push(c);
            } else if chars.peek().is_some_and(|(_, next)| *next == sign) {
                text.push(c);
                chars.next();
            } else {
                self.rest = &self.rest[at + 1..];
                return Some(text);
            }
        }
        None
    }
    fn word(&self) -> &'a str {
        let fits = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
        let end = self.rest.find(|c| !fits(c)).unwrap_or(self.rest.len());
        &self.rest[..end]
    }
    /// A function, TRUE or FALSE, or a place.
    fn named(&mut self, deep: usize) -> Option<Term> {
        let word = self.word();
        let after = self.rest[word.len()..].trim_start();
        if !word.is_empty() && after.starts_with('(') {
            let upper = word.to_ascii_uppercase();
            let (name, least, most) = KNOWN.iter().find(|k| k.0 == upper).copied()?;
            self.rest = &after[1..];
            let mut given = Vec::new();
            if !self.takes(")") {
                loop {
                    given.push(self.term(0, deep + 1)?);
                    if self.takes(")") {
                        break;
                    }
                    if !self.takes(if self.open { ";" } else { "," }) {
                        return None;
                    }
                }
            }
            return (least..=most)
                .contains(&given.len())
                .then_some(Term::Call(name, given));
        }
        for (name, on) in [("TRUE", true), ("FALSE", false)] {
            if word.eq_ignore_ascii_case(name) && !after.starts_with('!') {
                self.rest = &self.rest[word.len()..];
                return Some(Term::Is(Value::Truth(on)));
            }
        }
        if self.open {
            return None;
        }
        let place = self.place(false, None)?;
        if place.row != 0 && !self.rest.starts_with(':') {
            return Some(Term::Cell(place));
        }
        self.takes(":").then_some(())?;
        let last = self.place(false, place.sheet)?;
        // Whole columns.
        if place.row == 0 && last.row == 0 {
            let whole = |p: Place, row| Place {
                row,
                fixed: (true, p.fixed.1),
                ..p
            };
            return Some(Term::Area(whole(place, 1), whole(last, MAX_ROWS)));
        }
        (place.row != 0 && last.row != 0).then_some(Term::Area(place, last))
    }
    /// `Sheet!$B$7`, or `$Sheet.B7` in the other form. The row is 0 for a column alone.
    fn place(&mut self, open: bool, sheet: Option<usize>) -> Option<Place> {
        let mut sheet = sheet;
        let mark = if open { '.' } else { '!' };
        let from = self.rest;
        let lead = open && self.rest.starts_with('$');
        if lead {
            self.rest = &self.rest[1..];
        }
        if self.rest.starts_with('\'') {
            let name = self.quoted('\'')?;
            sheet = Some(self.sheet(&name)?);
            self.takes(&mark.to_string()).then_some(())?;
        } else if let Some(at) = self.rest.find(mark).filter(|at| {
            let fits = |c: char| c.is_alphanumeric() || c == '_' || c == ' ' && open;
            self.rest[..*at].chars().all(fits)
        }) {
            if at > 0 {
                sheet = Some(self.sheet(&self.rest[..at])?);
            }
            self.rest = &self.rest[at + 1..];
        } else if lead {
            self.rest = from;
        }
        let across = self.rest.starts_with('$');
        self.rest = self.rest.strip_prefix('$').unwrap_or(self.rest);
        let letters = self
            .rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(self.rest.len());
        if !(1..=3).contains(&letters) {
            return None;
        }
        let column = u32::try_from(crate::xlsx::column(&self.rest[..letters])).ok()?;
        self.rest = &self.rest[letters..];
        let down = self.rest.starts_with('$');
        self.rest = self.rest.strip_prefix('$').unwrap_or(self.rest);
        let digits = self
            .rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(self.rest.len());
        let row = if digits == 0 {
            0
        } else {
            self.rest[..digits].parse().ok().filter(|r| *r > 0)?
        };
        self.rest = &self.rest[digits..];
        let ends = !self
            .rest
            .starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '(');
        (ends && row <= MAX_ROWS && column <= MAX_COLUMNS && !(down && digits == 0)).then_some(
            Place {
                sheet,
                row,
                column,
                fixed: (down, across),
            },
        )
    }
    fn sheet(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.names.iter().position(|n| n.to_lowercase() == name)
    }
}
