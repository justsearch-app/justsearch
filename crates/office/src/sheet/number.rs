//! What a number looks like in its cell, where that is more than its text: a colour the format
//! names, and a sign that stands at the left edge of the cell.
use super::look::Color;
use crate::format;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Shown {
    pub text: String,
    pub before: String,
    pub color: Option<Color>,
    pub general: bool,
}

/// Stands for "fill the cell from here", which no file can write itself: such letters are taken
/// out of its codes first.
const GAP: char = '\u{e000}';

/// The codes Excel has by number and that the search leaves as plain numbers.
fn builtin(id: u32) -> &'static str {
    match id {
        5 => "#,##0 \"€\";-#,##0 \"€\"",
        6 => "#,##0 \"€\";[Red]-#,##0 \"€\"",
        7 => "#,##0.00 \"€\";-#,##0.00 \"€\"",
        8 => "#,##0.00 \"€\";[Red]-#,##0.00 \"€\"",
        41 => "_-* #,##0_-;-* #,##0_-;_-* \"-\"_-;_-@_-",
        42 => "_-* #,##0 \"€\"_-;-* #,##0 \"€\"_-;_-* \"-\" \"€\"_-;_-@_-",
        43 => "_-* #,##0.00_-;-* #,##0.00_-;_-* \"-\"??_-;_-@_-",
        44 => "_-* #,##0.00 \"€\"_-;-* #,##0.00 \"€\"_-;_-* \"-\"?? \"€\"_-;_-@_-",
        id => format::builtin(id),
    }
}
/// The code of a format a file names by number only.
pub(super) fn code(id: u32) -> &'static str {
    builtin(id)
}

const NAMED: [(&str, Color); 8] = [
    ("black", 0x000000),
    ("blue", 0x0000ff),
    ("cyan", 0x00ffff),
    ("green", 0x00ff00),
    ("magenta", 0xff00ff),
    ("red", 0xff0000),
    ("white", 0xffffff),
    ("yellow", 0xffff00),
];

/// One section of a code in the form `format` reads, its colour, and by how many thousands the
/// number is divided.
fn plain(section: &str) -> (String, Option<Color>, i32) {
    let mut out = String::with_capacity(section.len());
    let (mut color, mut thousands) = (None, 0);
    let mut chars = section.chars().filter(|c| *c != GAP).peekable();
    let (mut quoted, mut commas) = (false, 0);
    while let Some(c) = chars.next() {
        if quoted {
            quoted = c != '"';
            out.push(c);
            continue;
        }
        if c == ',' && out.ends_with(['0', '#', '?']) || c == ',' && commas > 0 {
            commas += 1;
            continue;
        }
        if commas > 0 {
            // Between two digits it groups them; after the last one it divides by a thousand.
            if matches!(c, '0' | '#' | '?') {
                out.push(',');
            } else {
                thousands += commas;
            }
            commas = 0;
        }
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            '\\' | '_' => {
                out.push(c);
                out.extend(chars.next());
            }
            '*' => {
                chars.next();
                out.push('"');
                out.push(GAP);
                out.push('"');
            }
            '[' => {
                let inner: String = chars.by_ref().take_while(|c| *c != ']').collect();
                let lower = inner.to_ascii_lowercase();
                if let Some((_, c)) = NAMED.iter().find(|(name, _)| *name == lower) {
                    color = Some(*c);
                } else if let Some(n) = lower.strip_prefix("color") {
                    let n = n.trim().parse::<usize>().ok();
                    color = n.and_then(|n| super::look::INDEXED.get(n + 7)).copied();
                } else {
                    out.push('[');
                    out.push_str(&inner);
                    out.push(']');
                }
            }
            c if c.is_ascii() => out.push(c),
            c => {
                out.push('\\');
                out.push(c);
            }
        }
    }
    (out, color, thousands + commas)
}

/// The section of `code` that is used for `x`.
fn section(code: &str, x: f64) -> (&str, bool) {
    let Some(parts) = format::sections(code) else {
        return ("General", false);
    };
    let i = format::section(x, parts.len());
    // A negative number in the only section keeps its sign.
    (
        parts.get(i).copied().unwrap_or("General"),
        i == 0 && x < 0.0,
    )
}

pub(super) fn shown(x: f64, code: &str, epoch: bool) -> Shown {
    if code.is_empty() || code.eq_ignore_ascii_case("general") {
        return Shown {
            text: format::general(x),
            general: true,
            ..Shown::default()
        };
    }
    let (own, signed) = section(code, x);
    if own.trim().is_empty() {
        // ";;;" shows nothing at all.
        return Shown::default();
    }
    let (own, color, thousands) = plain(own);
    let general = own.eq_ignore_ascii_case("general");
    let x = x / 1000f64.powi(thousands);
    let text = format::number(if signed { x } else { x.abs() }, &own, epoch);
    let (before, text) = match text.split_once(GAP) {
        Some((before, text)) => (before.to_owned(), text.replace(GAP, "")),
        None => (String::new(), text),
    };
    Shown {
        text,
        before,
        color,
        general,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(x: f64, code: &str) -> (String, String) {
        let _shown = format::Chosen::enter(true);
        let s = shown(x, code, false);
        (s.before, s.text)
    }

    #[test]
    fn a_sum_of_money_stands_at_the_right_and_its_sign_at_the_left() {
        let code = "_-£* #,##0.00_-;-£* #,##0.00_-;_-£* \"-\"??_-;_-@_-";
        assert_eq!(said(1234.5, code), (" £".into(), "1,234.50 ".into()));
        assert_eq!(said(-3.0, code), ("-£".into(), "3.00 ".into()));
        assert_eq!(said(0.0, code), (" £".into(), "-   ".into()));
        assert_eq!(said(2.0, "#,##0.00\\ €"), (String::new(), "2.00 €".into()));
        assert_eq!(said(2.0, "0.0€"), (String::new(), "2.0€".into()));
    }

    #[test]
    fn a_format_can_colour_a_number_shorten_it_and_leave_it_out() {
        let red = shown(-5.0, "0;[Red]-0", false);
        assert_eq!((red.text.as_str(), red.color), ("-5", Some(0xff0000)));
        assert_eq!(shown(5.0, "0;[Red]-0", false).color, None);
        assert_eq!(said(1_234_567.0, "#,##0,"), (String::new(), "1,235".into()));
        assert_eq!(
            said(1_234_567.0, "0.0,,\"M\""),
            (String::new(), "1.2M".into())
        );
        assert_eq!(said(5.0, ";;;"), Default::default());
        assert_eq!(said(-5.0, "0"), (String::new(), "-5".into()));
        assert!(shown(1.0 / 3.0, "General", false).general);
    }

    #[test]
    fn no_code_ends_the_reader() {
        for code in [
            "*",
            "\\",
            "_",
            "[",
            "\"",
            "[Color99]",
            "[color]",
            ",",
            ",,,",
            "0,,,,;;;;;",
            "*\u{e000}",
            "\u{e000}0",
            "[Red",
            "0;\"",
        ] {
            for x in [0.0, -1.5, 1e300, f64::MIN_POSITIVE] {
                let _ = shown(x, code, false);
            }
        }
    }
}
