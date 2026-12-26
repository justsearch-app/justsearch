//! A word that ends as an asked word ends, with another beginning:
//! "Entgeltabrechnung" for "gehaltsabrechnung", "Mobilfunkrechnung" for
//! "handyrechnung", "Halbjahreszeugnis" for "zeugnis". Such a paper names
//! the asked kind in other words; it holds the word in part.

use jsr_engine::plant;

/// The bytes of a paper's text read for such words: its head names its kind.
pub(super) const HEAD: usize = 2000;

/// The fewest letters two compounds must share at their end.
const LEAST: usize = 8;

/// `clue` is long enough to share such an end.
pub(super) fn long(clue: &str) -> bool {
    clue.chars().count() >= LEAST
}

/// `word` is a longer compound sharing the end of `clue`: at least eight
/// letters and half of the clue ("abrechnung" of "gehaltsabrechnung" and
/// "entgeltabrechnung", "gasrechnung" in "Erdgasrechnung"). A short word
/// inside a longer one, "beitrag" in "Rundfunkbeitrag", is too loose a tie.
pub(super) fn shares_end(clue: &str, word: &str) -> bool {
    if plant("compound-ends-ignored") || word == clue {
        return false;
    }
    let common = clue
        .chars()
        .rev()
        .zip(word.chars().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let clue_len = clue.chars().count();
    common >= LEAST && 2 * common >= clue_len && word.chars().count() > common
}

/// Moves files holding an asked word in part up past files holding fewer
/// of the asked words, counted 2 for a word held as asked and 1 in part.
/// Only such files move; all others keep their order.
pub(super) fn reorder(
    n: usize,
    count: impl Fn(usize) -> usize,
    part: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut placed: Vec<usize> = Vec::with_capacity(n);
    for i in 0..n {
        let mut at = placed.len();
        if part(i) {
            while at > 0 && count(placed[at - 1]) < count(i) {
                at -= 1;
            }
        }
        placed.insert(at, i);
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::{reorder, shares_end};

    #[test]
    fn a_compound_shares_the_end_of_an_asked_word() {
        assert!(shares_end("gehaltsabrechnung", "entgeltabrechnung"));
        assert!(shares_end("handyrechnung", "mobilfunkrechnung"));
        assert!(shares_end("gasrechnung", "erdgasrechnung"));
        assert!(!shares_end("zeugnis", "halbjahreszeugnis"));
        assert!(!shares_end("beitrag", "rundfunkbeitrag"));
        // The bare end is no compound of it, nor a short shared ending.
        assert!(!shares_end("gehaltsabrechnung", "abrechnung"));
        assert!(!shares_end("rechnung", "rechnung"));
        assert!(!shares_end("versicherung", "rechnung"));
        assert!(!shares_end("gehaltsabrechnung", "zeitung"));
        assert_eq!(reorder(4, |i| [2, 1, 1, 3][i], |i| i == 3), [3, 0, 1, 2]);
        assert_eq!(reorder(3, |i| [2, 1, 3][i], |_| false), [0, 1, 2]);
    }
}
