//! A formula worked out, step by step, with an end to the steps.
use super::{Place, Sign, TEXT, Term, Value, World, share};
use crate::format;
use crate::sheet::{MAX_COLUMNS, MAX_ROWS};

/// A formula while it is worked out for the cell at `at`.
pub struct Work<'a> {
    pub world: &'a World<'a>,
    pub base: (u32, u32),
    pub at: (u32, u32),
}

impl Work<'_> {
    fn moved(&self, p: Place) -> Option<(u32, u32)> {
        let one = |own: u32, fixed: bool, base: u32, at: u32, most: u32| {
            if fixed {
                return Some(own);
            }
            let n = i64::from(own) - i64::from(base) + i64::from(at);
            u32::try_from(n).ok().filter(|n| (1..=most).contains(n))
        };
        Some((
            one(p.row, p.fixed.0, self.base.0, self.at.0, MAX_ROWS)?,
            one(p.column, p.fixed.1, self.base.1, self.at.1, MAX_COLUMNS)?,
        ))
    }
    /// The values of an area as far as the sheet is used, and how many places it has.
    fn each(&self, term: &Term, mut see: impl FnMut(Value, bool)) -> Option<u64> {
        let (a, b) = match term {
            Term::Area(a, b) => (*a, *b),
            Term::Cell(a) => (*a, *a),
            other => {
                see(self.value(other)?, false);
                return Some(1);
            }
        };
        let (first, last) = (self.moved(a)?, self.moved(b)?);
        let (top, bottom) = (first.0.min(last.0), first.0.max(last.0));
        let (left, right) = (first.1.min(last.1), first.1.max(last.1));
        let used = self.world.used(a.sheet);
        for row in top..=bottom.min(used.0) {
            for column in left..=right.min(used.1) {
                see(self.world.at(a.sheet, row, column)?, true);
            }
        }
        Some(u64::from(bottom - top + 1) * u64::from(right - left + 1))
    }
    pub fn value(&self, term: &Term) -> Option<Value> {
        self.world.step()?;
        Some(match term {
            Term::Is(value) => value.clone(),
            // A rule takes the first cell of an area.
            Term::Cell(p) | Term::Area(p, _) => {
                let (row, column) = self.moved(*p)?;
                self.world.at(p.sheet, row, column)?
            }
            Term::Minus(t) => numeric(self.value(t)?.number().map(|x| -x)),
            Term::Share(t) => numeric(self.value(t)?.number().map(|x| x / 100.0)),
            Term::Two(sign, two) => {
                let (a, b) = (self.value(&two.0)?, self.value(&two.1)?);
                if a == Value::Fault || b == Value::Fault {
                    return Some(Value::Fault);
                }
                let sum = |f: fn(f64, f64) -> f64| {
                    numeric(a.number().and_then(|x| b.number().map(|y| f(x, y))))
                };
                match sign {
                    Sign::Join => {
                        let text = a.text() + &b.text();
                        if text.len() > TEXT {
                            return None;
                        }
                        Value::Text(text)
                    }
                    Sign::Plus => sum(|x, y| x + y),
                    Sign::Minus => sum(|x, y| x - y),
                    Sign::Times => sum(|x, y| x * y),
                    Sign::By => sum(|x, y| x / y),
                    Sign::Power => sum(f64::powf),
                    sign => Value::Truth(sign.holds(&a, &b)),
                }
            }
            Term::Call(name, given) => self.call(name, given)?,
        })
    }
    fn call(&self, name: &str, given: &[Term]) -> Option<Value> {
        let one = |n: usize| self.value(&given[n]);
        let truth = |on| Some(Value::Truth(on));
        // A number, or the fault a function given something else shows.
        macro_rules! number {
            ($n:expr) => {
                match one($n)?.number() {
                    Some(x) => x,
                    None => return Some(Value::Fault),
                }
            };
        }
        macro_rules! text {
            ($n:expr) => {
                match one($n)? {
                    Value::Fault => return Some(Value::Fault),
                    value => value.text(),
                }
            };
        }
        match name {
            "TRUE" => truth(true),
            "FALSE" => truth(false),
            "AND" | "OR" => {
                let (mut all, mut any, mut fault) = (true, false, false);
                for term in given {
                    self.each(term, |v, from| match v.truth() {
                        Some(on) => (all, any) = (all && on, any || on),
                        // Words among the cells of an area don't count.
                        None => fault |= !(from && matches!(v, Value::Text(_))),
                    })?;
                }
                if fault {
                    return Some(Value::Fault);
                }
                truth(if name == "AND" { all } else { any })
            }
            "NOT" => Some(one(0)?.truth().map_or(Value::Fault, |on| Value::Truth(!on))),
            "IF" => match one(0)?.truth() {
                None => Some(Value::Fault),
                Some(on) => match given.get(if on { 1 } else { 2 }) {
                    Some(term) => self.value(term),
                    None => truth(on),
                },
            },
            "IFERROR" => match one(0)? {
                Value::Fault => one(1),
                value => Some(value),
            },
            "ISBLANK" => truth(one(0)? == Value::Blank),
            "ISERROR" | "ISERR" | "ISNA" => truth(one(0)? == Value::Fault),
            "ISNUMBER" => truth(matches!(one(0)?, Value::Number(_))),
            "ISTEXT" => truth(matches!(one(0)?, Value::Text(_))),
            "ISEVEN" | "ISODD" => {
                let odd = number!(0).trunc().rem_euclid(2.0) == 1.0;
                truth(odd == (name == "ISODD"))
            }
            "LEN" => Some(Value::Number(text!(0).chars().count() as f64)),
            "TRIM" => {
                let text = text!(0);
                let words: Vec<_> = text.split(' ').filter(|w| !w.is_empty()).collect();
                Some(Value::Text(words.join(" ")))
            }
            "LOWER" => Some(Value::Text(text!(0).to_lowercase())),
            "UPPER" => Some(Value::Text(text!(0).to_uppercase())),
            "LEFT" | "RIGHT" => {
                let text = text!(0);
                let count = if given.len() > 1 { number!(1) } else { 1.0 };
                let count = count.clamp(0.0, TEXT as f64) as usize;
                let skip = text.chars().count().saturating_sub(count);
                Some(Value::Text(if name == "LEFT" {
                    text.chars().take(count).collect()
                } else {
                    text.chars().skip(skip).collect()
                }))
            }
            "MID" => {
                let (text, from, count) = (text!(0), number!(1), number!(2));
                if from < 1.0 || count < 0.0 {
                    return Some(Value::Fault);
                }
                let rest = text.chars().skip(from.min(TEXT as f64) as usize - 1);
                Some(Value::Text(
                    rest.take(count.min(TEXT as f64) as usize).collect(),
                ))
            }
            "SEARCH" | "FIND" => {
                let (mut what, mut text) = (text!(0), text!(1));
                if name == "SEARCH" {
                    (what, text) = (what.to_lowercase(), text.to_lowercase());
                }
                let at = text.find(&what).map(|at| text[..at].chars().count());
                Some(at.map_or(Value::Fault, |n| Value::Number(n as f64 + 1.0)))
            }
            "EXACT" => truth(text!(0) == text!(1)),
            "VALUE" => Some(Value::Number(number!(0))),
            "ROW" | "COLUMN" => {
                let (row, column) = match given.first() {
                    None => self.at,
                    Some(Term::Cell(p) | Term::Area(p, _)) => self.moved(*p)?,
                    Some(_) => return None,
                };
                Some(Value::Number(f64::from(if name == "ROW" {
                    row
                } else {
                    column
                })))
            }
            "MOD" => {
                let (x, by) = (number!(0), number!(1));
                Some(numeric(Some(x - by * (x / by).floor())))
            }
            "ABS" => Some(Value::Number(number!(0).abs())),
            "INT" => Some(Value::Number(number!(0).floor())),
            "ROUND" => {
                let by = 10f64.powi(number!(1).clamp(-300.0, 300.0) as i32);
                Some(numeric(Some((number!(0) * by).round() / by)))
            }
            "SUM" | "MIN" | "MAX" | "AVERAGE" | "MEDIAN" | "COUNT" | "COUNTA" => {
                let (mut all, mut filled, mut fault) = (Vec::new(), 0, false);
                for term in given {
                    self.each(term, |v, from| {
                        filled += usize::from(v != Value::Blank);
                        match v {
                            Value::Number(x) => all.push(x),
                            Value::Fault => fault = true,
                            v if !from => all.extend(v.number()),
                            _ => {}
                        }
                    })?;
                }
                let count = all.len() as f64;
                Some(match name {
                    "COUNT" => Value::Number(count),
                    "COUNTA" => Value::Number(filled as f64),
                    _ if fault => Value::Fault,
                    "SUM" => Value::Number(all.iter().sum()),
                    "MIN" => Value::Number(all.iter().copied().reduce(f64::min).unwrap_or(0.0)),
                    "MAX" => Value::Number(all.iter().copied().reduce(f64::max).unwrap_or(0.0)),
                    "MEDIAN" => {
                        all.sort_by(f64::total_cmp);
                        numeric(share(&all, 0.5))
                    }
                    _ => numeric(Some(all.iter().sum::<f64>() / count)),
                })
            }
            "COUNTBLANK" => {
                let mut filled = 0;
                let places = self.each(&given[0], |v, _| {
                    filled += u64::from(v != Value::Blank && v != Value::Text(String::new()));
                })?;
                Some(Value::Number(places.saturating_sub(filled) as f64))
            }
            "COUNTIF" => {
                let wanted = one(1)?;
                let (mut count, wish) = (0, Wish::of(&wanted));
                self.each(&given[0], |v, _| count += usize::from(wish.fits(&v)))?;
                Some(Value::Number(count as f64))
            }
            "TODAY" => Some(Value::Number(self.world.today()?.floor())),
            "NOW" => Some(Value::Number(self.world.today()?)),
            "DATE" => {
                let [y, m, d] =
                    [number!(0), number!(1), number!(2)].map(|x| x.clamp(-1e5, 1e5).trunc() as i64);
                let year =
                    if (0..1900).contains(&y) { y + 1900 } else { y } + (m - 1).div_euclid(12);
                let days = format::days(year, (m - 1).rem_euclid(12) + 1, 1) + d - 1 + 25_569;
                let days = if self.world.epoch { days - 1_462 } else { days };
                Some(Value::Number(days as f64))
            }
            "DAY" | "MONTH" | "YEAR" | "WEEKDAY" => {
                let mut x = number!(0).floor();
                if self.world.epoch {
                    x += 1_462.0;
                }
                if !(0.0..3e6).contains(&x) {
                    return Some(Value::Fault);
                }
                let day = x as i64;
                if name == "WEEKDAY" {
                    let (from, first) = match given
                        .get(1)
                        .map_or(Some(1.0), |t| self.value(t).and_then(|v| v.number()))
                    {
                        Some(1.0) => (1, 1),
                        Some(2.0) => (2, 1),
                        Some(3.0) => (2, 0),
                        _ => return None,
                    };
                    return Some(Value::Number(((day - from).rem_euclid(7) + first) as f64));
                }
                let (y, m, d) = format::civil(day - 25_569);
                Some(Value::Number(match name {
                    "DAY" => d,
                    "MONTH" => m,
                    _ => y,
                } as f64))
            }
            _ => None,
        }
    }
}

pub fn numeric(x: Option<f64>) -> Value {
    x.filter(|x| x.is_finite())
        .map_or(Value::Fault, Value::Number)
}

/// What COUNTIF looks for: "=x", ">5", or words with `*` and `?`.
pub struct Wish {
    sign: Sign,
    value: Value,
    pattern: Option<Vec<char>>,
}

impl Wish {
    fn of(wanted: &Value) -> Self {
        let Value::Text(text) = wanted else {
            return Self {
                sign: Sign::Same,
                value: wanted.clone(),
                pattern: None,
            };
        };
        let (sign, rest) = Sign::before(text, "<>").unwrap_or((Sign::Same, text));
        let value = match rest.trim().parse::<f64>() {
            Ok(x) if x.is_finite() => Value::Number(x),
            _ => Value::Text(rest.to_owned()),
        };
        let wild = rest.contains(['*', '?']) && matches!(sign, Sign::Same | Sign::Other);
        Self {
            sign,
            value,
            pattern: wild.then(|| rest.to_lowercase().chars().collect()),
        }
    }
    fn fits(&self, value: &Value) -> bool {
        if let Some(pattern) = &self.pattern {
            let words = matches!(value, Value::Text(t) if like(pattern, &t.to_lowercase()));
            return words == (self.sign == Sign::Same);
        }
        let same = matches!(
            (value, &self.value),
            (Value::Number(_), Value::Number(_)) | (Value::Text(_), Value::Text(_))
        ) || value == &self.value;
        if self.sign == Sign::Other {
            return !same || self.sign.holds(value, &self.value);
        }
        same && self.sign.holds(value, &self.value)
    }
}

pub fn like(pattern: &[char], text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t, mut star) = (0, 0, None);
    while t < text.len() {
        if pattern.get(p) == Some(&'*') {
            star = Some((p, t));
            p += 1;
        } else if pattern.get(p).is_some_and(|c| *c == '?' || *c == text[t]) {
            (p, t) = (p + 1, t + 1);
        } else if let Some((from, at)) = star {
            (p, t) = (from + 1, at + 1);
            star = Some((from, at + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}
