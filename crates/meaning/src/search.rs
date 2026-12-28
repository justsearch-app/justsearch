use crate::ledger::{required, text_record};
use crate::{
    DIMENSIONS, Error, GROUP_SIZE, Hash, MAKER, SearchLedger, SearchPlace, TOKEN_LIMIT, cut,
    cut_version, damage, group_key, norm_error, plant, read_vectors,
};
use std::cmp::Ordering;
use std::collections::{BTreeSet, BinaryHeap};
use std::ops::Range;
use std::time::{Duration, Instant};

#[path = "search_code.rs"]
mod searched;
pub use searched::{CodeCounts, code_search_limit, search_code, search_code_with_figures};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub place: Vec<u8>,
    pub score: f64,
    pub range: Range<usize>,
    pub over_limit: bool,
}

/// Phase measurements for a search, collected only with `MEASURE` enabled.
#[derive(Default)]
pub struct SearchFigures {
    pub walk: Option<Duration>,
    pub score: Duration,
    pub pass: Duration,
    pub hits: Duration,
    pub places: u64,
    pub passages: u64,
    hits_started: Option<Instant>,
}

impl SearchFigures {
    fn begin_hits(&mut self, started: Instant) -> Duration {
        let finished = Instant::now();
        self.hits_started = Some(finished);
        finished - started
    }

    /// Include the caller's conversion of meaning hits in the hit construction time.
    pub fn finish_hits(&mut self) {
        if let Some(started) = self.hits_started.take() {
            self.hits = started.elapsed();
        }
    }
}

struct Best {
    score: f64,
    passage: usize,
    hash: Hash,
    over_limit: bool,
}

struct Candidate {
    place: SearchPlace,
    best: Best,
}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        let paths = self.place.path.cmp(&other.place.path);
        let paths = if plant("meaning-ties-reverse-path") {
            paths.reverse()
        } else {
            paths
        };
        other
            .best
            .score
            .total_cmp(&self.best.score)
            .then(paths)
            .then_with(|| self.place.folder.cmp(&other.place.folder))
            .then_with(|| self.best.passage.cmp(&other.best.passage))
    }
}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Candidate {}

/// Score every passage in allowed current places in the pinned ledger. Use None for all
/// places, or pass a set of the ledger's place identities. The caller chooses the commit.
pub fn search<L: SearchLedger>(
    ledger: &L,
    question: &[f32],
    maker: &str,
    allowed: Option<&BTreeSet<Vec<u8>>>,
    limit: usize,
) -> Result<Vec<Hit>, Error<L::Error>> {
    search_with_figures::<false, L>(
        ledger,
        question,
        maker,
        allowed,
        limit,
        &mut SearchFigures::default(),
    )
}

pub fn search_with_figures<const MEASURE: bool, L: SearchLedger>(
    ledger: &L,
    question: &[f32],
    maker: &str,
    allowed: Option<&BTreeSet<Vec<u8>>>,
    limit: usize,
    figures: &mut SearchFigures,
) -> Result<Vec<Hit>, Error<L::Error>> {
    validate_question(question, maker)?;
    let started = MEASURE.then(Instant::now);
    let ignore_allowed = plant("meaning-search-allowed-ignored");
    if (allowed.is_some_and(BTreeSet::is_empty) && !ignore_allowed) || plant("meaning-q-no-hits") {
        if let Some(started) = started {
            figures.pass = figures.begin_hits(started);
        }
        return Ok(Vec::new());
    }
    let mut best = BinaryHeap::new();
    ledger.each_place(|mut place| {
        if (!place.state.current() && !(place.state.maker == MAKER && plant("meaning-rank-parked")))
            || (place.state.prefix() && plant("meaning-search-excludes-prefix"))
            || (allowed.is_some_and(|set| !set.contains(&place.id)) && !ignore_allowed)
        {
            return Ok(());
        }
        if let Some(own) = score_place::<MEASURE, L>(ledger, question, &place, None, figures)?
            && limit > 0
        {
            // Candidates only need the address of the served text and the winning passage.
            place.state.groups = Vec::new();
            keep_best(&mut best, Candidate { place, best: own }, limit);
        }
        Ok(())
    })?;
    if let Some(started) = started {
        figures.pass = figures.begin_hits(started);
    }
    hits(ledger, best)
}

/// The nearest passage of each of these places among those that are `wanted`, such as the ones
/// of some mails of a mailbox; none for a place without any.
pub fn search_parts<L: SearchLedger>(
    ledger: &L,
    question: &[f32],
    maker: &str,
    places: &BTreeSet<Vec<u8>>,
    wanted: impl Fn(&[u8], &Range<usize>) -> bool,
) -> Result<Vec<Hit>, Error<L::Error>> {
    validate_question(question, maker)?;
    let mut found = Vec::new();
    ledger.each_place(|place| {
        if !place.state.current() || !places.contains(&place.id) {
            return Ok(());
        }
        let bytes = required(ledger, &place.version.record)?;
        let passages: Vec<bool> = cut(text_record(&bytes, &place.version)?)
            .map(|passage| wanted(&place.id, &passage.range))
            .collect();
        let figures = &mut SearchFigures::default();
        if let Some(best) =
            score_place::<false, L>(ledger, question, &place, Some(&passages), figures)?
        {
            found.push(hit(ledger, Candidate { place, best })?);
        }
        Ok(())
    })?;
    Ok(found)
}

fn validate_question<E>(question: &[f32], maker: &str) -> Result<(), Error<E>> {
    if maker != MAKER && !plant("meaning-question-unknown-maker-accepted") {
        return Err(Error::InvalidQuestion("unknown meaning maker"));
    }
    if question.len() != DIMENSIONS && !plant("meaning-question-width-unchecked") {
        return Err(Error::InvalidQuestion("question must have 384 numbers"));
    }
    if question.iter().any(|value| !value.is_finite())
        && !plant("meaning-question-finite-unchecked")
    {
        return Err(Error::InvalidQuestion("question has a non-finite number"));
    }
    if norm_error(question) > 1e-3 && !plant("meaning-question-norm-unchecked") {
        return Err(Error::InvalidQuestion(
            "question vector length is outside tolerance",
        ));
    }
    Ok(())
}

fn keep_best(best: &mut BinaryHeap<Candidate>, candidate: Candidate, limit: usize) {
    if best.len() < limit {
        best.push(candidate);
    } else if let Some(mut worst) = best.peek_mut()
        && candidate < *worst
    {
        *worst = candidate;
    }
}

fn hits<L: SearchLedger>(
    ledger: &L,
    best: BinaryHeap<Candidate>,
) -> Result<Vec<Hit>, Error<L::Error>> {
    best.into_sorted_vec()
        .into_iter()
        .map(|candidate| hit(ledger, candidate))
        .collect()
}

fn score(question: &[f32], passage: &[f32]) -> f64 {
    let products = question
        .iter()
        .zip(passage)
        .map(|(&a, &b)| f64::from(a) * f64::from(b));
    if plant("meaning-score-reversed-components") {
        products.rev().fold(0.0, |sum, product| sum + product)
    } else {
        products.fold(0.0, |sum, product| sum + product)
    }
}

fn score_place<const MEASURE: bool, L: SearchLedger>(
    ledger: &L,
    question: &[f32],
    place: &SearchPlace,
    wanted: Option<&[bool]>,
    figures: &mut SearchFigures,
) -> Result<Option<Best>, Error<L::Error>> {
    let state = &place.state;
    state.check_counts()?;
    let mut best = None::<Best>;
    let skip = plant("meaning-scan-skip-last-group") && state.groups.len() > 1;
    let group_count = state.groups.len() - usize::from(skip);
    let mut count = 0;
    let mut cut_count = 0;
    for &given in state.groups.iter().take(group_count) {
        let key = group_key(place.version.fingerprint, given).map_err(Error::Damage)?;
        let bytes = required(ledger, &key)?;
        let record = read_vectors(&bytes, &key).map_err(Error::Damage)?;
        let expected = (state.passages - count as u64).min(GROUP_SIZE as u64) as usize;
        if record.sources.len() != expected {
            return Err(damage("meaning state passage count disagrees with record"));
        }
        for ((hash, tokens), passage) in record
            .sources
            .into_iter()
            .zip(record.tokens)
            .zip(record.vectors.as_chunks::<DIMENSIONS>().0)
        {
            let score = score(question, passage);
            let over_limit = tokens > TOKEN_LIMIT;
            if wanted.is_none_or(|wanted| wanted.get(count) == Some(&true))
                && best.as_ref().is_none_or(|best| score > best.score)
            {
                best = Some(Best {
                    score,
                    passage: count,
                    hash,
                    over_limit,
                });
            }
            count += 1;
            cut_count += u64::from(over_limit);
        }
    }
    if !skip && cut_count != state.over_limit {
        return Err(damage(
            "meaning state over-limit count disagrees with records",
        ));
    }
    if MEASURE {
        figures.passages += count as u64;
        figures.places += u64::from(count != 0);
    }
    Ok(best)
}

fn hit<L: SearchLedger>(ledger: &L, candidate: Candidate) -> Result<Hit, Error<L::Error>> {
    let Candidate { place, best } = candidate;
    let bytes = required(ledger, &place.version.record)?;
    let text = text_record(&bytes, &place.version)?;
    let mut passages = cut(text);
    // The parked-state plant needs only expose the otherwise excluded candidate.
    let passage = if place.state.cut != cut_version() && plant("meaning-rank-parked") {
        passages.next()
    } else {
        passages.nth(best.passage)
    }
    .ok_or_else(|| damage("meaning hit has no passage at its position"))?;
    if passage.hash != best.hash
        && !plant("meaning-hit-hash-unchecked")
        && !(place.state.cut != cut_version() && plant("meaning-rank-parked"))
    {
        return Err(damage(
            "meaning hit passage hash disagrees with served text",
        ));
    }
    Ok(Hit {
        place: place.id,
        score: best.score,
        range: passage.range,
        over_limit: best.over_limit,
    })
}
