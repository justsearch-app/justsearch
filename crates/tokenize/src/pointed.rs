//! Search-side alternatives for Arabic, Persian and Hebrew words: with or without the marks that
//! only say how a word is read, and with either script's kaf and yeh. The words written to an
//! index and exact matching are unchanged.

/// Short vowels, doubling and the small alef. Hamza and madda make another letter and stay.
const ARABIC: [char; 9] = [
    '\u{64B}', '\u{64C}', '\u{64D}', '\u{64E}', '\u{64F}', '\u{650}', '\u{651}', '\u{652}',
    '\u{670}',
];
const HEBREW: [char; 20] = [
    '\u{5B0}', '\u{5B1}', '\u{5B2}', '\u{5B3}', '\u{5B4}', '\u{5B5}', '\u{5B6}', '\u{5B7}',
    '\u{5B8}', '\u{5B9}', '\u{5BA}', '\u{5BB}', '\u{5BC}', '\u{5BD}', '\u{5BF}', '\u{5C1}',
    '\u{5C2}', '\u{5C4}', '\u{5C5}', '\u{5C7}',
];
const KAF: &[char] = &['\u{643}', '\u{6A9}'];
const YEH: &[char] = &['\u{649}', '\u{64A}', '\u{6CC}'];

/// A word without its reading marks: per letter the letters it can stand for, in order, and the
/// marks that can follow any of them, in order.
#[derive(Debug, PartialEq)]
pub struct Unpointed {
    pub letters: Vec<Vec<char>>,
    pub marks: &'static [char],
}

/// None unless every character is an Arabic or a Hebrew letter or one of its reading marks.
pub fn unpointed(word: &str) -> Option<Unpointed> {
    let marks: &'static [char] = match word.chars().next()? {
        '\u{621}'..='\u{64A}' | '\u{671}'..='\u{6D3}' => &ARABIC,
        '\u{5D0}'..='\u{5EA}' => &HEBREW,
        _ => return None,
    };
    let mut letters = Vec::new();
    for c in word.chars() {
        if marks.contains(&c) {
            continue;
        }
        let same_script = match marks.len() {
            9 => matches!(c, '\u{621}'..='\u{63A}' | '\u{641}'..='\u{64A}' | '\u{671}'..='\u{6D3}'),
            _ => matches!(c, '\u{5D0}'..='\u{5EA}'),
        };
        if !same_script {
            return None;
        }
        let same = [KAF, YEH].into_iter().find(|s| s.contains(&c));
        letters.push(same.map_or_else(|| vec![c], <[char]>::to_vec));
    }
    Some(Unpointed { letters, marks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_marks_go_and_kaf_and_yeh_stand_for_each_other() {
        let of = |w| unpointed(w).map(|u| u.letters);
        assert_eq!(of("كِتَابٌ"), of("كتاب"));
        assert_eq!(of("كتاب"), of("کتاب"));
        assert_eq!(of("علي"), of("علی"));
        assert_eq!(of("שָׁלוֹם"), of("שלום"));
        // Hamza and madda are other letters; so is every other word.
        assert_ne!(of("أحمد"), of("احمد"));
        assert_ne!(of("آب"), of("اب"));
        for other in ["café", "москва", "١٢", "كتابa", ""] {
            assert_eq!(unpointed(other), None, "{other}");
        }
    }
}
