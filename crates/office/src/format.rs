//! Fixed-locale display of cached spreadsheet values. Unsupported codes fall back to General.
#[derive(Clone, Debug)]
enum Token {
    Lit(String),
    Digit(char),
    Dot,
    Comma,
    Slash,
    Percent,
    Exp(bool, usize),
    General,
    Text,
    Date(char, usize),
    Elapsed(char),
    Am(bool),
}

thread_local! {
    static CHOSEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// While held on, a workbook reads as a person sees it: Excel's built-in date and time formats
/// and dates written with dots display as such, not as the stored serial numbers, and a header or footer that
/// only numbers the pages ("Page &P") is left out. Only a file the person chose is read so:
/// the same workbook inside a mail, archive or document keeps its embedded reading.
pub(crate) struct Chosen(bool);
impl Chosen {
    pub(crate) fn enter(on: bool) -> Self {
        Self(CHOSEN.replace(on))
    }
}
impl Drop for Chosen {
    fn drop(&mut self) {
        CHOSEN.set(self.0);
    }
}
pub(crate) fn chosen() -> bool {
    CHOSEN.get()
}
fn elapsed_hours() -> &'static str {
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("builtin-elapsed-hours-wrap") {
        return "hh:mm:ss";
    }
    "[h]:mm:ss"
}

/// Excel's built-in display codes. A date shown in the computer's own short format (14)
/// reads as an ISO date, times on a 24-hour clock; East Asian built-in dates stay General.
pub(crate) fn builtin(id: u32) -> &'static str {
    match id {
        14 if chosen() => "yyyy-mm-dd",
        15 if chosen() => "d-mmm-yy",
        16 if chosen() => "d-mmm",
        17 if chosen() => "mmm-yy",
        18 | 20 if chosen() => "hh:mm",
        19 | 21 if chosen() => "hh:mm:ss",
        22 if chosen() => "yyyy-mm-dd hh:mm",
        45 if chosen() => "mm:ss",
        46 if chosen() => elapsed_hours(),
        47 if chosen() => "mm:ss.0",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        37 => "#,##0 ;(#,##0)",
        38 => "#,##0 ;[Red](#,##0)",
        39 => "#,##0.00;(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        48 => "##0.0E+0",
        49 => "@",
        _ => "General",
    }
}

fn rounded(x: f64, decimals: i32) -> f64 {
    let scale = 10f64.powi(decimals);
    if scale.is_finite() && (x * scale).is_finite() && scale != 0.0 {
        (x * scale).round() / scale
    } else {
        x
    }
}
fn trim(mut s: String) -> String {
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}
fn scientific(x: f64, significant: usize, plus: bool, width: usize) -> String {
    let mut exponent = if x == 0.0 {
        0
    } else {
        x.abs().log10().floor() as i32
    };
    let mut mantissa = if x == 0.0 {
        0.0
    } else {
        x / 10f64.powi(exponent)
    };
    // At the subnormal end 10^exponent may underflow. Rust's formatter remains bounded there.
    if !mantissa.is_finite() {
        let raw = format!("{:.*e}", significant.saturating_sub(1), x);
        return raw
            .split_once('e')
            .map(|(m, e)| format!("{}E{:+03}", trim(m.into()), e.parse::<i32>().unwrap_or(0)))
            .unwrap_or(raw);
    }
    mantissa = rounded(mantissa, significant.saturating_sub(1) as i32);
    if mantissa.abs() >= 10.0 {
        mantissa /= 10.0;
        exponent += 1;
    }
    let sign = if exponent < 0 {
        "-"
    } else if plus {
        "+"
    } else {
        ""
    };
    format!(
        "{}E{sign}{:0width$}",
        format_args!("{:.*}", significant.saturating_sub(1), mantissa),
        exponent.unsigned_abs()
    )
}
pub(crate) fn general(x: f64) -> String {
    if !x.is_finite() {
        return String::new();
    }
    if x == 0.0 {
        return "0".into();
    }
    if !(1e-9..1e11).contains(&x.abs()) {
        let s = scientific(x, 6, true, 2);
        return s
            .split_once('E')
            .map(|(m, e)| format!("{}E{e}", trim(m.into())))
            .unwrap_or(s);
    }
    let decimals = 10 - x.abs().log10().floor() as i32;
    trim(format!(
        "{:.*}",
        decimals.max(0) as usize,
        rounded(x, decimals)
    ))
}

// Separate sections without interpreting tokens in sections unused by this value.
pub(crate) fn sections(code: &str) -> Option<Vec<&str>> {
    if code.len() > crate::xlsx::MAX_FORMAT_BYTES {
        return None;
    }
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut bracket = false;
    let mut escaped = false;
    for (i, c) in code.char_indices() {
        if escaped {
            escaped = false;
        } else if !quoted && matches!(c, '\\' | '_' | '*') {
            escaped = true;
        } else if c == '"' && !bracket {
            quoted = !quoted;
        } else if !quoted && c == '[' {
            bracket = true;
        } else if !quoted && c == ']' {
            bracket = false;
        } else if !quoted && !bracket && c == ';' {
            parts.push(&code[start..i]);
            start = i + 1;
        }
    }
    parts.push(&code[start..]);
    (parts.len() <= 4).then_some(parts)
}
fn tokens(code: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let token = match c {
            '"' => {
                i += 1;
                let start = i;
                while i < chars.len() && chars[i] != '"' {
                    i += 1;
                }
                if i == chars.len() {
                    return None;
                }
                Token::Lit(chars[start..i].iter().collect())
            }
            '\\' | '_' | '*' => {
                i += 1;
                let next = *chars.get(i)?;
                Token::Lit(if c == '_' {
                    " ".into()
                } else if c == '*' {
                    String::new()
                } else {
                    next.to_string()
                })
            }
            '[' => {
                i += 1;
                let start = i;
                while i < chars.len() && chars[i] != ']' {
                    i += 1;
                }
                if i == chars.len() {
                    return None;
                }
                let b: String = chars[start..i].iter().collect();
                let lower = b.to_ascii_lowercase();
                if ["h", "m", "s"].contains(&lower.as_str()) {
                    Token::Elapsed(lower.chars().next()?)
                } else if let Some(locale) = b.strip_prefix('$') {
                    Token::Lit(
                        locale
                            .split_once('-')
                            .map(|(s, _)| s)
                            .unwrap_or(locale)
                            .into(),
                    )
                } else if [
                    "black", "blue", "cyan", "green", "magenta", "red", "white", "yellow",
                ]
                .contains(&lower.as_str())
                    || lower
                        .strip_prefix("color")
                        .is_some_and(|s| s.parse::<u8>().is_ok())
                {
                    Token::Lit(String::new())
                } else {
                    return None;
                }
            }
            'G' | 'g'
                if chars[i..]
                    .iter()
                    .take(7)
                    .collect::<String>()
                    .eq_ignore_ascii_case("General") =>
            {
                i += 6;
                Token::General
            }
            'A' | 'a'
                if chars[i..]
                    .iter()
                    .take(5)
                    .collect::<String>()
                    .eq_ignore_ascii_case("AM/PM") =>
            {
                i += 4;
                Token::Am(false)
            }
            'A' | 'a'
                if chars[i..]
                    .iter()
                    .take(3)
                    .collect::<String>()
                    .eq_ignore_ascii_case("A/P") =>
            {
                i += 2;
                Token::Am(true)
            }
            'E' | 'e' => {
                i += 1;
                let sign = *chars.get(i)?;
                if sign != '+' && sign != '-' {
                    return None;
                }
                let mut n = 0;
                while chars.get(i + 1) == Some(&'0') {
                    i += 1;
                    n += 1;
                }
                if n == 0 {
                    return None;
                }
                Token::Exp(sign == '+', n)
            }
            'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' => {
                let lower = c.to_ascii_lowercase();
                let mut n = 1;
                while chars
                    .get(i + 1)
                    .is_some_and(|x| x.to_ascii_lowercase() == lower)
                {
                    i += 1;
                    n += 1;
                }
                if lower == 'y' && n == 3 {
                    return None;
                }
                if n > match lower {
                    'y' | 'd' => 4,
                    'm' => 5,
                    _ => 2,
                } {
                    return None;
                }
                Token::Date(lower, n)
            }
            '0' | '#' | '?' => Token::Digit(c),
            '.' => Token::Dot,
            ',' => Token::Comma,
            '%' => Token::Percent,
            '@' => Token::Text,
            '/' => Token::Slash,
            '$' | '-' | '+' | '(' | ')' | ':' | '!' | '^' | '&' | '\'' | '~' | '{' | '}' | '<'
            | '>' | '=' | ' ' => Token::Lit(c.to_string()),
            _ => return None,
        };
        out.push(token);
        i += 1;
    }
    for (i, t) in out.iter().enumerate() {
        let between_digits = i > 0
            && matches!(out.get(i - 1), Some(Token::Digit(_)))
            && matches!(out.get(i + 1), Some(Token::Digit(_)));
        if matches!(t, Token::Comma) && !between_digits
            || matches!(t, Token::Slash) && between_digits
        {
            return None;
        }
    }
    Some(out)
}

pub(crate) fn limit(code: &str) -> Option<&'static str> {
    if code.len() > crate::xlsx::MAX_FORMAT_BYTES {
        return Some("number format bytes");
    }
    if sections(code).is_some_and(|parts| {
        parts.iter().filter_map(|s| tokens(s)).any(|s| {
            s.iter()
                .map(|t| match t {
                    Token::Digit(_) => 1,
                    Token::Exp(_, width) => *width,
                    _ => 0,
                })
                .sum::<usize>()
                > crate::xlsx::MAX_FORMAT_DIGITS
        })
    }) {
        return Some("number format digits");
    }
    None
}

fn cell_chars(value: &str) -> impl Iterator<Item = char> + '_ {
    let mut cr = false;
    value.chars().filter_map(move |c| {
        let skip = cr && c == '\n';
        cr = c == '\r';
        (!skip).then_some(if matches!(c, '\r' | '\n' | '\t') {
            ' '
        } else {
            c
        })
    })
}
pub(crate) fn text(value: &str, code: &str, max: usize) -> String {
    let Some(parts) = sections(code) else {
        return cell_chars(value).take(max).collect();
    };
    if parts.len() < 4 {
        return cell_chars(value).take(max).collect();
    }
    let mut out = String::new();
    let mut room = max;
    let Some(ts) = tokens(parts[3]) else {
        return cell_chars(value).take(max).collect();
    };
    for t in &ts {
        let s = match t {
            Token::Lit(s) => s.as_str(),
            Token::Text => value,
            _ => continue,
        };
        for c in cell_chars(s).take(room) {
            out.push(c);
            room -= 1;
        }
        if room == 0 {
            break;
        }
    }
    out
}
pub(crate) fn number(x: f64, code: &str, epoch: bool) -> String {
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("xlsx-format-general") {
        return general(x);
    }
    display_number(x, code, epoch, None)
}
/// Which of `count` sections of a form is for `x`: numbers, those below zero, zero.
pub(crate) fn section(x: f64, count: usize) -> usize {
    if x < 0.0 && count > 1 {
        1
    } else if x == 0.0 && count > 2 {
        2
    } else {
        0
    }
}
// An ISO cell owns its General representation; converting it to a serial must not lose it.
fn display_number(x: f64, code: &str, epoch: bool, stored: Option<&str>) -> String {
    let fallback = || stored.map(str::to_owned).unwrap_or_else(|| general(x));
    let Some(parts) = sections(code) else {
        return fallback();
    };
    let i = section(x, parts.len());
    let Some(ts) = tokens(parts[i]) else {
        return fallback();
    };
    if stored.is_some() && matches!(ts.as_slice(), [Token::General]) {
        return fallback();
    }
    let ts = &ts;
    let date = ts
        .iter()
        .any(|t| matches!(t, Token::Date(..) | Token::Elapsed(_) | Token::Am(_)));
    let value = if date { x } else { x.abs() };
    let result = if date {
        date_format(value, ts, epoch)
    } else {
        numeric(value, ts)
    };
    match result {
        Some(s) if x < 0.0 && parts.len() == 1 && !date => format!("-{s}"),
        Some(s) => s,
        None => fallback(),
    }
}
fn numeric(x: f64, ts: &[Token]) -> Option<String> {
    let x = x * 100f64.powi(ts.iter().filter(|t| matches!(t, Token::Percent)).count() as i32);
    if !x.is_finite() {
        return None;
    }
    let dots: Vec<_> = ts
        .iter()
        .enumerate()
        .filter_map(|(i, t)| matches!(t, Token::Dot).then_some(i))
        .collect();
    let exps: Vec<_> = ts
        .iter()
        .enumerate()
        .filter_map(|(i, t)| matches!(t, Token::Exp(..)).then_some(i))
        .collect();
    if dots.len() > 1 || exps.len() > 1 {
        return None;
    }
    let end = exps.first().copied().unwrap_or(ts.len());
    let dot = dots.first().copied();
    if dot.is_some_and(|i| i >= end)
        || ts[end..]
            .iter()
            .any(|t| matches!(t, Token::Digit(_) | Token::Dot | Token::Comma))
    {
        return None;
    }
    let integer: Vec<_> = ts[..dot.unwrap_or(end)]
        .iter()
        .enumerate()
        .filter_map(|(i, t)| matches!(t, Token::Digit(_)).then_some(i))
        .collect();
    let fraction: Vec<_> = dot
        .map(|d| {
            ts[d + 1..end]
                .iter()
                .enumerate()
                .filter_map(|(i, t)| matches!(t, Token::Digit(_)).then_some(d + 1 + i))
                .collect()
        })
        .unwrap_or_default();
    if dot.is_some_and(|d| ts[d + 1..end].iter().any(|t| matches!(t, Token::Comma))) {
        return None;
    }
    let placeholders = !integer.is_empty() || !fraction.is_empty();
    if !exps.is_empty() && !placeholders {
        return None;
    }
    let mut slots = vec![String::new(); ts.len()];
    let mut decimal_shown = false;
    if placeholders {
        let mut value = x;
        let mut exponent = 0i32;
        if !exps.is_empty() && x != 0.0 {
            let order = x.log10().floor() as i32;
            let width = integer.len().max(1) as i32;
            let optional = integer.iter().any(|i| matches!(ts[*i], Token::Digit('#')));
            exponent = if optional {
                order.div_euclid(width) * width
            } else {
                order - width + 1
            };
            value = x / 10f64.powi(exponent);
            if !value.is_finite() {
                return None;
            }
            value = rounded(value, fraction.len() as i32);
            if value >= 10f64.powi(width) {
                value /= 10f64.powi(width);
                exponent += width;
            }
        }
        let value = rounded(value, fraction.len() as i32);
        let fixed = format!("{:.*}", fraction.len(), value);
        let (whole, frac) = fixed.split_once('.').unwrap_or((&fixed, ""));
        let mut whole = whole.to_string();
        let minimum = integer
            .iter()
            .position(|i| matches!(ts[*i], Token::Digit('0' | '?')))
            .map_or(0, |i| integer.len() - i);
        if whole == "0" && minimum == 0 {
            whole.clear();
        }
        let significant = if whole == "0" { 0 } else { whole.len() };
        if whole.len() < minimum {
            whole.insert_str(0, &"0".repeat(minimum - whole.len()));
        }
        let grouping = ts.iter().any(|t| matches!(t, Token::Comma));
        let chars: Vec<_> = whole
            .chars()
            .enumerate()
            .map(|(i, c)| {
                if grouping && i > 0 && (whole.len() - i).is_multiple_of(3) {
                    format!(",{c}")
                } else {
                    c.to_string()
                }
            })
            .collect();
        let mut cursor = chars.len();
        for &i in integer.iter().rev() {
            if cursor > 0 {
                cursor -= 1;
                slots[i] = if matches!(ts[i], Token::Digit('?'))
                    && cursor < whole.len().saturating_sub(significant)
                {
                    " ".into()
                } else {
                    chars[cursor].clone()
                };
            }
        }
        if let Some(&i) = integer.first() {
            slots[i].insert_str(0, &chars[..cursor].concat());
        } else if let Some(d) = dot {
            slots[d].push_str(&whole);
        }
        let required = fraction
            .iter()
            .rposition(|i| matches!(ts[*i], Token::Digit('0')))
            .map_or(0, |i| i + 1);
        let shown = frac.trim_end_matches('0').len().max(required);
        for (n, &i) in fraction.iter().enumerate().take(shown) {
            slots[i] = frac.get(n..n + 1)?.into();
        }
        for &i in fraction.iter().skip(shown) {
            if matches!(ts[i], Token::Digit('?')) {
                slots[i] = " ".into();
            }
        }
        decimal_shown = shown > 0
            || fraction.is_empty()
            || fraction.iter().any(|i| matches!(ts[*i], Token::Digit('?')));
        if let Some(&i) = exps.first()
            && let Token::Exp(plus, width) = ts[i]
        {
            let sign = if exponent < 0 {
                "-"
            } else if plus {
                "+"
            } else {
                ""
            };
            slots[i] = format!("E{sign}{:0width$}", exponent.unsigned_abs());
        }
    }
    let mut out = String::new();
    for (i, t) in ts.iter().enumerate() {
        match t {
            Token::Lit(s) => out.push_str(s),
            Token::Percent => out.push('%'),
            Token::Slash => out.push('/'),
            Token::General => out.push_str(&general(x)),
            Token::Text if !placeholders => out.push_str(&general(x)),
            Token::Dot => {
                out.push_str(&slots[i]);
                if decimal_shown {
                    out.push('.');
                }
            }
            Token::Digit(_) | Token::Exp(..) => out.push_str(&slots[i]),
            Token::Comma | Token::Text => {}
            _ => return None,
        }
    }
    Some(out)
}

// Gregorian days relative to 1970-01-01, and its inverse (400-year eras).
pub(crate) fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yo = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    era * 146097 + yo * 365 + yo / 4 - yo / 100 + (153 * mp + 2) / 5 + d - 1 - 719468
}
pub(crate) fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yo = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yo + era * 400;
    let doy = doe - (365 * yo + yo / 4 - yo / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}
pub(crate) fn iso(value: &str, code: &str, epoch: bool) -> String {
    if code.eq_ignore_ascii_case("General") || sections(code).is_none() {
        return value.into();
    }
    let parse = || -> Option<f64> {
        let date = value.get(..10)?;
        let mut p = date.split('-');
        let y: i64 = p.next()?.parse().ok()?;
        let m: i64 = p.next()?.parse().ok()?;
        let d: i64 = p.next()?.parse().ok()?;
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(1..=9999).contains(&y) {
            return None;
        }
        let day = days(y, m, d);
        let mut serial = (day
            - days(
                if epoch { 1904 } else { 1899 },
                if epoch { 1 } else { 12 },
                if epoch { 1 } else { 31 },
            )) as f64;
        if !epoch && day >= days(1900, 3, 1) {
            serial += 1.0;
        }
        if let Some(time) = value.get(11..) {
            let mut t = time.trim_end_matches('Z').split(':');
            let h: f64 = t.next()?.parse().ok()?;
            let m: f64 = t.next()?.parse().ok()?;
            let s: f64 = t.next()?.parse().ok()?;
            if !(0.0..24.0).contains(&h) || !(0.0..60.0).contains(&m) || !(0.0..60.0).contains(&s) {
                return None;
            }
            serial += (h * 3600.0 + m * 60.0 + s) / 86400.0;
        }
        Some(serial)
    };
    parse()
        .map(|n| display_number(n, code, epoch, Some(value)))
        .unwrap_or_else(|| value.into())
}
fn date_format(x: f64, ts: &[Token], epoch: bool) -> Option<String> {
    if !(0.0..2958466.0).contains(&x) {
        return None;
    }
    let minute = |i: usize| {
        if !matches!(ts[i], Token::Date('m', 1 | 2)) {
            return false;
        }
        let prev = ts[..i].iter().rev().find(|t| !matches!(t, Token::Lit(_)));
        let next = ts[i + 1..].iter().find(|t| !matches!(t, Token::Lit(_)));
        matches!(prev, Some(Token::Date('h', _) | Token::Elapsed('h')))
            || matches!(next, Some(Token::Date('s', _) | Token::Elapsed('s')))
    };
    let mut precision = 0usize;
    for (i, t) in ts.iter().enumerate() {
        if matches!(t, Token::Date('s', _) | Token::Elapsed('s'))
            && matches!(ts.get(i + 1), Some(Token::Dot))
        {
            let count = ts[i + 2..]
                .iter()
                .take_while(|t| matches!(t, Token::Digit('0')))
                .count();
            if count == 0 || count > 3 {
                return None;
            }
            precision = count;
        }
    }
    let has_s = ts
        .iter()
        .any(|t| matches!(t, Token::Date('s', _) | Token::Elapsed('s')));
    let has_m = ts.iter().enumerate().any(|(i, t)| {
        matches!(t, Token::Date('m', _)) && minute(i) || matches!(t, Token::Elapsed('m'))
    });
    let has_h = ts
        .iter()
        .any(|t| matches!(t, Token::Date('h', _) | Token::Elapsed('h')));
    let scale = 10i64.pow(precision as u32);
    let unit = if has_s {
        1.0 / scale as f64
    } else if has_m {
        60.0
    } else if has_h {
        3600.0
    } else {
        86400.0
    };
    let total = if has_s || has_m || has_h {
        (x * 86400.0 / unit).round() * unit
    } else {
        x.floor() * 86400.0
    };
    let ticks = (total * scale as f64).round() as i64;
    let seconds = ticks / scale;
    let day = seconds / 86400;
    let hour = (seconds / 3600) % 24;
    let min = (seconds / 60) % 60;
    let sec = seconds % 60;
    let (y, m, d) = if epoch {
        civil(days(1904, 1, 1) + day)
    } else if day == 60 {
        (1900, 2, 29)
    } else if day == 0 {
        (1900, 1, 0)
    } else {
        civil(days(1899, 12, 31) + day - i64::from(day > 60))
    };
    let weekday = if epoch {
        (days(1904, 1, 1) + day + 4).rem_euclid(7)
    } else {
        (days(1899, 12, 31) + day - i64::from(day > 60) + 4).rem_euclid(7)
    } as usize;
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let weekdays = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let am = ts.iter().any(|t| matches!(t, Token::Am(_)));
    let mut out = String::new();
    let mut i = 0;
    while i < ts.len() {
        match &ts[i] {
            Token::Lit(s) => out.push_str(s),
            Token::Slash => out.push('/'),
            Token::Date('y', n) => out.push_str(&if *n == 2 {
                format!("{:02}", y % 100)
            } else {
                format!("{y:04}")
            }),
            Token::Date('m', n) if !minute(i) => {
                let name = months.get(m.saturating_sub(1) as usize)?;
                out.push_str(&match n {
                    1 => m.to_string(),
                    2 => format!("{m:02}"),
                    3 => name.get(..3)?.into(),
                    4 => (*name).into(),
                    _ => name.get(..1)?.into(),
                });
            }
            Token::Date('d', n) => out.push_str(&match n {
                1 => d.to_string(),
                2 => format!("{d:02}"),
                3 => weekdays[weekday].get(..3)?.into(),
                _ => weekdays[weekday].into(),
            }),
            Token::Date(c, n) => {
                let v = match c {
                    'h' => {
                        if am {
                            if hour % 12 == 0 { 12 } else { hour % 12 }
                        } else {
                            hour
                        }
                    }
                    'm' => min,
                    's' => sec,
                    _ => return None,
                };
                out.push_str(&if *n == 2 {
                    format!("{v:02}")
                } else {
                    v.to_string()
                });
            }
            Token::Elapsed(c) => out.push_str(&match c {
                'h' => (seconds / 3600).to_string(),
                'm' => (seconds / 60).to_string(),
                's' => seconds.to_string(),
                _ => return None,
            }),
            Token::Am(short) => out.push_str(if hour < 12 {
                if *short { "A" } else { "AM" }
            } else if *short {
                "P"
            } else {
                "PM"
            }),
            Token::Dot
                if i > 0 && matches!(ts[i - 1], Token::Date('s', _) | Token::Elapsed('s')) =>
            {
                out.push('.');
                out.push_str(&format!("{:0precision$}", ticks.rem_euclid(scale)));
                i += precision;
            }
            // 14.03.2024, as dates are written in German, Polish and a dozen other languages.
            Token::Dot if chosen() && !crate::hidden::plant("sheet-dotted-dates-unread") => {
                out.push('.');
            }
            _ => return None,
        }
        i += 1;
    }
    Some(out)
}

#[cfg(test)]
#[path = "format_cases.rs"]
mod table;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn built_in_dates_read_as_dates_only_while_chosen() {
        let shown = |id: u32, x: f64, epoch: bool| number(x, builtin(id), epoch);
        assert_eq!(shown(14, 43191.0, false), "43191");
        let _dates = Chosen::enter(true);
        for (id, x, epoch, expected) in [
            (14, 43191.0, false, "2018-04-01"),
            (14, 43191.9, false, "2018-04-01"),
            (14, 0.0, false, "1900-01-00"),
            (14, 60.0, false, "1900-02-29"),
            (14, 61.0, false, "1900-03-01"),
            (14, 0.0, true, "1904-01-01"),
            (14, 41729.0, true, "2018-04-01"),
            (14, -1.0, false, "-1"),
            (14, 2958466.0, false, "2958466"),
            (15, 43191.0, false, "1-Apr-18"),
            (16, 43191.0, false, "1-Apr"),
            (17, 43191.0, false, "Apr-18"),
            (18, 0.75, false, "18:00"),
            (19, 0.75 + 1.0 / 86400.0, false, "18:00:01"),
            (22, 43191.75, false, "2018-04-01 18:00"),
            (22, 43_191.999_999, false, "2018-04-02 00:00"),
            (45, 0.03125, false, "45:00"),
            (46, 1.5, false, "36:00:00"),
            (47, 1.0 / 86400.0 / 10.0, false, "00:00.1"),
            // A plain number and East Asian built-in dates stay as they were.
            (0, 43191.0, false, "43191"),
            (27, 43191.0, false, "43191"),
            (31, 43191.0, false, "43191"),
            (57, 43191.0, false, "43191"),
        ] {
            assert_eq!(shown(id, x, epoch), expected, "{id} {x} {epoch}");
        }
        {
            let _inside = Chosen::enter(false);
            assert_eq!(shown(14, 43191.0, false), "43191", "an embedded workbook");
        }
        assert_eq!(
            shown(14, 43191.0, false),
            "2018-04-01",
            "the guard restores"
        );
    }
    #[test]
    fn dates_written_with_dots_read_as_dates_only_while_chosen() {
        for (code, x, expected) in [
            ("DD.MM.YYYY", 45349.0, "27.02.2024"),
            ("dd.mm.yy;@", 45349.0, "27.02.24"),
            ("d. mmmm yyyy", 45349.0, "27. February 2024"),
            ("dd.mm.yyyy hh:mm", 45349.5, "27.02.2024 12:00"),
            ("[$-407]d.m.yyyy", 45349.0, "27.2.2024"),
        ] {
            assert_eq!(
                number(x, code, false),
                "45349".to_owned() + if x > 45349.0 { ".5" } else { "" }
            );
            let _dates = Chosen::enter(true);
            assert_eq!(number(x, code, false), expected, "{code}");
        }
        let _dates = Chosen::enter(true);
        assert_eq!(
            number(45349.25, "0.00", false),
            "45349.25",
            "a number keeps its point"
        );
        assert_eq!(number(0.5 / 86400.0, "mm:ss.0", false), "00:00.5");
    }
    #[test]
    fn contract_f_literal_table() {
        let _dates = Chosen::enter(true);
        for &(id, value, code, expected, epoch, kind) in super::table::CASES {
            let actual_code = if id.starts_with("builtin-") {
                builtin(code.parse().unwrap())
            } else {
                code
            };
            let got = match kind {
                "s" => text(value, actual_code, usize::MAX),
                "d" => iso(value, actual_code, epoch),
                _ => number(value.parse().unwrap(), actual_code, epoch),
            };
            assert_eq!(got, expected, "{id}: {value} {code}");
        }
        for (value, code, expected) in [
            (12.5, "0E+00.0", "12.5"),
            (12.5, "0.0E+00E+00", "12.5"),
            (4.0, "0.", "4."),
            (0.125, ".00", ".13"),
            (123.0, "000-000", "000-123"),
            (36526.0, "yyy", "36526"),
            (12.0, "0E+00000000000", "1E+00000000001"),
        ] {
            assert_eq!(number(value, code, false), expected, "{code}");
        }
    }
}
