//! What the program says outside of its page, in the language of the page: in the dialogs of the
//! system, and once the window has closed. The words are those of `language/de.js`, where the page
//! finds them too, so a sentence has one German.
use super::GERMAN;
use std::sync::OnceLock;

/// The English sentence, `{name}` where a value goes, and its German. The longest first: a short
/// one could take a long sentence for its value.
static TOLD: OnceLock<Vec<(String, String)>> = OnceLock::new();

/// The table of what the native side says stands last in the file.
fn table() -> Vec<(String, String)> {
    let all = std::str::from_utf8(GERMAN).unwrap_or_default();
    let lines = all
        .split_once("\ntold:{\n")
        .map_or("", |(_, told)| told)
        .lines();
    let mut found = Vec::new();
    for mut line in lines {
        while let Some((one, rest)) = pair(line) {
            found.push(one);
            line = rest.trim_start_matches(',');
        }
    }
    found.sort_by_key(|(english, _)| std::cmp::Reverse(english.len()));
    found
}

/// `'a':'b',` as a script writes it.
fn pair(line: &str) -> Option<((String, String), &str)> {
    let (english, rest) = text(line.trim_start())?;
    let (german, rest) = text(rest.strip_prefix(':')?)?;
    Some(((english, german), rest))
}

fn text(from: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = from.strip_prefix('\'')?.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\'' => return Some((out, &from[at + 2..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// A value that says why is a sentence again. Every other one may be the name of a file and stays.
const REASONS: [&str; 3] = ["e", "why", "detail"];

/// Programs or places one after another, joined by our own "and": a name of a person's keeps its.
fn list(all: &str) -> String {
    let place = |at: &str| {
        at.starts_with(['/', '…', '\\']) || at.as_bytes().get(1).is_some_and(|two| *two == b':')
    };
    let places = place(all);
    let mut out = String::new();
    for (n, part) in all.split(" and ").enumerate() {
        if n > 0 {
            out.push_str(if !places || place(part) {
                " und "
            } else {
                " and "
            });
        }
        out.push_str(part);
    }
    out
}

/// `{name}` parted from what stands around it: every second part is a name.
fn parts(words: &str) -> Vec<&str> {
    words.split(['{', '}']).collect()
}

/// The values in `said`, if it is this sentence.
fn values<'a>(sentence: &[&str], said: &'a str) -> Option<Vec<&'a str>> {
    let mut rest = said.strip_prefix(sentence.first()?)?;
    let mut values = Vec::new();
    let mut at = 2;
    while let Some(next) = sentence.get(at) {
        let last = at + 1 == sentence.len();
        let end = match next.is_empty() || last {
            true => rest.strip_suffix(next)?.len(),
            false => rest.find(next)?,
        };
        if end == 0 {
            return None;
        }
        values.push(&rest[..end]);
        rest = &rest[end + next.len()..];
        at += 2;
    }
    rest.is_empty().then_some(values)
}

/// The same in German. What nobody translated stays as it is.
pub fn german(said: &str) -> String {
    let told = TOLD.get_or_init(table);
    if let Some((_, own)) = told.iter().find(|(english, _)| english == said) {
        return own.clone();
    }
    for (english, own) in told.iter().filter(|(english, _)| english.contains('{')) {
        let sentence = parts(english);
        if let Some(values) = values(&sentence, said) {
            let names: Vec<&str> = sentence.iter().skip(1).step_by(2).copied().collect();
            let mut out = String::new();
            for (n, part) in parts(own).into_iter().enumerate() {
                match names.iter().position(|name| n % 2 == 1 && *name == part) {
                    Some(at) if REASONS.contains(&part) => out.push_str(&german(values[at])),
                    Some(at) if ["names", "paths"].contains(&part) => {
                        out.push_str(&list(values[at]))
                    }
                    Some(at) => out.push_str(values[at]),
                    None => out.push_str(part),
                }
            }
            return out;
        }
    }
    said.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_dialog_says_has_the_words_of_the_page_and_the_unknown_stays() {
        assert!(table().len() > 200, "{}", table().len());
        assert_eq!(
            german("Choose folders to search"),
            "Ordner für die Suche wählen"
        );
        assert_eq!(german("Nobody wrote this"), "Nobody wrote this");
        assert_eq!(german(""), "");
        assert_eq!(german("and 3 more"), "und 3 weitere");
        assert_eq!(german("/home/anna/and 3 more"), "/home/anna/and 3 more");
        let inner =
            german("JustSearch couldn't start. The portable profile could not be isolated.");
        assert!(inner.starts_with("JustSearch konnte nicht starten. "));
        assert!(!inner.contains("could not"), "{inner}");
    }

    #[test]
    fn several_programs_and_places_are_joined_in_german_and_a_name_stays() {
        assert_eq!(
            list("Codex CLI and Claude Code"),
            "Codex CLI und Claude Code"
        );
        assert_eq!(list("/a/Mum and Dad/x and …/y"), "/a/Mum and Dad/x und …/y");
        assert_eq!(list("C:\\a and D:\\b"), "C:\\a und D:\\b");
        let said = german("Taken away: the connection to Codex CLI and Claude Code.");
        assert!(said.contains("Codex CLI und Claude Code"), "{said}");
    }

    #[test]
    fn a_sentence_with_values_is_known_by_all_that_stands_around_them() {
        let is = |sentence: &str, said| {
            values(&parts(sentence), said)
                .map(|all| all.into_iter().map(str::to_owned).collect::<Vec<_>>())
        };
        assert_eq!(
            is("{a} of {b}.", "2 of 3."),
            Some(vec!["2".into(), "3".into()])
        );
        assert_eq!(is("{a} of {b}.", "2 of 3"), None);
        assert_eq!(is("Gone. {why}", "Gone. "), None);
        assert_eq!(is("Gone. {why}", "Gone. Away."), Some(vec!["Away.".into()]));
        assert_eq!(is("Still here", "Still here"), Some(vec![]));
        assert_eq!(
            pair(" 'It\\'s':'a\\nb','c':'d'"),
            Some((("It's".into(), "a\nb".into()), ",'c':'d'"))
        );
        assert_eq!(pair("}};"), None);
    }
}
