//! A day named with its year is a fact a file holds or not, however either
//! side wrote it. Only dates whose day and month cannot be swapped count:
//! a month name, a year first, dots (always day first), or a slash or dash
//! where one side is above twelve or both are the same. Better no lift than a
//! wrong one.

use jsr_engine::plant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Date {
    year: u16,
    month: u8,
    day: u8,
}

// Month names and their usual shortenings and grammatical forms, in the
// languages the program reads most (en, de, fr, es, it, nl, pt, hr).
const MONTHS: [&[&str]; 12] = [
    &[
        "january",
        "jan",
        "januar",
        "jänner",
        "janvier",
        "janv",
        "enero",
        "ene",
        "gennaio",
        "gen",
        "januari",
        "janeiro",
        "siječanj",
        "siječnja",
        "sij",
    ],
    &[
        "february",
        "feb",
        "februar",
        "feber",
        "février",
        "févr",
        "fevrier",
        "febrero",
        "febbraio",
        "februari",
        "fevereiro",
        "fev",
        "veljača",
        "veljače",
        "velj",
    ],
    &[
        "march", "mar", "märz", "mär", "mrz", "maerz", "mars", "marzo", "maart", "mrt", "março",
        "marco", "ožujak", "ožujka", "ožu",
    ],
    &[
        "april", "apr", "avril", "avr", "abril", "abr", "aprile", "travanj", "travnja", "tra",
    ],
    &[
        "may", "mai", "mayo", "maggio", "mei", "maio", "svibanj", "svibnja", "svi",
    ],
    &[
        "june", "jun", "juni", "juin", "junio", "giugno", "junho", "lipanj", "lipnja", "lip",
    ],
    &[
        "july", "jul", "juli", "juillet", "juil", "julio", "luglio", "lug", "julho", "srpanj",
        "srpnja", "srp",
    ],
    &[
        "august", "aug", "août", "aout", "agosto", "ago", "augustus", "kolovoz", "kolovoza", "kol",
    ],
    &[
        "september",
        "sep",
        "sept",
        "septembre",
        "septiembre",
        "settembre",
        "set",
        "setembro",
        "rujan",
        "rujna",
        "ruj",
    ],
    &[
        "october",
        "oct",
        "oktober",
        "okt",
        "octobre",
        "octubre",
        "ottobre",
        "ott",
        "outubro",
        "out",
        "listopad",
        "listopada",
        "lis",
    ],
    &[
        "november",
        "nov",
        "novembre",
        "noviembre",
        "novembro",
        "studeni",
        "studenoga",
        "studenog",
        "stu",
    ],
    &[
        "december",
        "dec",
        "dezember",
        "dez",
        "décembre",
        "decembre",
        "déc",
        "diciembre",
        "dic",
        "dicembre",
        "dezembro",
        "prosinac",
        "prosinca",
        "pro",
    ],
];

// English names take ordinal days: "3rd March 2026", "the 21st of March".
const ENGLISH: &[&str] = &[
    "january",
    "jan",
    "february",
    "feb",
    "march",
    "mar",
    "april",
    "apr",
    "may",
    "june",
    "jun",
    "july",
    "jul",
    "august",
    "aug",
    "september",
    "sep",
    "sept",
    "october",
    "oct",
    "november",
    "nov",
    "december",
    "dec",
];

// Day endings: 3rd, 21st, 1er.
fn ordinal(word: &str) -> bool {
    matches!(
        word.to_lowercase().as_str(),
        "st" | "nd" | "rd" | "th" | "er"
    )
}

// Spanish and Portuguese write "3 de marzo de 2026".
const WITH_DE: &[&str] = &[
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
    "janeiro",
    "fevereiro",
    "março",
    "marco",
    "maio",
    "junho",
    "julho",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

/// Whether a word names a month, in any language read here.
pub(crate) fn names_month(word: &str) -> bool {
    month(word).is_some()
}

// Short forms that are also everyday words; they name a month only with a
// day and a four-digit year on either side, which every reading requires.
pub(super) fn month(word: &str) -> Option<u8> {
    let word = word.to_lowercase();
    let word = word.trim_end_matches('.');
    MONTHS
        .iter()
        .position(|names| names.contains(&word))
        .map(|at| at as u8 + 1)
}

impl Date {
    /// Year, month and day, to compare dates.
    pub(super) fn key(&self) -> (u16, u8, u8) {
        (self.year, self.month, self.day)
    }

    fn new(year: u32, month: u32, day: u32) -> Option<Self> {
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if year.is_multiple_of(4)
                && (!year.is_multiple_of(100) || year.is_multiple_of(400)) =>
            {
                29
            }
            2 => 28,
            _ => return None,
        };
        ((1000..=2999).contains(&year) && (1..=days).contains(&day)).then_some(Self {
            year: year as u16,
            month: month as u8,
            day: day as u8,
        })
    }

    /// Digits every form of this day with its year contains.
    pub(super) fn needle(&self) -> String {
        format!("{:02}", self.year % 100)
    }

    /// The ways a file may write this day, as the words the index holds.
    pub(super) fn spellings(&self) -> Vec<Vec<String>> {
        let year = self.year.to_string();
        let short = format!("{:02}", self.year % 100);
        let days = [self.day.to_string(), format!("{:02}", self.day)];
        let months = [self.month.to_string(), format!("{:02}", self.month)];
        let mut all = Vec::new();
        let mut add = |spelling: Vec<String>| {
            if !all.contains(&spelling) {
                all.push(spelling);
            }
        };
        // Day and month are padded alike in practice: 3.3.26 or 03.03.2026.
        for (day, month) in days.iter().zip(&months) {
            add(vec![day.clone(), month.clone(), year.clone()]);
            add(vec![day.clone(), month.clone(), short.clone()]);
            add(vec![year.clone(), month.clone(), day.clone()]);
            add(vec![month.clone(), day.clone(), year.clone()]);
        }
        // Phone photos and scanners: IMG_20260303_1412.jpg.
        add(vec![format!("{year}{:02}{:02}", self.month, self.day)]);
        // Exports and logs: 2026-03-03T14:00:00 holds "03t14" as one word.
        for hour in 0..24 {
            add(vec![
                year.clone(),
                months[1].clone(),
                format!("{}t{hour:02}", days[1]),
            ]);
        }
        let ordinal = format!(
            "{}{}",
            self.day,
            match self.day {
                1 | 21 | 31 => "st",
                2 | 22 => "nd",
                3 | 23 => "rd",
                _ => "th",
            }
        );
        for name in MONTHS[usize::from(self.month) - 1] {
            let name = (*name).to_owned();
            if ENGLISH.contains(&name.as_str()) {
                add(vec![ordinal.clone(), name.clone(), year.clone()]);
                add(vec![name.clone(), ordinal.clone(), year.clone()]);
                add(vec![
                    ordinal.clone(),
                    "of".into(),
                    name.clone(),
                    year.clone(),
                ]);
            }
            if self.day == 1 {
                add(vec!["1er".into(), name.clone(), year.clone()]);
            }
            // Bank statements: 03-MAR-26.
            if name.chars().count() <= 4 {
                for day in &days {
                    add(vec![day.clone(), name.clone(), short.clone()]);
                }
            }
            for day in &days {
                add(vec![day.clone(), name.clone(), year.clone()]);
            }
            add(vec![name.clone(), days[0].clone(), year.clone()]);
            if WITH_DE.contains(&name.as_str()) {
                add(vec![
                    days[0].clone(),
                    "de".into(),
                    name,
                    "de".into(),
                    year.clone(),
                ]);
            }
        }
        all
    }
}

fn year(digits: &str) -> Option<u32> {
    let value: u32 = digits.parse().ok()?;
    match digits.len() {
        4 => Some(value),
        2 if value < 70 => Some(2000 + value),
        2 => Some(1900 + value),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
enum Piece<'a> {
    Number(&'a str),
    Word(&'a str),
    Mark(char),
}

fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if c.is_ascii_digit() {
            let mut end = start + 1;
            while let Some(&(at, d)) = chars.peek() {
                if !d.is_ascii_digit() {
                    break;
                }
                end = at + 1;
                chars.next();
            }
            out.push(Piece::Number(&text[start..end]));
        } else if c.is_alphabetic() {
            let mut end = start + c.len_utf8();
            while let Some(&(at, d)) = chars.peek() {
                if !d.is_alphabetic() {
                    break;
                }
                end = at + d.len_utf8();
                chars.next();
            }
            out.push(Piece::Word(&text[start..end]));
        } else if !c.is_whitespace() {
            out.push(Piece::Mark(c));
        } else {
            out.push(Piece::Mark(' '));
        }
    }
    out.dedup_by(|a, b| *a == Piece::Mark(' ') && *b == Piece::Mark(' '));
    out
}

/// Every unambiguous day with its year written in the text.
pub(super) fn dates(text: &str) -> Vec<Date> {
    let p = pieces(text);
    let mut found = Vec::new();
    let mut push = |date: Option<Date>| {
        if let Some(date) = date
            && !found.contains(&date)
        {
            found.push(date);
        }
    };
    let number = |i: usize| match p.get(i) {
        Some(Piece::Number(n)) => Some(*n),
        _ => None,
    };
    let mark = |i: usize| match p.get(i) {
        Some(Piece::Mark(c)) => Some(*c),
        _ => None,
    };
    // A number glued to a letter or to another number part ("v1.2.2024",
    // "192.168.1.1") is not a date.
    let free_before = |i: usize| {
        i == 0
            || match &p[i - 1] {
                Piece::Mark('.' | '-' | '/' | ',') => {
                    i < 2 || !matches!(p[i - 2], Piece::Number(_) | Piece::Word(_))
                }
                Piece::Mark(_) => true,
                _ => false,
            }
    };
    let free_after = |i: usize| match p.get(i) {
        None => true,
        Some(Piece::Mark('.' | '-' | '/' | ',' | ':')) => {
            !matches!(p.get(i + 1), Some(Piece::Number(_) | Piece::Word(_)))
        }
        Some(Piece::Mark(_)) => true,
        _ => false,
    };
    for i in 0..p.len() {
        let Some(first) = number(i) else { continue };
        if !free_before(i) {
            continue;
        }
        // Numbers joined by one kind of mark, optionally followed by a space.
        let joined = |at: usize| -> Option<(char, usize)> {
            let sep = mark(at)?;
            if !matches!(sep, '.' | '-' | '/') {
                return None;
            }
            let next = if mark(at + 1) == Some(' ') {
                at + 2
            } else {
                at + 1
            };
            number(next).map(|_| (sep, next))
        };
        if let Some((sep, second_at)) = joined(i + 1)
            && let Some((sep2, third_at)) = joined(second_at + 1)
            && sep == sep2
        {
            let second = number(second_at).unwrap_or_default();
            let third = number(third_at).unwrap_or_default();
            // A time may follow a year-first day directly: 2026-03-03T14:00.
            let timed = first.len() == 4
                && matches!(p.get(third_at + 1), Some(Piece::Word("T" | "t")))
                && number(third_at + 2).is_some();
            if !timed && !free_after(third_at + 1) {
                continue;
            }
            let n = |s: &str| s.parse::<u32>().ok();
            if first.len() == 4 {
                // Year first: 2026-03-03, 2026.03.03, 2026/03/03.
                if let (Some(m), Some(d)) = (n(second), n(third))
                    && second.len() <= 2
                    && third.len() <= 2
                {
                    push(Date::new(n(first).unwrap_or(0), m, d));
                }
                continue;
            }
            if first.len() > 2 || second.len() > 2 {
                continue;
            }
            let (Some(a), Some(b), Some(y)) = (n(first), n(second), year(third)) else {
                continue;
            };
            match sep {
                // Dots after a day are written day first.
                '.' => push(Date::new(y, b, a)),
                _ if a == b || b > 12 => push(Date::new(y, a, b).or(Date::new(y, b, a))),
                _ if a > 12 => push(Date::new(y, b, a)),
                _ => {}
            }
            continue;
        }
        // A month name next to the day, then the year: "3 March 2026",
        // "3. März 2026", "3 de marzo de 2026", "March 3, 2026".
        if first.len() <= 2 {
            let mut at = i + 1;
            if matches!(p.get(at), Some(Piece::Word(w)) if ordinal(w)) {
                at += 1;
            }
            // Bank statements: 03-Mar-2026, 03-MAR-26. The named month
            // leaves no doubt, so a two-digit year counts here.
            if mark(at) == Some('-') {
                if let Some(Piece::Word(name)) = p.get(at + 1)
                    && let Some(m) = month(name)
                    && mark(at + 2) == Some('-')
                    && let Some(y) = number(at + 3)
                    && free_after(at + 4)
                    && let (Some(y), Ok(d)) = (year(y), first.parse())
                {
                    push(Date::new(y, u32::from(m), d));
                }
                continue;
            }
            if mark(at) == Some('.') {
                at += 1;
            }
            if mark(at) == Some(' ') {
                at += 1;
            }
            if matches!(p.get(at), Some(Piece::Word(w))
                if w.eq_ignore_ascii_case("de") || w.eq_ignore_ascii_case("of"))
            {
                at += 2;
            }
            if let Some(Piece::Word(name)) = p.get(at)
                && let Some(m) = month(name)
            {
                let mut at = at + 1;
                if mark(at) == Some('.') {
                    at += 1;
                }
                if mark(at) == Some(',') {
                    at += 1;
                }
                if mark(at) == Some(' ') {
                    at += 1;
                }
                if matches!(p.get(at), Some(Piece::Word(w)) if w.eq_ignore_ascii_case("de")) {
                    at += 2;
                }
                if let Some(y) = number(at)
                    && y.len() == 4
                    && free_after(at + 1)
                    && let Ok(d) = first.parse()
                {
                    push(Date::new(y.parse().unwrap_or(0), u32::from(m), d));
                }
            }
        }
    }
    // "March 3, 2026"
    for i in 0..p.len() {
        let Some(Piece::Word(name)) = p.get(i) else {
            continue;
        };
        let Some(m) = month(name) else { continue };
        if i > 0 && !matches!(p[i - 1], Piece::Mark(_)) {
            continue;
        }
        let mut at = i + 1;
        if mark(at) == Some('.') {
            at += 1;
        }
        if mark(at) != Some(' ') {
            continue;
        }
        at += 1;
        let Some(day) = number(at).filter(|d| d.len() <= 2) else {
            continue;
        };
        at += 1;
        if matches!(p.get(at), Some(Piece::Word(w)) if ordinal(w)) {
            at += 1;
        }
        if mark(at) == Some(',') {
            at += 1;
        }
        if mark(at) == Some(' ') {
            at += 1;
        }
        if let Some(y) = number(at)
            && y.len() == 4
            && free_after(at + 1)
        {
            push(Date::new(
                y.parse().unwrap_or(0),
                u32::from(m),
                day.parse().unwrap_or(0),
            ));
        }
    }
    found
}

/// Days written as eight digits, year first, as phones and scanners name
/// files (IMG_20260303_1412.jpg). Only names: in a text such a number is
/// more often an amount or an id.
fn compact(name: &str) -> Vec<Date> {
    let p = pieces(name);
    p.iter()
        .enumerate()
        .filter_map(|(i, piece)| {
            let Piece::Number(digits) = piece else {
                return None;
            };
            let free = |at: Option<&Piece>| !matches!(at, Some(Piece::Number(_)));
            if digits.len() != 8 || !free(i.checked_sub(1).and_then(|at| p.get(at))) {
                return None;
            }
            let n = |range: std::ops::Range<usize>| digits[range].parse::<u32>().ok();
            let year = n(0..4).filter(|y| (1970..=2099).contains(y))?;
            Date::new(year, n(4..6)?, n(6..8)?)
        })
        .collect()
}

/// Each day a line of text names, as year, month and day, and each month named with its year
/// alone, with day 0.
pub(crate) fn days_in(line: &str) -> Vec<(u16, u8, u8)> {
    let days = dates(line).into_iter().map(|d| (d.year, d.month, d.day));
    let months = months(line, false).into_iter().map(|m| m.key());
    days.chain(months).collect()
}

/// The two days a line can mean where day and month are both twelve at most and stand between
/// slashes or dashes, as in 6/9/2014: 9 June or 6 September. Month first is the first of them.
pub(crate) fn days_either(line: &str) -> Vec<[(u16, u8, u8); 2]> {
    let p = pieces(line);
    let number = |i: usize| match p.get(i) {
        Some(Piece::Number(n)) => Some(*n),
        _ => None,
    };
    let part = |i: usize| -> Option<u32> {
        let n = number(i).filter(|n| n.len() <= 2)?;
        n.parse().ok().filter(|n| (1..=12).contains(n))
    };
    // As for every date: no part of a longer number, such as a version or an address.
    let glued = |i: Option<usize>| {
        let mark = |at: usize| matches!(p.get(at), Some(Piece::Mark('.' | '-' | '/' | ',')));
        i.is_some_and(|i| number(i).is_some() || mark(i) && number(i.wrapping_sub(1)).is_some())
    };
    let mut found = Vec::new();
    for i in 0..p.len() {
        let sep = match (p.get(i + 1), p.get(i + 3)) {
            (Some(Piece::Mark(a @ ('/' | '-'))), Some(Piece::Mark(b))) if a == b => *a,
            _ => continue,
        };
        let more =
            matches!(p.get(i + 5), Some(Piece::Mark(c)) if *c == sep) && number(i + 6).is_some();
        let (Some(a), Some(b), Some(y)) = (part(i), part(i + 2), number(i + 4).and_then(year))
        else {
            continue;
        };
        if a == b || more || glued(i.checked_sub(1)) {
            continue;
        }
        let day = |month, day| Date::new(y, month, day).map(|d| (d.year, d.month, d.day));
        if let (Some(first), Some(second)) = (day(a, b), day(b, a)) {
            found.push([first, second]);
        }
    }
    found
}

/// The same of a file's name, where phones and scanners write a day as eight digits.
pub(crate) fn days_in_name(name: &str) -> Vec<(u16, u8, u8)> {
    let compact = compact(name).into_iter().map(|d| (d.year, d.month, d.day));
    compact.chain(days_in(name)).collect()
}

/// Days named without a year ("Tuesday, 3 June", "am 3. Juni"), as month and day.
pub(crate) fn days_without_year(line: &str) -> Vec<(u8, u8)> {
    let p = pieces(line);
    let day = |i: usize| match p.get(i) {
        Some(Piece::Number(n)) if n.len() <= 2 => {
            n.parse::<u8>().ok().filter(|d| (1..=31).contains(d))
        }
        _ => None,
    };
    let year = |i: usize| matches!(p.get(i), Some(Piece::Number(n)) if n.len() == 4);
    // Past an ordinal ending, a dot, a comma and a space.
    let past = |mut at: usize| {
        if matches!(p.get(at), Some(Piece::Word(w)) if ordinal(w)) {
            at += 1;
        }
        while matches!(p.get(at), Some(Piece::Mark('.' | ',' | ' '))) {
            at += 1;
        }
        at
    };
    let mut found = Vec::new();
    for (i, piece) in p.iter().enumerate() {
        let Piece::Word(name) = piece else { continue };
        let Some(m) = month(name).filter(|_| name.chars().count() >= 3) else {
            continue;
        };
        let mut back = i;
        while back > 0 && matches!(p[back - 1], Piece::Mark('.' | ' ')) {
            back -= 1;
        }
        if back > 0 && matches!(&p[back - 1], Piece::Word(w) if ordinal(w)) {
            back -= 1;
        }
        let before = back.checked_sub(1).and_then(day);
        let after = past(i + 1);
        let found_day = match before {
            Some(d) if !year(after) => Some(d),
            Some(_) => None,
            None => day(after).filter(|_| !year(past(after + 1))),
        };
        if let Some(d) = found_day {
            found.push((m, d));
        }
    }
    found
}

/// Whether a file holds every asked day, in its text or its name.
pub(super) fn holds(name: &str, text: Option<&str>, asked: &[Date]) -> bool {
    if asked.is_empty() {
        return true;
    }
    let stem = super::amounts::stem(name);
    let mut held = dates(stem);
    held.extend(compact(stem));
    if let Some(text) = text {
        held.extend(dates(text));
    }
    asked.iter().all(|a| held.contains(a))
}

/// A month named with its year: "March 2024", "März 2024", "03/2024",
/// "2024-03". A bare month name, or one beside a day, is not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Month {
    year: u16,
    month: u8,
}

// Short English names that are no everyday word may stand with a two-digit
// year in a question: "payslip mar 24".
const SHORT: &[&str] = &[
    "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
];

impl Month {
    /// Year and month, and day 0, to compare with dates.
    pub(super) fn key(&self) -> (u16, u8, u8) {
        (self.year, self.month, 0)
    }

    fn new(year: u32, month: u32) -> Option<Self> {
        ((1970..=2099).contains(&year) && (1..=12).contains(&month)).then_some(Self {
            year: year as u16,
            month: month as u8,
        })
    }

    /// The year, which every form of this month a file holds contains.
    pub(super) fn needle(&self) -> String {
        self.year.to_string()
    }

    /// A first look at a name: the year with the month's number right
    /// beside it, or with a name of the month anywhere.
    pub(super) fn near(&self, name: &[u8]) -> bool {
        let year = self.needle();
        let year = year.as_bytes();
        let month = [b'0' + self.month / 10, b'0' + self.month % 10];
        let at: Vec<usize> = (0..name.len().saturating_sub(3))
            .filter(|&i| name[i] == year[0] && name[i..i + 4] == *year)
            .collect();
        if at.is_empty() {
            return false;
        }
        let beside = |from: usize, to: usize| {
            let digits: Vec<u8> = name[from.min(name.len())..to.min(name.len())]
                .iter()
                .copied()
                .filter(u8::is_ascii_digit)
                .collect();
            digits.starts_with(&month)
                || digits.ends_with(&month)
                || (self.month < 10 && (digits == [month[1]]))
        };
        at.iter()
            .any(|&i| beside(i + 4, i + 7) || beside(i.saturating_sub(3), i))
            || {
                let lower = String::from_utf8_lossy(name).to_lowercase();
                MONTHS[usize::from(self.month) - 1]
                    .iter()
                    .any(|m| m.chars().count() >= 3 && lower.contains(m))
            }
    }
}

/// Every month with its year named in the text. `question` also admits a
/// short English name with a two-digit year.
pub(super) fn months(text: &str, question: bool) -> Vec<Month> {
    let p = pieces(text);
    let mut found = Vec::new();
    let mut push = |month: Option<Month>| {
        if let Some(month) = month
            && !found.contains(&month)
        {
            found.push(month);
        }
    };
    let number = |i: usize| match p.get(i) {
        Some(Piece::Number(n)) => Some(*n),
        _ => None,
    };
    let mark = |i: usize| match p.get(i) {
        Some(Piece::Mark(c)) => Some(*c),
        _ => None,
    };
    // Nothing joined before or after: no day, version or longer number.
    let free_before = |i: usize| {
        i == 0
            || match &p[i - 1] {
                Piece::Mark('.' | '-' | '/' | ',' | ':') => {
                    i < 2 || !matches!(p[i - 2], Piece::Number(_) | Piece::Word(_))
                }
                Piece::Mark(_) => true,
                _ => false,
            }
    };
    let free_after = |i: usize| match p.get(i) {
        None => true,
        Some(Piece::Mark('.' | '-' | '/' | ',' | ':')) => {
            !matches!(p.get(i + 1), Some(Piece::Number(_) | Piece::Word(_)))
        }
        Some(Piece::Mark(_)) => true,
        _ => false,
    };
    for i in 0..p.len() {
        match p[i] {
            // 03/2024, 3/2024, 03.2024, 03-2024, 2024-03, 2024/03
            Piece::Number(first) => {
                let Some(sep @ ('.' | '-' | '/')) = mark(i + 1) else {
                    continue;
                };
                let Some(second) = number(i + 2) else {
                    continue;
                };
                if !free_before(i) || !free_after(i + 3) {
                    continue;
                }
                let n = |s: &str| s.parse::<u32>().ok();
                if first.len() <= 2 && second.len() == 4 {
                    push(n(first).zip(n(second)).and_then(|(m, y)| Month::new(y, m)));
                } else if first.len() == 4 && second.len() == 2 && sep != '.' {
                    push(n(first).zip(n(second)).and_then(|(y, m)| Month::new(y, m)));
                }
            }
            // March 2024, März 2024, Mar. 2024, mar 24
            Piece::Word(name) => {
                let Some(m) = month(name) else { continue };
                // Not the month of a day: "3 March 2024", "3rd March 2024".
                let mut back = i;
                while back > 0 && matches!(p[back - 1], Piece::Mark(' ' | '.')) {
                    back -= 1;
                }
                if back > 0
                    && matches!(&p[back - 1], Piece::Number(_) | Piece::Word(_))
                    && (matches!(p[back - 1], Piece::Number(_))
                        || matches!(&p[back - 1], Piece::Word(w) if ordinal(w)
                            || w.eq_ignore_ascii_case("de") || w.eq_ignore_ascii_case("of")))
                {
                    continue;
                }
                if i > 0 && !matches!(p[i - 1], Piece::Mark(_)) {
                    continue;
                }
                let mut at = i + 1;
                if mark(at) == Some('.') {
                    at += 1;
                }
                if mark(at) == Some(',') {
                    at += 1;
                }
                if mark(at) == Some(' ') {
                    at += 1;
                }
                let Some(y) = number(at) else { continue };
                if !free_after(at + 1) {
                    continue;
                }
                let lower = name.to_lowercase();
                let year = match y.len() {
                    4 => y.parse().ok(),
                    2 if question && SHORT.contains(&lower.trim_end_matches('.')) => {
                        y.parse::<u32>().ok().map(|y| 2000 + y)
                    }
                    _ => None,
                };
                push(year.and_then(|y| Month::new(y, u32::from(m))));
            }
            Piece::Mark(_) => {}
        }
    }
    found
}

/// How a file holds every asked month: 2 when its name or text names each,
/// 1 when it holds at least a day in each, 0 otherwise.
/// `path` is the file's path below its root: a folder such as
/// ".../2024/03/", ".../2024-03/" or ".../2024/März/" names the month too.
pub(super) fn month_level(path: &str, text: Option<&str>, asked: &[Month]) -> u8 {
    if asked.is_empty() {
        return 2;
    }
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = super::amounts::stem(name);
    let mut named = months(stem, false);
    named.extend(folder_months(folder));
    let mut days = dates(stem);
    days.extend(compact(stem));
    // A file names a month only beside its four-digit year: read just
    // around each place the year is written, not the whole text.
    if let Some(text) = text {
        for window in around_years(text, asked) {
            named.extend(months(window, false));
            days.extend(dates(window));
        }
    }
    if asked.iter().all(|a| named.contains(a)) {
        return 2;
    }
    let held = |a: &Month| days.iter().any(|d| d.year == a.year && d.month == a.month);
    u8::from(asked.iter().all(held))
}

/// Months the folders of a path name: one folder ("2024-03", "März 2024",
/// "2024/03 März" is two) or a year folder with a month folder in it.
fn folder_months(folder: &str) -> Vec<Month> {
    if plant("discovery-month-folders-ignored") {
        return Vec::new();
    }
    let parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    let mut found = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        found.extend(months(part, false));
        let Some(next) = parts.get(i + 1) else {
            continue;
        };
        if part.len() != 4 || !part.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        found.extend(months(&format!("{part}/{next}"), false));
        // 2024/März, 2024/03 März
        if let Some(Piece::Word(name)) = pieces(next)
            .into_iter()
            .find(|piece| !matches!(piece, Piece::Number(_) | Piece::Mark(_)))
            && let Some(m) = month(name)
        {
            found.extend(part.parse().ok().and_then(|y| Month::new(y, u32::from(m))));
        }
    }
    found
}

/// Stretches of text around each asked year, wide enough for any form of a
/// month or day written with it, merged where they meet.
fn around_years<'t>(text: &'t str, asked: &[Month]) -> Vec<&'t str> {
    const REACH: usize = 48;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for month in asked {
        let year = month.year.to_string();
        for (at, _) in text.match_indices(&year) {
            let mut start = at.saturating_sub(REACH);
            while !text.is_char_boundary(start) {
                start -= 1;
            }
            let mut end = (at + year.len() + REACH).min(text.len());
            while !text.is_char_boundary(end) {
                end += 1;
            }
            spans.push((start, end));
        }
    }
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in spans {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged.into_iter().map(|(a, b)| &text[a..b]).collect()
}

/// The times a question names for a mail's day: each month with its year as `months` reads
/// it, a German or English month name alone ("Elternbrief Mai", "invoice june"), and a year
/// alone. Each with the question's words naming it, as written (lower case).
pub(super) fn mail_times(question: &str) -> Vec<jsr_engine::AskedTime> {
    let p = pieces(question);
    let mut out: Vec<jsr_engine::AskedTime> = Vec::new();
    let with_year = months(question, true);
    for m in &with_year {
        let year = m.year.to_string();
        let words = p
            .iter()
            .filter_map(|piece| match piece {
                Piece::Word(w) if month(w) == Some(m.month) => Some(w.to_lowercase()),
                Piece::Number(n) if *n == year || (n.len() == 2 && year.ends_with(n)) => {
                    Some((*n).to_owned())
                }
                _ => None,
            })
            .collect();
        out.push(jsr_engine::AskedTime {
            words,
            year: Some(m.year),
            month: Some(m.month),
            days: None,
        });
    }
    for piece in &p {
        match piece {
            Piece::Word(w) => {
                let lower = w.to_lowercase();
                let Some(m) = crate::when::month(&lower) else {
                    continue;
                };
                if with_year.iter().any(|y| u32::from(y.month) == m) {
                    continue;
                }
                out.push(jsr_engine::AskedTime {
                    words: vec![lower],
                    year: None,
                    month: Some(m as u8),
                    days: None,
                });
            }
            Piece::Number(n) if n.len() == 4 => {
                let Some(y) = n.parse::<u16>().ok().filter(|y| (1970..=2099).contains(y)) else {
                    continue;
                };
                if with_year.iter().any(|m| m.year == y) {
                    continue;
                }
                out.push(jsr_engine::AskedTime {
                    words: vec![(*n).to_owned()],
                    year: Some(y),
                    month: None,
                    days: None,
                });
            }
            _ => {}
        }
    }
    // "mail von gestern", "letzte Woche": the days a phrase names, on today's clock.
    if !plant("mail-times-skip-phrases") {
        let clock = crate::when::now();
        let offset = jsr_sys::local_offset(clock.div_euclid(1_000_000_000) as i64).unwrap_or(0);
        if let Some(window) = crate::when::asked(question, clock, offset)
            && !out
                .iter()
                .any(|time| time.words.iter().any(|w| window.words.contains(w)))
        {
            let day = |at: i128| {
                let (y, m, d) = crate::when::civil(at.div_euclid(crate::when::DAY) as i64);
                u32::try_from(y).unwrap_or(0) * 10_000 + m * 100 + d
            };
            out.push(jsr_engine::AskedTime {
                words: window.words.clone(),
                year: None,
                month: None,
                days: Some((day(window.from), day(window.to))),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: u32, month: u32, day: u32) -> Date {
        Date::new(year, month, day).unwrap_or(Date {
            year: 0,
            month: 0,
            day: 0,
        })
    }

    #[test]
    fn a_question_names_the_times_a_mail_day_holds() {
        let times = |q: &str| -> Vec<(Vec<String>, Option<u16>, Option<u8>)> {
            mail_times(q)
                .into_iter()
                .map(|t| (t.words, t.year, t.month))
                .collect()
        };
        let words = |w: &[&str]| w.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            times("Elternbrief September 2024"),
            [(words(&["september", "2024"]), Some(2024), Some(9))]
        );
        assert_eq!(
            times("invoice Mar 23"),
            [(words(&["mar", "23"]), Some(2023), Some(3))]
        );
        // German or English month names alone, a year alone.
        assert_eq!(times("Elternbrief Mai"), [(words(&["mai"]), None, Some(5))]);
        assert_eq!(times("invoice june"), [(words(&["june"]), None, Some(6))]);
        assert_eq!(
            times("Nebenkosten 2021"),
            [(words(&["2021"]), Some(2021), None)]
        );
        // Short forms that are everyday words, and other numbers, name no time alone.
        assert!(times("set out pro 12 300 12345").is_empty());
    }

    #[test]
    fn the_same_day_however_written() {
        for text in [
            "3 March 2026",
            "on 3 march 2026,",
            "March 3, 2026",
            "Mar. 3 2026",
            "3. März 2026",
            "den 03. März 2026",
            "3 mars 2026",
            "3 de marzo de 2026",
            "3. ožujka 2026.",
            "3.3.26",
            "03.03.2026",
            "03. 03. 2026.",
            "2026-03-03",
            "2026/03/03",
            "03/03/2026",
            "3-3-2026",
            "Datum: 03.03.2026, 14:00",
            "3rd March 2026",
            "March 3rd, 2026",
            "on the 3rd of March 2026",
            "03-Mar-2026",
            "03-MAR-26",
            "2026-03-03T14:00:00",
            "at 2026-03-03t09:15Z",
        ] {
            assert_eq!(dates(text), [day(2026, 3, 3)], "{text}");
        }
        assert_eq!(dates("14/03/2026"), [day(2026, 3, 14)]);
        assert_eq!(dates("03/14/2026"), [day(2026, 3, 14)]);
        assert_eq!(dates("14.3.2026"), [day(2026, 3, 14)]);
        assert_eq!(dates("14-03-2026"), [day(2026, 3, 14)]);
        assert_eq!(dates("on 3 may 2026 we"), [day(2026, 5, 3)]);
        assert_eq!(dates("the 21st of March 2026"), [day(2026, 3, 21)]);
        assert_eq!(dates("1er mars 2026"), [day(2026, 3, 1)]);
        assert!(holds("Scan_2026-03-03.pdf", None, &[day(2026, 3, 3)]));
        assert!(holds(
            "2026-03-03 Rechnung.pdf",
            Some("Danke"),
            &[day(2026, 3, 3)]
        ));
        assert!(holds("IMG_20260303_1412.jpg", None, &[day(2026, 3, 3)]));
        assert!(!holds("Kunde 20260303.txt", None, &[day(2026, 3, 4)]));
        // Eight digits are a day only in a name, and only as a real day.
        assert!(!holds("x.txt", Some("Order 20260303"), &[day(2026, 3, 3)]));
        assert!(!holds("ID_20261403.jpg", None, &[day(2026, 3, 14)]));
        assert!(!holds("Invoice 120260303.pdf", None, &[day(2026, 3, 3)]));
    }

    #[test]
    fn a_month_with_its_year_however_written_but_never_a_bare_month() {
        let march = Month::new(2024, 3);
        for text in [
            "energy bill march 2024",
            "März 2024",
            "Mar. 2024",
            "Statement period 3/2024",
            "03/2024",
            "03.2024",
            "Severn Energy 2024-03",
            "2024/03",
        ] {
            assert_eq!(months(text, false).first().copied(), march, "{text}");
        }
        assert_eq!(months("payslip mar 24", true).first().copied(), march);
        for text in [
            "payslip mar 24",
            "may 24",
            "march",
            "may",
            "3 March 2024",
            "3rd March 2024",
            "2024-03-03",
            "15.03.2024",
            "Council Tax 2024-25",
            "Invoice 2023-111",
            "v1.2024",
            "march 24",
        ] {
            assert_eq!(months(text, false), [], "{text}");
        }
        assert_eq!(months("may 24", true), []);
        let asked = [march.unwrap_or(Month { year: 0, month: 0 })];
        assert_eq!(month_level("Severn Energy 2024-03.pdf", None, &asked), 2);
        assert_eq!(
            month_level("x.txt", Some("Statement period 3/2024"), &asked),
            2
        );
        assert_eq!(month_level("x.txt", Some("Paid on 15.03.2024"), &asked), 1);
        assert_eq!(month_level("IMG_20240315_1200.jpg", None, &asked), 1);
        assert_eq!(month_level("x.txt", Some("Paid on 15.04.2024"), &asked), 0);
        assert_eq!(month_level("x.txt", Some("anything"), &[]), 2);
        // The first look at names lets through every name that holds it.
        for name in [
            "Severn Energy 2024-03.pdf",
            "Kontoauszug 03-2024.pdf",
            "Abschlag 3-2024.pdf",
            "IMG_20240315_1200.jpg",
            "Vodafone bill March 2024.pdf",
            "Stand März 2024.docx",
        ] {
            assert!(asked[0].near(name.as_bytes()), "{name}");
        }
        assert!(!asked[0].near(b"Kontoauszug 2024-12.pdf"));
        assert!(!asked[0].near(b"Invoice 2023-03.pdf"));
    }

    #[test]
    fn what_could_be_another_day_or_no_day_is_left_alone() {
        for text in [
            "03/04/2026",
            "4/3/26",
            "3 March",
            "March 2026",
            "v1.2.2024",
            "192.168.1.1",
            "1.2.3",
            "31.02.2026",
            "2026-13-01",
            "3.3.2026.5",
            "03-04-2026",
            "3rd of 2026",
            "2026-03-03Tag",
            "03-Mar-2026-5",
            "47.00 EUR",
            "1.249,50",
        ] {
            assert_eq!(dates(text), [], "{text}");
        }
        assert_eq!(
            Date::new(2026, 3, 3).map(|d| d.spellings().len() > 10),
            Some(true)
        );
    }
}
