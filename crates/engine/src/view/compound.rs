//! A compound may be remembered as two words, or two as one.
//! A pair of postings alone is not evidence that the author wrote that pair:
//! two paragraphs, two sentences or the wrong order can use the same words.
use crate::{Index, Result, word_error};
use jsr_wordindex::View;
use std::collections::BTreeSet;

type PrintedPair = (String, BTreeSet<Vec<u8>>);

impl Index {
    // A short, space-separated clue can name one printed word. A real pair
    // of adjacent postings always wins. Avoid running a phrase search unless
    // the joined spelling is live and at least one half is uncommon.
    pub(super) fn joined_word(
        &self,
        text: &str,
        words: &[String],
        views: &[View<'_>],
        current: &impl Fn() -> bool,
    ) -> Result<Option<String>> {
        let [a, b, ..] = words else { return Ok(None) };
        if words.len() > 3
            || !text.chars().all(|c| c.is_alphabetic() || c == ' ')
            || a.chars().count() < 4
            || b.chars().count() < 4
            || a.chars().count() + b.chars().count() > 32
            || !current()
        {
            return Ok(None);
        }
        let joined = format!("{a}{b}");
        if !jsr_wordindex::live_word_presence(views, &[&joined]).map_err(word_error)?[0]
            || words.contains(&joined)
            || !current()
        {
            return Ok(None);
        }
        let counts = jsr_wordindex::document_frequencies(views, &[a, b]).map_err(word_error)?;
        if counts.iter().all(|c| c[0].saturating_add(c[1]) > 128) || !current() {
            return Ok(None);
        }
        if !counts.contains(&[0, 0]) {
            // Count adjacent pairs without materializing any citations.
            let pair = format!("\"{a} {b}\"");
            if self
                .rank_words(&pair, None, crate::SearchOrder::Relevance, 0)?
                .count
                > 0
            {
                return Ok(None);
            }
        }
        Ok(Some(joined))
    }

    pub(super) fn printed_pair(
        &self,
        word: &str,
        views: &[View<'_>],
        current: &impl Fn() -> bool,
    ) -> Result<Option<PrintedPair>> {
        if !(8..=32).contains(&word.len()) || !word.bytes().all(|c| c.is_ascii_lowercase()) {
            return Ok(None);
        }
        let cuts: Vec<_> = (4..=word.len() - 4).map(|p| word.split_at(p)).collect();
        let wanted: Vec<_> = cuts.iter().flat_map(|&(a, b)| [a, b]).collect();
        let present = jsr_wordindex::live_word_presence(views, &wanted).map_err(word_error)?;
        let mut pairs = cuts
            .into_iter()
            .zip(present.as_chunks::<2>().0)
            .filter_map(|(p, held)| (held[0] && held[1]).then_some(p));
        let Some((a, b)) = pairs.next() else {
            return Ok(None);
        };
        if pairs.next().is_some() || !current() {
            return Ok(None);
        }
        // A phrase match needs both halves. Bound the number of source
        // checks by the rarer half and allow cancellation between files.
        const LIMIT: usize = 128;
        let counts = jsr_wordindex::document_frequencies(views, &[a, b]).map_err(word_error)?;
        if counts
            .iter()
            .all(|c| c[0].saturating_add(c[1]) > LIMIT as u64)
        {
            return Ok(None);
        }
        let phrase = format!("\"{a} {b}\"");
        let candidates = self.rank_words(&phrase, None, crate::SearchOrder::Relevance, LIMIT)?;
        let mut places = BTreeSet::new();
        for candidate in candidates.cited_places() {
            if !current() {
                return Ok(None);
            }
            let (key, hit) = candidate?;
            let file = hit.path.rsplit('/').next().unwrap_or(&hit.path);
            if spaced(file, a, b)
                || hit
                    .lines
                    .iter()
                    .any(|l| l.unseen.is_none() && spaced(&l.text, a, b))
            {
                places.insert(key.to_vec());
            } else if crate::plant("typed-neighbour-veto") {
                return Ok(None);
            }
        }
        Ok((!places.is_empty()).then_some((phrase, places)))
    }
}
fn spaced(text: &str, left: &str, right: &str) -> bool {
    let mut at = None;
    let mut found = false;
    jsr_tokenize::for_each_spanned(text, |w, _, span| {
        if w == right
            && let Some(old) = at
            && old < span.start
            && text.get(old..span.start).is_some_and(|gap| {
                gap.chars()
                    .all(|c| matches!(c, ' ' | '\t' | '\u{a0}' | '\u{202f}'))
            })
        {
            found = true;
        }
        at = (w == left).then_some(span.end);
    });
    found
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn on_the_same_printed_line_not_punctuation_or_two_sentences() {
        for t in ["eine Hafen Lampe", "HAFEN\u{a0}LAMPE", "Hafen\tLampe"] {
            assert!(spaced(t, "hafen", "lampe"), "{t}")
        }
        for t in [
            "Lampenhafen",
            "Hafen. Lampe",
            "Hafen/Lampe",
            "Hafen\nLampe",
            "Hafen rote Lampe",
            "Lampe Hafen",
            "Hafenlampen",
        ] {
            assert!(!spaced(t, "hafen", "lampe"), "{t}")
        }
    }
}
