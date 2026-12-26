//! Turkish ı and İ are one letter with i for searching: "yilmaz" finds
//! Yılmaz, "yılmaz" Yilmaz and "izmir" İzmir, as the typed word itself. A
//! question word no file holds is read as the spelling a file holds when the
//! two differ only there. Nothing in an index changes.
use jsr_engine::plant;

/// The spellings of a word with each i, ı or i̇ (i with a combining dot, as
/// İ is written lower case) put as each of the three, the word's own left
/// out. Empty for a word with more than four such letters.
fn spellings(word: &str) -> Vec<String> {
    let mut parts: Vec<Option<char>> = Vec::new();
    let mut chars = word.chars().peekable();
    while let Some(c) = chars.next() {
        if c == 'i' || c == 'ı' {
            if c == 'i' && chars.peek() == Some(&'\u{307}') {
                chars.next();
            }
            parts.push(None);
        } else {
            parts.push(Some(c));
        }
    }
    let places = parts.iter().filter(|p| p.is_none()).count();
    if places == 0 || places > 4 {
        return Vec::new();
    }
    let mut out = vec![String::new()];
    for part in parts {
        out = match part {
            Some(c) => out
                .into_iter()
                .map(|mut s| {
                    s.push(c);
                    s
                })
                .collect(),
            None => out
                .into_iter()
                .flat_map(|s| ["i", "ı", "i\u{307}"].map(|i| format!("{s}{i}")))
                .collect(),
        };
    }
    out.retain(|s| s != word);
    out
}

/// `question` with each word no file holds, but that a file holds with
/// another i, ı or İ, written as that file holds it. `held` says for each
/// spelling whether a file holds it, by its text or its name.
pub(super) fn as_held<E>(
    question: &str,
    mut held: impl FnMut(&[String]) -> Result<Vec<bool>, E>,
) -> Result<String, E> {
    if plant("dotless-i-literal") || !question.contains(['i', 'ı', 'I', 'İ']) {
        return Ok(question.to_owned());
    }
    let mut words = Vec::new();
    jsr_tokenize::for_each_spanned(question, |word, _, span| {
        if word.chars().count() >= 3 && word.chars().all(|c| c.is_alphabetic() || c == '\u{307}') {
            words.push((word.to_owned(), span));
        }
    });
    let mut out = question.to_owned();
    // From the end, so that earlier spans keep their place.
    for (word, span) in words.into_iter().rev() {
        let others = spellings(&word);
        if others.is_empty() || held(std::slice::from_ref(&word))?[0] {
            continue;
        }
        if let Some((other, _)) = others.iter().zip(held(&others)?).find(|(_, held)| *held) {
            out.replace_range(span, other);
        }
    }
    Ok(out)
}

/// A name key (`names::normalized`) with ı and İ written as I, so that
/// keys of either spelling compare equal.
pub(super) fn key(key: &str) -> std::borrow::Cow<'_, str> {
    if plant("dotless-i-literal") || !key.contains(['ı', 'İ', '\u{307}']) {
        return key.into();
    }
    let mut out = String::with_capacity(key.len());
    for c in key.chars() {
        match c {
            'ı' | 'İ' => out.push('I'),
            '\u{307}' if out.ends_with('I') => {}
            c => out.push(c),
        }
    }
    out.into()
}

#[cfg(test)]
mod tests {
    use super::{as_held, spellings};

    #[test]
    fn i_and_dotless_i_are_one_letter() {
        let index = [
            "yılmaz",
            "i\u{307}zmir",
            "işik",
            "familie",
            "rechnung",
            "yildiz",
        ];
        let held = |words: &[String]| -> Result<Vec<bool>, ()> {
            Ok(words.iter().map(|w| index.contains(&w.as_str())).collect())
        };
        assert_eq!(
            as_held("letzte rechnung an familie yilmaz", held),
            Ok("letzte rechnung an familie yılmaz".to_owned())
        );
        assert_eq!(as_held("Yilmaz", held), Ok("yılmaz".to_owned()));
        assert_eq!(
            as_held("izmir hotel", held),
            Ok("i\u{307}zmir hotel".to_owned())
        );
        assert_eq!(as_held("ışık", held), Ok("işik".to_owned()));
        assert_eq!(as_held("yıldız", held), Ok("yildiz".to_owned()));
        // A word some file holds as typed, or one no spelling answers, stays.
        assert_eq!(as_held("familie", held), Ok("familie".to_owned()));
        assert_eq!(as_held("kino", held), Ok("kino".to_owned()));
        assert!(spellings("visibilities").is_empty());
        assert_eq!(spellings("ali").len(), 2);
        assert_eq!(super::key("FAMILIE YıLMAZ"), "FAMILIE YILMAZ");
        assert_eq!(super::key("İZMIR"), "IZMIR");
        assert_eq!(super::key("I\u{307}ZMIR"), "IZMIR");
    }
}
