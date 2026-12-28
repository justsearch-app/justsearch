//! A sum of money is a fact, however it was written. "47 euro" names the
//! same amount as "Total 47.00 EUR", "€47" or "47,- €", but not 847 euros,
//! 47.50 EUR, $47 or shelf 47.

use jsr_engine::{Index, SearchFilter, SearchOrder, WordList, plant};
use std::collections::{BTreeMap, BTreeSet};

/// Files read for their amounts for each spelling of the digits, in rank
/// order. A typed key must not wait on a whole library.
const READS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Amount {
    /// The value in hundredths; 47 and 47.00 are the same amount.
    cents: u64,
    currency: &'static str,
}

impl Amount {
    /// The value in hundredths.
    pub(super) fn cents(&self) -> u64 {
        self.cents
    }

    /// A whole number that can be a year, 1900 to 2099.
    pub(super) fn year_like(&self) -> bool {
        self.cents.is_multiple_of(100)
            && (190_000..210_000).contains(&self.cents)
            && !plant("amounts-years-are-sums")
    }

    /// Digits any written form of this sum contains: its last whole group.
    pub(super) fn needle(&self) -> String {
        (self.cents / 100 % 1000).to_string()
    }

    /// The indexed words of each way to write this amount's digits: "2400"
    /// and "2,400" are the words 2400 and 2 400. Cents follow when not zero.
    pub(super) fn spellings(&self) -> Vec<Vec<String>> {
        let whole = (self.cents / 100).to_string();
        let mut grouped = Vec::new();
        let head = whole.len() % 3;
        if head != 0 {
            grouped.push(whole[..head].to_owned());
        }
        for at in (head..whole.len()).step_by(3) {
            grouped.push(whole[at..at + 3].to_owned());
        }
        let mut all = vec![vec![whole]];
        if grouped.len() > 1 {
            all.push(grouped);
        }
        let cents = self.cents % 100;
        if cents != 0 {
            for spelling in &mut all {
                spelling.push(format!("{cents:02}"));
            }
        }
        all
    }
}

// Lowercase words and symbols beside a number, and the currency they name.
const CURRENCIES: &[(&str, &str)] = &[
    ("€", "EUR"),
    ("eur", "EUR"),
    ("euro", "EUR"),
    ("euros", "EUR"),
    ("eura", "EUR"),
    ("$", "USD"),
    ("us$", "USD"),
    ("usd", "USD"),
    ("dollar", "USD"),
    ("dollars", "USD"),
    ("dólar", "USD"),
    ("dólares", "USD"),
    ("dolar", "USD"),
    ("dolara", "USD"),
    ("£", "GBP"),
    ("gbp", "GBP"),
    ("pound", "GBP"),
    ("pounds", "GBP"),
    ("pfund", "GBP"),
    ("livres", "GBP"),
    ("libras", "GBP"),
    ("funti", "GBP"),
    ("chf", "CHF"),
    ("fr.", "CHF"),
    ("sfr.", "CHF"),
    ("sfr", "CHF"),
    ("franken", "CHF"),
    ("¥", "JPY"),
    ("jpy", "JPY"),
    ("yen", "JPY"),
    ("kn", "HRK"),
    ("kuna", "HRK"),
    ("kuna.", "HRK"),
    ("kune", "HRK"),
    ("hrk", "HRK"),
    ("sek", "SEK"),
    ("nok", "NOK"),
    ("dkk", "DKK"),
    ("pln", "PLN"),
    ("zł", "PLN"),
    ("czk", "CZK"),
    ("kč", "CZK"),
    ("cad", "CAD"),
    ("aud", "AUD"),
];

/// Whether a word names a currency.
pub(super) fn names_currency(word: &str) -> bool {
    currency(word).is_some()
}

fn currency(word: &str) -> Option<&'static str> {
    let word = word.to_lowercase();
    CURRENCIES
        .iter()
        .find(|(spelling, _)| *spelling == word)
        .map(|(_, code)| *code)
}

fn symbol(c: char) -> bool {
    matches!(c, '€' | '$' | '£' | '¥')
}

fn gap(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{a0}' | '\u{202f}' | '\u{2009}')
}

/// The amounts with a currency named right beside them, in the order written.
pub(super) fn amounts(text: &str) -> Vec<Amount> {
    let mut found = Vec::new();
    numbers(text, |cents, _, currencies, _| {
        for currency in currencies {
            let amount = Amount { cents, currency };
            if !found.contains(&amount) {
                found.push(amount);
            }
        }
    });
    found
}

/// Each whole number written, standing clear of letters and larger numbers,
/// with its value in hundredths, whether it has cents, and the currencies
/// named beside it.
fn numbers(text: &str, mut each: impl FnMut(u64, bool, Vec<&'static str>, (usize, usize))) {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].1;
        if !c.is_ascii_digit() || i > 0 && joined_before(&chars, i) {
            i += 1;
            continue;
        }
        let start = i;
        let (end, value) = number(&chars, start);
        i = end.max(start + 1);
        let Some((cents, end)) = value else { continue };
        if !ends_cleanly(&chars, end) {
            continue;
        }
        // Two digits after a last comma or point: "412,80", "53.80".
        let digits = &text[chars[start].0..chars.get(end).map_or(text.len(), |c| c.0)];
        let decimal = digits.rfind(['.', ',']).is_some_and(|at| {
            digits.len() - at == 3 && digits[at + 1..].bytes().all(|b| b.is_ascii_digit())
        });
        let mut currencies = Vec::new();
        currencies.extend(before(text, &chars, start));
        currencies.extend(after(text, &chars, end));
        each(cents, decimal, currencies, (start, end));
    }
}

/// The sums a question asks: with a currency beside them, or written with
/// cents and no currency, "412,80", as a sum in any currency.
pub(super) fn asked(question: &str) -> Vec<Amount> {
    let mut found = Vec::new();
    numbers(question, |cents, decimal, currencies, _| {
        if currencies.is_empty() && decimal && !plant("discovery-cents-are-words") {
            found.push(Amount {
                cents,
                currency: ANY,
            });
        }
        for currency in currencies {
            found.push(Amount { cents, currency });
        }
    });
    found.dedup();
    found
}

/// Whether a question names a sum in words: "betrag 2024", "total 2024".
pub(super) fn names_a_sum(question: &str) -> bool {
    const SUM: &[&str] = &[
        "betrag",
        "summe",
        "gesamtbetrag",
        "rechnungsbetrag",
        "amount",
        "total",
        "sum",
    ];
    question
        .split_whitespace()
        .any(|word| SUM.contains(&word.to_lowercase().as_str()))
}

/// Numbers of three or more digits typed alone, "maler 1428": a sum may be
/// remembered without cents while the paper writes "1.428,00 EUR" or
/// "4.105,50 EUR".
pub(super) fn bare(question: &str) -> Vec<Amount> {
    let mut found = Vec::new();
    for word in question.split_whitespace() {
        if word.len() >= 3
            && word.len() <= 15
            && !word.starts_with('0')
            && word.bytes().all(|b| b.is_ascii_digit())
            && let Ok(whole) = word.parse::<u64>()
        {
            let amount = Amount {
                cents: whole * 100,
                currency: ANY,
            };
            if !found.contains(&amount) {
                found.push(amount);
            }
        }
    }
    found
}

/// The sums a question writes with cents and no currency, as typed.
pub(super) fn typed_sums(question: &str) -> Vec<String> {
    let mut found = Vec::new();
    let chars: Vec<(usize, char)> = question.char_indices().collect();
    numbers(question, |_, decimal, currencies, (start, end)| {
        if decimal && currencies.is_empty() {
            let from = chars[start].0;
            let to = chars.get(end).map_or(question.len(), |c| c.0);
            found.push(question[from..to].to_owned());
        }
    });
    found
}

/// The text writes the sum as typed, standing alone: "412,80" in "von
/// 412,80 Euro", not in "3.412,80".
pub(super) fn written_as(text: &str, typed: &str) -> bool {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = false;
    numbers(text, |_, _, _, (start, end)| {
        let from = chars[start].0;
        let to = chars.get(end).map_or(text.len(), |c| c.0);
        found |= &text[from..to] == typed;
    });
    found
}

/// The currency of a sum asked without one.
const ANY: &str = "";

// A digit right after a letter, a digit or a code joiner belongs to a word,
// a part number or a larger number, not to an amount.
fn joined_before(chars: &[(usize, char)], i: usize) -> bool {
    let prev = chars[i - 1].1;
    if prev.is_alphanumeric() {
        return !symbol(prev);
    }
    if matches!(prev, '-' | '/' | '.' | ',' | '\'' | '_' | '#') {
        return i >= 2 && chars[i - 2].1.is_alphanumeric();
    }
    false
}

/// Read digits and separators from `start`. Returns where reading stopped and,
/// for a well-formed number, its value in hundredths and the end of its text.
fn number(chars: &[(usize, char)], start: usize) -> (usize, Option<(u64, usize)>) {
    let mut groups: Vec<String> = Vec::new();
    let mut seps: Vec<char> = Vec::new();
    let mut i = start;
    loop {
        let mut group = String::new();
        while i < chars.len() && chars[i].1.is_ascii_digit() {
            group.push(chars[i].1);
            i += 1;
        }
        groups.push(group);
        let Some(&(_, sep)) = chars.get(i) else { break };
        let digits_after = chars[i + 1..]
            .iter()
            .take_while(|(_, c)| c.is_ascii_digit())
            .count();
        let accepted = match sep {
            '.' | ',' | '\'' => digits_after > 0,
            // A space separates thousands only before exactly three digits.
            c if gap(c) => {
                digits_after == 3
                    && groups.last().is_some_and(|g| g.len() <= 3)
                    && seps.iter().all(|s| gap(*s))
            }
            _ => false,
        };
        if !accepted {
            break;
        }
        seps.push(sep);
        i += 1;
    }
    let end = i;
    // "60,-" and "60.–" say whole euros.
    let mut stop = end;
    if matches!(chars.get(end).map(|c| c.1), Some('.' | ','))
        && matches!(chars.get(end + 1).map(|c| c.1), Some('-' | '–'))
    {
        stop = end + 2;
    }
    (end, value(&groups, &seps).map(|cents| (cents, stop)))
}

fn value(groups: &[String], seps: &[char]) -> Option<u64> {
    let (whole, whole_seps, cents) = match (groups.split_last(), seps.last()) {
        (Some((last, rest)), Some(&sep))
            if matches!(sep, '.' | ',') && (1..=2).contains(&last.len()) =>
        {
            let cents: u64 = format!("{last:0<2}").parse().ok()?;
            (rest, &seps[..seps.len() - 1], cents)
        }
        _ => (groups, seps, 0),
    };
    let first = whole.first()?;
    if whole.len() > 1 {
        let sep = whole_seps[0];
        if !(1..=3).contains(&first.len())
            || whole[1..].iter().any(|g| g.len() != 3)
            || whole_seps
                .iter()
                .any(|&s| s != sep && !(gap(s) && gap(sep)))
            || (whole_seps.len() < seps.len() && seps.last() == Some(&sep))
        {
            return None;
        }
    }
    let digits: String = whole.concat();
    if digits.is_empty() || digits.len() > 15 {
        return None;
    }
    digits
        .parse::<u64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(cents)
}

// Not a part code, percentage, date, time or a number running into a word.
fn ends_cleanly(chars: &[(usize, char)], end: usize) -> bool {
    let Some(&(_, next)) = chars.get(end) else {
        return true;
    };
    let then = chars.get(end + 1).map(|c| c.1);
    match next {
        '%' => false,
        '-' | '/' | ':' | '.' | ',' | '_' => !then.is_some_and(char::is_alphanumeric),
        c if c.is_alphanumeric() => {
            // "47EUR" and "47€" are fine; "47kg" and "47B" are not.
            let word: String = chars[end..]
                .iter()
                .map(|c| c.1)
                .take_while(|c| c.is_alphabetic())
                .collect();
            currency(&word).is_some()
        }
        _ => true,
    }
}

fn before(text: &str, chars: &[(usize, char)], start: usize) -> Option<&'static str> {
    let mut i = start;
    let mut spaces = 0;
    while i > 0 && gap(chars[i - 1].1) && spaces < 3 {
        i -= 1;
        spaces += 1;
    }
    if i == 0 {
        return None;
    }
    let end = chars[i - 1];
    if symbol(end.1) {
        return currency(&end.1.to_string());
    }
    let mut j = i;
    while j > 0 && (chars[j - 1].1.is_alphabetic() || chars[j - 1].1 == '$') {
        j -= 1;
    }
    if j == i || j > 0 && chars[j - 1].1.is_alphanumeric() {
        return None;
    }
    let to = chars.get(i).map_or(text.len(), |c| c.0);
    currency(text[chars[j].0..to].trim_end_matches(gap))
}

fn after(text: &str, chars: &[(usize, char)], end: usize) -> Option<&'static str> {
    let mut i = end;
    let mut spaces = 0;
    while i < chars.len() && gap(chars[i].1) && spaces < 3 {
        i += 1;
        spaces += 1;
    }
    let first = chars.get(i)?.1;
    if symbol(first) {
        return currency(&first.to_string());
    }
    let mut j = i;
    while j < chars.len() && chars[j].1.is_alphabetic() {
        j += 1;
    }
    if j == i {
        return None;
    }
    let to = chars.get(j).map_or(text.len(), |c| c.0);
    let word = &text[chars[i].0..to];
    if j < chars.len() && chars[j].1 == '.' {
        let dotted = &text[chars[i].0..chars[j].0 + 1];
        if let Some(code) = currency(dotted) {
            return Some(code);
        }
    }
    if chars.get(j).is_some_and(|c| c.1.is_numeric()) {
        return None;
    }
    currency(word)
}

/// Whether a file holds every asked amount, in its text or its name.
pub(super) fn holds(name: &str, text: Option<&str>, asked: &[Amount]) -> bool {
    if asked.is_empty() {
        return true;
    }
    let mut held = Vec::new();
    let mut written = Vec::new();
    let mut read = |text: &str| {
        held.extend(amounts(text));
        if asked.iter().any(|a| a.currency == ANY) {
            numbers(text, |cents, _, _, _| written.push(cents));
        }
    };
    read(stem(name));
    if let Some(text) = text {
        read(text);
    }
    asked
        .iter()
        .all(|a| held.contains(a) || a.currency == ANY && written.contains(&a.cents))
}

/// How a file holds the asked sums: 2 each as asked, 1 when one asked as a
/// whole number of at least three digits is written with other cents
/// ("4105 euro" in "4.105,50 EUR", "4105,50" or "4,105.50"), else 0.
pub(super) fn holds_level(name: &str, text: Option<&str>, asked: &[Amount]) -> u8 {
    if asked.is_empty() {
        return 2;
    }
    let mut held = Vec::new();
    let mut written = Vec::new();
    let any = asked.iter().any(|a| a.currency == ANY);
    let mut read = |text: &str| {
        held.extend(amounts(text));
        if any {
            numbers(text, |cents, _, _, _| written.push(cents));
        }
    };
    read(stem(name));
    if let Some(text) = text {
        read(text);
    }
    let exact = |a: &Amount| held.contains(a) || a.currency == ANY && written.contains(&a.cents);
    if asked.iter().all(exact) {
        return 2;
    }
    if plant("amounts-whole-needs-cents") {
        return 0;
    }
    u8::from(asked.iter().all(|a| {
        let whole = a.cents / 100;
        exact(a)
            || a.cents % 100 == 0
                && whole >= 100
                && (held
                    .iter()
                    .any(|h| h.currency == a.currency && h.cents / 100 == whole)
                    || a.currency == ANY && written.iter().any(|c| c / 100 == whole))
    }))
}

/// The root and path of each file holding the asked facts, with how
/// closely it holds them: 2 as asked, 1 only as a day in an asked month.
pub(super) type Holders = BTreeMap<(Vec<u8>, Vec<u8>), u8>;

/// The files that hold every asked fact (sum or day), however written,
/// and the word list with those it lacked added after its own. Files that
/// only share a number never join the list. Each spelling is searched as a
/// phrase and its best matches are read in rank order.
pub(super) fn holders<'a>(
    index: &'a Index,
    list: WordList<'a>,
    spellings: Vec<Vec<String>>,
    holds: impl Fn(&str, Option<&str>) -> u8,
    filter: &SearchFilter,
    current: &impl Fn() -> bool,
) -> Result<(WordList<'a>, Holders), crate::SearchError> {
    let mut keys = BTreeSet::new();
    let mut found = BTreeMap::new();
    let mut words = Vec::new();
    let texts: Vec<String> = spellings
        .iter()
        .map(|spelling| spelling.join(" "))
        .collect();
    let held = index.held_spellings(&texts)?;
    let (spellings, questions): (Vec<_>, Vec<_>) = spellings
        .into_iter()
        .zip(held)
        .filter(|(_, held)| *held)
        .map(|(spelling, _)| {
            let question = match spelling.as_slice() {
                [one] => one.clone(),
                many => format!("\"{}\"", many.join(" ")),
            };
            (spelling, question)
        })
        .unzip();
    if questions.is_empty() || !current() {
        return Ok((list, BTreeMap::new()));
    }
    let lists = index.rank_filtered_questions(&questions, filter, READS)?;
    let mut read = BTreeSet::new();
    for (spelling, matches) in spellings.into_iter().zip(&lists) {
        if !current() {
            break;
        }
        let mut found_here = false;
        for (rank, (root, path)) in matches.locations().enumerate() {
            // Each file is read once, whichever spelling found it.
            if !read.insert(matches.place_key(rank)) || !current() {
                continue;
            }
            let name = String::from_utf8_lossy(basename(path));
            // A name holding all as asked needs no reading.
            let named = holds(&name, None);
            let holder = if named == 2 {
                named
            } else {
                match matches.served_text(rank, |text| holds(&name, Some(text)))? {
                    Some(holder) => holder,
                    None => named,
                }
            };
            if holder > 0 {
                keys.insert(matches.place_key(rank).to_vec());
                found.insert((root.to_vec(), path.to_vec()), holder);
                found_here = true;
            }
        }
        // Only spellings some holder uses rank the added files, so the
        // ranking stays within the parser's word limit.
        if found_here {
            for word in spelling {
                if !words.contains(&word) {
                    words.push(word);
                }
            }
        }
    }
    if keys.is_empty() || !current() {
        return Ok((list, BTreeMap::new()));
    }
    let more = index.rank_words(
        &words.join(" "),
        jsr_engine::Within {
            allowed: Some(&keys),
            mails: filter.mails().as_ref(),
        },
        SearchOrder::Relevance,
        keys.len(),
    )?;
    Ok((list.append_missing(more)?, found))
}

/// The files among the first `first` of the list that hold the asked
/// facts. A month is written in far more files than a sum or a day, so it
/// is looked for only where the question's other words already led.
pub(super) fn holders_among(
    list: &WordList<'_>,
    first: usize,
    years: &[String],
    holds: impl Fn(&str, Option<&str>) -> u8,
    current: &impl Fn() -> bool,
) -> Result<Holders, crate::SearchError> {
    let mut found = BTreeMap::new();
    for (rank, (root, path)) in list.locations().enumerate().take(first) {
        if !current() {
            break;
        }
        let name = String::from_utf8_lossy(path);
        let named = holds(&name, None);
        // Only a text holding the year can name the month.
        let holder = if named == 2
            || !list
                .matching_words(rank)
                .any(|w| years.iter().any(|y| y == w))
        {
            named
        } else {
            list.served_text(rank, |text| holds(&name, Some(text)))?
                .unwrap_or(named)
        };
        if holder > 0 {
            found.insert((root.to_vec(), path.to_vec()), holder);
        }
    }
    Ok(found)
}

/// The last part of a recorded path.
pub(super) fn basename(path: &[u8]) -> &[u8] {
    path.rsplit(|&b| b == b'/').next().unwrap_or(path)
}

/// A file name without a short extension, so that "47 EUR.pdf" or
/// "Scan_2026-03-03.pdf" end where the name does.
pub(super) fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty()
                && (1..=5).contains(&extension.len())
                && extension.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            stem
        }
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eur(cents: u64) -> Amount {
        Amount {
            cents,
            currency: "EUR",
        }
    }

    #[test]
    fn the_same_sum_however_written() {
        for (text, cents) in [
            ("47 euro", 4700),
            ("EUR 47", 4700),
            ("€47", 4700),
            ("47 €", 4700),
            ("Total 47.00 EUR paid", 4700),
            ("verkauft für 47,- €", 4700),
            ("Gesamtbetrag: 1.249,50 €", 124_950),
            ("€1,249.50", 124_950),
            ("1249,50 Euro", 124_950),
            ("Amount due: €2,400.00", 240_000),
            ("2.400 €", 240_000),
            ("Montant TTC : 3 312,40 €", 331_240),
            ("Ukupno: 86,00 EUR.", 8600),
            ("86 eura", 8600),
            ("47EUR", 4700),
        ] {
            assert_eq!(amounts(text), [eur(cents)], "{text}");
        }
        assert_eq!(
            amounts("Total $139.99 USD"),
            [Amount {
                cents: 13999,
                currency: "USD"
            }]
        );
        assert_eq!(
            amounts("Total CHF 75.50"),
            [Amount {
                cents: 7550,
                currency: "CHF"
            }]
        );
        assert_eq!(
            amounts("Total paid £58.00"),
            [Amount {
                cents: 5800,
                currency: "GBP"
            }]
        );
    }

    #[test]
    fn numbers_that_are_not_the_sum() {
        for text in [
            "shelf 47, return by Friday",
            "rises to 847 euros",
            "Part 47-B12 at 9.80 EUR",
            "Weight 47 kg",
            "47.50 EUR",
            "Fare $47.00",
            "ID 20047 EUR",
            "1,047.00 EUR",
            "47% EUR",
        ] {
            let found = amounts(text);
            assert!(!found.contains(&eur(4700)), "{text}: {found:?}");
        }
        assert_eq!(eur(240_000).spellings(), [vec!["2400"], vec!["2", "400"]]);
        assert_eq!(
            eur(124_950).spellings(),
            [vec!["1249", "50"], vec!["1", "249", "50"]]
        );
        assert_eq!(eur(4700).spellings(), [vec!["47"]]);
        assert!(holds("x.txt", Some("Room 47 costs 5 euro"), &[eur(500)]));
        assert!(!holds("x.txt", Some("Room 47 costs 5 euro"), &[eur(4700)]));
        assert!(!holds(
            "x.txt",
            Some("Aluleiste 1.249,50 mm"),
            &[eur(124_950)]
        ));
        assert!(!holds("x.txt", Some("Preis: 1.249,00 €"), &[eur(124_950)]));
        assert!(holds("Rechnung 47,00 EUR.pdf", None, &[eur(4700)]));
        assert!(holds("Rechnung 47 EUR.pdf", Some("Danke"), &[eur(4700)]));
    }
}
