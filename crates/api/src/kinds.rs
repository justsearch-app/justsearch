//! Words of a question a file need not write to answer it: a word naming
//! the file's kind ("the pdf about the knee", "fotos vom gardasee", see
//! `jsr_engine::kind_words`) and, beside other words, the little words
//! ("the", "vom", "im"). They only change the order; a file writing them
//! still holds them as ever.
use crate::discovery::telling;
use jsr_engine::{kind_words, plant};

/// German contractions of a little word with an article, which a question
/// said aloud is full of ("fotos vom gardasee", "beim zahnarzt").
const CONTRACTIONS: &[&str] = &["vom", "beim", "ins", "ans", "aufs", "fürs", "ums", "durchs"];

pub(crate) fn little(clue: &str) -> bool {
    telling::little(clue) || CONTRACTIONS.contains(&clue.to_lowercase().as_str())
}

/// The kinds of file that hold `clue` without writing it: those it names,
/// or every kind (empty) for a little word. `None` when it must be written.
pub(crate) fn held_without_writing(clue: &str) -> Option<&'static [&'static str]> {
    if plant("kinds-names-need-every-word") {
        None
    } else if little(clue) {
        Some(&[])
    } else {
        kind_words::kinds(clue)
    }
}

/// Whether a clue tells files apart by what they write: neither a little
/// word nor a word naming a kind of file.
pub(crate) fn telling(clue: &str) -> bool {
    !little(clue) && !kind_words::is_kind_word(clue)
}

/// The asked words to count in a file's text. Beside a word naming a kind
/// of file and some telling word, the little words are left out, so that
/// "the" and "with" do not outweigh the kind a file is of.
pub(crate) fn counted_words(asked: &[String]) -> Vec<String> {
    if !plant("kinds-count-little-words")
        && asked.iter().any(|w| kind_words::is_kind_word(w))
        && asked.iter().any(|w| telling(w))
    {
        asked.iter().filter(|w| !little(w)).cloned().collect()
    } else {
        asked.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::{counted_words, held_without_writing};

    #[test]
    fn little_words_go_uncounted_only_beside_a_kind_word() {
        let words = |q: &str| q.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            counted_words(&words("the spreadsheet with the accounts")),
            words("spreadsheet accounts")
        );
        assert_eq!(counted_words(&words("the accounts")), words("the accounts"));
        assert_eq!(counted_words(&words("the pdf")), words("the pdf"));
        assert_eq!(held_without_writing("fotos"), Some(&["picture"][..]));
        assert_eq!(held_without_writing("vom"), Some(&[][..]));
        assert_eq!(held_without_writing("gardasee"), None);
    }
}
