//! The day a file is about: when a letter was written, a mail was sent, a meeting was held.
//! Read from the file itself, because its change time is often only the day it was copied.
use crate::discovery::{days_either, days_in, days_in_name, days_without_year, names_month};
use jsr_engine::plant;

/// Year, month and day; day 0 where only the month is known.
pub type Day = (u16, u8, u8);

/// So many lines from the start are looked at.
const LINES: usize = 90;
/// A date this much weaker than the best one raises no doubt.
const CLEAR: i32 = 24;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnDay {
    pub day: Option<Day>,
    /// Nothing else in the file speaks for another day.
    pub sure: bool,
    /// Other days that could be meant, best first.
    pub others: Vec<Day>,
    /// The line of the file that says it. Empty where only its name or its own fields do.
    pub line: String,
    /// The two days the head of a mail can mean, which `line` says then.
    pub either: Option<[Day; 2]>,
}

/// Words beside the day something was written, sent, held or delivered.
const OWN: &[&str] = &[
    "date",
    "dated",
    "datum",
    "sent",
    "gesendet",
    "written",
    "meeting",
    "minutes",
    "besprechung",
    "protokoll",
    "termin",
    "delivered",
    "delivery",
    "lieferdatum",
    "lieferung",
    "geliefert",
    "visit",
    "besuch",
    "begehung",
    "abnahme",
    "signed",
    "unterzeichnet",
    "call",
    "telefonat",
    "anruf",
    "issued",
    "ausgestellt",
    "held",
    "vom",
    "stand",
];
/// Words of a stamp: the day a letter came, which says less than the day it was written.
const CAME: &[&str] = &["received", "eingang", "eingegangen", "erhalten"];
/// Words beside a day that is not the file's own.
const OTHER: &[&str] = &[
    "due",
    "payable",
    "fällig",
    "zahlbar",
    "valid",
    "until",
    "gültig",
    "bis",
    "expires",
    "expiry",
    "printed",
    "druck",
    "gedruckt",
    "ausdruck",
    "deadline",
    "frist",
    "latest",
    "spätestens",
    "born",
    "geboren",
    "geb",
    "since",
    "seit",
    "founded",
    "gegründet",
    "revision",
    "template",
    "vorlage",
    "planned",
    "geplant",
    "starts",
    "beginn",
    "ends",
    "ende",
    "expected",
    "voraussichtlich",
    "next",
    "nächste",
    "nächster",
    "wrote",
    "schrieb",
    "period",
    "zeitraum",
    "by",
    "print",
    "druckdatum",
    "fälligkeitsdatum",
    "zahlungsdatum",
];

fn words(line: &str) -> impl Iterator<Item = String> + '_ {
    line.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

fn said(line: &str) -> i32 {
    let mut score = 0;
    for word in words(line) {
        if OTHER.contains(&word.as_str())
            || is_birth(&word) && !plant("gather-day-of-birth-as-the-papers")
        {
            score = score.min(0) - 60;
        } else if score == 0
            && (OWN.contains(&word.as_str()) || word.ends_with("datum") || word.ends_with("date"))
        {
            score = 45;
        } else if score == 0 && CAME.contains(&word.as_str()) {
            score = 8;
        }
    }
    score.max(-70)
}

fn is_birth(word: &str) -> bool {
    ["born", "dob", "geboren", "geb"].contains(&word)
        || word.starts_with("birth")
        || word.starts_with("geburt")
}

/// Small words inside the name of a place: "Frankfurt am Main", "Burton upon Trent". "In" is none:
/// "Concert in Hannover" is no place.
const INSIDE: &[&str] = &[
    "a", "am", "an", "auf", "bei", "da", "de", "del", "der", "des", "di", "do", "du", "la", "le",
    "les", "ob", "of", "on", "sur", "the", "under", "upon", "vor",
];

/// "Marienhafen, 6 February 2026": how a letter says where and when it was written. After the comma
/// stands the day and nothing else: "Anna Lee, birthday 12 January 2015" is about her.
fn place_and_day(line: &str) -> bool {
    // As a form asks for both: "Ort, Datum: Hannover, 14.03.2025".
    let asked = line.split_once(':').filter(|(label, _)| {
        let label: Vec<_> = words(label).collect();
        let label: Vec<_> = label.iter().map(String::as_str).collect();
        matches!(
            label[..],
            ["ort", "datum"]
                | ["ort", "und", "datum"]
                | ["place", "date"]
                | ["place", "and", "date"]
        )
    });
    let line = asked.map_or(line, |(_, rest)| rest.trim());
    let Some((place, day)) = line.split_once(',') else {
        return false;
    };
    let place = place.trim();
    let begun = |word: &str| {
        let word = word.trim_start_matches(|c: char| !c.is_alphabetic());
        // "Bad Homburg v.d.H."
        word.starts_with(char::is_uppercase) || word.contains('.')
    };
    line.chars().count() <= 48
        && (1..=4).contains(&place.split_whitespace().count())
        && place.starts_with(char::is_uppercase)
        && place.split_whitespace().last().is_some_and(begun)
        && (place.split_whitespace()).all(|word| begun(word) || INSIDE.contains(&word))
        && !place.contains(|c: char| c.is_ascii_digit() || c == ':')
        && words(place).all(|word| !is_birth(&word) && !OTHER.contains(&word.as_str()))
        && days_in(place).is_empty()
        && (only_a_day(day) || plant("gather-day-with-words-after-the-place"))
        && !days_in(day).is_empty()
}

/// The two days the head of the first mail in it can mean: "Sent: 6/9/2014" is 9 June or
/// 6 September. Which one it is nothing else in a file settles: other days are due days, days of
/// birth, days of the mails it answers. So the day found elsewhere stays, and is not sure.
fn sent_either(lines: &[&str]) -> Option<([Day; 2], usize)> {
    let begins = |line: &str, labels: &[&str]| {
        let label = line.split_once(':').map_or("", |(label, _)| label);
        labels.iter().any(|l| l.eq_ignore_ascii_case(label.trim()))
    };
    let at = lines
        .iter()
        .position(|line| begins(line, &["sent", "gesendet", "date", "datum"]))?;
    let near = &lines[at.saturating_sub(6)..lines.len().min(at + 7)];
    let head = ["from", "von", "subject", "betreff"];
    let days = days_either(lines[at]);
    let [days] = days[..] else { return None };
    (days_in(lines[at]).is_empty() && near.iter().any(|line| begins(line, &head)))
        .then_some((days, at))
}

/// Six digits of their own in a name, as in "250306 Protokoll": year, month, day.
fn short_day(stem: &str) -> Option<Day> {
    let mut parts = stem.split(|c: char| !c.is_alphanumeric());
    let six = parts.find(|p| p.len() == 6 && p.bytes().all(|b| b.is_ascii_digit()))?;
    let two = |at: usize| six[at..at + 2].parse::<u8>().unwrap_or(0);
    let (year, month, day) = (two(0), two(2), two(4));
    ((10..=40).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day)).then_some((
        2000 + u16::from(year),
        month,
        day,
    ))
}

/// Labels of the day a paper itself was written, sent or made out, with nothing but the day after them.
const ITSELF: &[&str] = &[
    "date",
    "dated",
    "sent",
    "issued",
    "issued on",
    "invoice date",
    "date of invoice",
    "date of issue",
    "letter date",
    "meeting date",
    "date of meeting",
    "datum",
    "gesendet",
    "rechnungsdatum",
    "ausgestellt am",
    "erstellt am",
];
/// What else stands in a day and its hour.
const AROUND: &[&str] = &[
    "mon", "tue", "tues", "wed", "thu", "thur", "thurs", "fri", "sat", "sun", "mo", "di", "mi",
    "do", "fr", "sa", "so", "st", "nd", "rd", "th", "the", "of", "den", "le", "at", "um", "am",
    "pm", "uhr",
];
fn only_a_day(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
        && words(text).all(|word| {
            names_month(&word)
                || crate::when::weekday(&word).is_some()
                || AROUND.contains(&word.as_str())
        })
}
/// Whether this line names its day as the paper's own and says nothing else: "Date: 3 March 2020". A
/// day without such a word before it can be that of a birth, a payment or the letter it answers, and
/// what stands above it is no sure sign either: it is not said then.
fn says_itself(line: &str) -> bool {
    let lower = line.to_lowercase();
    ITSELF.iter().any(|label| {
        let rest = lower.strip_prefix(label);
        rest.is_some_and(|rest| !rest.starts_with(char::is_alphanumeric) && only_a_day(rest))
    })
}

/// A day a paper says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// Two where the head of a mail reads two ways.
    pub days: Vec<Day>,
    /// The line that says it. Empty where only its name does.
    pub line: String,
    /// Its name says it, too.
    pub named: bool,
}

/// So many lines from the start can be the head of a letter.
const HEAD: usize = 20;
/// Years between the day at the head of a letter and the day its file was last saved. "Lee, 12.01.1975"
/// is written like "Hannover, 14.03.2025" and is a day of birth.
const LONG_AGO: i128 = 15;
const YEAR: i128 = 31_556_952_000_000_000;

/// Whether this line is the head of a letter, with the place and the day it was written.
fn heads(lines: &[&str], at: usize, day: Day, changed: i128) -> bool {
    let before = at.checked_sub(1).map_or("", |i| lines[i]);
    let born = words(before).any(|word| is_birth(&word));
    let saved = 1970 + changed / YEAR;
    let old = changed > 0 && saved - i128::from(day.0) > LONG_AGO;
    at < HEAD && place_and_day(lines[at]) && !born && (!old || plant("dated-by-a-birthday"))
}

/// The day a document says of itself: the one rule for every list, whether it shows the day or is
/// sorted by it. None where the day is not sure, or where neither its name nor a line that is about
/// that day alone says it. `list`: a table or a web page, of which the head of a letter says nothing.
pub fn dated(name: &str, text: &str, list: bool, changed: i128) -> Option<Said> {
    let found = own_day(name, text, None, changed);
    if let Some(days) = found.either {
        return Some(Said {
            days: days.to_vec(),
            line: found.line,
            named: false,
        });
    }
    let day = found
        .day
        .filter(|_| found.sure || plant("dated-by-a-guess"))?;
    let lines = lines(text);
    let holds = |line: &str| {
        days_in(line).contains(&day) || days_without_year(line).contains(&(day.1, day.2))
    };
    let line = (0..lines.len()).find(|&at| {
        holds(lines[at])
            && (says_itself(lines[at])
                || !list && heads(&lines, at, day, changed)
                || plant("dated-by-any-line"))
    });
    let named = in_name(name, day);
    (line.is_some() || named).then(|| Said {
        days: vec![day],
        line: line.map_or_else(String::new, |at| lines[at].to_owned()),
        named,
    })
}

/// Whether the name of a file says this day.
pub fn in_name(name: &str, day: Day) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let mut named = days_in_name(stem).into_iter().chain(short_day(stem));
    named.any(|said| said == day) && !plant("dated-as-its-name")
}

/// The text without its lines that hold hidden words: those never speak for a file.
pub fn visible(text: &str, hidden: &[jsr_engine::Hidden]) -> String {
    if hidden.is_empty() || plant("desktop-day-from-hidden-text") {
        return text.to_owned();
    }
    let mut start = 0;
    text.split_inclusive('\n')
        .filter(|line| {
            let span = start..start + line.len();
            start = span.end;
            jsr_engine::unseen(text, span, hidden).is_none()
        })
        .collect()
}

/// The lines that are looked at.
fn lines(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim);
    lines.filter(|line| !line.is_empty()).take(LINES).collect()
}

/// `text`: what is stored of the file. `mail`: the day its sender wrote, where it is a mail.
/// `changed`: when it was last saved, in nanoseconds since 1970.
pub(super) fn own_day(name: &str, text: &str, mail: Option<Day>, changed: i128) -> OwnDay {
    if let Some(day) = mail {
        return OwnDay {
            day: Some(day),
            sure: true,
            others: Vec::new(),
            line: String::new(),
            either: None,
        };
    }
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let named: Vec<Day> = days_in_name(stem);
    let mut found: Vec<(Day, i32)> = Vec::new();
    let mut add = |day: Day, score: i32| {
        // The same day said again is a little surer, not a new one.
        match found.iter_mut().find(|(d, _)| *d == day) {
            Some((_, best)) => *best = (*best).max(score) + 4,
            None => found.push((day, score)),
        }
    };
    let lines = lines(text);
    // A day without its year gets the one the file names first, else the one in its name.
    let year = lines
        .iter()
        .flat_map(|line| days_in(line))
        .chain(named.iter().copied())
        .map(|day| day.0)
        .next()
        .or_else(|| lines.iter().chain([&stem]).find_map(|line| a_year(line)));
    for (at, line) in lines.iter().enumerate() {
        let near = 60 - (at as i32 * 2).min(60);
        let before = at.checked_sub(1).map_or("", |i| lines[i]);
        // A label may stand alone above its day.
        let label = match said(line) {
            0 if days_in(before).is_empty() && before.chars().count() <= 40 => said(before) / 2,
            own => own,
        };
        // Alone on its line a day is the head of a letter more often than a part of a sentence.
        let alone = if place_and_day(line) && label == 0 {
            45
        } else if line.chars().count() <= 40 {
            12
        } else {
            0
        };
        for day in days_in(line) {
            let month = if day.2 == 0 { -34 } else { 0 };
            add(day, near + label + alone + month);
        }
        if let Some(year) = year {
            for (month, day) in days_without_year(line) {
                add((year, month, day), near + label + alone - 6);
            }
        }
    }
    for day in &named {
        // The name was given by a person or a scanner: it decides between days in the text, and
        // counts alone where the text has none.
        match found.iter_mut().find(|(d, _)| d == day) {
            Some((_, score)) => *score += 40,
            None => found.push((*day, if day.2 == 0 { 26 } else { 48 })),
        }
    }
    if let Some(day) = short_day(stem).filter(|day| !named.contains(day)) {
        match found.iter_mut().find(|(d, _)| *d == day) {
            Some((_, score)) => *score += 30,
            None => found.push((day, 24)),
        }
    }
    // Nobody dates a paper years after it was last saved: that is a misread digit, or an end
    // agreed on. It counts only where nothing else is found, and is not sure then.
    let last = u16::try_from(1970 + changed / YEAR + 2).unwrap_or(u16::MAX);
    if changed > 0 && !plant("gather-day-long-after-the-file") {
        for (_, score) in found.iter_mut().filter(|(day, _)| day.0 > last) {
            *score -= 200;
        }
    }
    let either = sent_either(&lines).filter(|_| !plant("gather-day-either-way-unsaid"));
    // A whole day of a month says more than the month.
    let days: Vec<Day> = found.iter().map(|(day, _)| *day).collect();
    found.retain(|(d, _)| d.2 != 0 || !days.iter().any(|o| o.2 != 0 && (o.0, o.1) == (d.0, d.1)));
    found.sort_by_key(|(day, score)| (-score, *day));
    let Some(&(day, best)) = found.first() else {
        // Nothing else says a day: the first of the two is better than none.
        return either.map_or_else(OwnDay::default, |([first, second], at)| OwnDay {
            day: Some(first),
            sure: false,
            others: vec![second],
            line: lines[at].to_owned(),
            either: Some([first, second]),
        });
    };
    let mut others: Vec<Day> = found[1..]
        .iter()
        .filter(|(other, score)| best - score < CLEAR && (other.2 != 0 || day.2 == 0))
        .map(|(day, _)| *day)
        .take(2)
        .collect();
    // Only the name a person gave the file decides between the two.
    let either = either.filter(|_| !named.contains(&day));
    if let Some((days, _)) = either {
        others.retain(|other| !days.contains(other));
        others.splice(0..0, days.into_iter().filter(|other| *other != day));
        others.truncate(2);
    }
    let holds = |line: &&&str| {
        days_in(line).contains(&day)
            || year == Some(day.0) && days_without_year(line).contains(&(day.1, day.2))
    };
    OwnDay {
        day: Some(day),
        line: either
            .map(|(_, at)| lines[at])
            .or_else(|| lines.iter().find(holds).copied())
            .map_or_else(String::new, str::to_owned),
        either: either.map(|(days, _)| days),
        sure: others.is_empty() && best >= 20 && day.2 != 0,
        others,
    }
}

/// A year standing alone, as in "Site meeting 4, spring 2025".
fn a_year(line: &str) -> Option<u16> {
    line.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| word.len() == 4)
        .filter_map(|word| word.parse().ok())
        .find(|year| (1990..=2099).contains(year))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(name: &str, text: &str) -> Option<Day> {
        own_day(name, text, None, 0).day
    }

    #[test]
    fn a_letter_has_the_day_at_its_head_and_not_the_day_it_is_due() {
        let text = "Brandt Interiors\nInvoice 2025-117\nInvoice date: 14 March 2025\nPayable by 28 March 2025\nWork done in February 2025";
        assert_eq!(day("Scan_0043.pdf", text), Some((2025, 3, 14)));
        let text = "Zahlbar bis 28.03.2025\nHannover, 14.03.2025\nSehr geehrte Frau Meyer,";
        assert_eq!(day("brief.docx", text), Some((2025, 3, 14)));
    }

    #[test]
    fn a_day_without_its_year_takes_the_year_the_file_names() {
        let text =
            "Minutes of site meeting 4\nTuesday, 3 June\nProject 2025-011\nNext meeting: 17 June";
        assert_eq!(day("minutes.docx", text), Some((2025, 6, 3)));
        assert_eq!(day("note.txt", "Tuesday, 3 June\nShe called."), None);
    }

    #[test]
    fn the_name_decides_where_the_text_says_nothing() {
        assert_eq!(
            day("IMG_20250611.jpg", "Beton Lager\n12 Sack"),
            Some((2025, 6, 11))
        );
        assert_eq!(day("Offer.pdf", "Offer for new desks"), None);
        let both = own_day(
            "2025-03-14 Offer.pdf",
            "14 March 2025\nValid until 14 April 2025",
            None,
            0,
        );
        assert_eq!((both.day, both.sure), (Some((2025, 3, 14)), true));
    }

    /// Mails printed from Outlook in America: 43 of 176 such had a wrong day that was called sure.
    #[test]
    fn a_mail_whose_day_reads_two_ways_keeps_its_day_and_is_not_sure() {
        let of = |name: &str, text: &str| own_day(name, text, None, 0);
        let mail = "From: Sarah\nTo: Nancy\nSent: 6/9/2014 3:14:40 PM\nSubject: Retainers\n";
        let (june, september) = ((2014, 6, 9), (2014, 9, 6));
        let due = of("a.pdf", &format!("{mail}It ends June 30, 2014."));
        assert_eq!((due.day, due.sure), (Some((2014, 6, 30)), false));
        assert_eq!(due.others, [june, september]);
        let quoted = of("a.pdf", &format!("{mail}On Mon, Jun 9, 2014 Nancy wrote:"));
        assert_eq!((quoted.day, quoted.sure), (Some(june), false));
        assert_eq!(quoted.others.first(), Some(&september));
        let alone = of("a.pdf", mail);
        assert_eq!((alone.day, alone.sure), (Some(june), false));
        assert_eq!(alone.others, [september]);
        // The person's own name for it decides.
        let named = of("2014-06-09 Retainers.pdf", mail);
        assert_eq!((named.day, named.sure), (Some(june), true));
        // Anywhere but in the head of its first mail such a day raises no doubt.
        for text in [
            "Marienhafen, 14 March 2025\nMeeting: 3/4/2025",
            "Date: 14 March 2025\nFrom: Ada\nSent: 3/4/2025\nFrom: Bo",
            "Invoice date: 14 March 2025\nDate: 3/4/2025",
            "From: Ada\nSent: 3/14/2025 10:00\nSubject: x\nFrom: Bo\nSent: 3/4/2025",
        ] {
            let found = of("a.pdf", text);
            assert_eq!(
                (found.day, found.sure),
                (Some((2025, 3, 14)), true),
                "{text}"
            );
        }
    }

    #[test]
    fn a_day_names_the_line_that_says_it() {
        let text = "Harbour Clinic\nMarienhafen, 24 April 2024\nYour order of 2 April 2024";
        let found = own_day("Scan_0007.pdf", text, None, 0);
        assert_eq!(found.line, "Marienhafen, 24 April 2024");
        let text = "Minutes 4\nTuesday, 3 June\nProject 2025-011";
        assert_eq!(own_day("m.docx", text, None, 0).line, "Tuesday, 3 June");
        assert_eq!(own_day("2025-03-14 a.pdf", "Offer", None, 0).line, "");
    }

    /// Files saved in July 2024.
    const SAVED: i128 = 1_720_000_000_000_000_000;

    fn list(name: &str, text: &str) -> Option<(Vec<Day>, String, bool)> {
        dated(name, text, false, SAVED).map(|said| (said.days, said.line, said.named))
    }

    #[test]
    fn a_list_says_only_a_day_the_document_is_sure_of_and_knows_whether_its_name_says_it() {
        let letter = "Harbour Clinic\nDate: 24 April 2024\nYour order of 2 April 2024";
        let said = |named| Some((vec![(2024, 4, 24)], "Date: 24 April 2024".to_owned(), named));
        assert_eq!(list("Scan_0007.pdf", letter), said(false));
        assert_eq!(list("2024-04-24 Clinic.pdf", letter), said(true));
        assert_eq!(list("240424 Clinic.pdf", letter), said(true));
        let desks = Some((vec![(2024, 4, 24)], String::new(), true));
        assert_eq!(list("2024-04-24 a.xlsx", "Desks"), desks);
        assert_eq!(list("a.pdf", "Progress report\nMarch 2025"), None);
        let two = "Date: 3 March 2020\nDate: 5 April 2020";
        assert_eq!(list("a.pdf", two), None);
        for (text, line) in [
            ("ACME\nInvoice date: 3 March 2020\nTotal 40", 1),
            ("Offer\nDate Tuesday, March 3, 2020\nA lamp", 1),
            ("Datum: 03.03.2020 10:15 Uhr\nBesprechung", 0),
        ] {
            let line = text.lines().nth(line).unwrap().to_owned();
            assert_eq!(list("a.pdf", text), Some((vec![(2020, 3, 3)], line, false)));
        }
        // A day of something else, though it is the only one that reads one way.
        for text in [
            "PASSPORT\nDate of birth 12 January 1975\nDate of expiry 3 March 2030",
            "PASSPORT\nDate of birth\n12 January 1975",
            "PASSPORT\nPlace and date of birth\nHannover, 12 January 2015",
            "Ausweis\nGeburtsort und -tag\nHannover, 12.01.2015",
            // Nothing before the day says whose it is.
            "Date: 3/4/2015\nDate of birth:\n12 January 1975\nDear Dr Moss,",
            "Amount due 40.00\nDue date:\n17 March 2020\nDear Ms Lee,",
            "Date: 3/4/2015\nDear Ms Lee,\nThank you for your letter of 20 February 2015.",
            "Lease\nThe lease begins on 1 May 2015 and runs for a year.",
            "Tables\nThe fair on 3 May 2021 was well visited.",
            "Invoice Date: 03/04/2015\nOrder date: March 1, 2015",
            "Dates: 3 March 2020 the hall, open to all",
            "Sent from Hannover to Ada on 3 March 2020",
            "Announced branches, as per 7 May 2016",
            "Geburtsort und -datum: Hannover, 12.01.2015",
            "Place of birth: Hannover, 12 January 2015",
            "Birthday: Lee, 12 January 2015",
            "Geboren in Hannover, 12.01.2015",
            "Lease begins: Hannover, 12 January 2015",
            "In your letter: Hannover, 12 January 2015",
            // After the comma as well as before it.
            "Anna Lee, Geburtsdatum: 12.01.2015",
            "Lee Anna, Geburtstag 12.01.2015",
            "Anna Lee, birthday 12 January 2015",
            "Name, Geburtsdatum: Lee, 12.01.2015",
            "Anna Lee, DOB 12 January 2015",
            "Wohnung Hannover, Mietbeginn 12.01.2015",
            "Flat Hannover, lease from 12 January 2015",
            "Geburt in Hannover, 12.01.2015",
            "Concert in Hannover, 12 January 2015",
        ] {
            assert_eq!(list("a.pdf", text), None, "{text}");
        }
        let mail =
            "From: Sarah\nSent: 6/9/2014 3:14 PM\nSubject: Retainers\nIt ends June 30, 2014.";
        let both = vec![(2014, 6, 9), (2014, 9, 6)];
        let line = "Sent: 6/9/2014 3:14 PM".to_owned();
        assert_eq!(list("a.pdf", mail), Some((both, line, false)));
    }

    #[test]
    fn a_day_of_birth_never_raises_a_doubt_about_the_day_of_the_paper() {
        for born in [
            "Anna Lee, Geburtsdatum: 12.01.2015",
            "Geburtsdatum: 12.01.2015",
            "Date of birth: 12 January 2015",
        ] {
            let line = "Hannover, 14.03.2024";
            let said = Some((vec![(2024, 3, 14)], line.to_owned(), false));
            assert_eq!(list("a.pdf", &format!("{line}\n{born}\nSchule")), said);
        }
    }

    #[test]
    fn the_head_of_a_letter_says_its_day_and_a_birthday_written_like_one_does_not() {
        for (line, day) in [
            ("Marienhafen, 24 April 2024", (2024, 4, 24)),
            ("Bad Nenndorf, den 14.03.2024", (2024, 3, 14)),
            ("Bad Homburg v.d.H., 14.03.2024", (2024, 3, 14)),
            ("Halle (Saale), 14.03.2024", (2024, 3, 14)),
            ("Burton upon Trent, 12 January 2015", (2015, 1, 12)),
            ("Saint-Jean de Monts, le 9 juin 2015", (2015, 6, 9)),
            ("New York, January 12, 2015", (2015, 1, 12)),
            ("Ort, Datum: Hannover, 12.01.2015", (2015, 1, 12)),
            ("Place and date: Burton, 12 January 2015", (2015, 1, 12)),
            ("München, Montag, 12.01.2015", (2015, 1, 12)),
            ("Frankfurt am Main, den 12. Januar 2015", (2015, 1, 12)),
        ] {
            let text = format!("Harbour Clinic\n{line}\nDear Ms Lee,");
            let said = Some((vec![day], line.to_owned(), false));
            assert_eq!(list("a.pdf", &text), said, "{line}");
            // Of a table or a web page such a line can be about anything.
            assert_eq!(dated("a.xlsx", &text, true, SAVED), None);
        }
        let born = "Lee, 12.01.1975\nSehr geehrte Frau Kollegin,";
        assert_eq!(list("a.pdf", born), None);
        // Far down it is about something the text speaks of.
        let far = format!("{}Bonn, 24 April 2024", "words of a report\n".repeat(30));
        assert_eq!(list("a.pdf", &far), None);
    }

    #[test]
    fn place_and_day_is_when_a_letter_was_written() {
        let text = "RECEIVED 26.04.2024\nHarbour Clinic\nMarienhafen, 24 April 2024\nYour order of 2 April 2024";
        assert_eq!(day("Scan_0007.pdf", text), Some((2024, 4, 24)));
        let list = "Open items\nPrint date: 12.05.2024\nStand: 30.04.2024";
        assert_eq!(day("list.pdf", list), Some((2024, 4, 30)));
    }

    #[test]
    fn six_digits_in_a_name_are_a_day_where_nothing_says_better() {
        assert_eq!(
            day("250306 notes.txt", "She called about the desks"),
            Some((2025, 3, 6))
        );
        assert_eq!(day("Scan 118243.pdf", "Offer"), None);
    }

    #[test]
    fn a_month_alone_is_said_to_be_unsure() {
        let found = own_day("report.pdf", "Progress report\nMarch 2025", None, 0);
        assert_eq!((found.day, found.sure), (Some((2025, 3, 0)), false));
    }

    #[test]
    fn a_day_long_after_the_file_was_saved_is_a_misread_one() {
        let saved = 1_720_000_000_000_000_000; // July 2024
        let of = |text| own_day("scan.pdf", text, None, saved);
        let read = of("Ulm, 28.06.2054\nInvoice\nDelivered on 3 July 2024\n");
        assert_eq!((read.day, read.sure), (Some((2024, 7, 3)), true));
        // Next year's fair is announced now.
        assert_eq!(of("Fair\n5 May 2025\n").day, Some((2025, 5, 5)));
        // Nothing else to go by: told, and not as sure.
        let only = of("28.06.2054\n");
        assert_eq!((only.day, only.sure), (Some((2054, 6, 28)), false));
    }
}
