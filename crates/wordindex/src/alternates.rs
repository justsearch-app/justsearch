//! Intersect per-letter alternatives with a pre-existing, ordered dictionary.
//! Skip the entire interval between the next possible spelling and the next
//! actual term. In particular no Cartesian product is built, no document is
//! opened, and only a fully matched term needs its live postings checked.
use crate::{
    Result, View,
    codec::{term_head, term_lists},
};
use std::collections::BTreeSet;

// The least string permitted by columns which is >= the word. Return true for
// an exact member. Unicode scalar order equals lexicographic UTF-8 order here.
fn ceiling(cols: &[&[char]], word: &str, out: &mut String) -> Option<bool> {
    out.clear();
    let mut term = word.chars();
    let mut next = None;
    for (i, col) in cols.iter().enumerate() {
        let Some(c) = term.next() else {
            for col in &cols[i..] {
                out.push(col[0]);
            }
            return Some(false);
        };
        match col.binary_search(&c) {
            Ok(k) => {
                if let Some(&greater) = col.get(k + 1) {
                    next = Some((out.len(), i, greater));
                }
                out.push(c);
            }
            Err(k) => {
                if let Some(&higher) = col.get(k) {
                    out.push(higher);
                    for col in &cols[i + 1..] {
                        out.push(col[0]);
                    }
                    return Some(false);
                } else {
                    let (len, j, higher) = next?;
                    out.truncate(len);
                    out.push(higher);
                    for col in &cols[j + 1..] {
                        out.push(col[0]);
                    }
                    return Some(false);
                }
            }
        }
    }
    if term.next().is_none() {
        return Some(true);
    }
    let (len, j, higher) = next?;
    out.truncate(len);
    out.push(higher);
    for col in &cols[j + 1..] {
        out.push(col[0]);
    }
    Some(false)
}

/// Reading marks one letter can carry in a word looked for.
const MARKS_PER_LETTER: usize = 3;

/// As `ceiling`, where up to `MARKS_PER_LETTER` of `marks` can follow every letter.
fn ceiling_marked(cols: &[&[char]], marks: &[char], word: &str, out: &mut String) -> Option<bool> {
    out.clear();
    // The least character after `c`, if any, that can stand at a place: `at` letters and `on`
    // marks on the last of them came before it.
    let above = |at: usize, on: usize, c: Option<char>| {
        let least = |of: &[char]| {
            of.get(c.map_or(0, |c| of.partition_point(|&x| x <= c)))
                .copied()
        };
        let letter = cols.get(at).and_then(|col| least(col));
        let mark = (at > 0 && on < MARKS_PER_LETTER)
            .then(|| least(marks))
            .flatten();
        letter.into_iter().chain(mark).min()
    };
    let step = |at: usize, on: usize, c: char| {
        if marks.binary_search(&c).is_ok() {
            (at, on + 1)
        } else {
            (at + 1, 0)
        }
    };
    let finish = |out: &mut String, mut at: usize, mut on: usize| {
        while at < cols.len() {
            let Some(c) = above(at, on, None) else { break };
            out.push(c);
            (at, on) = step(at, on, c);
        }
    };
    let (mut at, mut on) = (0, 0);
    let mut next = None;
    for c in word.chars() {
        let here = (out.len(), at, on);
        if let Some(greater) = above(at, on, Some(c)) {
            next = Some((here, greater));
        }
        let allowed = cols
            .get(at)
            .is_some_and(|col| col.binary_search(&c).is_ok())
            || at > 0 && on < MARKS_PER_LETTER && marks.binary_search(&c).is_ok();
        if !allowed {
            let ((len, a, o), greater) = next?;
            out.truncate(len);
            out.push(greater);
            let (a, o) = step(a, o, greater);
            finish(out, a, o);
            return Some(false);
        }
        out.push(c);
        (at, on) = step(at, on, c);
    }
    if at == cols.len() {
        return Some(true);
    }
    finish(out, at, on);
    Some(false)
}

/// As `live_spellings_while`, for words whose letters can carry reading marks: `marks`, in
/// order, none of them in a column. At most 16 answers: endings alone give a word several.
pub fn live_marked_spellings_while(
    views: &[View<'_>],
    columns: &[&[char]],
    marks: &[char],
    skip: &str,
    current: impl FnMut() -> bool,
) -> Result<Option<Vec<String>>> {
    if !marks.windows(2).all(|v| v[0] < v[1])
        || columns
            .iter()
            .flat_map(|c| c.iter())
            .any(|c| marks.contains(c))
    {
        return Ok(None);
    }
    let seek = |word: &str, out: &mut String| ceiling_marked(columns, marks, word, out);
    let width = columns.len() * (1 + MARKS_PER_LETTER);
    live_while(views, columns, (width, 16), skip, seek, current)
}

/// The complete live alternatives, or `None` for an interrupted or overly
/// broad/costly lookup. No partial subset is presented as a verified answer.
pub fn live_spellings_while(
    views: &[View<'_>],
    columns: &[&[char]],
    skip: &str,
    current: impl FnMut() -> bool,
) -> Result<Option<Vec<String>>> {
    let seek = |word: &str, out: &mut String| ceiling(columns, word, out);
    live_while(views, columns, (columns.len(), 8), skip, seek, current)
}

/// `seek` gives the least spelling that is no less than a word, and whether it is that word.
/// `width`: the most characters a spelling has; `most`: the most answers.
fn live_while(
    views: &[View<'_>],
    columns: &[&[char]],
    (width, most): (usize, usize),
    skip: &str,
    seek: impl Fn(&str, &mut String) -> Option<bool>,
    mut current: impl FnMut() -> bool,
) -> Result<Option<Vec<String>>> {
    if columns.is_empty()
        || columns.len() > 32
        || columns
            .iter()
            .any(|c| c.is_empty() || !c.windows(2).all(|v| v[0] < v[1]))
    {
        return Ok(None);
    }
    let (mut minimum, mut needle, mut scratch) = (String::new(), String::new(), Vec::new());
    seek("", &mut minimum);
    let mut answer = BTreeSet::new();
    let mut visits = 0usize;
    for v in views {
        v.validate()?;
        if v.dead.count() == u64::from(v.piece.documents) {
            continue;
        }
        let mut from = 0;
        let mut upper: Vec<(u32, Box<[u8]>)> = Vec::new();
        needle.clone_from(&minimum);
        let mut direct = false;
        while from < v.piece.terms {
            if !current() || visits >= 320 {
                return Ok(None);
            }
            visits += 1;
            if !direct {
                // Every next spelling sorts after the last. Right-hand pivots
                // already read from this piece still bound the new binary
                // search; do not reread the entire dictionary's upper half.
                while let Some((id, token)) = upper.last() {
                    if *id >= from && token.as_ref() >= needle.as_bytes() {
                        break;
                    }
                    from = from.max(*id + 1);
                    upper.pop();
                }
                let mut end = upper.last().map_or(v.piece.terms, |x| x.0);
                while from < end {
                    let mid = from + (end - from) / 2;
                    let head = term_head(v.piece, mid, &mut scratch)?;
                    if head.word < needle.as_str() {
                        from = mid + 1
                    } else {
                        // A needle is at most four UTF-8 bytes per input
                        // character. One byte beyond it keeps strict ordering,
                        // even if the actual saved token is very large.
                        let bytes = head.word.as_bytes();
                        let n = bytes.len().min(4 * width + 1);
                        upper.push((mid, bytes[..n].into()));
                        end = mid
                    }
                }
            }
            if from >= v.piece.terms {
                break;
            }
            let head = term_head(v.piece, from, &mut scratch)?;
            match seek(head.word, &mut needle) {
                None => break,
                Some(true) => {
                    if head.word != skip && !answer.contains(head.word) {
                        let lists = term_lists(v.piece, &head)?;
                        if crate::search::has_live_posting(v, &lists)? {
                            answer.insert(head.word.to_owned());
                            if answer.len() > most {
                                return Ok(None);
                            }
                        }
                    }
                    from += 1;
                    direct = true;
                }
                Some(false) => {
                    from += 1;
                    direct = false;
                }
            }
        }
    }
    Ok(Some(answer.into_iter().collect()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ceiling_with_marks_is_the_least_spelling_from_a_word_on() {
        // A letter before the marks in order (b), one after them (z), as in Arabic and Persian.
        let cols: [&[char]; 2] = [&['b', 'z'], &['c', 'y']];
        let marks = ['m', 'n'];
        let mut runs = vec![String::new()];
        for _ in 0..MARKS_PER_LETTER {
            let longer: Vec<String> = runs
                .iter()
                .flat_map(|r| marks.iter().map(move |m| format!("{r}{m}")))
                .collect();
            runs.extend(longer);
        }
        let mut all = Vec::new();
        for a in cols[0] {
            for b in cols[1] {
                for x in &runs {
                    for y in &runs {
                        all.push(format!("{a}{x}{b}{y}"));
                    }
                }
            }
        }
        all.sort();
        all.dedup();
        let mut attempts = all.clone();
        attempts.extend(
            [
                "", "a", "b", "bm", "bmmmm", "bcz", "bd", "bn", "bnnnn", "c", "z", "zyn", "zynnnn",
                "zz", "é",
            ]
            .map(str::to_owned),
        );
        for q in attempts {
            let next = all.iter().find(|x| *x >= &q);
            let mut out = String::new();
            assert_eq!(
                ceiling_marked(&cols, &marks, &q, &mut out).map(|eq| (out, eq)),
                next.map(|x| (x.clone(), x == &q)),
                "{q}"
            );
        }
    }
    #[test]
    fn ceiling_is_the_exact_product_successor_without_materializing_the_product() {
        let cols: [&[char]; 3] = [&['a', 'á', 'ä'], &['c', 'ć'], &['z', 'ż']];
        let mut all = Vec::new();
        for a in cols[0] {
            for b in cols[1] {
                for c in cols[2] {
                    all.push(format!("{a}{b}{c}"));
                }
            }
        }
        all.sort();
        let mut attempts = all.clone();
        attempts.extend(
            [
                "", "ac", "aǔ", "aćź", "aczxxxx", "âzz", "é", "äcż1", "áa", "aczα", "zzz",
            ]
            .map(str::to_owned),
        );
        for q in attempts {
            let next = all.iter().find(|x| *x >= &q);
            let mut out = String::new();
            assert_eq!(
                ceiling(&cols, &q, &mut out).map(|eq| (out, eq)),
                next.map(|x| (x.clone(), x == &q)),
                "{q}"
            );
        }
    }
}
