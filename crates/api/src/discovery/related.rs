//! Which results have something to do with the question.
//!
//! A file belongs to it when it holds at least half of the words that matter (one of a long
//! chatty sentence is enough when it stands in the file's own name), or when its best
//! passage is close to the question in meaning. "im so annoyed" found a hundred files before
//! that held "so", or that nothing was close to and these the least far.
use super::*;

/// Close enough in meaning by itself, for the one meaning model there is. A file that is what
/// is asked in other words lies at 0.35 to 0.7; in a folder without any the nearest lies at
/// 0.2 to 0.45. Of 1,101 files that short searches not used for choosing it had in their first
/// ten, five went.
const NEAR: f64 = 0.35;
/// The order speaks for the first results: with one of the words they may be further off.
const FIRST: usize = 3;
const NEAR_AMONG_THE_FIRST: f64 = 0.25;
/// From this many words on a question is talk, most of it about the search and not the file:
/// "ich hab doch irgendwo meinen Lebenslauf gespeichert, verdammt". Half of them is too much to
/// ask then of a file that carries one in its own name.
const TALK: usize = 5;

/// The words of `question` a file must answer to, split as the index splits text: no little
/// word, no number, no word asking for the newest or naming a time. `None` when the question
/// can't be judged by its words: a script written without spaces, whose words are its letters.
pub(super) fn telling(question: &str, window: Option<&crate::when::Window>) -> Option<Vec<String>> {
    let mut words: Vec<String> = Vec::new();
    let mut spaced = true;
    jsr_tokenize::for_each_joined(question, |word, joined| {
        spaced &= joined == jsr_tokenize::Joined::Other && !word.chars().any(unspaced);
        let word = normalized(word);
        let lower = word.to_lowercase();
        if word.chars().any(char::is_alphabetic)
            && word.chars().nth(1).is_some()
            && !crate::kinds::little(&word)
            && !latest::asks(&word)
            && !window.is_some_and(|window| window.names(&lower))
            && !words.contains(&word)
        {
            words.push(word);
        }
    });
    (spaced && !words.is_empty() || plant("related-judges-unspaced")).then_some(words)
}

/// Han, Hiragana and Katakana.
fn unspaced(c: char) -> bool {
    matches!(u32::from(c), 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

/// Whether a file that holds `word` holds the asked `clue`: as typed, as the start of a longer
/// word, or as a part of one typed joined or apart ("credit card", "creditcard").
pub(super) fn same(clue: &str, word: &str) -> bool {
    let long = |word: &str| word.chars().nth(2).is_some();
    word == clue
        || word.starts_with(clue)
        || long(clue) && word.contains(clue)
        || long(word) && clue.contains(word)
}

/// Whether the file at this `place` of the list (from 1), holding `held` of `asked` words, one
/// of them in its own name if `named`, and this close in meaning, is shown.
pub(super) fn belongs(
    place: usize,
    held: usize,
    named: bool,
    asked: usize,
    near: Option<f64>,
) -> bool {
    let near = near.unwrap_or(-1.0);
    2 * held >= asked
        || named && asked >= TALK && !plant("related-takes-talk-for-the-file")
        || near >= NEAR && !plant("related-by-words-only")
        || held > 0
            && near >= NEAR_AMONG_THE_FIRST
            && place <= FIRST
            && !plant("related-first-files-go")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_a_file_must_answer_to() {
        let words = |q: &str| telling(q, None).map(|words| words.join(" ").to_lowercase());
        assert_eq!(words("Who was Kidinnu?").as_deref(), Some("kidinnu"));
        assert_eq!(
            words("the gas bill, the BILL 4105").as_deref(),
            Some("gas bill")
        );
        assert_eq!(words("latest payslip").as_deref(), Some("payslip"));
        assert_eq!(words("2024"), None);
        assert_eq!(words("東京の天気 report"), None);
        assert_eq!(words("ใบแจ้งหนี้ bill"), None);
    }

    #[test]
    fn half_of_the_words_or_closeness() {
        assert!(belongs(9, 1, false, 2, None));
        assert!(belongs(9, 2, false, 3, None));
        assert!(!belongs(1, 1, false, 3, None));
        assert!(!belongs(1, 0, false, 1, Some(0.34)));
        assert!(belongs(9, 0, false, 1, Some(0.35)));
        assert!(belongs(3, 1, false, 3, Some(0.25)));
        assert!(!belongs(3, 1, false, 3, Some(0.24)));
        assert!(!belongs(3, 0, false, 3, Some(0.25)));
        assert!(!belongs(4, 1, false, 3, Some(0.25)));
        // One word of a chatty sentence is enough in the file's own name, not of a short search.
        assert!(belongs(9, 1, true, 5, None));
        assert!(!belongs(9, 1, false, 5, None));
        assert!(!belongs(9, 1, true, 4, None));
    }

    #[test]
    fn what_stays_still_points_at_the_file_it_is_like() {
        let mut picks: Vec<_> = (0..4)
            .map(|i| groups::Selected::ungrouped(Pick::Word(i)))
            .collect();
        picks[2].group.similar_to = Some(1);
        picks[3].group.similar_to = Some(2);
        groups::keep(&mut picks, &[false, true, true, true]);
        let like: Vec<_> = picks.iter().map(|pick| pick.group.similar_to).collect();
        assert_eq!(like, [None, None, Some(1)]);
    }

    #[test]
    fn a_word_joined_or_apart_is_the_same() {
        assert!(same("INSUR", "INSURANCE"));
        assert!(same("CREDITCARD", "CREDIT"));
        assert!(same("CARD", "CREDITCARD"));
        assert!(!same("BILL", "GAS"));
    }
}
