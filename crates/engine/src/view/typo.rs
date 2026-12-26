//! A last resort for an absent typed word. No outside dictionary or new data on disk.
//! Ambiguous cases abstain; a replacement question interrupts the old lookup.
use super::{Result, View, word_error};
use std::{
    cell::RefCell,
    collections::{BTreeSet, VecDeque},
};

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzäöüß";

fn neighbours(a: char, b: char) -> bool {
    // Both common English and German keyboard layouts. Rows are staggered
    // by roughly half a key. Horizontal neighbours and the nearest diagonals.
    [
        ["qwertyuiop", "asdfghjkl", "zxcvbnm"],
        ["qwertzuiopü", "asdfghjklöä", "yxcvbnm"],
    ]
    .iter()
    .any(|rows| {
        let at = |c| {
            rows.iter()
                .enumerate()
                .find_map(|(y, row)| row.chars().position(|v| v == c).map(|x| (2 * x + y, y)))
        };
        match (at(a), at(b)) {
            (Some((x, y)), Some((xx, yy))) => {
                y.abs_diff(yy) <= 1 && x.abs_diff(xx) <= if y == yy { 2 } else { 1 }
            }
            _ => false,
        }
    })
}

/// Letters a person spelling by ear puts for each other: any two vowels, and
/// these consonant pairs (insurence, middlemarsh, persuation, elternabent).
fn sound_alike(a: char, b: char) -> bool {
    const VOWELS: &str = "aeiouyäöü";
    (VOWELS.contains(a) && VOWELS.contains(b))
        || [
            ('c', 's'),
            ('c', 'k'),
            ('c', 'z'),
            ('s', 'z'),
            ('s', 't'),
            ('k', 'q'),
            ('t', 'd'),
            ('b', 'p'),
            ('g', 'k'),
            ('f', 'v'),
            ('v', 'w'),
        ]
        .iter()
        .any(|&(x, y)| (a, b) == (x, y) || (a, b) == (y, x))
}

/// One edit away, the first two letters as typed: a correctly spelled word
/// no file holds ("rental", "brother") must not become another ("dental",
/// "bother"). Only an extra key struck beside its neighbour may go there
/// ("rfechnung"). A replaced letter is a keyboard neighbour in a word of
/// seven letters or more, or a letter that sounds alike in one of eight or
/// more; at the end of the word only the latter ("vermieter" stays).
fn candidates(word: &str) -> BTreeSet<String> {
    let w: Vec<char> = word.chars().collect();
    let mut out = BTreeSet::new();
    if !(5..=24).contains(&w.len()) || w.iter().any(|c| !LETTERS.contains(*c)) {
        return out;
    }
    let loose = crate::plant("typo-edits-first-letters");
    let first = if loose { 0 } else { 2 };
    for i in 0..w.len() {
        let join = |middle: &[char], end| {
            w[..i]
                .iter()
                .chain(middle)
                .chain(&w[end..])
                .collect::<String>()
        };
        let struck_beside = (i > 0 && neighbours(w[i - 1], w[i]))
            || (i + 1 < w.len() && neighbours(w[i + 1], w[i]));
        if i >= first || i == 1 && struck_beside {
            out.insert(join(&[], i + 1));
        }
        if i < first {
            continue;
        }
        if i + 1 < w.len() && w[i] != w[i + 1] {
            out.insert(join(&[w[i + 1], w[i]], i + 2));
        }
        let last = i + 1 == w.len();
        for c in LETTERS.chars() {
            let replace = c != w[i]
                && if loose {
                    neighbours(w[i], c)
                } else {
                    // Seven letters for a key beside the right one, eight
                    // for a letter spelled by ear: "college" is no "collage".
                    let by_ear = w.len() >= 8 && sound_alike(w[i], c);
                    if last {
                        by_ear
                    } else {
                        w.len() >= 7 && neighbours(w[i], c) || by_ear
                    }
                };
            if replace {
                out.insert(join(&[c], i + 1));
            }
            // A missing final letter belongs to the existing unfinished-word
            // route. In a completed word, don't turn off its trailing-space escape.
            out.insert(join(&[c], i));
        }
    }
    out.remove(word);
    out.retain(|candidate| !candidate.starts_with(word));
    out
}

/// The snapshot owns this bounded cache; a new committed index starts empty.
/// It keeps only completed answers, not query fragments, source text or files.
#[derive(Default)]
pub(super) struct Recent(RefCell<VecDeque<(String, Option<String>)>>);
impl Recent {
    pub(super) fn unique(
        &self,
        word: &str,
        views: &[View<'_>],
        current: &impl Fn() -> bool,
    ) -> Result<Option<String>> {
        if let Some((_, answer)) = self.0.borrow().iter().find(|(k, _)| k == word) {
            return Ok(answer.clone());
        }
        let candidates = candidates(word);
        if candidates.is_empty() {
            return Ok(None);
        }
        let wanted: Vec<_> = candidates.iter().map(String::as_str).collect();
        let mut visits = 0u32;
        let found = jsr_wordindex::unique_live_candidate_while(views, &wanted, || {
            if crate::plant("typed-limits-library-spellings") {
                visits += 1;
                if visits > 1800 {
                    return false;
                }
            }
            current()
        })
        .map_err(word_error)?;
        let jsr_wordindex::Candidate::Complete(found) = found else {
            return Ok(None);
        };
        let answer = found.map(str::to_owned);
        let mut recent = self.0.borrow_mut();
        recent.push_front((word.to_owned(), answer.clone()));
        recent.truncate(48);
        Ok(answer)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_library_proves_a_missing_letter_without_caching_an_interruption()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use jsr_wordindex::{Document, Limits, Piece, Word};
        use std::{cell::Cell, collections::BTreeSet};
        let miss = "titraton";
        let edits = candidates(miss);
        let mut alphabet: BTreeSet<String> = ["titration".to_owned()].into();
        for word in &edits {
            for suffix in ["qax", "qbe", "qci", "qdo"] {
                alphabet.insert(format!("{word}{suffix}"));
            }
        }
        let doc = Document {
            identity: vec![1],
            name: Vec::new(),
            body: alphabet
                .into_iter()
                .enumerate()
                .map(|(i, text)| Word {
                    text,
                    position: i as u32,
                })
                .collect(),
        };
        let mut bytes = Vec::new();
        jsr_wordindex::build(&[doc], &mut bytes, Limits::default())?;
        let piece = Piece::open(&bytes, Limits::default())?;
        let live = BTreeSet::<u32>::new();
        // Many independently searchable pieces, each close enough to spend comparisons.
        let views: Vec<_> = (0..12)
            .map(|_| View {
                piece: &piece,
                dead: &live,
            })
            .collect();
        let wanted: Vec<_> = edits.iter().map(String::as_str).collect();
        let mut old_budget = 1800;
        assert_eq!(
            jsr_wordindex::unique_live_candidate(&views, &wanted, &mut old_budget)?,
            None
        );
        assert_eq!(old_budget, 0);
        let recent = Recent::default();
        let n = Cell::new(0);
        assert_eq!(
            recent.unique(miss, &views, &|| {
                let k = n.get();
                n.set(k + 1);
                k < 20
            })?,
            None
        );
        assert!(recent.0.borrow().is_empty());
        assert_eq!(
            recent.unique(miss, &views, &|| true)?.as_deref(),
            Some("titration")
        );
        assert_eq!(recent.0.borrow().len(), 1);
        Ok(())
    }

    #[test]
    fn one_edit_family_keeps_missing_letters_swaps_doubles_and_neighbours() {
        for (miss, exact) in [
            ("frühsütck", "frühstück"),
            ("nattali", "natali"),
            ("requets", "request"),
            ("lettter", "letter"),
            ("titraton", "titration"),
            ("titratipn", "titration"),
            ("rfechnung", "rechnung"),
        ] {
            assert!(candidates(miss).contains(exact), "{miss}");
        }
        assert!(!candidates("titratio").contains("titration")); // unfinished last letter stays a prefix
    }

    #[test]
    fn a_replaced_letter_is_one_spelled_by_ear_and_never_in_the_first_two() {
        for (miss, exact) in [
            ("insurence", "insurance"),
            ("middlemarsh", "middlemarch"),
            ("mortgege", "mortgage"),
            ("persuation", "persuasion"),
            ("elternabent", "elternabend"),
            ("gewechshaus", "gewächshaus"),
        ] {
            assert!(candidates(miss).contains(exact), "{miss}");
        }
        for (word, other) in [
            ("rental", "dental"),
            ("vermieter", "vermietet"),
            ("brother", "bother"),
            ("bother", "brother"),
            ("chemist", "chemise"),
            ("nachbar", "nachbau"),
            ("kasten", "kosten"),
            ("welding", "wedding"),
            ("boilar", "boiler"),
            ("college", "collage"),
            ("postman", "postmen"),
            ("plumber", "plumper"),
        ] {
            assert!(!candidates(word).contains(other), "{word} {other}");
        }
    }
}
