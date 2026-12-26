//! Other spellings and endings of a typed word, proposed here and kept only
//! if the index holds them. German, English, Russian and Ukrainian, without a
//! dictionary: a wrong proposal is simply absent from the vocabulary.
use std::collections::BTreeSet;

/// A word's other forms, closest first, each once and never the word itself.
pub(super) struct Forms {
    pub spellings: Vec<String>,
    pub endings: Vec<String>,
}

pub(super) fn of(word: &str) -> Forms {
    let spellings = spellings(word);
    let mut seen = BTreeSet::from([word.to_owned()]);
    seen.extend(spellings.iter().cloned());
    let mut endings_found = Vec::new();
    let mut add = |form: String| {
        if seen.insert(form.clone()) {
            endings_found.push(form);
        }
    };
    // Vertraege reaches Vertrag through Verträge, and Haus reaches Haeuser through Häuser.
    let near = if spellings.len() < 8 {
        &spellings[..]
    } else {
        &[]
    };
    for word in std::iter::once(word).chain(near.iter().map(String::as_str)) {
        for form in endings(word) {
            let written = written_out(&form);
            add(form);
            add(written);
        }
    }
    Forms {
        spellings,
        endings: endings_found,
    }
}

fn written_out(word: &str) -> String {
    word.replace('ä', "ae")
        .replace('ö', "oe")
        .replace('ü', "ue")
        .replace('ß', "ss")
}

/// Spellings where the umlauts and ß are written out, or the reverse.
/// A word has few such places. One with more than four gets only the two
/// uniform spellings.
pub(super) fn spellings(word: &str) -> Vec<String> {
    // Each part is either fixed text or a place with two spellings.
    let mut places = Vec::new();
    let mut parts: Vec<(String, Option<&str>)> = Vec::new();
    let mut rest = word;
    let mut before = None;
    while let Some(c) = rest.chars().next() {
        let pair = [("ä", "ae"), ("ö", "oe"), ("ü", "ue"), ("ß", "ss")]
            .into_iter()
            .find_map(|(one, two)| {
                if rest.starts_with(one) {
                    Some((one, two))
                // "neue", "Bauer" and "Quelle" hold no umlaut.
                } else if rest.starts_with(two)
                    && !(two == "ue" && matches!(before, Some('a' | 'e' | 'q' | 'ä')))
                {
                    Some((two, one))
                } else {
                    None
                }
            });
        let taken = if let Some((here, other)) = pair {
            places.push(parts.len());
            parts.push((here.to_owned(), Some(other)));
            here.len()
        } else {
            parts.push((c.to_string(), None));
            c.len_utf8()
        };
        before = rest[..taken].chars().next_back();
        rest = &rest[taken..];
    }
    let write = |choose: &dyn Fn(usize, &str) -> bool| {
        let mut out = String::new();
        for (i, (here, other)) in parts.iter().enumerate() {
            out.push_str(match other {
                Some(other) if choose(i, here) => other,
                _ => here,
            });
        }
        out
    };
    let mut found = Vec::new();
    if places.len() <= 4 {
        for set in 1..1usize << places.len() {
            found.push(write(&|i, _| {
                places
                    .iter()
                    .position(|&p| p == i)
                    .is_some_and(|bit| set & (1 << bit) != 0)
            }));
        }
    } else {
        found.push(write(&|_, here| here.is_ascii()));
        found.push(write(&|_, here| !here.is_ascii()));
    }
    found.retain(|w| w != word);
    found.dedup();
    found
}

const ENDINGS: [&str; 11] = [
    "ern", "em", "en", "er", "es", "e", "n", "s", "ing", "ed", "ies",
];

/// Words that differ in a common ending, with or without the umlaut of a
/// German plural: Märkte, Markt, Markts. At least three letters stay, and
/// three only with the endings short nouns take: Tage, boxes, Räder.
fn endings(word: &str) -> Vec<String> {
    if word.chars().any(is_cyrillic) {
        return slavic(word);
    }
    let mut stems = Vec::new();
    let mut stem = |s: String, ending: &str| {
        let fits = match s.chars().count() {
            0..3 => false,
            3 => short(&s, ending),
            _ => true,
        };
        if fits && !stems.contains(&s) {
            stems.push(s);
        }
    };
    stem(word.to_owned(), "");
    // "parking" is not "park", but "booking" is "booked": -ing reaches only
    // the -ed form of its stem.
    let mut past = None;
    for ending in ENDINGS {
        let own = match ending {
            "ing" => {
                past = word
                    .strip_suffix("ing")
                    .filter(|rest| rest.chars().count() >= 3)
                    .map(|rest| format!("{rest}ed"));
                true
            }
            // "washer" reaches wash, washing, washed, and "visiter" visite.
            "er" => {
                crate::plant("forms-keep-english-er")
                    && word
                        .strip_suffix("er")
                        .is_some_and(|rest| !rest.ends_with('d') && !rest.contains(['ä', 'ö', 'ü']))
            }
            _ => false,
        };
        if own && !crate::plant("forms-strip-every-ending") {
            continue;
        }
        if let Some(rest) = word.strip_suffix(ending) {
            stem(rest.to_owned(), ending);
            if ending == "ies" {
                stem(format!("{rest}y"), "");
            }
        }
    }
    let mut found: Vec<String> = Vec::new();
    if !crate::plant("forms-strip-every-ending") {
        found.extend(past);
    }
    for stem in stems {
        for base in [Some(stem.clone()), shifted(&stem)].into_iter().flatten() {
            let y = base.strip_suffix('y').map(|s| format!("{s}ies"));
            let three = base.chars().count() == 3;
            let all = std::iter::once(base.clone())
                .chain(
                    ENDINGS[..10]
                        .iter()
                        .filter(|e| !three || short(&base, e))
                        // "Karten", "Vögeln", "Federn", but no word takes it after "io".
                        .filter(|e| **e != "n" || base.ends_with(['e', 'l', 'r']))
                        .map(|e| format!("{base}{e}")),
                )
                .chain(y);
            for form in all {
                if form != word && !found.contains(&form) {
                    found.push(form);
                }
            }
        }
    }
    found
}

fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{400}'..='\u{4ff}')
}

/// Russian and Ukrainian case and number endings of nouns, names and
/// adjectives, longest first.
const SLAVIC: [&str; 54] = [
    "ями", "ами", "ові", "еві", "ого", "ому", "ими", "ых", "их", "ах", "ях", "ам", "ям", "ов",
    "ев", "ей", "ой", "ий", "ый", "ій", "ія", "ії", "ію", "ів", "ия", "ие", "ии", "ию", "ая", "яя",
    "ое", "ее", "ые", "ую", "юю", "ою", "ею", "єю", "ом", "ем", "а", "я", "о", "е", "є", "ы", "и",
    "і", "ї", "у", "ю", "ь", "й", "",
];

/// Words that differ in one such ending: пирожков, пирожки; Ольги, Ольга;
/// врача, врач. At least three letters stay. A vowel that comes and goes
/// (пирожок) is not reached.
fn slavic(word: &str) -> Vec<String> {
    let mut found = Vec::new();
    if crate::plant("forms-no-slavic-endings") {
        return found;
    }
    for ending in SLAVIC {
        let Some(stem) = word.strip_suffix(ending) else {
            continue;
        };
        if stem.chars().count() < 3 || !stem.chars().all(is_cyrillic) {
            continue;
        }
        for other in SLAVIC {
            let form = format!("{stem}{other}");
            if form != word && !found.contains(&form) {
                found.push(form);
            }
        }
    }
    found
}

/// Whether a stem of three letters takes this ending. "er" needs the umlaut of
/// Räder, or "pap" would reach "paper".
fn short(stem: &str, ending: &str) -> bool {
    matches!(ending, "" | "e" | "en" | "es" | "s")
        || matches!(ending, "er" | "ern") && stem.contains(['ä', 'ö', 'ü'])
}

/// The last vowel with its umlaut, or without it. Äpfel, Väter and Gärten
/// carry it before their last syllable.
fn shifted(stem: &str) -> Option<String> {
    let body = ["el", "er", "en"]
        .into_iter()
        .find_map(|end| stem.strip_suffix(end))
        .unwrap_or(stem);
    let (mut at, mut vowel) = body
        .char_indices()
        .rev()
        .find(|(_, c)| "aeiouyäöü".contains(*c))?;
    if matches!(vowel, 'u') && stem[..at].ends_with(['a', 'ä']) {
        (at, vowel) = stem[..at].char_indices().next_back()?;
    }
    let other = match vowel {
        'a' => 'ä',
        'o' => 'ö',
        'u' => 'ü',
        'ä' => 'a',
        'ö' => 'o',
        'ü' => 'u',
        _ => return None,
    };
    let end = at + vowel.len_utf8();
    Some(format!("{}{other}{}", &stem[..at], &stem[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_out_umlauts_go_both_ways_and_mix() {
        let has = |word: &str, other: &str| spellings(word).iter().any(|w| w == other);
        for (a, b) in [
            ("fruehstueck", "frühstück"),
            ("frühstück", "fruehstueck"),
            ("frühstück", "frühstueck"),
            ("strasse", "straße"),
            ("maerz", "märz"),
            ("goethe", "göthe"),
        ] {
            assert!(has(a, b), "{a} {b}");
        }
        for word in ["neue", "bauer", "quelle", "induktion", ""] {
            assert_eq!(spellings(word), Vec::<String>::new(), "{word}");
        }
        // Many places stay bounded.
        assert_eq!(spellings("äöüäöü"), ["aeoeueaeoeue"]);
    }

    #[test]
    fn endings_reach_other_numbers_and_cases() {
        let has = |word: &str, other: &str| endings(word).iter().any(|w| w == other);
        for (a, b) in [
            ("bauernmärkte", "bauernmarkt"),
            ("bauernmarkt", "bauernmärkte"),
            ("häuser", "haus"),
            ("haus", "häuser"),
            ("beweise", "beweises"),
            ("prüfungen", "prüfung"),
            ("booking", "booked"),
            ("booked", "booking"),
            ("raccoons", "raccoon"),
            ("theories", "theory"),
            ("theory", "theories"),
            ("learning", "learned"),
            ("äpfel", "apfel"),
            ("apfel", "äpfel"),
            ("vätern", "vater"),
            ("garten", "gärten"),
            ("züge", "zug"),
            ("zug", "zügen"),
            ("räder", "rad"),
            ("kinder", "kind"),
            ("rad", "räder"),
            ("tage", "tag"),
            ("tag", "tagen"),
            ("boxes", "box"),
        ] {
            assert!(has(a, b), "{a} {b}");
        }
        for (a, b) in [
            ("pap", "paper"),
            ("paper", "pap"),
            ("the", "then"),
            ("parking", "park"),
            ("welding", "weld"),
        ] {
            assert!(!has(a, b), "{a} {b}");
        }
        assert!(endings("ab").is_empty());
        assert!(!has("bauernmarkt", "bauernmarkt"));
        assert!(has("karte", "karten") && !has("induktio", "induktion"));
    }
    #[test]
    fn a_word_in_er_still_reaches_the_forms_of_its_stem() {
        let has = |word: &str, other: &str| endings(word).iter().any(|w| w == other);
        for (a, b) in [
            ("washer", "wash"),
            ("washer", "washing"),
            ("washer", "washed"),
            ("vacciner", "vaccin"),
            ("visiter", "visit"),
            ("visiter", "visites"),
            ("visiter", "visite"),
        ] {
            assert!(has(a, b), "{a} {b}");
        }
    }
    #[test]
    fn spelling_and_ending_combine_and_nothing_repeats() {
        for (a, b) in [
            ("haeuser", "haus"),
            ("haus", "haeuser"),
            ("vertraege", "vertrag"),
            ("vertrag", "vertraege"),
            ("buecher", "buch"),
            ("pruefungen", "prüfung"),
            ("prüfung", "pruefungen"),
        ] {
            let forms = of(a);
            let all: Vec<_> = forms.spellings.iter().chain(&forms.endings).collect();
            assert!(all.iter().any(|w| *w == b), "{a} {b}");
            assert!(all.iter().all(|w| *w != a), "{a}");
            let distinct: BTreeSet<_> = all.iter().collect();
            assert_eq!(distinct.len(), all.len(), "{a}");
            assert!(all.len() < 600, "{a} {}", all.len());
        }
    }
    #[test]
    fn russian_and_ukrainian_endings_reach_their_words() {
        let has = |word: &str, other: &str| of(word).endings.iter().any(|w| w == other);
        for (a, b) in [
            ("пирожков", "пирожки"),
            ("ольги", "ольга"),
            ("врача", "врач"),
            ("сергея", "сергей"),
            ("подругой", "подруга"),
            ("квитанції", "квитанція"),
            ("андрія", "андрій"),
        ] {
            assert!(has(a, b), "{a} {b}");
        }
        // Two letters never stay, and a Latin name gets no Cyrillic.
        assert!(!has("она", "он") && of("мы").endings.is_empty());
        assert!(!has("olga", "ольга"));
    }
}
