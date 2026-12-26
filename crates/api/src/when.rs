//! A time said in words: "mail from claire before christmas", "kontoauszug
//! vom mai", "was hat oma im märz geschrieben", "fotos von letzter woche".
//! Only whole phrases count: a month after a preposition and the relative
//! phrases below. A bare month ("Dienstplan Dezember") or a month with its
//! year (finding's dates) is no phrase here, nor is "next week".
//!
//! The phrase only changes the order: among the first files, one dated
//! inside the window comes before files outside it that hold as many or
//! fewer of the other words, never before one holding more. The phrase's
//! own words are not counted, so a text saying "last month" is not lifted
//! for it, and a name saying it ("Yesterday chords") keeps its place.
//! With the meaning model the same holds below its closest few files.
use jsr_engine::{WordList, plant};

/// How many of the first files a time phrase can put in another order in
/// a finished search.
pub(crate) const LOOKED_AT: usize = 256;

pub(crate) const DAY: i128 = 86_400_000_000_000;

/// Now, in nanoseconds since 1970.
pub(crate) fn now() -> i128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i128)
}

/// A span of time a question names, and the words naming it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    /// Inclusive start and exclusive end, in nanoseconds since 1970 of the
    /// person's own clock: a day begins at local midnight.
    pub(crate) from: i128,
    pub(crate) to: i128,
    /// The person's offset from UTC, in nanoseconds east.
    pub(crate) offset: i128,
    /// The question's words that name the time, as written in lower case
    /// (prepositions included).
    pub(crate) words: Vec<String>,
    /// A month named without its year ("screenshot from january"): the
    /// latest such month, or one a year before when that holds no file
    /// asked for.
    pub(crate) bare_month: bool,
}

/// Month names in English and German: alone in a question, they name a
/// month for a mail's day (`discovery::dates::mail_times`).
const MONTHS: &[&[&str]] = &[
    &["january", "januar", "jänner"],
    &["february", "februar"],
    &["march", "märz", "maerz"],
    &["april"],
    &["may", "mai"],
    &["june", "juni"],
    &["july", "juli"],
    &["august"],
    &["september"],
    &["october", "oktober"],
    &["november"],
    &["december", "dezember"],
];

/// French, Spanish, Italian, Dutch and Portuguese months, read only in a
/// phrase: alone, "mars" or "mayo" is as often a word.
const OTHER_MONTHS: &[&[&str]] = &[
    &["janvier", "enero", "gennaio", "januari", "janeiro"],
    &[
        "février",
        "fevrier",
        "febrero",
        "febbraio",
        "februari",
        "fevereiro",
    ],
    &["mars", "marzo", "maart", "março"],
    &["avril", "abril", "aprile"],
    &["mayo", "maggio", "mei", "maio"],
    &["juin", "junio", "giugno", "junho"],
    &["juillet", "julio", "luglio", "julho"],
    &["août", "aout", "agosto", "augustus"],
    &[
        "septembre",
        "septiembre",
        "setiembre",
        "settembre",
        "setembro",
    ],
    &["octobre", "octubre", "ottobre", "outubro"],
    &["novembre", "noviembre", "novembro"],
    &["décembre", "decembre", "diciembre", "dicembre", "dezembro"],
];

/// Polish months, as named, after "z" and after "w", read only after a
/// Polish preposition: "zapatos de marca" is no March.
const POLISH_MONTHS: &[&[&str]] = &[
    &["styczeń", "stycznia", "styczniu", "styczen"],
    &["luty", "lutego", "lutym"],
    &["marzec", "marca", "marcu"],
    &["kwiecień", "kwietnia", "kwietniu", "kwiecien"],
    &["maj", "maja", "maju"],
    &["czerwiec", "czerwca", "czerwcu"],
    &["lipiec", "lipca", "lipcu"],
    &["sierpień", "sierpnia", "sierpniu", "sierpien"],
    &[
        "wrzesień",
        "września",
        "wrześniu",
        "wrzesien",
        "wrzesnia",
        "wrzesniu",
    ],
    &[
        "październik",
        "października",
        "październiku",
        "pazdziernik",
        "pazdziernika",
        "pazdzierniku",
    ],
    &["listopad", "listopada", "listopadzie"],
    &["grudzień", "grudnia", "grudniu", "grudzien"],
];

/// Where the word after a French or Italian elision starts ("d'août", "dell'anno"):
/// after its apostrophe, when the word before it is an elided article or
/// preposition. Names and English possessives ("o'neill", "mum's") stay whole.
pub(crate) fn elided(word: &str) -> Option<usize> {
    let at = word.find(['\'', '’'])?;
    let before = &word[..at];
    let rest = at + word[at..].chars().next()?.len_utf8();
    (rest < word.len()
        && matches!(
            before,
            "d" | "l"
                | "qu"
                | "j"
                | "n"
                | "s"
                | "c"
                | "m"
                | "t"
                | "jusqu"
                | "lorsqu"
                | "puisqu"
                | "dell"
                | "all"
                | "dall"
                | "nell"
                | "sull"
                | "un"
                | "quell"
        )
        && !plant("when-elision-whole"))
    .then_some(rest)
}

/// Months that are also first names: "mail from may" may ask for May's
/// mails, so a file holding the word counts it like the other words.
fn first_name(word: &str) -> bool {
    matches!(word, "april" | "may" | "june" | "august" | "julio" | "maja")
        && !plant("when-month-names-uncounted")
}

const LAST: &[&str] = &[
    "last",
    "past",
    "letzte",
    "letzten",
    "letzter",
    "letztes",
    "vergangene",
    "vergangenen",
    "vergangener",
    "vergangenes",
    "vorige",
    "vorigen",
    "voriger",
    "voriges",
    // Dutch, Polish.
    "vorig",
    "afgelopen",
    "zeszły",
    "zeszłym",
    "zeszłego",
    "zeszła",
    "zeszłej",
    "ubiegły",
    "ubiegłym",
    "ubiegłego",
    "ubiegłej",
];
/// Before a time: from then until today. "since yesterday", "seit letzter woche".
const SINCE: &[&str] = &["since", "seit", "depuis", "desde", "sinds"];

/// Right before such a word it says what is asked for, and no file need hold it:
/// "what is new since yesterday".
const NEW: &[&str] = &[
    "new",
    "changed",
    "neu",
    "neue",
    "neues",
    "neuen",
    "geändert",
    "nouveau",
    "nuevo",
    "novo",
    "nieuw",
];

const THIS: &[&str] = &[
    "this", "diese", "diesen", "dieser", "dieses", "diesem", // English, German
    "cette", "ce", "esta", "este", "questa", "questo", "deze", "dit", "tym",
];

/// Words after a span that make it the last one: "la semaine dernière",
/// "el mes pasado", "l'anno scorso", "o ano passado". Each only after a span
/// of its own language.
fn last_after(span: &str, next: &str) -> bool {
    match span {
        "semaine" | "année" | "annee" => {
            matches!(next, "dernière" | "derniere" | "passée" | "passee")
        }
        "mois" => matches!(next, "dernier" | "passé" | "passe"),
        "semana" => matches!(next, "pasada" | "passada"),
        "mes" | "año" => next == "pasado",
        "mês" | "ano" => next == "passado",
        "settimana" => matches!(next, "scorsa" | "passata"),
        "mese" | "anno" => matches!(next, "scorso" | "passato"),
        _ => false,
    }
}

/// How many: "zwei wochen", "two weeks", "3 tagen", "einem monat".
fn count(word: &str) -> Option<i64> {
    Some(match word {
        "a" | "an" | "one" | "ein" | "eine" | "einem" | "einer" | "einen" => 1,
        "two" | "zwei" => 2,
        "three" | "drei" => 3,
        "four" | "vier" => 4,
        "five" | "fünf" | "fuenf" => 5,
        "six" | "sechs" => 6,
        "seven" | "sieben" => 7,
        "eight" | "acht" => 8,
        "nine" | "neun" => 9,
        "ten" | "zehn" => 10,
        _ if (1..=2).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit()) => {
            word.parse().ok().filter(|n| *n > 0)?
        }
        _ => return None,
    })
}

/// A span counted back: "vor zwei wochen", "two weeks ago".
fn unit(word: &str) -> Option<Span> {
    Some(match word {
        "day" | "days" | "tag" | "tage" | "tagen" => Span::Day,
        "week" | "weeks" | "woche" | "wochen" => Span::Week,
        "month" | "months" | "monat" | "monate" | "monaten" => Span::Month,
        "year" | "years" | "jahr" | "jahre" | "jahren" => Span::Year,
        _ => return None,
    })
}

/// Monday 0 to Sunday 6.
pub(crate) fn weekday(word: &str) -> Option<i64> {
    Some(match word {
        "monday" | "montag" => 0,
        "tuesday" | "dienstag" => 1,
        "wednesday" | "mittwoch" => 2,
        "thursday" | "donnerstag" => 3,
        "friday" | "freitag" => 4,
        "saturday" | "samstag" | "sonnabend" => 5,
        "sunday" | "sonntag" => 6,
        _ => return None,
    })
}

/// The Monday of the week of `day`: 1970-01-01 was a Thursday.
fn monday(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// The window `n` spans before the one holding `today`: that day, that
/// week, that month or that year.
fn ago(span: Span, n: i64, today: i64) -> (i64, i64) {
    let (year, month, _) = civil(today);
    match span {
        Span::Day => (today - n, today - n + 1),
        Span::Week | Span::Weekend | Span::Season(_) => {
            let start = monday(today) - 7 * n;
            (start, start + 7)
        }
        Span::Month => {
            let back = i64::from(month) - 1 - n;
            let (y, m) = (year + back.div_euclid(12), back.rem_euclid(12) as u32 + 1);
            let (ny, nm) = next_month(y, m);
            (month_start(y, m), month_start(ny, nm))
        }
        Span::Year => (days(year - n, 1, 1), days(year - n + 1, 1, 1)),
    }
}

#[derive(Clone, Copy)]
enum Span {
    Day,
    Week,
    Weekend,
    Month,
    Year,
    Season(u32),
}

fn span(word: &str) -> Option<Span> {
    Some(match word.trim_end_matches("'s").trim_end_matches('’') {
        "week" | "woche" | "semaine" | "semana" | "settimana" | "tydzień" | "tydzien"
        | "tygodniu" | "tygodnia" => Span::Week,
        "weekend" | "wochenende" | "weekendzie" => Span::Weekend,
        "month" | "monat" | "monats" | "mois" | "mes" | "mês" | "mese" | "maand" | "miesiąc"
        | "miesiac" | "miesiącu" | "miesiacu" | "miesiąca" => Span::Month,
        "year" | "jahr" | "jahres" | "année" | "annee" | "año" | "ano" | "anno" | "jaar"
        | "rok" | "roku" => Span::Year,
        "spring" | "frühling" | "fruehling" | "frühjahr" => Span::Season(3),
        "summer" | "sommer" => Span::Season(6),
        "autumn" | "fall" | "herbst" => Span::Season(9),
        "winter" => Span::Season(12),
        _ => return None,
    })
}

pub(crate) fn month(word: &str) -> Option<u32> {
    MONTHS
        .iter()
        .position(|names| names.contains(&word))
        .map(|at| at as u32 + 1)
}

fn listed(months: &[&[&str]], word: &str) -> Option<u32> {
    months
        .iter()
        .position(|names| names.contains(&word))
        .map(|at| at as u32 + 1)
}

/// The month a word names after `before` ("in march", "im märz", "vom mai",
/// "photos d'août", "fotos de agosto", "foto di agosto", "foto's van augustus",
/// "zdjęcia z sierpnia", "w sierpniu"). A word of one language stays a word
/// beside a month of another: "photos from mars", "the van may break",
/// "places we may visit", "zapatos de marca".
fn month_after(before: &str, word: &str) -> Option<u32> {
    match before {
        "from" | "on" | "during" | "im" | "vom" | "von" => month(word),
        "in" => month(word).or_else(|| listed(OTHER_MONTHS, word).filter(|_| word != "mars")),
        "en" | "de" | "d" | "di" | "ad" | "van" | "uit" | "em" => listed(OTHER_MONTHS, word)
            .or_else(|| month(word).filter(|_| !matches!(word, "may" | "march"))),
        "z" | "ze" | "w" | "we" => listed(POLISH_MONTHS, word),
        _ => None,
    }
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
pub(crate) fn days(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day since 1970-01-01.
pub(crate) fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn month_start(year: i64, month: u32) -> i64 {
    days(year, month, 1)
}

fn next_month(year: i64, month: u32) -> (i64, u32) {
    if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

/// The window of a phrase on `today` (days since 1970), as days.
fn window_days(last: bool, span: Span, today: i64) -> (i64, i64) {
    let (year, month, _) = civil(today);
    match span {
        Span::Day if last => (today - 1, today),
        Span::Day => (today, today + 1),
        Span::Week => {
            let monday = monday(today);
            if last {
                (monday - 7, monday)
            } else {
                (monday, today + 1)
            }
        }
        // Saturday and Sunday; the last one is before this week's Monday.
        Span::Weekend if last && !plant("when-weekend-of-this-week") => {
            (monday(today) - 2, monday(today))
        }
        Span::Weekend => (monday(today) + 5, monday(today) + 7),
        Span::Month if last => {
            let (y, m) = if month == 1 {
                (year - 1, 12)
            } else {
                (year, month - 1)
            };
            (month_start(y, m), month_start(year, month))
        }
        Span::Month => (month_start(year, month), today + 1),
        Span::Year if last => (days(year - 1, 1, 1), days(year, 1, 1)),
        Span::Year => (days(year, 1, 1), today + 1),
        Span::Season(first) => {
            // The season's occurrence that has begun most recently; "last"
            // means the one before it when today falls inside it.
            let starts = |y: i64| month_start(y, first);
            let end = |y: i64| {
                let (ey, em) = next_month(y, first);
                let (ey, em) = next_month(ey, em);
                let (ey, em) = next_month(ey, em);
                month_start(ey, em)
            };
            let mut y = if starts(year) <= today {
                year
            } else {
                year - 1
            };
            if last && end(y) > today {
                y -= 1;
            }
            (starts(y), end(y))
        }
    }
}

/// The time a question names in a phrase, on the day of `clock`
/// (nanoseconds since 1970, UTC) where the person is `offset` seconds east
/// of UTC: "yesterday" at 00:30 in Berlin is the day before there.
pub(crate) fn asked(question: &str, clock: i128, offset: i32) -> Option<Window> {
    if plant("when-ignores-phrases") {
        return None;
    }
    let words: Vec<String> = question
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .flat_map(|w| match elided(&w) {
            Some(at) => vec![
                w[..at].trim_end_matches(['\'', '’']).to_owned(),
                w[at..].to_owned(),
            ],
            None => vec![w],
        })
        .collect();
    let offset = if plant("when-days-in-utc") {
        0
    } else {
        i128::from(offset) * 1_000_000_000
    };
    let today = (clock + offset).div_euclid(DAY) as i64;
    let at = |i: usize| words.get(i).map(String::as_str);
    let found = |from: i64, to: i64, said: &[&str]| Window {
        from: i128::from(from) * DAY,
        to: i128::from(to) * DAY,
        offset,
        words: said.iter().map(|w| (*w).to_owned()).collect(),
        bare_month: false,
    };
    for (i, word) in words.iter().enumerate() {
        let word = word.as_str();
        match word {
            "yesterday" | "gestern" | "ayer" | "ieri" | "wczoraj" | "gisteren" | "ontem" => {
                return Some(found(today - 1, today, &[word]));
            }
            "today" | "heute" | "hoy" | "oggi" | "dzisiaj" | "dziś" | "dzis" | "vandaag"
            | "hoje" | "aujourd'hui" | "aujourd’hui" => {
                return Some(found(today, today + 1, &[word]));
            }
            "vorgestern" | "anteayer" | "altroieri" | "przedwczoraj" | "eergisteren"
            | "anteontem" => return Some(found(today - 2, today - 1, &[word])),
            "day"
                if at(i + 1) == Some("before")
                    && at(i + 2) == Some("yesterday")
                    && !plant("when-only-yesterday") =>
            {
                return Some(found(today - 2, today - 1, &[word, "before", "yesterday"]));
            }
            _ => {}
        }
        // "since yesterday", "seit montag": from then on, today with it.
        if SINCE.contains(&word)
            && let Some(next) = at(i + 1)
            && !plant("when-ignores-since")
        {
            // No phrase is longer.
            let rest = words[i + 1..words.len().min(i + 5)].join(" ");
            let seconds = i32::try_from(offset / 1_000_000_000).unwrap_or(0);
            let day = weekday(next).map(|wanted| {
                let back = ((today + 3).rem_euclid(7) - wanted - 1).rem_euclid(7) + 1;
                found(today - back, today, &[next])
            });
            let then = day.or_else(|| asked(&rest, clock, seconds));
            if let Some(mut then) = then
                && then.words.first().is_some_and(|first| first == next)
                && then.from <= i128::from(today) * DAY
            {
                then.to = i128::from(today + 1) * DAY;
                then.words.push(word.to_owned());
                let before = i.checked_sub(1).and_then(at);
                then.words
                    .extend(before.filter(|word| NEW.contains(word)).map(str::to_owned));
                return Some(then);
            }
        }
        // "vor zwei wochen", "two weeks ago".
        if !plant("when-ignores-ago") {
            if word == "vor"
                && let Some(n) = at(i + 1).and_then(count)
                && let Some(unit_word) = at(i + 2)
                && let Some(span) = unit(unit_word)
            {
                let (from, to) = ago(span, n, today);
                return Some(found(
                    from,
                    to,
                    &[word, at(i + 1).unwrap_or_default(), unit_word],
                ));
            }
            if let Some(n) = count(word)
                && let Some(unit_word) = at(i + 1)
                && let Some(span) = unit(unit_word)
                && at(i + 2) == Some("ago")
            {
                let (from, to) = ago(span, n, today);
                return Some(found(from, to, &[word, unit_word, "ago"]));
            }
        }
        // "letzten montag", "last monday": the latest one before today.
        if LAST.contains(&word)
            && let Some(name) = at(i + 1)
            && let Some(wanted) = weekday(name)
            && !plant("when-ignores-weekdays")
        {
            let back = ((today + 3).rem_euclid(7) - wanted - 1).rem_euclid(7) + 1;
            return Some(found(today - back, today - back + 1, &[word, name]));
        }
        // "la semaine dernière", "el mes pasado".
        if let Some(span) = span(word)
            && let Some(next) = at(i + 1)
            && last_after(word, next)
        {
            let (from, to) = window_days(true, span, today);
            return Some(found(from, to, &[word, next]));
        }
        if (word == "before" || word == "vor")
            && matches!(at(i + 1), Some("christmas" | "xmas" | "weihnachten"))
        {
            let (year, month, _) = civil(today);
            let year = if month == 12 { year } else { year - 1 };
            return Some(found(
                days(year, 12, 1),
                days(year, 12, 25),
                &[word, at(i + 1).unwrap_or_default()],
            ));
        }
        let last = LAST.contains(&word);
        if (last || THIS.contains(&word))
            && let Some(next) = at(i + 1)
            && let Some(span) = span(next)
        {
            let (from, to) = window_days(last, span, today);
            return Some(found(from, to, &[word, next]));
        }
        if let Some(name) = at(i + 1)
            && let Some(m) = month_after(word, name)
            // A month with its year is a fact finding's dates read.
            && !at(i + 2).is_some_and(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()))
        {
            let (year, now_month, _) = civil(today);
            let year = if m <= now_month || plant("when-months-ahead") {
                year
            } else {
                year - 1
            };
            let (ny, nm) = next_month(year, m);
            return Some(Window {
                bare_month: true,
                ..found(month_start(year, m), month_start(ny, nm), &[word, name])
            });
        }
    }
    None
}

/// A date written in a picture's name: IMG_20250705_…, IMG-20251224-WA…,
/// Screenshot 2025-09-02, PXL_20240101…. The file date of a copy or a
/// download is when it was copied; the camera's is in its name.
pub(crate) fn named_day(path: &[u8]) -> Option<i64> {
    if plant("when-pictures-by-file-date") {
        return None;
    }
    let name = path.rsplit(|&b| b == b'/').next().unwrap_or(path);
    let digits: Vec<(usize, u8)> = name
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, b)| !matches!(b, b'-' | b'_'))
        .collect();
    // Eight digits in a row once separators are left out, joined in the name.
    for start in 0..digits.len().saturating_sub(7) {
        let run = &digits[start..start + 8];
        if !run.iter().all(|(_, b)| b.is_ascii_digit())
            || run[7].0 - run[0].0 > 9
            || (start > 0 && digits[start - 1].1.is_ascii_digit())
        {
            continue;
        }
        let n = |a: usize, b: usize| {
            run[a..b]
                .iter()
                .fold(0u32, |n, (_, d)| n * 10 + u32::from(d - b'0'))
        };
        let (y, m, d) = (n(0, 4), n(4, 6), n(6, 8));
        if (1990..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
            return Some(days(i64::from(y), m, d));
        }
    }
    None
}

/// A mail reading begins with its subject and "From: … · YYYY-MM-DD", or
/// "Date: YYYY-MM-DD" without a sender.
fn mail_day(text: &str) -> Option<i64> {
    let date = text.lines().take(3).find_map(|line| {
        line.strip_prefix("Date: ").or_else(|| {
            line.strip_prefix("From: ")
                .and_then(|from| from.rsplit_once(" · "))
                .map(|(_, date)| date)
        })
    })?;
    let mut parts = date.trim().splitn(3, '-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.get(..2)?.parse().ok()?;
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days(y, m, d))
}

impl Window {
    /// The same month a year before, for a month named without its year.
    pub(crate) fn year_before(&self) -> Option<Window> {
        if !self.bare_month {
            return None;
        }
        let (y, m, _) = civil(self.from.div_euclid(DAY) as i64);
        let (ny, nm) = next_month(y - 1, m);
        Some(Window {
            from: i128::from(month_start(y - 1, m)) * DAY,
            to: i128::from(month_start(ny, nm)) * DAY,
            ..self.clone()
        })
    }

    fn holds_day(&self, day: i64) -> bool {
        let at = i128::from(day) * DAY;
        self.from <= at && at < self.to
    }

    /// The day a ranked file is of: a mail's own date, a picture's date in
    /// its name, else the date the file was last changed.
    fn day_of(
        &self,
        list: &WordList<'_>,
        rank: usize,
        path: &[u8],
    ) -> jsr_engine::Result<Option<i64>> {
        let kind = list.kind(rank);
        if matches!(kind.as_str(), "mail" | "msg")
            && !plant("when-mail-by-file-date")
            && let Some(Some(day)) = list.served_text(rank, mail_day)?
        {
            return Ok(Some(day));
        }
        if kind == "picture"
            && let Some(day) = named_day(path)
        {
            return Ok(Some(day));
        }
        Ok(list
            .served_time(rank)?
            .map(|t| (t + self.offset).div_euclid(DAY) as i64))
    }

    /// The day of a picture, if it is of the time: when its camera says it
    /// was taken, else the date in its name, else its change time.
    pub(crate) fn picture_day(
        &self,
        path: &[u8],
        taken: Option<i64>,
        changed: i128,
    ) -> Option<i64> {
        let day = taken
            .filter(|_| !plant("when-ignores-taken"))
            .or_else(|| named_day(path))
            .unwrap_or_else(|| (changed + self.offset).div_euclid(DAY) as i64);
        self.holds_day(day).then_some(day)
    }

    /// Whether it goes from a day until today: "since yesterday".
    pub(crate) fn since(&self) -> bool {
        self.words.iter().any(|word| SINCE.contains(&word.as_str()))
            && !plant("when-since-among-old-words")
    }

    /// Whether `word` is one of the words naming the time.
    pub(crate) fn names(&self, word: &str) -> bool {
        // "what is new since yesterday?"
        let word = if plant("when-question-mark-hides-it") {
            word
        } else {
            word.trim_matches(|c: char| !c.is_alphanumeric())
        };
        self.words.iter().any(|w| w == word)
    }

    /// The order `order` (ranks of `list`) with, among its first `n`, each
    /// file of the time before the files above it that are not and hold as
    /// many or fewer of the question's other telling words, and before
    /// those that are and hold fewer.
    pub(crate) fn first(
        &self,
        list: &WordList<'_>,
        mut order: Vec<usize>,
        n: usize,
    ) -> jsr_engine::Result<Vec<usize>> {
        let n = n.min(order.len());
        if n < 2 {
            return Ok(order);
        }
        let paths: Vec<&[u8]> = list.locations().map(|(_, path)| path).collect();
        let counts: Vec<usize> = order[..n]
            .iter()
            .map(|&rank| self.other_words(list.matching_words(rank)))
            .collect();
        let placed = moved_up(
            &counts,
            &mut |i| {
                Ok(self
                    .day_of(list, order[i], paths[order[i]])?
                    .is_some_and(|day| self.holds_day(day)))
            },
            |_| false,
        )?;
        let head: Vec<usize> = placed.iter().map(|&i| order[i]).collect();
        order[..n].copy_from_slice(&head);
        Ok(order)
    }

    /// How many of the question's other telling words `held` holds.
    fn other_words<'w>(&self, held: impl Iterator<Item = &'w str>) -> usize {
        held.filter(|w| {
            (!self.words.iter().any(|p| p == w) || first_name(w)) && crate::kinds::telling(w)
        })
        .count()
    }

    /// The model's list in the same way, among its first `n`: a file of
    /// the time moves up past the files that are not and hold as many or
    /// fewer of the other words (as the word search found them), but never
    /// past one of the model's closest files unless that one is not of the
    /// time and holds none of the words.
    pub(crate) fn first_scored(
        &self,
        index: &jsr_engine::Index,
        words: Option<&WordList<'_>>,
        scored: Vec<crate::Hit>,
        n: usize,
        closest: usize,
    ) -> jsr_engine::Result<Vec<crate::Hit>> {
        let n = n.min(scored.len());
        if n < 2 || plant("when-model-order-kept") {
            return Ok(scored);
        }
        let ranks: std::collections::BTreeMap<(&[u8], &[u8]), usize> = words
            .into_iter()
            .flat_map(|list| list.locations().enumerate().map(|(i, key)| (key, i)))
            .collect();
        let counts: Vec<usize> = scored[..n]
            .iter()
            .map(|hit| {
                let key = (
                    hit.file.folder_bytes.as_slice(),
                    hit.file.path_bytes.as_slice(),
                );
                match (words, ranks.get(&key)) {
                    (Some(list), Some(&rank)) => self.other_words(list.matching_words(rank)),
                    _ => 0,
                }
            })
            .collect();
        let mut inside = |i: usize| -> jsr_engine::Result<bool> {
            let file = &scored[i].file;
            let mut day = None;
            if matches!(file.kind.as_str(), "mail" | "msg") && !plant("when-mail-by-file-date") {
                let (_, place) = index.ranked_place(&file.folder_bytes, &file.path_bytes)?;
                day = index
                    .comparison_text(&place, MAIL_TEXT)?
                    .as_deref()
                    .and_then(mail_day);
            }
            if day.is_none() && file.kind == "picture" {
                day = named_day(&file.path_bytes);
            }
            let day = day.unwrap_or_else(|| (file.changed + self.offset).div_euclid(DAY) as i64);
            Ok(self.holds_day(day))
        };
        let close = |i: usize| {
            scored[i]
                .ranks
                .meaning
                .is_some_and(|m| m <= closest && !plant("when-passes-the-closest"))
        };
        let placed = moved_up(&counts, &mut inside, close)?;
        let mut slots: Vec<Option<crate::Hit>> = scored.into_iter().map(Some).collect();
        let mut out = Vec::with_capacity(slots.len());
        for i in placed.into_iter().chain(n..slots.len()) {
            out.extend(slots[i].take());
        }
        Ok(out)
    }
}

/// Mails longer than this are dated by their file.
const MAIL_TEXT: u64 = 1 << 20;

/// The new order of `counts.len()` files: each file of the time
/// (`inside`) moves up past the files that are not and hold as many or
/// fewer of the other words (`counts`), and past those that are and hold
/// fewer. It never passes a `close` file of the time or holding a word.
/// `inside` is asked only where a place can change.
fn moved_up(
    counts: &[usize],
    inside: &mut dyn FnMut(usize) -> jsr_engine::Result<bool>,
    close: impl Fn(usize) -> bool,
) -> jsr_engine::Result<Vec<usize>> {
    let mut known: Vec<Option<bool>> = vec![None; counts.len()];
    let mut of_time = |i: usize| -> jsr_engine::Result<bool> {
        if let Some(held) = known[i] {
            return Ok(held);
        }
        let held = inside(i)?;
        known[i] = Some(held);
        Ok(held)
    };
    let mut placed: Vec<usize> = Vec::with_capacity(counts.len());
    for (i, &count) in counts.iter().enumerate() {
        let mut at = placed.len();
        if placed.last().is_some_and(|&j| counts[j] <= count) && of_time(i)? {
            while at > 0 {
                let j = placed[at - 1];
                if counts[j] > count
                    || (counts[j] == count && of_time(j)?)
                    || (close(j) && (counts[j] > 0 || of_time(j)?))
                {
                    break;
                }
                at -= 1;
            }
        }
        placed.insert(at, i);
    }
    Ok(placed)
}

#[cfg(test)]
mod tests {
    use super::{DAY, asked, civil, days, mail_day, named_day};

    fn on(y: i64, m: u32, d: u32) -> i128 {
        i128::from(days(y, m, d)) * DAY + 9 * 3_600_000_000_000
    }
    type Day = (i64, u32, u32);
    fn span(q: &str, clock: i128) -> Option<(Day, Day)> {
        asked(q, clock, 0).map(|w| (civil((w.from / DAY) as i64), civil((w.to / DAY) as i64)))
    }

    #[test]
    fn phrases_name_their_window_and_bare_months_none() {
        assert_eq!(civil(days(2025, 12, 29)), (2025, 12, 29));
        let now = on(2025, 12, 29); // a Monday
        assert_eq!(
            span("mail von sabine letzte woche", now),
            Some(((2025, 12, 22), (2025, 12, 29)))
        );
        assert_eq!(
            span("bilder von gestern", now),
            Some(((2025, 12, 28), (2025, 12, 29)))
        );
        assert_eq!(
            span("was hat oma im märz geschrieben", now),
            Some(((2025, 3, 1), (2025, 4, 1)))
        );
        assert_eq!(
            span("vor weihnachten", now),
            Some(((2025, 12, 1), (2025, 12, 25)))
        );
        assert_eq!(
            span("haushaltsbuch vom letzten jahr", now),
            Some(((2024, 1, 1), (2025, 1, 1)))
        );
        assert_eq!(
            span("letzten sommer", now),
            Some(((2025, 6, 1), (2025, 9, 1)))
        );
        let jan = on(2026, 1, 16);
        assert_eq!(
            span("energy statement from march", jan),
            Some(((2025, 3, 1), (2025, 4, 1)))
        );
        assert_eq!(
            span("from january", jan),
            Some(((2026, 1, 1), (2026, 2, 1)))
        );
        assert_eq!(
            span("bank mail from last month", jan),
            Some(((2025, 12, 1), (2026, 1, 1)))
        );
        assert_eq!(
            span("before christmas", jan),
            Some(((2025, 12, 1), (2025, 12, 25)))
        );
        assert_eq!(
            span("last summer", on(2026, 7, 10)),
            Some(((2025, 6, 1), (2025, 9, 1)))
        );
        assert_eq!(
            span("this summer", on(2026, 7, 10)),
            Some(((2026, 6, 1), (2026, 9, 1)))
        );
        assert_eq!(
            span("last winter", jan),
            Some(((2024, 12, 1), (2025, 3, 1)))
        );
        for none in [
            "dienstplan dezember",
            "termin nächste woche",
            "next week",
            "energy march 2024",
            "im märz 2024",
            "christmas cake",
        ] {
            assert_eq!(span(none, now), None, "{none}");
        }
    }

    #[test]
    fn months_in_six_more_languages_name_their_month() {
        let now = on(2025, 12, 29);
        let august = Some(((2025, 8, 1), (2025, 9, 1)));
        for q in [
            "photos d'août",
            "photos d’aout",
            "fotos de agosto",
            "foto di agosto",
            "zdjęcia z sierpnia",
            "zdjecia w sierpniu",
            "foto's van augustus",
            "fotos em agosto",
            "factures en août",
        ] {
            assert_eq!(span(q, now), august, "{q}");
        }
        assert_eq!(
            span("rachunek w maju", now),
            Some(((2025, 5, 1), (2025, 6, 1)))
        );
        assert_eq!(
            span("faktura z marca", now),
            Some(((2025, 3, 1), (2025, 4, 1)))
        );
        assert_eq!(
            span("dell'anno di marzo", now),
            Some(((2025, 3, 1), (2025, 4, 1)))
        );
        for none in [
            "foto di marco",
            "photos of a march",
            "facture d'août 2024",
            "fotos de agosto 2023",
            "o'neill may",
            "lettre de juliette",
            // Words of German and English, or of another language.
            "places we may visit",
            "zapatos de marca",
            "photos from mars",
            "the van may break",
            "the march in may 2024",
        ] {
            assert_eq!(span(none, now), None, "{none}");
        }
    }

    #[test]
    fn ordinary_relative_times_name_their_days() {
        let now = on(2026, 12, 22); // a Tuesday
        let week = Some(((2026, 12, 14), (2026, 12, 21)));
        for q in [
            "letzte woche",
            "vorige woche",
            "mail von letzter woche",
            "last week",
            "vor einer woche",
            "a week ago",
            "la semaine dernière",
            "la semana pasada",
            "la settimana scorsa",
            "a semana passada",
            "vorige week",
            "afgelopen week",
            "zdjęcia z zeszłego tygodnia",
        ] {
            assert_eq!(span(q, now), week, "{q}");
        }
        for (q, want) in [
            ("diese woche", ((2026, 12, 21), (2026, 12, 23))),
            ("this week", ((2026, 12, 21), (2026, 12, 23))),
            ("fotos letztes wochenende", ((2026, 12, 19), (2026, 12, 21))),
            ("photos from last weekend", ((2026, 12, 19), (2026, 12, 21))),
            ("dieses wochenende", ((2026, 12, 26), (2026, 12, 28))),
            ("letzten monat", ((2026, 11, 1), (2026, 12, 1))),
            ("last month", ((2026, 11, 1), (2026, 12, 1))),
            ("diesen monat", ((2026, 12, 1), (2026, 12, 23))),
            ("le mois dernier", ((2026, 11, 1), (2026, 12, 1))),
            ("el mes pasado", ((2026, 11, 1), (2026, 12, 1))),
            ("vorige maand", ((2026, 11, 1), (2026, 12, 1))),
            ("letztes jahr", ((2025, 1, 1), (2026, 1, 1))),
            ("last year", ((2025, 1, 1), (2026, 1, 1))),
            ("l'anno scorso", ((2025, 1, 1), (2026, 1, 1))),
            ("o ano passado", ((2025, 1, 1), (2026, 1, 1))),
            ("vorgestern", ((2026, 12, 20), (2026, 12, 21))),
            ("the day before yesterday", ((2026, 12, 20), (2026, 12, 21))),
            ("heute", ((2026, 12, 22), (2026, 12, 23))),
            ("ayer", ((2026, 12, 21), (2026, 12, 22))),
            ("hoje", ((2026, 12, 22), (2026, 12, 23))),
            ("wczoraj", ((2026, 12, 21), (2026, 12, 22))),
            ("vor zwei wochen", ((2026, 12, 7), (2026, 12, 14))),
            ("two weeks ago", ((2026, 12, 7), (2026, 12, 14))),
            ("vor 3 tagen", ((2026, 12, 19), (2026, 12, 20))),
            ("vor einem monat", ((2026, 11, 1), (2026, 12, 1))),
            ("2 years ago", ((2024, 1, 1), (2025, 1, 1))),
            ("letzten montag", ((2026, 12, 21), (2026, 12, 22))),
            ("last tuesday", ((2026, 12, 15), (2026, 12, 16))),
            ("letzten freitag", ((2026, 12, 18), (2026, 12, 19))),
            ("screenshot from january", ((2026, 1, 1), (2026, 2, 1))),
            ("fotos vom januar", ((2026, 1, 1), (2026, 2, 1))),
            ("since yesterday", ((2026, 12, 21), (2026, 12, 23))),
            ("was ist neu seit gestern", ((2026, 12, 21), (2026, 12, 23))),
            ("lamps since last week", ((2026, 12, 14), (2026, 12, 23))),
            ("seit montag", ((2026, 12, 21), (2026, 12, 23))),
            ("since friday", ((2026, 12, 18), (2026, 12, 23))),
        ] {
            assert_eq!(span(q, now), Some(want), "{q}");
        }
        for none in [
            "last will",
            "letzter wille",
            "mes derniers fichiers",
            "two weeks",
            "vor zwei",
            "montag",
            "weekend plans",
            "letzte rechnung",
            "the last day",
            "ce document",
            "dit is het",
            "seit 2019",
            "since then",
            "the first since",
            "since since since",
        ] {
            assert_eq!(span(none, now), None, "{none}");
        }
        // However often it is typed, the answer comes at once.
        assert_eq!(span(&"since ".repeat(400), now), None);
    }

    #[test]
    fn a_picture_or_a_mail_tells_its_own_day() {
        assert_eq!(
            named_day(b"Bilder/Handy/IMG_20251226_141784.jpg"),
            Some(days(2025, 12, 26))
        );
        assert_eq!(
            named_day(b"WhatsApp/IMG-20251125-WA0038.jpg"),
            Some(days(2025, 11, 25))
        );
        assert_eq!(
            named_day(b"Screenshot 2025-09-02.png"),
            Some(days(2025, 9, 2))
        );
        assert_eq!(named_day(b"Scan_123456789.pdf"), None);
        assert_eq!(named_day(b"IMG_0001.jpg"), None);
        assert_eq!(
            mail_day("Quote\nFrom: Gareth <g@example> · 2024-11-09\nHi"),
            Some(days(2024, 11, 9))
        );
        assert_eq!(
            mail_day("Note\nDate: 2025-01-31\nHi"),
            Some(days(2025, 1, 31))
        );
        assert_eq!(mail_day("From the hill · 2024"), None);
    }
}
