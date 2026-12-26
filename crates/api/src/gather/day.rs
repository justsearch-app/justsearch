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
        if OTHER.contains(&word.as_str()) {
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

/// "Marienhafen, 6 February 2026": how a letter says where and when it was written.
fn place_and_day(line: &str) -> bool {
    let Some((place, day)) = line.split_once(',') else {
        return false;
    };
    let place = place.trim();
    let begun = |word: &str| word.starts_with(char::is_uppercase);
    line.chars().count() <= 48
        && (1..=4).contains(&place.split_whitespace().count())
        && place.split_whitespace().next().is_some_and(begun)
        && !place.contains(|c: char| c.is_ascii_digit())
        && days_in(place).is_empty()
        && day.split_whitespace().count() <= 5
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
    "do", "fr", "sa", "so", "st", "nd", "rd", "th", "the", "of", "den", "at", "um", "am", "pm",
    "uhr",
];
/// Whether this line names its day as the paper's own and says nothing else: "Date: 3 March 2020". A
/// day without such a word before it can be that of a birth, a payment or the letter it answers, and
/// what stands above it is no sure sign either: it is not said then.
fn says_itself(line: &str) -> bool {
    let only = |text: &str| {
        text.contains(|c: char| c.is_ascii_digit())
            && words(text).all(|word| {
                names_month(&word)
                    || crate::when::weekday(&word).is_some()
                    || AROUND.contains(&word.as_str())
            })
    };
    let lower = line.to_lowercase();
    ITSELF.iter().any(|label| {
        let rest = lower.strip_prefix(label);
        rest.is_some_and(|rest| !rest.starts_with(char::is_alphanumeric) && only(rest))
    })
}

/// The day a document says of itself and the line that says it, for a list of files. Two days where
/// the head of a mail reads two ways. None where it is not sure, where no line is about that day
/// alone, or where its name says it already.
pub fn dated(name: &str, text: &str, changed: i128) -> Option<(Vec<Day>, String)> {
    let found = own_day(name, text, None, changed);
    let (days, line) = match (found.either, found.day) {
        (Some(days), _) => (days.to_vec(), found.line),
        (None, Some(day)) if found.sure || plant("dated-by-a-guess") => {
            let mut says = lines(text).into_iter().filter(|line| {
                let whole = days_in(line).contains(&day);
                let short = || days_without_year(line).contains(&(day.1, day.2));
                (whole || short()) && (says_itself(line) || plant("dated-by-any-line"))
            });
            (vec![day], says.next()?.to_owned())
        }
        _ => return None,
    };
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let named = days_in_name(stem).into_iter().chain(short_day(stem));
    let said = named.into_iter().any(|day| days.contains(&day)) && !plant("dated-as-its-name");
    (!said).then_some((days, line))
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
    const YEAR: i128 = 31_556_952_000_000_000;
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

    #[test]
    fn a_list_says_only_a_day_the_document_is_sure_of_and_its_name_does_not_say() {
        let letter = "Harbour Clinic\nDate: 24 April 2024\nYour order of 2 April 2024";
        let said = Some((vec![(2024, 4, 24)], "Date: 24 April 2024".to_owned()));
        assert_eq!(dated("Scan_0007.pdf", letter, 0), said);
        assert_eq!(dated("2024-04-24 Clinic.pdf", letter, 0), None);
        assert_eq!(dated("240424 Clinic.pdf", letter, 0), None);
        assert_eq!(dated("a.pdf", "Progress report\nMarch 2025", 0), None);
        let two = "Date: 3 March 2020\nDate: 5 April 2020";
        assert_eq!(dated("a.pdf", two, 0), None);
        for (text, line) in [
            ("ACME\nInvoice date: 3 March 2020\nTotal 40", 1),
            ("Offer\nDate Tuesday, March 3, 2020\nA lamp", 1),
            ("Datum: 03.03.2020 10:15 Uhr\nBesprechung", 0),
        ] {
            let line = text.lines().nth(line).unwrap().to_owned();
            assert_eq!(dated("a.pdf", text, 0), Some((vec![(2020, 3, 3)], line)));
        }
        // A day of something else, though it is the only one that reads one way.
        for text in [
            "PASSPORT\nDate of birth 12 January 1975\nDate of expiry 3 March 2030",
            "PASSPORT\nDate of birth\n12 January 1975",
            "PASSPORT\nPlace and date of birth\nHannover, 12 January 1975",
            // Nothing before the day says whose it is, however much it looks like a letter's.
            "Date: 3/4/2015\nDate of birth:\n12 January 1975\nDear Dr Moss,",
            "Amount due 40.00\nDue date:\n17 March 2020\nDear Ms Lee,",
            "Lee, 12.01.1975\nSehr geehrte Frau Kollegin,",
            "Harbour Clinic\nMarienhafen, 24 April 2024\nDear Ms Lee,",
            "Date: 3/4/2015\nDear Ms Lee,\nThank you for your letter of 20 February 2015.",
            "Lease\nThe lease begins on 1 May 2015 and runs for a year.",
            "Invoice Date: 03/04/2015\nOrder date: March 1, 2015",
            "Dates: 3 March 2020 the hall, open to all",
            "Sent from Hannover to Ada on 3 March 2020",
        ] {
            assert_eq!(dated("a.pdf", text, 0), None, "{text}");
        }
        let mail =
            "From: Sarah\nSent: 6/9/2014 3:14 PM\nSubject: Retainers\nIt ends June 30, 2014.";
        let both = vec![(2014, 6, 9), (2014, 9, 6)];
        let line = "Sent: 6/9/2014 3:14 PM".to_owned();
        assert_eq!(dated("a.pdf", mail, 0), Some((both, line)));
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
