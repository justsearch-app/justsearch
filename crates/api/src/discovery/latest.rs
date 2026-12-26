//! "the latest payslip", "erste rechnung vodafone", "ältester mietvertrag":
//! a word asking for the newest or the oldest of the files that answer.
//!
//! It only changes the order among the first files: one dated later (or
//! earlier) moves up past files that hold as many of the question's
//! words, never past one holding more; a file holding more moves up past one
//! holding fewer. The asking word counts as a word, below the others, so a
//! paper saying "Letzte Mahnung" or "First aid" keeps its worth, but "Erste
//! Hilfe" does not answer "erste gehaltsabrechnung". A paper's
//! date is the date in its name, else its own first date, else the day it
//! was last changed. Words a time phrase takes ("letzte woche") are left to
//! that phrase.
use super::dates;
use jsr_engine::plant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wanted {
    Newest,
    Oldest,
}

const NEWEST: &[&str] = &[
    "latest",
    "newest",
    "last",
    "recent",
    "current",
    "letzte",
    "letzter",
    "letztes",
    "letzten",
    "neueste",
    "neuester",
    "neuestes",
    "neuesten",
    "neuste",
    "neuster",
    "neustes",
    "neusten",
    "aktuell",
    "aktuelle",
    "aktueller",
    "aktuelles",
    "aktuellen",
    "jüngste",
    "jüngster",
    "jüngstes",
    "jüngsten",
    // French, Spanish, Italian, Polish, Dutch, Portuguese
    "dernier",
    "dernière",
    "derniere",
    "derniers",
    "dernières",
    "dernieres",
    "récent",
    "récente",
    "recente",
    "récents",
    "récentes",
    "último",
    "última",
    "ultimo",
    "ultima",
    "últimos",
    "últimas",
    "ultimos",
    "ultimas",
    "reciente",
    "recientes",
    "ultimi",
    "ultime",
    "recenti",
    "attuale",
    "ostatni",
    "ostatnia",
    "ostatnie",
    "ostatniego",
    "ostatnią",
    "ostatniej",
    "najnowszy",
    "najnowsza",
    "najnowsze",
    "najnowszą",
    "aktualny",
    "aktualna",
    "aktualne",
    "laatste",
    "nieuwste",
    "recentste",
    "actuele",
    "huidige",
    "recentes",
    "atual",
];
const OLDEST: &[&str] = &[
    "first",
    "oldest",
    "earliest",
    "erste",
    "erster",
    "erstes",
    "ersten",
    "älteste",
    "ältester",
    "ältestes",
    "ältesten",
    "früheste",
    "frühester",
    "frühestes",
    "frühesten",
    // French, Spanish, Italian, Polish, Dutch, Portuguese
    "première",
    "premières",
    "primera",
    "primero",
    "primeros",
    "primeras",
    "primo",
    "primi",
    "pierwszy",
    "pierwsza",
    "pierwsze",
    "pierwszą",
    "pierwszego",
    "najstarszy",
    "najstarsza",
    "najstarsze",
    "eerste",
    "oudste",
    "primeiro",
    "primeira",
    "primeiros",
    "primeiras",
];

fn wanted(word: &str) -> Option<Wanted> {
    if NEWEST.contains(&word) {
        Some(Wanted::Newest)
    } else if OLDEST.contains(&word) {
        Some(Wanted::Oldest)
    } else {
        None
    }
}

/// What a question asks for, if one of its words asks for the newest or
/// the oldest beside some other telling word. `taken` says which words a
/// time phrase names.
pub(super) fn asked(question: &str, taken: impl Fn(&str) -> bool) -> Option<Wanted> {
    if plant("latest-words-ignored") {
        return None;
    }
    let lower = question.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut found = None;
    for word in &words {
        if let Some(asked) = wanted(word).filter(|_| !taken(word)) {
            if found.is_some_and(|f| f != asked) {
                return None;
            }
            found = Some(asked);
        }
    }
    let other = words
        .iter()
        .any(|w| wanted(w).is_none() && !taken(w) && crate::kinds::telling(w));
    found.filter(|_| other)
}

pub(super) const DAY: i128 = 86_400_000_000_000;

/// The civil date of a day since 1970-01-01.
pub(super) fn civil(days: i64) -> (u16, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    ((yoe + era * 400 + i64::from(month <= 2)) as u16, month, day)
}

/// A name without its extension: "Factura enero 2026.pdf", "Bolletta Enel
/// 02-2026.pdf". A year ("vom 12.03.2024") or a month ("3.mai") after the
/// last dot is no extension.
fn without_extension(text: &str) -> &str {
    match text.rsplit_once('.') {
        Some((stem, ext))
            if (1..=5).contains(&ext.len())
                && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                && ext.bytes().any(|b| b.is_ascii_alphabetic())
                && dates::month(ext).is_none()
                && !plant("latest-name-extension-kept") =>
        {
            stem
        }
        _ => text,
    }
}

/// A date written in `text`: its first day, else its first month, else
/// its first year standing alone.
pub(super) fn written(text: &str) -> Option<(u16, u8, u8)> {
    let text = without_extension(text);
    if let Some(day) = year_first(text) {
        return Some(day);
    }
    if let Some(date) = dates::dates(text).first() {
        return Some(date.key());
    }
    if let Some(month) = dates::months(text, false).first() {
        return Some(month.key());
    }
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|run| run.len() == 4)
        .filter_map(|run| run.parse::<u16>().ok())
        .find(|year| (1970..=2100).contains(year))
        .map(|year| (year, 0, 0))
}

/// A date written year first, as names write it: "2025-11", "2025_11_04",
/// "20251104".
fn year_first(text: &str) -> Option<(u16, u8, u8)> {
    let bytes = text.as_bytes();
    let number = |at: usize, len: usize| -> Option<u16> {
        let part = bytes.get(at..at + len)?;
        part.iter()
            .all(u8::is_ascii_digit)
            .then(|| part.iter().fold(0u16, |n, d| n * 10 + u16::from(d - b'0')))
    };
    for at in 0..bytes.len() {
        if at > 0 && bytes[at - 1].is_ascii_digit() {
            continue;
        }
        let Some(year) = number(at, 4).filter(|y| (1970..=2100).contains(y)) else {
            continue;
        };
        let mut next = at + 4;
        let separated = matches!(bytes.get(next), Some(b'-' | b'_' | b'.'));
        if separated {
            next += 1;
        }
        let Some(month) = number(next, 2).filter(|m| (1..=12).contains(m)) else {
            continue;
        };
        next += 2;
        let mut day = 0;
        let sep = matches!(bytes.get(next), Some(b'-' | b'_' | b'.'));
        if sep == separated
            && let Some(d) = number(next + usize::from(sep), 2).filter(|d| (1..=31).contains(d))
            && !bytes
                .get(next + usize::from(sep) + 2)
                .is_some_and(u8::is_ascii_digit)
        {
            day = d;
        } else if bytes.get(next).is_some_and(u8::is_ascii_digit) {
            continue;
        }
        return Some((year, month as u8, day as u8));
    }
    None
}

/// How much of a paper's text is read for its own date.
pub(super) const HEAD: usize = 600;

/// The order of the first `n` results: each moves up past the results
/// above it at the same level that hold fewer of the question's words, or
/// as many and are older (or newer, for the oldest). `date` gives a
/// result's date.
pub(super) fn reorder<E>(
    n: usize,
    level: impl Fn(usize) -> usize,
    count: impl Fn(usize) -> usize,
    mut date: impl FnMut(usize) -> Result<Option<(u16, u8, u8)>, E>,
    asked: Wanted,
) -> Result<Vec<usize>, E> {
    let mut known: Vec<Option<Option<(u16, u8, u8)>>> = vec![None; n];
    let mut dated = |i: usize| -> Result<Option<(u16, u8, u8)>, E> {
        if let Some(day) = known[i] {
            return Ok(day);
        }
        let day = date(i)?;
        known[i] = Some(day);
        Ok(day)
    };
    let mut placed: Vec<usize> = Vec::with_capacity(n);
    for i in 0..n {
        let mut at = placed.len();
        while at > 0 {
            let j = placed[at - 1];
            if level(j) != level(i) || count(j) > count(i) {
                break;
            }
            // The asking word alone, "Das letzte Einhorn" for "letzte
            // rechnung vodafone", answers less than the other words.
            if count(j) < count(i) && !plant("latest-fewer-words-kept") {
                at -= 1;
                continue;
            }
            let (Some(mine), Some(theirs)) = (dated(i)?, dated(j)?) else {
                break;
            };
            let later = match asked {
                Wanted::Newest => mine > theirs,
                Wanted::Oldest => mine < theirs,
            };
            if !later {
                break;
            }
            at -= 1;
        }
        placed.insert(at, i);
    }
    Ok(placed)
}

/// Whether a word asks for the newest or the oldest.
pub(super) fn asks(word: &str) -> bool {
    wanted(&word.to_lowercase()).is_some()
}

/// Whether a word asks for the newest.
pub(super) fn newest(word: &str) -> bool {
    wanted(&word.to_lowercase()) == Some(Wanted::Newest)
}

#[cfg(test)]
mod tests {
    use super::{Wanted, asked, without_extension, written};

    #[test]
    fn the_latest_or_the_first_is_asked_in_six_more_languages() {
        for q in [
            "dernière facture edf",
            "derniere facture",
            "última factura luz",
            "ultima bolletta",
            "ostatnia faktura",
            "laatste factuur",
            "última fatura",
        ] {
            assert_eq!(asked(q, |_| false), Some(Wanted::Newest), "{q}");
        }
        for q in [
            "première fiche de paie",
            "primera nómina",
            "pierwsza umowa",
            "eerste loonstrook",
            "primeiro recibo",
        ] {
            assert_eq!(asked(q, |_| false), Some(Wanted::Oldest), "{q}");
        }
        // Names and words of other languages stay words.
        for q in [
            "premier inn booking",
            "prima rechnung",
            "actual costs",
            "premiere pro project",
            "premiere theater karten",
            "python primer notes",
        ] {
            assert_eq!(asked(q, |_| false), None, "{q}");
        }
    }

    #[test]
    fn a_month_in_a_name_is_read_before_its_extension() {
        assert_eq!(
            written("Factura Iberdrola enero 2026.pdf"),
            Some((2026, 1, 0))
        );
        assert_eq!(
            written("Eneco termijnnota november 2026.pdf"),
            Some((2026, 11, 0))
        );
        assert_eq!(written("Bolletta Enel 02-2026.pdf"), Some((2026, 2, 0)));
        assert_eq!(written("Rechnung März 2026.pdf"), Some((2026, 3, 0)));
        assert_eq!(written("Lebenslauf 2024.docx"), Some((2024, 0, 0)));
        // A year or a month after the last dot is no extension.
        assert_eq!(written("Rechnung vom 12.03.2024"), Some((2024, 3, 12)));
        assert_eq!(written("Kontoauszug 31.12.2025"), Some((2025, 12, 31)));
        assert_eq!(without_extension("Termin 3.mai"), "Termin 3.mai");
        assert_eq!(without_extension("Termin 3.Mai"), "Termin 3.Mai");
        assert_eq!(without_extension("Vertrag v2.1"), "Vertrag v2.1");
        assert_eq!(without_extension("Brief.docx"), "Brief");
        assert_eq!(written("Abrechnung 03.2025"), Some((2025, 3, 0)));
    }

    #[test]
    fn a_date_is_read_from_a_name_or_a_paper() {
        assert_eq!(written("Rechnung 2025-11.txt"), Some((2025, 11, 0)));
        assert_eq!(written("Lebenslauf_2024.txt"), Some((2024, 0, 0)));
        assert_eq!(written("IMG_20251104_181502.jpg"), Some((2025, 11, 4)));
        assert_eq!(written("Council Tax 2025-26.txt"), Some((2025, 0, 0)));
        assert_eq!(written("Statement 4471-02.txt"), None);
        assert_eq!(
            written("Northern Bank statement 4471, period ending 31 January 2025."),
            Some((2025, 1, 31))
        );
        assert_eq!(
            written("Kontoauszug Nr. 8 vom 31.10.2025\\nGirokonto"),
            Some((2025, 10, 31))
        );
    }
}
