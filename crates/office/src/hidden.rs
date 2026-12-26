//! Text a Word, spreadsheet or PowerPoint file hides in its default view: byte ranges of the text a
//! reader writes, with what hides them (the `hidden` lines of the evidence part; record README,
//! "The evidence part").

/// Why a range is hidden, one bit per token, in the order the tokens are written.
pub const VANISH: u16 = 1;
pub const TINY: u16 = 1 << 1;
pub const SAME_COLOUR: u16 = 1 << 2;
pub const HIDDEN_SHEET: u16 = 1 << 3;
pub const HIDDEN_ROW: u16 = 1 << 4;
pub const HIDDEN_COLUMN: u16 = 1 << 5;
pub const HIDDEN_SLIDE: u16 = 1 << 6;
pub const HIDDEN_SHAPE: u16 = 1 << 7;
pub const OFF_SLIDE: u16 = 1 << 8;
pub const NOT_IN_VIEW: u16 = 1 << 9;
const TOKENS: [&str; 10] = [
    "vanish",
    "tiny",
    "same-colour",
    "hidden-sheet",
    "hidden-row",
    "hidden-column",
    "hidden-slide",
    "hidden-shape",
    "off-slide",
    "not-in-view",
];

/// Hidden byte ranges of a text, with what hides them (the bits above).
pub type Spans = Vec<(usize, usize, u16)>;

/// The spans within `from..to`, moved so that `from` lands on `at`.
pub fn moved(spans: &[(usize, usize, u16)], from: usize, to: usize, at: usize) -> Spans {
    spans
        .iter()
        .filter_map(|&(s, e, b)| {
            let (s, e) = (s.max(from), e.min(to));
            (s < e).then(|| (s - from + at, e - from + at, b))
        })
        .collect()
}

/// Spans sorted and apart: where spans overlap, their reasons join; touching spans of the same
/// reasons join into one.
pub fn tidy(mut spans: Spans) -> Spans {
    spans.retain(|(s, e, b)| s < e && *b != 0);
    spans.sort_unstable();
    let mut points: Vec<usize> = spans.iter().flat_map(|(s, e, _)| [*s, *e]).collect();
    points.sort_unstable();
    points.dedup();
    let mut out: Spans = Vec::new();
    let mut first = 0;
    for w in points.windows(2) {
        let (a, z) = (w[0], w[1]);
        while first < spans.len() && spans[first].1 <= a {
            first += 1;
        }
        let bits = spans[first..]
            .iter()
            .take_while(|(s, _, _)| *s <= a)
            .filter(|(_, e, _)| *e > a)
            .fold(0, |b, (_, _, x)| b | x);
        if bits == 0 {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 == a && last.2 == bits => last.1 = z,
            _ => out.push((a, z, bits)),
        }
    }
    out
}

/// Spans moved through insertions into their text: `log` holds, in order, each insertion's
/// offset in the text and its length (`embedding::splice_logged`); the result is bound to the
/// new text's `len` bytes.
pub fn through_insertions(
    spans: &[(usize, usize, u16)],
    log: &[(usize, usize)],
    len: usize,
) -> Spans {
    let shift = |at: usize, inclusive: bool| -> usize {
        log.iter()
            .filter(|(o, _)| if inclusive { *o <= at } else { *o < at })
            .map(|(_, n)| n)
            .sum()
    };
    spans
        .iter()
        .filter_map(|&(s, e, b)| {
            let (s, e) = (s + shift(s, true), (e + shift(e, false)).min(len));
            (s < e).then_some((s, e, b))
        })
        .collect()
}

/// The `hidden` lines of these spans on `text` (on character boundaries; ranges of white space
/// alone are left out, as they hide nothing).
pub fn lines(spans: Spans, text: &str) -> Vec<jsr_record::Hidden> {
    tidy(spans)
        .into_iter()
        .filter_map(|(s, e, bits)| {
            let s = (s..=text.len()).find(|&i| text.is_char_boundary(i))?;
            let e = (s..=e.min(text.len()))
                .rev()
                .find(|&i| text.is_char_boundary(i))?;
            if s >= e || text[s..e].trim().is_empty() {
                return None;
            }
            let tokens: Vec<&str> = TOKENS
                .iter()
                .enumerate()
                .filter(|(i, _)| bits & (1 << i) != 0)
                .map(|(_, t)| *t)
                .collect();
            Some(jsr_record::Hidden {
                start: s,
                end: e,
                tokens: tokens.join(","),
            })
        })
        .collect()
}

/// A planted fault (tools/planted.sh) is set for this run.
pub(crate) fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").as_deref() == Ok(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_join_split_and_move() {
        // Overlaps join their reasons; touching spans of the same reasons join.
        assert_eq!(
            tidy(vec![
                (0, 10, VANISH),
                (4, 6, TINY),
                (10, 12, VANISH),
                (20, 20, TINY)
            ]),
            vec![(0, 4, VANISH), (4, 6, VANISH | TINY), (6, 12, VANISH)]
        );
        assert_eq!(moved(&[(2, 8, TINY)], 4, 20, 0), vec![(0, 4, TINY)]);
        // An insertion at a span's start moves it; one at its end does not reach into it.
        assert_eq!(
            through_insertions(&[(5, 10, VANISH)], &[(5, 3), (10, 4)], 100),
            vec![(8, 13, VANISH)]
        );
        let text = "ab cd é";
        let l = lines(
            vec![(2, 3, VANISH), (3, 5, VANISH | NOT_IN_VIEW), (6, 7, TINY)],
            text,
        );
        assert_eq!(
            l.iter()
                .map(|h| (h.start, h.end, h.tokens.as_str()))
                .collect::<Vec<_>>(),
            vec![(3, 5, "vanish,not-in-view")]
        );
    }
}
