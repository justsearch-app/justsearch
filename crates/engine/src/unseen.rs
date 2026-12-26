//! Stored text that the original's normal view does not show: where, and why.
use jsr_record::{Evidence, Hidden};
use std::{collections::BTreeSet, ops::Range};

/// What the original hides of one span of its stored text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unseen {
    /// All of the span's characters are hidden, spaces aside.
    pub whole: bool,
    /// The reader's reasons (crates/record/README.md, "Office tokens").
    pub why: BTreeSet<String>,
}

/// The hidden ranges a reading's evidence names. A part that fails its check names none.
pub(crate) fn ranges(evidence: Option<&[u8]>, text: &str) -> Vec<Hidden> {
    if crate::plant("unseen-not-noted") {
        return Vec::new();
    }
    evidence
        .and_then(|part| std::str::from_utf8(part).ok())
        .and_then(|part| Evidence::parse(part, text).ok().flatten())
        .map(|evidence| evidence.hidden)
        .unwrap_or_default()
}

/// What `hidden` (ascending and apart) hides of `span`. None when no character but spaces is.
pub fn unseen(text: &str, span: Range<usize>, hidden: &[Hidden]) -> Option<Unseen> {
    let blank = |from, to| text.get(from..to).is_none_or(|s| s.trim().is_empty());
    let mut found = Unseen {
        whole: true,
        why: BTreeSet::new(),
    };
    let mut at = span.start;
    let first = hidden.partition_point(|h| h.end <= span.start);
    for h in hidden[first..].iter().take_while(|h| h.start < span.end) {
        let (start, end) = (h.start.max(span.start), h.end.min(span.end));
        found.whole &= blank(at, start);
        at = end;
        if !blank(start, end) {
            found.why.extend(h.tokens.split(',').map(str::to_owned));
        }
    }
    found.whole &= blank(at, span.end);
    found.whole |= crate::plant("unseen-part-as-whole");
    (!found.why.is_empty()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_is_hidden_wholly_partly_or_not() {
        let text = "seen gone\tmore\n  \nlast";
        let hide = |start, end, tokens: &str| Hidden {
            start,
            end,
            tokens: tokens.into(),
        };
        let hidden = [
            hide(5, 9, "vanish"),
            hide(9, 14, "vanish,tiny"),
            hide(15, 17, "hidden-row"),
        ];
        let of = |span| {
            unseen(text, span, &hidden)
                .map(|u| (u.whole, u.why.into_iter().collect::<Vec<_>>().join(" ")))
        };
        assert_eq!(of(0..14), Some((false, "tiny vanish".into())));
        assert_eq!(of(5..14), Some((true, "tiny vanish".into())));
        assert_eq!(of(4..9), Some((true, "vanish".into())));
        assert_eq!(of(0..4), None);
        // Spaces alone say nothing.
        assert_eq!(of(15..17), None);
        assert_eq!(of(18..22), None);
        assert_eq!(unseen(text, 0..22, &[]), None);
    }

    #[test]
    fn evidence_that_fails_its_check_names_no_range() {
        let text = "a hidden word";
        let evidence = Evidence {
            hidden: vec![Hidden {
                start: 2,
                end: 8,
                tokens: "vanish".into(),
            }],
            ..Evidence::default()
        };
        let part = evidence.encode(text).unwrap();
        assert_eq!(ranges(Some(part.as_bytes()), text), evidence.hidden);
        assert!(ranges(Some(part.as_bytes()), "another text").is_empty());
        assert!(ranges(Some(&part.as_bytes()[..part.len() - 1]), text).is_empty());
        assert!(ranges(None, text).is_empty());
    }
}
