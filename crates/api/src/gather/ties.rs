//! What ties further files to those that hold a name: a project number and the project's name, a
//! short form, a mail address, a person. Only what stands in the files found and hardly anywhere
//! else counts, so that the letterhead of the office itself never does.
use super::plain;
use jsr_engine::plant;
use std::collections::{BTreeMap, BTreeSet};

/// So much of each file is looked through.
const NEAR: usize = 24 * 1024;
/// A file with so many different numbers or hosts is a list of everything and ties nothing.
const LIST: usize = 5;
const TITLES: &[&str] = &["Ms", "Mr", "Mrs", "Dr", "Herr", "Herrn", "Frau"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Sort {
    /// A number somebody gave, as of a project.
    Code,
    /// What the project behind such a number is called.
    Called,
    /// The short form that stands right beside the name in a list of clients.
    Alias,
    Short,
    Part,
    Host,
    Person,
}

#[derive(Clone, Debug)]
pub(super) struct Candidate {
    pub text: String,
    pub sort: Sort,
    /// In so many of the files looked through.
    pub seen: usize,
    /// It is made of the name itself: a host, a short form with its first letters, or the
    /// rarest of the name's words.
    pub telling: bool,
}

impl Candidate {
    /// `here`: files found already that hold it; `more`: all the others that do; `known`: how
    /// many of those hold something else that stands in the files found.
    pub(super) fn binds(&self, here: usize, more: usize, known: usize) -> bool {
        let share = |per_cent: usize| here * 100 >= (here + more) * per_cent;
        let backed = |per_cent: usize| known * 100 >= more * per_cent;
        more > 0
            && match self.sort {
                Sort::Code => here > 1 && share(40),
                Sort::Called => here > 1 && share(40),
                Sort::Alias => here > 0,
                Sort::Short => here > 1 && (share(50) || self.telling && backed(40)),
                // "Clinic" alone names many: only with something of theirs beside it.
                // Of a large collection it says little either way.
                Sort::Part => {
                    (self.telling || share(60) && here > 1 || backed(40))
                        && (more <= 100 || share(50))
                }
                Sort::Host => self.telling || here > 2 && share(75),
                Sort::Person => here > 2 && share(70),
            }
    }
}

/// Without a mark: letters and digits, small.
fn bare(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn candidates(names: &[String], texts: &[String]) -> Vec<Candidate> {
    let mut seen: BTreeMap<(Sort, String), (String, usize)> = BTreeMap::new();
    // "Version 2" stands behind many numbers and is no project's name.
    let mut behind: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let whole: Vec<String> = names.iter().map(|name| plain(name)).collect();
    // A list of everything ties nothing by itself, but it says what they are called for short.
    let mut aliases: BTreeMap<String, String> = BTreeMap::new();
    let initials: BTreeSet<char> = names
        .iter()
        .flat_map(|name| name.split(|c: char| !c.is_alphanumeric()))
        .filter_map(|word| word.chars().next())
        .filter(|c| c.is_uppercase())
        .collect();
    for text in texts {
        let end = (0..=text.len().min(NEAR))
            .rev()
            .find(|at| text.is_char_boundary(*at));
        let text = &text[..end.unwrap_or(0)];
        let mut own: BTreeMap<(Sort, String), String> = BTreeMap::new();
        let mut add = |sort, word: &str| {
            let key = plain(word);
            if !key.is_empty() {
                own.entry((sort, key)).or_insert_with(|| word.to_owned());
            }
        };
        for line in text.lines() {
            let words = line
                .split(|c: char| c.is_whitespace() || "<>()[]\"“”„;,|".contains(c))
                .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()));
            let mut rest = line;
            for word in words {
                if let Some(at) = rest.find(word).filter(|_| !word.is_empty()) {
                    rest = &rest[at + word.len()..];
                }
                if let Some(host) = host(word) {
                    add(Sort::Host, host);
                } else if number(word) {
                    add(Sort::Code, word);
                    if let Some(called) = called(rest) {
                        let numbers = behind.entry(plain(&called)).or_default();
                        numbers.insert(plain(word));
                        add(Sort::Called, &called);
                    }
                } else if (2..=5).contains(&word.chars().count())
                    && word.chars().all(char::is_uppercase)
                    // The week of a year, in English and German.
                    && !matches!(word, "CW" | "KW")
                    && word.chars().next().is_some_and(|c| initials.contains(&c))
                    // In a line of capitals it is a word like the others.
                    && line.chars().any(char::is_lowercase)
                {
                    add(Sort::Short, word);
                    let before = &line[..line.len() - rest.len() - word.len()];
                    if stands_for(word, before, rest, &whole) && !plant("gather-alias-missed") {
                        aliases.insert(plain(word), word.to_owned());
                    }
                }
            }
            for person in people(line) {
                add(Sort::Person, &person);
            }
        }
        let many = |sort| own.keys().filter(|key| key.0 == sort).count() >= LIST;
        if many(Sort::Code) || many(Sort::Host) {
            continue;
        }
        for (key, word) in own {
            seen.entry(key).or_insert_with(|| (word, 0)).1 += 1;
        }
    }
    let own_words: BTreeSet<&str> = whole.iter().flat_map(|name| name.split(' ')).collect();
    let mut firsts: Vec<String> = Vec::new();
    let mut out: Vec<Candidate> = Vec::new();
    out.extend(aliases.into_values().map(|text| Candidate {
        text,
        sort: Sort::Alias,
        seen: usize::MAX,
        telling: true,
    }));
    // Words of a name of several, and its first letters.
    for name in names {
        let words: Vec<&str> = name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        // The pieces of an address or a number say nothing alone: "com", or the year of 2025-019.
        let whole = address(name) || !name.contains(char::is_whitespace) && number(name);
        if words.len() < 2 || whole && !plant("gather-address-cut-into-words") {
            continue;
        }
        let first: String = words.iter().filter_map(|w| w.chars().next()).collect();
        let part = |text: String, sort| Candidate {
            text,
            sort,
            seen: usize::MAX,
            telling: false,
        };
        let long = words.iter().filter(|word| word.chars().count() >= 4);
        out.extend(long.map(|word| part((*word).to_owned(), Sort::Part)));
        // Written small, "MS" of a Meeting Suite is every Ms.
        let title = TITLES.iter().any(|t| plain(t) == plain(&first));
        if first.chars().count() > 1 && first.chars().all(char::is_uppercase) && !title {
            firsts.push(first.clone());
            out.push(part(first, Sort::Short));
        }
    }
    out.extend(
        seen.into_iter()
            .filter(|((sort, key), (_, n))| {
                let least = match sort {
                    Sort::Code | Sort::Host => 1,
                    _ => 2,
                };
                let one = *sort != Sort::Called || behind[key].len() == 1;
                // "Client Harbour" is no person's name.
                let own = *sort == Sort::Person && key.split(' ').any(|w| own_words.contains(w));
                *n >= least && one && !own && !whole.iter().any(|name| super::holds(key, name))
            })
            .map(|((sort, _), (text, seen))| Candidate {
                text,
                sort,
                seen,
                telling: false,
            }),
    );
    // What says most is looked up first: there is room for so many only.
    out.sort_by_key(|c| (c.sort == Sort::Person, std::cmp::Reverse(c.seen)));
    let mut given = BTreeSet::new();
    out.retain(|c| given.insert(plain(&c.text)) && !whole.contains(&plain(&c.text)));
    // The name a host is made of says that it is theirs.
    let telling: Vec<String> = names
        .iter()
        .flat_map(|name| name.split(|c: char| !c.is_alphanumeric()))
        .filter(|word| word.chars().count() >= 4)
        .map(bare)
        .collect();
    for c in &mut out {
        c.telling |= c.sort == Sort::Short && firsts.iter().any(|f| c.text.starts_with(f));
        if c.sort == Sort::Host
            && telling
                .iter()
                .filter(|w| bare(&c.text).contains(*w))
                .count()
                > 1
        {
            (c.seen, c.telling) = (usize::MAX, true);
        }
    }
    out
}

/// For each tie a line that holds it beside one of the names, the shortest there is: the row of a
/// list that says whose project a number is. Empty where none does.
pub(super) fn proofs<'a>(
    names: &[String],
    ties: impl Iterator<Item = &'a String>,
    texts: &[String],
) -> Vec<String> {
    /// So much of a text is looked through, and so much of a line is told.
    const FAR: usize = 8 * NEAR;
    const TOLD: usize = 160;
    let names: Vec<String> = names.iter().map(|name| plain(name)).collect();
    let ties: Vec<String> = ties.map(|tie| plain(tie)).collect();
    let mut out: Vec<Option<&str>> = vec![None; ties.len()];
    if plant("gather-ties-unproved") {
        return vec![String::new(); ties.len()];
    }
    let named = |line: &str| names.iter().any(|name| super::holds(line, name));
    for text in texts {
        for line in text.get(..FAR).unwrap_or(text).lines().map(str::trim) {
            let told = plain(line);
            if !named(&told) {
                continue;
            }
            for (tie, best) in ties.iter().zip(&mut out) {
                // The name can hold the tie itself, and says nothing of it then.
                let beside = super::holds(&told, tie)
                    && !names.iter().any(|name| super::holds(name, tie))
                    && best.is_none_or(|best| line.len() < best.len());
                if beside {
                    *best = Some(line);
                }
            }
        }
    }
    let part = |(line, tie): (Option<&str>, &String)| {
        let words: Vec<&str> = line?.split_whitespace().collect();
        // From the first word on from which both still fit.
        (0..words.len().min(200))
            .map(|from| super::cut(&words[from..].join(" "), TOLD))
            .find(|part| {
                let part = plain(part);
                named(&part) && super::holds(&part, tie)
            })
    };
    let all = out.into_iter().zip(&ties);
    all.map(|one| part(one).unwrap_or_default()).collect()
}

/// Whether `short` is what a list calls one of the names: it stands right behind or before the
/// name, and its letters come one after the other in what the list writes there.
fn stands_for(short: &str, before: &str, after: &str, names: &[String]) -> bool {
    const FORMS: &[&str] = &[
        "AG", "BV", "CO", "EG", "EK", "EV", "GBR", "GMBH", "INC", "KG", "LLC", "LLP", "LTD", "OHG",
        "PLC", "SA", "SE", "UG",
    ];
    /// So much may stand between the two, such as the kind of company.
    const APART: usize = 40;
    if FORMS.contains(&short) || TITLES.iter().any(|t| plain(t) == plain(short)) {
        return false;
    }
    let (before, after) = (plain(before), plain(after));
    names.iter().any(|name| {
        // "FBL" for a Freibad Lindengrund: how its second word begins is among the letters.
        let second = name.split(' ').nth(1).and_then(|word| word.chars().next());
        if second.is_some_and(|c| !plain(short).chars().skip(1).any(|s| s == c)) {
            return false;
        }
        let behind = before.rfind(name.as_str()).map(|at| &before[at..]);
        let behind = behind.filter(|told| told.len() <= name.len() + APART);
        let ahead = after.starts_with(name.as_str()).then_some(name.as_str());
        behind.or(ahead).is_some_and(|told| {
            let mut told = told.chars();
            let mut letters = plain(short).chars().collect::<Vec<_>>().into_iter();
            letters.next() == told.next() && letters.all(|c| told.any(|t| t == c))
        })
    })
}

/// The surname of someone whose whole name ties: a mail often says no more than that.
pub(super) fn surname(person: &str) -> Option<String> {
    person
        .rsplit(' ')
        .next()
        .filter(|name| name.chars().count() >= 4)
        .map(str::to_owned)
}

/// The words behind a number on the same line, up to three that begin large: "2025-011 Blue Hall".
fn called(rest: &str) -> Option<String> {
    let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || "–-:,()".contains(c));
    let mut out: Vec<&str> = Vec::new();
    for word in rest.split_whitespace().take(3) {
        let clean = word.trim_end_matches(['.', ',', ';', ':', ')']);
        let large = clean
            .chars()
            .next()
            .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit() && !out.is_empty());
        if !large || clean.chars().count() > 24 || number(clean) {
            break;
        }
        out.push(clean);
        if clean.len() < word.len() {
            break;
        }
    }
    (out.len() > 1).then(|| out.join(" "))
}

/// A mail address, or the name of a site or of what stands behind the @.
fn address(name: &str) -> bool {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    !name.contains(char::is_whitespace)
        && end.chars().count() >= 2
        && end.chars().all(char::is_lowercase)
}

/// What stands behind the @ of an address, or a site's name.
fn host(word: &str) -> Option<&str> {
    let host = match word.split_once('@') {
        Some((_, host)) => host,
        None => word
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .strip_prefix("www.")?,
    };
    let host = host.split('/').next()?;
    let clean = host.contains('.')
        && host.len() >= 5
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-'));
    clean.then_some(host)
}

/// A number somebody gave: a project, an order, an invoice. Not a day, a sum or a telephone.
fn number(word: &str) -> bool {
    let digits = word.chars().filter(char::is_ascii_digit).count();
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    let joined = word.contains(['-', '/', '_']);
    (5..=24).contains(&word.chars().count())
        && digits >= 2
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '/' | '_' | '.'))
        && (letters > 0 && letters <= digits + 6 || joined && !word.starts_with('0'))
        && !a_day(word)
        // The name of a file ends in letters.
        && word.rsplit_once('.').is_none_or(|(_, end)| end.bytes().all(|b| b.is_ascii_digit()))
}

/// Two or three numbers that are a day or a month, whatever joins them. "2025-017" is none.
fn a_day(word: &str) -> bool {
    let parts: Vec<&str> = word.split(['-', '/', '.', '_']).collect();
    let (2..=3) = parts.len() else {
        return false;
    };
    let numbers: Option<Vec<u16>> = parts.iter().map(|part| part.parse().ok()).collect();
    let short = parts.iter().filter(|part| part.len() <= 2).count();
    let year = |n: &u16| (1900..2100).contains(n);
    numbers.is_some_and(|n| {
        short + usize::from(n.iter().any(year)) >= parts.len()
            && n.iter().filter(|n| !year(n)).all(|n| *n <= 31)
    }) || word.contains(':')
        || word.contains('T') && word.starts_with("20") && word.matches('-').count() == 2
}

/// Two names after each other, or a name after its title.
fn people(line: &str) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let named = |word: &str| {
        let word = word.trim_end_matches([',', '.', ':', ';', ')']);
        let mut chars = word.chars();
        chars.next().is_some_and(char::is_uppercase)
            && word.chars().count() >= 3
            && chars.all(|c| c.is_lowercase() || c == '-' || c == '’' || c == '\'')
    };
    let clean = |word: &str| word.trim_end_matches([',', '.', ':', ';', ')']).to_owned();
    words
        .windows(2)
        .filter_map(|two| {
            let ends = two[0].ends_with([',', ':', ';', ')']);
            let title = TITLES.contains(&two[0].trim_end_matches('.'));
            (!ends && named(two[1]) && (title || named(two[0]) && !two[0].ends_with('.')))
                .then(|| format!("{} {}", clean(two[0]), clean(two[1])))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_somebody_gave_are_told_from_days_and_sums() {
        for word in [
            "HC-2025-017",
            "P1187-B",
            "2025-0117",
            "RE/2025/113",
            "2024-017",
            "2025-031",
            "A24-139-2",
            "2024-01-GF",
        ] {
            assert!(number(word), "{word}");
        }
        for word in [
            "14.03.2025",
            "2025-03-14",
            "14/3/25",
            "2025-03",
            "03/2025",
            "1.250,00",
            "0511-220",
            "2025",
            "Offer",
            "12-14",
        ] {
            assert!(!number(word), "{word}");
        }
    }

    #[test]
    fn a_tie_stands_in_the_files_found_and_in_few_others() {
        let c = |sort| Candidate {
            text: String::new(),
            sort,
            seen: 1,
            telling: false,
        };
        assert!(c(Sort::Host).binds(9, 3, 0));
        assert!(!c(Sort::Host).binds(4, 3, 0), "a supplier of several");
        assert!(!c(Sort::Host).binds(8, 0, 0), "leads nowhere");
        assert!(!c(Sort::Person).binds(4, 90, 90), "the office's own people");
        assert!(c(Sort::Code).binds(17, 12, 0));
        assert!(!c(Sort::Code).binds(2, 7, 7), "a supplier's tax number");
        // A word of the name, in files that hold the same number or host beside it.
        assert!(c(Sort::Part).binds(4, 27, 20));
        assert!(
            !c(Sort::Part).binds(40, 60, 2),
            "someone else with that word"
        );
        let mut telling = c(Sort::Part);
        telling.telling = true;
        assert!(telling.binds(4, 20, 0));
        assert!(!telling.binds(582, 1703, 0), "a word of thousands of files");
    }

    #[test]
    fn what_a_project_is_called_stands_behind_its_number() {
        assert_eq!(
            called(" Blue Corridor, second floor"),
            Some("Blue Corridor".into())
        );
        assert_eq!(called(" – Ward 3"), Some("Ward 3".into()));
        assert_eq!(called(" of 3 May"), None);
        assert_eq!(called(""), None);
        let texts = [
            "Project 2024-017 Blue Corridor\nms@x.example".to_owned(),
            "2024-017 Blue Corridor".to_owned(),
        ];
        let found = candidates(&["Harbour Clinic".into()], &texts);
        let texts: Vec<_> = found.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Harbour",
                "Clinic",
                "HC",
                "2024-017",
                "Blue Corridor",
                "x.example"
            ]
        );
    }

    #[test]
    fn a_list_says_what_someone_is_called_for_short() {
        let names = [plain("Freibad Lindengrund")];
        let is = |short, before, after| stands_for(short, before, after, &names);
        assert!(is(
            "FBL",
            "W-1222 Becken Drei Freibad Lindengrund e.V. ",
            " Torben"
        ));
        assert!(is("FBL", "Freibad Lindengrund e.V.;", ";Torben Wessling"));
        assert!(is("FBL", "", " Freibad Lindengrund"));
        assert!(!is("FBL", "Gasthof Lindengrund;", ";Hallinger"));
        assert!(!is("FEG", "Freibad Lindengrund ", ""), "other letters");
        assert!(!is("LB", "Freibad Lindengrund ", ""), "another beginning");
        let far = "Freibad Lindengrund, which we have known since the year it was dug; ";
        assert!(!is("FBL", far, ""));
        let steiner = [plain("Steiner Werke")];
        assert!(
            !stands_for("SE", "Steiner Werke ", "", &steiner),
            "a kind of company"
        );
        // It counts where the list itself is too long to tie anything.
        let list = "A-101 A-102 A-103 A-104 A-105 A-106\nFreibad Lindengrund;FBL;Wessling\n";
        let found = candidates(&["Freibad Lindengrund".into()], &[list.to_owned()]);
        assert!(
            found
                .iter()
                .any(|c| c.text == "FBL" && c.sort == Sort::Alias),
            "{found:?}"
        );
    }

    #[test]
    fn names_of_people_and_hosts_are_seen() {
        assert_eq!(
            people("Dear Ms Meyer, regards Anna Meyer"),
            ["Ms Meyer", "Anna Meyer"]
        );
        assert_eq!(surname("Ms Meyer"), Some("Meyer".into()));
        assert_eq!(host("a.meyer@harbour.example"), Some("harbour.example"));
        assert_eq!(host("harbour"), None);
        for name in ["harbour-clinic.example", "a.meyer@harbour.com", "2025-019"] {
            assert!(candidates(&[name.into()], &[]).is_empty(), "{name}");
        }
        for name in [
            "Harbour Clinic",
            "W. Meyer",
            "2024-01.17",
            "St.Mary",
            "HC-24.1",
        ] {
            assert!(!address(name), "{name}");
        }
        let suite = candidates(&["Meeting Suite".into()], &[]);
        assert!(suite.iter().all(|c| c.sort == Sort::Part), "{suite:?}");
    }
}
