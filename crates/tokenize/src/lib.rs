//! Words for the index and the search; see README.md for the rules.

mod latin;
mod pointed;
pub use latin::{dj_spellings, initial_dj, unmarked, unmarked_latin_letter};
pub use pointed::{Unpointed, unpointed};

use std::ops::Range;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::{
    canonical_combining_class, compose, decompose_compatible, is_combining_mark,
};

/// Words longer than this many characters are dropped (they still take a position).
pub const MAX_WORD_CHARS: usize = 64;

/// Calls `f(word, position)` for every word of `text`, in order.
pub fn for_each(text: &str, mut f: impl FnMut(&str, u32)) {
    let mut words = Words::new(true, |word: &str, pos, _, _| f(word, pos));
    words.normalized(text, false);
}

/// As `for_each`, with the byte range in the original text that produced each word.
/// When one original character normalizes to several words, their ranges can overlap.
pub fn for_each_spanned(text: &str, mut f: impl FnMut(&str, u32, Range<usize>)) {
    let mut words = Words::new(true, |word: &str, pos, span, _| f(word, pos, span));
    words.normalized(text, true);
}

/// As `for_each`, with one unused position at each break (a byte offset in `text`): a word
/// before a break and a word after it are never adjacent, so no phrase spans a break. Breaks
/// out of order, outside the text or inside a character are ignored. Without breaks the
/// positions are those of `for_each`.
pub fn for_each_between(text: &str, breaks: &[usize], mut f: impl FnMut(&str, u32)) {
    between(text, breaks, |part, _, base| {
        let mut last = None;
        for_each(part, |word, pos| {
            let pos = base.saturating_add(pos);
            last = Some(pos);
            f(word, pos);
        });
        last
    });
}

/// As `for_each_between`, with the byte range in the whole `text` of each word.
pub fn for_each_spanned_between(
    text: &str,
    breaks: &[usize],
    mut f: impl FnMut(&str, u32, Range<usize>),
) {
    between(text, breaks, |part, at, base| {
        let mut last = None;
        for_each_spanned(part, |word, pos, span| {
            let pos = base.saturating_add(pos);
            last = Some(pos);
            f(word, pos, span.start + at..span.end + at);
        });
        last
    });
}

/// Calls `part(text, its offset, first position)` for each stretch between breaks; `part`
/// returns the last position it gave a word.
fn between(text: &str, breaks: &[usize], mut part: impl FnMut(&str, usize, u32) -> Option<u32>) {
    let mut start = 0;
    let mut base = 0u32;
    let mut parts = breaks
        .iter()
        .copied()
        .filter(|&b| b > 0 && b < text.len() && text.is_char_boundary(b));
    loop {
        let end = loop {
            match parts.next() {
                Some(b) if b <= start => continue,
                Some(b) => break b,
                None => break text.len(),
            }
        };
        if let Some(last) = part(&text[start..end], start, base) {
            // One position stays unused between the last word and the next.
            base = last.saturating_add(2);
        }
        if end == text.len() {
            return;
        }
        start = end;
    }
}

/// As `for_each`, also telling for each word whether it is a letter or mark of a script
/// written without spaces (Thai, Lao, Khmer, Myanmar) and, if so, whether the character
/// before it, after normalization, was one too: such words with nothing between them form a
/// run.
pub fn for_each_joined(text: &str, mut f: impl FnMut(&str, Joined)) {
    let mut words = Words::new(true, |word: &str, _, _, joined| f(word, joined));
    words.normalized(text, false);
}

/// How a word stands to the word before it (see [`for_each_joined`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joined {
    /// Not a letter or mark of a script written without spaces.
    Other,
    /// Such a letter or mark that begins a run.
    Starts,
    /// Such a letter or mark that continues the run of the word before it.
    Continues,
}

/// The number of words of `text` as the earlier rule counted them: Thai, Lao, Khmer and
/// Myanmar letters and marks in runs, as letters of other scripts are. Page and evidence
/// word counts keep this count, so what a reading records and which pages are recognized
/// do not change with the words the index stores.
pub fn count_in_runs(text: &str) -> u64 {
    let mut n = 0;
    let mut words = Words::new(false, |_: &str, _, _, _| n += 1);
    words.normalized(text, false);
    n
}

struct Words<F> {
    word: String,
    len: usize,
    pos: u32,
    span: Range<usize>,
    /// Whether letters and marks of scripts written without spaces are each a word.
    split: bool,
    /// Whether the last character pushed was such a letter or mark.
    after_unspaced: bool,
    emit_word: F,
}

impl<F: FnMut(&str, u32, Range<usize>, Joined)> Words<F> {
    fn new(split: bool, emit_word: F) -> Self {
        Self {
            word: String::new(),
            len: 0,
            pos: 0,
            span: 0..0,
            split,
            after_unspaced: false,
            emit_word,
        }
    }

    /// Pushes every character of `text` after NFKC, with its source span if `spanned`.
    fn normalized(&mut self, text: &str, spanned: bool) {
        if spanned {
            self.spanned(text);
        } else if text.is_ascii() {
            for (start, c) in text.char_indices() {
                self.push(c, start..start + 1);
            }
        } else {
            for c in text.nfkc() {
                self.push(c, 0..0);
            }
        }
        self.emit(Joined::Other);
    }

    /// A raw ASCII starter cannot be the second half of a canonical composition.
    /// Inside ASCII islands, skip Unicode normalization. Keep the final
    /// starter with the following non-ASCII text so e + acute can still compose.
    fn spanned(&mut self, text: &str) {
        let bytes = text.as_bytes();
        if text.is_ascii() {
            self.ascii(text, 0);
            return;
        }
        let mut start = 0;
        let mut next = 0;
        while next < bytes.len() {
            let first = next
                + bytes[next..]
                    .iter()
                    .position(u8::is_ascii)
                    .unwrap_or(bytes.len() - next);
            let end = first
                + bytes[first..]
                    .iter()
                    .position(|b| !b.is_ascii())
                    .unwrap_or(bytes.len() - first);
            if end - first >= 2 {
                self.unicode_span(&text[start..first], start);
                let until = if end < bytes.len() { end - 1 } else { end };
                self.ascii(&text[first..until], first);
                start = until;
            }
            next = end;
        }
        self.unicode_span(&text[start..], start);
    }

    fn unicode_span(&mut self, text: &str, offset: usize) {
        spanned_nfkc(text, |c, span| {
            self.push(c, offset + span.start..offset + span.end)
        });
    }

    /// Append ordinary, single-byte letters and digits to the same unfinished
    /// token; positions, normalization expansions and the 64-character cut stay
    /// entirely with the shared word state.
    fn ascii(&mut self, text: &str, offset: usize) {
        if text.is_empty() {
            return;
        }
        self.after_unspaced = false;
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if !bytes[i].is_ascii_alphanumeric() {
                self.emit(Joined::Other);
                i += 1;
                continue;
            }
            let start = i;
            let mut uppercase = false;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                uppercase |= bytes[i].is_ascii_uppercase();
                i += 1;
            }
            // Between separators a lowercase word is already normalized.
            // At either edge the same token might include Unicode text.
            if self.len == 0 && !uppercase && i < bytes.len() {
                if i - start <= MAX_WORD_CHARS {
                    (self.emit_word)(
                        &text[start..i],
                        self.pos,
                        offset + start..offset + i,
                        Joined::Other,
                    );
                }
                self.pos = self.pos.saturating_add(1);
                i += 1;
                continue;
            }
            if self.len == 0 {
                self.span.start = offset + start;
            }
            self.span.end = offset + i;
            let keep = (i - start).min(MAX_WORD_CHARS.saturating_sub(self.len));
            self.len += i - start;
            let part = &text[start..start + keep];
            if uppercase {
                self.word
                    .extend(part.bytes().map(|b| char::from(b.to_ascii_lowercase())));
            } else {
                self.word.push_str(part);
            }
        }
    }

    fn push(&mut self, c: char, span: Range<usize>) {
        let after_unspaced = std::mem::replace(&mut self.after_unspaced, false);
        if self.split && is_unspaced(c) {
            self.emit(Joined::Other);
            self.add(c, span);
            self.emit(if after_unspaced {
                Joined::Continues
            } else {
                Joined::Starts
            });
            self.after_unspaced = true;
        } else if is_ideograph(c) {
            self.emit(Joined::Other);
            self.add(c, span);
            self.emit(Joined::Other);
        } else if c.is_alphanumeric() || (self.len > 0 && is_combining_mark(c)) {
            self.add(c, span);
        } else {
            self.emit(Joined::Other);
        }
    }

    fn add(&mut self, c: char, span: Range<usize>) {
        if self.len == 0 {
            self.span = span;
        } else {
            include(&mut self.span, span);
        }
        self.len += 1;
        if self.len <= MAX_WORD_CHARS {
            self.word.extend(c.to_lowercase());
        }
    }

    fn emit(&mut self, joined: Joined) {
        if self.len == 0 {
            return;
        }
        if self.len <= MAX_WORD_CHARS {
            (self.emit_word)(&self.word, self.pos, self.span.clone(), joined);
        }
        self.pos = self.pos.saturating_add(1);
        self.word.clear();
        self.len = 0;
    }
}

fn include(span: &mut Range<usize>, other: Range<usize>) {
    span.start = span.start.min(other.start);
    span.end = span.end.max(other.end);
}

struct Scalar {
    ch: char,
    span: Range<usize>,
    class: u8,
}

impl Scalar {
    fn compose(&mut self, next: &Self) -> bool {
        // A canonical composition never takes an ASCII character as its second part.
        if next.ch.is_ascii() {
            return false;
        }
        let Some(composed) = compose(self.ch, next.ch) else {
            return false;
        };
        self.ch = composed;
        include(&mut self.span, next.span.clone());
        true
    }
}

/// Compatibility decomposition and canonical recomposition, retaining the source
/// spans through reordering and composition. Only the current combining sequence
/// is buffered.
fn spanned_nfkc(text: &str, mut emit: impl FnMut(char, Range<usize>)) {
    let mut starter: Option<Scalar> = None;
    let mut marks = Vec::<Scalar>::new();
    let mut flush =
        |starter: &mut Option<Scalar>, marks: &mut Vec<Scalar>, next: Option<Scalar>| {
            marks.sort_by_key(|part| part.class);
            if let Some(base) = starter {
                let mut blocked = 0;
                marks.retain(|part| {
                    if blocked < part.class && base.compose(part) {
                        false
                    } else {
                        blocked = part.class;
                        true
                    }
                });
                if marks.is_empty() && next.as_ref().is_some_and(|part| base.compose(part)) {
                    return;
                }
            }
            if let Some(part) = starter.take() {
                emit(part.ch, part.span);
            }
            for part in marks.drain(..) {
                emit(part.ch, part.span);
            }
            *starter = next;
        };
    for (start, c) in text.char_indices() {
        decompose_compatible(c, |ch| {
            let part = Scalar {
                ch,
                span: start..start + c.len_utf8(),
                class: canonical_combining_class(ch),
            };
            if part.class == 0 {
                flush(&mut starter, &mut marks, Some(part));
            } else {
                marks.push(part);
            }
        });
    }
    flush(&mut starter, &mut marks, None);
}

/// A case-insensitive key for matching displayed filenames or saved labels.
/// Unlike word tokenization it preserves punctuation, accents and spacing.
pub fn display_key(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_uppercase();
    }
    // Case conversion can split a letter into several scalars (e.g. ΐ).
    // Start from the same decomposed sequence and recompose after conversion.
    // Lower first so ẞ and ß both expand to SS. Upper unifies σ and final ς.
    let mut key = String::with_capacity(text.len());
    for c in text.nfd().flat_map(char::to_lowercase) {
        if c == 'ı' {
            key.push(c);
        } else {
            key.extend(c.to_uppercase());
        }
    }
    key.nfc().collect()
}

/// The words of `text`, in order.
pub fn tokens(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    for_each(text, |w, _| v.push(w.to_string()));
    v
}

/// A letter or mark (general category L* or M*) of Thai, Lao, Myanmar (with its extended
/// blocks) or Khmer (with Khmer Symbols): these scripts are written without spaces between
/// words, so each such character is a word. Their digits are not: they form runs as other
/// digits do.
fn is_unspaced(c: char) -> bool {
    matches!(c as u32,
        0x0E00..=0x0EFF       // Thai, Lao
        | 0x1000..=0x109F     // Myanmar
        | 0x1780..=0x17FF     // Khmer
        | 0x19E0..=0x19FF     // Khmer Symbols
        | 0xA9E0..=0xA9FF     // Myanmar Extended-B
        | 0xAA60..=0xAA7F) // Myanmar Extended-A
        // In these blocks, Alphabetic adds only marks to the letters.
        && (c.is_alphabetic() || is_combining_mark(c))
        && !(plant("thai-mark-joins") && (0x0E00..=0x0E7F).contains(&(c as u32)) && is_combining_mark(c))
}

fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").ok().as_deref() == Some(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}

/// Han, Hiragana and Katakana: written without spaces, so each character is a word.
fn is_ideograph(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF       // Hiragana, Katakana
        | 0x3400..=0x4DBF     // Han extension A
        | 0x4E00..=0x9FFF     // Han
        | 0xF900..=0xFAFF     // Han compatibility
        | 0x20000..=0x3FFFF) // Han extensions B and later
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_pos(t: &str) -> Vec<(String, u32)> {
        let mut v = Vec::new();
        for_each(t, |w, p| v.push((w.to_string(), p)));
        v
    }

    #[test]
    fn spanned_ascii_islands_match_the_unsplit_unicode_machine() {
        let atoms = [
            "a",
            "ASCII-B27?xyz",
            " .!\t",
            "0123456789",
            " e\u{301}",
            "\u{301}\u{323}",
            "ﬁ",
            "Ｌ",
            "Ångström",
            "ไทย",
            "東京",
            "한글",
            "İİ",
        ];
        let collect = |raw: &str, new: bool| {
            let mut out = Vec::new();
            let mut w = Words::new(true, |s: &str, p, r, j| out.push((s.to_owned(), p, r, j)));
            if new {
                w.normalized(raw, true);
            } else {
                spanned_nfkc(raw, |c, r| w.push(c, r));
                w.emit(Joined::Other);
            }
            out
        };
        for width in [0, 1, 16, 30, 31, 32, 33, 63, 64, 65, 90] {
            for l in atoms {
                for r in atoms {
                    let input = format!(
                        "{l}{}e\u{301}{r}{}.{l}{r}",
                        "R".repeat(width),
                        " ascii Word49".repeat(width / 3)
                    );
                    assert_eq!(collect(&input, true), collect(&input, false), "{input}");
                }
            }
        }
    }

    #[test]
    fn splits_on_everything_but_letters_and_digits() {
        assert_eq!(
            tokens("Hello, World! e-mail 3.14 _x_"),
            ["hello", "world", "e", "mail", "3", "14", "x"]
        );
    }

    #[test]
    fn folds_compatibility_forms_and_case() {
        assert_eq!(
            tokens("ﬁnd ＡＢＣ STRASSE Straße"),
            ["find", "abc", "strasse", "straße"]
        );
    }

    #[test]
    fn keeps_combining_marks_inside_words() {
        // "e" + combining acute composes under NFKC; a Devanagari vowel sign stays inside its word.
        assert_eq!(tokens("cafe\u{301} हिन्दी"), ["café", "हिन्दी"]);
    }

    #[test]
    fn ideographs_are_single_words() {
        assert_eq!(
            tokens("東京タワーabc"),
            ["東", "京", "タ", "ワ", "ー", "abc"]
        );
    }

    #[test]
    fn breaks_leave_a_position_unused_and_keep_spans_whole() {
        let text = "tagged vervain\nBobbin order\nvervain bobbin";
        let mut seen = Vec::new();
        // The second break is out of order and ignored; 5 is inside no word.
        for_each_spanned_between(text, &[15, 3, 28], |word, pos, span| {
            seen.push((word.to_owned(), pos, &text[span]));
        });
        let positions: Vec<_> = seen.iter().map(|(w, p, _)| (w.as_str(), *p)).collect();
        assert_eq!(
            positions,
            [
                ("tagged", 0),
                ("vervain", 1),
                ("bobbin", 3),
                ("order", 4),
                ("vervain", 6),
                ("bobbin", 7)
            ]
        );
        assert!(
            seen.iter()
                .all(|(w, _, source)| source.to_lowercase() == *w)
        );
        let mut plain = Vec::new();
        for_each_between(text, &[15, 3, 28], |word, pos| {
            plain.push((word.to_owned(), pos))
        });
        assert_eq!(
            plain,
            seen.iter()
                .map(|(w, p, _)| (w.clone(), *p))
                .collect::<Vec<_>>()
        );
        let mut none = Vec::new();
        for_each_between(text, &[], |word, pos| none.push((word.to_owned(), pos)));
        assert_eq!(none, with_pos(text));
        // A break inside a character or outside the text is ignored.
        let mut odd = Vec::new();
        for_each_between("é x", &[1, 99], |word, pos| {
            odd.push((word.to_owned(), pos))
        });
        assert_eq!(odd, with_pos("é x"));
    }

    #[test]
    fn long_words_are_dropped_but_take_a_position() {
        let long = "a".repeat(MAX_WORD_CHARS + 1);
        assert_eq!(
            with_pos(&format!("x {long} y")),
            [("x".to_string(), 0), ("y".to_string(), 2)]
        );
    }

    #[test]
    fn source_spans_follow_normalization_and_preserve_positions() {
        let text = "ﬁnd \u{1100}\u{1161} cafe\u{301}\u{327} 東京 ㌀ ＡＢＣ";
        let mut seen = Vec::new();
        for_each_spanned(text, |word, pos, span| {
            seen.push(((word.to_owned(), pos), &text[span]));
        });
        assert_eq!(
            seen.iter()
                .map(|(word, _)| word.clone())
                .collect::<Vec<_>>(),
            with_pos(text)
        );
        assert_eq!(
            seen.iter().map(|(_, source)| *source).collect::<Vec<_>>(),
            [
                "ﬁnd",
                "\u{1100}\u{1161}",
                "cafe\u{301}\u{327}",
                "東",
                "京",
                "㌀",
                "㌀",
                "㌀",
                "㌀",
                "ＡＢＣ"
            ]
        );
    }

    #[test]
    fn letters_and_marks_of_unspaced_scripts_are_each_a_word() {
        // Thai: consonants, a vowel mark above, a tone mark, a cancellation mark.
        assert_eq!(tokens("อนุรักษ์"), ["อ", "น", "ุ", "ร", "ั", "ก", "ษ", "์"]);
        // Lao, Khmer (with a subscript sign and a vowel sign), Myanmar (with spacing marks).
        assert_eq!(tokens("ລາວ"), ["ລ", "າ", "ວ"]);
        assert_eq!(tokens("ខ្មែរ"), ["ខ", "្", "ម", "ែ", "រ"]);
        assert_eq!(tokens("မြန်မာ"), ["မ", "ြ", "န", "်", "မ", "ာ"]);
        // Myanmar Extended-A and -B letters, and the Thai repetition sign (Lm).
        assert_eq!(tokens("ꩠꧠๆ"), ["ꩠ", "ꧠ", "ๆ"]);
    }

    #[test]
    fn their_digits_stay_runs_and_other_characters_are_unchanged() {
        // Thai, Lao, Khmer and Myanmar digits join each other and Latin as other digits do.
        assert_eq!(
            tokens("ก๑๒3x ໑໒ ០១ ၁၂ ႑႒"),
            ["ก", "๑๒3x", "໑໒", "០១", "၁၂", "႑႒"]
        );
        // Punctuation and symbols of these blocks separate words; a mark of another script
        // after such a letter is not part of a word, as after Han.
        assert_eq!(tokens("ก๏ข ฿ ៘ ᧠ ก\u{301}x"), ["ก", "ข", "ก", "x"]);
        // NFKC first: SARA AM is NIKHAHIT and SARA AA.
        assert_eq!(tokens("ทำ"), ["ท", "ํ", "า"]);
        // A word of another script next to such a letter stays whole.
        assert_eq!(tokens("abcกdef"), ["abc", "ก", "def"]);
    }

    #[test]
    fn runs_are_letters_and_marks_with_nothing_between() {
        let mut seen = Vec::new();
        for_each_joined("กข คง1จ abc", |word, joined| {
            seen.push((word.to_owned(), joined));
        });
        use Joined::*;
        assert_eq!(
            seen,
            [
                ("ก".into(), Starts),
                ("ข".into(), Continues),
                ("ค".into(), Starts),
                ("ง".into(), Continues),
                ("1".into(), Other),
                ("จ".into(), Starts),
                ("abc".into(), Other),
            ]
        );
        // Reordered marks and one character that normalizes to two stay in the run.
        let mut seen = Vec::new();
        for_each_joined("ກ\u{ec8}\u{eb8}ທຳ", |_, joined| seen.push(joined));
        assert_eq!(
            seen,
            [
                Starts, Continues, Continues, Continues, Continues, Continues
            ]
        );
    }

    #[test]
    fn counting_in_runs_is_the_earlier_count() {
        assert_eq!(count_in_runs("อนุรักษ์พลังงาน abc ทำ"), 3);
        assert_eq!(count_in_runs("東京 ab-cd"), 4);
        // A run of more than 64 characters was dropped, so it is not counted.
        assert_eq!(count_in_runs(&"ก".repeat(MAX_WORD_CHARS + 1)), 0);
        assert_eq!(count_in_runs(""), 0);
        let mut n = 0;
        for_each("x y ก", |_, _| n += 1);
        assert_eq!(count_in_runs("x y ก"), n);
    }

    #[test]
    fn empty_and_symbol_only_input() {
        assert!(tokens("").is_empty());
        assert!(tokens(" .,;— ").is_empty());
    }
}

#[test]
fn spanned_scans_borrow_complete_lowercase_ascii_words() {
    // The last ASCII starter before a non-ASCII scalar might still compose.
    let text = "é red planet e\u{301} 中文 2025 abcＤ";
    let mut tokens = Vec::new();
    for_each_spanned(text, |word, pos, span| {
        if matches!(word, "red" | "planet" | "2025") {
            assert!(std::ptr::eq(word, &text[span.clone()]), "copied {word}");
        }
        tokens.push((word.to_owned(), pos, text[span].to_owned()));
    });
    assert_eq!(tokens[2], ("planet".into(), 2, "planet".into()));
    assert_eq!(tokens[3], ("é".into(), 3, "e\u{301}".into()));
    assert_eq!(tokens[7], ("abcd".into(), 7, "abcＤ".into()));
}
