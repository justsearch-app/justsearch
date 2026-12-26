use crate::codec::{Cursor, Lengths, List, find_term, identity, term_head, term_lists};
use crate::{Result, View, invalid};

#[derive(Clone, Debug, Default)]
pub struct Query {
    pub words: Vec<String>,
    pub phrases: Vec<Vec<String>>,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Totals {
    pub documents: u64,
    pub field_lengths: [u64; 2],
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub piece: usize,
    pub document: u32,
    pub identity: Vec<u8>,
    pub score: f64,
}

struct ListCursor<'a> {
    cursor: Cursor<'a>,
    word: usize,
    field: usize,
    bound: f64,
}
fn below(upper: f64, threshold: f64) -> bool {
    upper < threshold - threshold.abs() * 1e-9
}
fn phrase_matches(positions: &[[Vec<u32>; 2]], phrase: &[usize]) -> bool {
    (0..2).any(|field| {
        positions[phrase[0]][field].iter().any(|start| {
            phrase[1..].iter().enumerate().all(|(offset, word)| {
                start
                    .checked_add((offset + 1) as u32)
                    .is_some_and(|pos| positions[*word][field].binary_search(&pos).is_ok())
            })
        })
    })
}

/// Live document frequencies in name/body order, one row per supplied word.
/// Unmarked pieces use stored counts; marked pieces scan document blocks, not positions.
pub fn document_frequencies(
    views: &[View<'_>],
    words: &[impl AsRef<str>],
) -> Result<Vec<[u64; 2]>> {
    let mut df = vec![[0u64; 2]; words.len()];
    for view in views {
        view.validate()?;
        for (wi, word) in words.iter().enumerate() {
            let term = find_term(view.piece, word.as_ref())?;
            if let Some(term) = &term {
                for (field, list) in term.lists.iter().enumerate() {
                    if view.dead.count() == 0 {
                        df[wi][field] += u64::from(list.count);
                    } else {
                        let mut cursor = Cursor::new(view.piece, *list);
                        while let Some((doc, _)) = cursor.next()? {
                            if !view.dead.contains(doc)? {
                                df[wi][field] += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(df)
}

/// The positions of each word in one field of one document of a view (empty for a word the
/// document lacks), for a caller that scores parts of a document, such as the mails of a
/// mailbox. The document is the `Hit::document` of a hit in this view.
pub fn positions(
    view: &View<'_>,
    document: u32,
    words: &[impl AsRef<str>],
    field: usize,
) -> Result<Vec<Vec<u32>>> {
    view.validate()?;
    let mut out = Vec::with_capacity(words.len());
    for word in words {
        out.push(match find_term(view.piece, word.as_ref())? {
            Some(term) => Cursor::new(view.piece, term.lists[field.min(1)]).positions(document)?,
            None => Vec::new(),
        });
    }
    Ok(out)
}

/// Whether each term occurs in at least one live document, in the supplied
/// order. Unlike ranking, an existence question needs no total frequency.
/// Check each view's bounds, but don't seek another copy of a proven word.
pub fn live_word_presence(views: &[View<'_>], words: &[impl AsRef<str>]) -> Result<Vec<bool>> {
    let mut present = vec![false; words.len()];
    let mut remaining = words.len();
    for view in views {
        view.validate()?;
        if remaining == 0 || view.dead.count() == u64::from(view.piece.documents) {
            continue;
        }
        for (word, seen) in words.iter().zip(&mut present) {
            if !*seen
                && let Some(term) = find_term(view.piece, word.as_ref())?
                && has_live_posting(view, &term.lists)?
            {
                *seen = true;
                remaining -= 1;
            }
        }
    }
    Ok(present)
}

/// A complete proof of absence/uniqueness, or a request replaced while searching.
pub enum Candidate<'a> {
    Complete(Option<&'a str>),
    Interrupted,
}

/// Check sorted, distinct possible spellings against the whole live vocabulary.
/// Share comparison nodes across keys; only matching terms need their postings
/// descriptors. Two different live words prove ambiguity immediately.
pub fn unique_live_candidate_while<'w>(
    views: &[View<'_>],
    words: &[&'w str],
    mut current: impl FnMut() -> bool,
) -> Result<Candidate<'w>> {
    let mut answer = None;
    let mut scratch = Vec::new();
    let mut todo = Vec::new();
    for view in views {
        view.validate()?;
        todo.push((0u32, view.piece.terms, words));
        while let Some((lo, hi, keys)) = todo.pop() {
            if lo >= hi || keys.is_empty() {
                continue;
            }
            if !current() {
                return Ok(Candidate::Interrupted);
            }
            let mid = lo + (hi - lo) / 2;
            let head = term_head(view.piece, mid, &mut scratch)?;
            let cut = keys.partition_point(|k| *k < head.word);
            let eq = keys.get(cut) == Some(&head.word);
            if eq {
                let key = keys[cut];
                let lists = term_lists(view.piece, &head)?;
                if answer != Some(key) && has_live_posting(view, &lists)? {
                    if answer.is_some() {
                        return Ok(Candidate::Complete(None));
                    }
                    answer = Some(key);
                }
            }
            todo.push((lo, mid, &keys[..cut]));
            todo.push((mid + 1, hi, &keys[cut + usize::from(eq)..]));
        }
    }
    Ok(Candidate::Complete(answer))
}

/// Bounded variant for callers that prefer an abstention to completing the walk.
pub fn unique_live_candidate<'w>(
    views: &[View<'_>],
    words: &[&'w str],
    budget: &mut usize,
) -> Result<Option<&'w str>> {
    let result = unique_live_candidate_while(views, words, || {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        true
    })?;
    Ok(match result {
        Candidate::Interrupted => None,
        Candidate::Complete(answer) => answer,
    })
}

pub(super) fn has_live_posting(view: &View<'_>, lists: &[List; 2]) -> Result<bool> {
    let dead = view.dead.count();
    if dead == u64::from(view.piece.documents) {
        return Ok(false);
    }
    for &list in lists {
        if u64::from(list.count) > dead {
            return Ok(true);
        }
        let mut cursor = Cursor::new(view.piece, list);
        while let Some((doc, _)) = cursor.next()? {
            if !view.dead.contains(doc)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// OR over distinct words, AND over phrases; BM25 per field, with byte identity tie breaks.
/// Caller totals must describe exactly the live collection. No document scan learns them here.
pub fn search(views: &[View<'_>], query: &Query, totals: Totals, limit: usize) -> Result<Vec<Hit>> {
    search_by(views, query, totals, limit, |a, b| a.cmp(b))
}

/// Rank with the caller's identity order for ties, including ties at the result limit.
pub fn search_by(
    views: &[View<'_>],
    query: &Query,
    totals: Totals,
    limit: usize,
    compare: impl Fn(&[u8], &[u8]) -> std::cmp::Ordering,
) -> Result<Vec<Hit>> {
    let mut hits = Vec::new();
    walk(views, query, totals, limit, |hit, _| {
        let index = hits.partition_point(|old: &Hit| {
            old.score > hit.score
                || (old.score == hit.score && !compare(&old.identity, &hit.identity).is_gt())
        });
        if index < limit {
            hits.insert(index, hit);
            if hits.len() > limit {
                hits.pop();
            }
        }
        Ok(if hits.len() == limit {
            hits.last().map_or(0.0, |h| h.score)
        } else {
            0.0
        })
    })?;
    Ok(hits)
}

/// Visit every matching document with its collection-wide score, without a relevance cutoff.
pub fn each_match(
    views: &[View<'_>],
    query: &Query,
    totals: Totals,
    mut visit: impl FnMut(Hit) -> Result<()>,
) -> Result<()> {
    each_match_with_counts(views, query, totals, |hit, _| visit(hit))
}

/// Also expose the live name/body frequencies already collected for this hit.
/// They follow the first appearance of each distinct query word. Borrowing
/// these counts requires no second posting walk and reads no stored document.
pub fn each_match_with_counts(
    views: &[View<'_>],
    query: &Query,
    totals: Totals,
    mut visit: impl FnMut(Hit, &[[u32; 2]]) -> Result<()>,
) -> Result<()> {
    walk(views, query, totals, 1, |hit, counts| {
        visit(hit, counts)?;
        Ok(0.0)
    })
}

fn walk(
    views: &[View<'_>],
    query: &Query,
    totals: Totals,
    limit: usize,
    mut visit: impl FnMut(Hit, &[[u32; 2]]) -> Result<f64>,
) -> Result<()> {
    let mut live = 0u64;
    let mut result_bound = usize::MAX;
    for view in views {
        view.validate()?;
        live += u64::from(view.piece.document_count()) - view.dead.count();
        result_bound = result_bound.min(view.piece.limits.results);
    }
    if totals.documents != live {
        return Err(invalid("live document total disagrees with views"));
    }
    if limit > result_bound {
        return Err(invalid("result count bound"));
    }
    let mut words = Vec::new();
    for word in &query.words {
        if !words.contains(&word.as_str()) {
            words.push(word.as_str());
        }
    }
    let phrases: Vec<Vec<usize>> = query
        .phrases
        .iter()
        .map(|phrase| {
            if phrase.len() < 2 {
                return Err(invalid("phrase needs at least two words"));
            }
            phrase
                .iter()
                .map(|word| {
                    words
                        .iter()
                        .position(|w| *w == word)
                        .ok_or_else(|| invalid("phrase word absent from query"))
                })
                .collect()
        })
        .collect::<Result<_>>()?;
    if words.is_empty() || live == 0 || limit == 0 {
        return Ok(());
    }
    let df = document_frequencies(views, &words)?;
    let avg = totals
        .field_lengths
        .map(|length| length as f64 / live as f64);
    let idf: Vec<_> = df
        .iter()
        .map(|counts| {
            counts
                .map(|count| (1.0 + (live as f64 - count as f64 + 0.5) / (count as f64 + 0.5)).ln())
        })
        .collect();
    let mut threshold = 0.0;
    let mut contributions = vec![[0.0; 2]; words.len()];
    let mut counts = vec![[0u32; 2]; words.len()];
    for (piece, view) in views.iter().enumerate() {
        let mut cursors = Vec::new();
        for (word, text) in words.iter().enumerate() {
            if let Some(term) = find_term(view.piece, text)? {
                for (field, list) in term.lists.iter().enumerate() {
                    if list.count != 0 {
                        let mut cursor = Cursor::new(view.piece, *list);
                        cursor.seek(0)?;
                        cursors.push(ListCursor {
                            cursor,
                            word,
                            field,
                            bound: idf[word][field],
                        });
                    }
                }
            }
        }
        cursors.sort_by(|a, b| b.bound.total_cmp(&a.bound));
        let mut lengths = Lengths::new(view.piece);
        let mut next = 0;
        loop {
            // The suffix cannot supply a competitive document on its own. It is
            // sought only for candidates supplied by the remaining prefix.
            let mut active = cursors.len();
            let mut bound = 0.0;
            while active > 0 && below(bound + cursors[active - 1].bound, threshold) {
                active -= 1;
                bound += cursors[active].bound;
            }
            if active == 0 {
                break;
            }
            let mut doc = None;
            for list in &mut cursors[..active] {
                if let Some((id, _)) = list.cursor.seek(next)? {
                    doc = Some(doc.map_or(id, |old: u32| old.min(id)));
                }
            }
            let Some(doc) = doc else {
                break;
            };
            next = doc + 1;
            if view.dead.contains(doc)? {
                continue;
            }
            let dl = lengths.get(doc)?;
            contributions.fill([0.0; 2]);
            counts.fill([0; 2]);
            let mut remaining: f64 = cursors.iter().map(|c| c.bound).sum();
            let mut partial = 0.0;
            let mut rejected = false;
            for list in &mut cursors {
                if let Some((id, count)) = list.cursor.seek(doc)?
                    && id == doc
                {
                    let field = list.field;
                    if count > dl[field] || avg[field] == 0.0 {
                        return Err(invalid("field length disagrees with postings or totals"));
                    }
                    let tf = f64::from(count);
                    let value = idf[list.word][field] * tf
                        / (tf + 1.2 * (0.25 + 0.75 * f64::from(dl[field]) / avg[field]));
                    contributions[list.word][field] = value;
                    counts[list.word][field] = count;
                    partial += value;
                }
                remaining = (remaining - list.bound).max(0.0);
                if below(partial + remaining, threshold) {
                    rejected = true;
                    break;
                }
            }
            if rejected {
                continue;
            }
            // Retain the original summation order exactly, independent of cursor order.
            let mut score = 0.0;
            for row in &contributions {
                for value in row {
                    score += value;
                }
            }
            if score < threshold {
                continue;
            }
            if !phrases.is_empty() {
                if phrases
                    .iter()
                    .any(|phrase| !(0..2).any(|field| phrase.iter().all(|w| counts[*w][field] > 0)))
                {
                    continue;
                }
                let mut positions: Vec<[Vec<u32>; 2]> =
                    (0..words.len()).map(|_| Default::default()).collect();
                for list in &mut cursors {
                    if counts[list.word][list.field] > 0
                        && phrases.iter().any(|p| {
                            p.contains(&list.word) && p.iter().all(|w| counts[*w][list.field] > 0)
                        })
                    {
                        positions[list.word][list.field] = list.cursor.positions(doc)?;
                    }
                }
                if !phrases
                    .iter()
                    .all(|phrase| phrase_matches(&positions, phrase))
                {
                    continue;
                }
            }
            threshold = visit(
                Hit {
                    piece,
                    document: doc,
                    identity: identity(view.piece, doc)?,
                    score,
                },
                &counts,
            )?;
        }
    }
    Ok(())
}
