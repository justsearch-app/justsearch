use super::{Best, Candidate, Hit, SearchFigures, hits, keep_best, score, validate_question};
use crate::{
    CodeLedger, CodeRow, DIMENSIONS, Error, GROUP_SIZE, Hash, SearchPlace, TOKEN_LIMIT, code,
    cut_version, damage, group_key, ledger::required, plant, read_vectors,
};
use jsr_record::checksum;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, BinaryHeap},
    rc::Rc,
    time::Instant,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CodeCounts {
    pub rows: u64,
    pub passages: u64,
    pub groups_scored: u64,
    pub places_scored: u64,
}

pub fn code_search_limit() -> usize {
    if plant("code-limits-16-2") { 8 } else { 100 }
}

struct RankedGroup<'a> {
    place: Vec<u8>,
    path: Vec<u8>,
    folder: &'a [u8],
    group: u32,
    record: Hash,
    passages: usize,
    estimate: f64,
    estimated_passage: usize,
    ordinal: u64,
    cut: u32,
}

impl Ord for RankedGroup<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        // Estimates are finite. Equal values, including signed zeros, tie by path.
        let estimates = if self.estimate == other.estimate {
            Ordering::Equal
        } else {
            other.estimate.total_cmp(&self.estimate)
        };
        estimates
            .then_with(|| self.path.cmp(&other.path))
            .then_with(|| self.folder.cmp(other.folder))
            .then_with(|| self.group.cmp(&other.group))
    }
}

impl PartialOrd for RankedGroup<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for RankedGroup<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for RankedGroup<'_> {}

#[derive(Default)]
struct Groups<'a> {
    ranked: BTreeSet<Rc<RankedGroup<'a>>>,
    places: BTreeMap<Vec<u8>, Vec<Rc<RankedGroup<'a>>>>,
}

impl<'a> Groups<'a> {
    fn offer(&mut self, group: RankedGroup<'a>, total: usize, per_place: usize) {
        if self.ranked.len() == total && self.ranked.last().is_some_and(|worst| group >= **worst) {
            return;
        }
        let place = self.places.entry(group.place.clone()).or_default();
        let group = Rc::new(group);
        if place.len() == per_place
            && let Some((index, worst)) = place.iter().enumerate().max_by_key(|(_, group)| *group)
        {
            if group >= *worst {
                return;
            }
            self.ranked.remove(worst);
            place[index] = group.clone();
        } else {
            place.push(group.clone());
        }
        self.ranked.insert(group);
        // The cut can only improve, so an evicted group cannot qualify later. Keeping
        // both limits here also covers place keys whose code rows interleave in the walk.
        if self.ranked.len() > total
            && let Some(worst) = self.ranked.pop_last()
            && let Some(entry) = self.places.get_mut(&worst.place)
        {
            entry.retain(|g| !Rc::ptr_eq(g, &worst));
            if entry.is_empty() {
                self.places.remove(&worst.place);
            }
        }
    }
}

/// Walk a pinned commit's codes and score the selected records exactly.
pub fn search_code<L: CodeLedger>(
    ledger: &L,
    question: &[f32],
    maker: &str,
    allowed: Option<&BTreeSet<Vec<u8>>>,
    limit: usize,
) -> Result<(Vec<Hit>, CodeCounts), Error<L::Error>> {
    search_code_with_figures::<false, L>(
        ledger,
        question,
        maker,
        allowed,
        limit,
        &mut SearchFigures::default(),
    )
}

pub fn search_code_with_figures<const MEASURE: bool, L: CodeLedger>(
    ledger: &L,
    question: &[f32],
    maker: &str,
    allowed: Option<&BTreeSet<Vec<u8>>>,
    limit: usize,
    figures: &mut SearchFigures,
) -> Result<(Vec<Hit>, CodeCounts), Error<L::Error>> {
    if limit > code_search_limit() || plant("meaning-rank-parked") {
        return super::search_with_figures::<MEASURE, L>(
            ledger, question, maker, allowed, limit, figures,
        )
        .map(|hits| (hits, CodeCounts::default()));
    }
    validate_question(question, maker)?;
    let started = MEASURE.then(Instant::now);
    let numbers = question
        .try_into()
        .map_err(|_| Error::InvalidQuestion("question must have 384 numbers"))?;
    let constants = code::b8().map_err(Error::Damage)?;
    let side = code::question(numbers, constants)
        .map_err(|_| Error::InvalidQuestion("question cannot be encoded"))?;
    let (total, per_place) = if plant("code-limits-16-2") {
        (16, 2)
    } else {
        (1000, 8)
    };
    let total = total - usize::from(plant("code-candidate-fewer"));
    let per_place = if plant("code-no-place-limit") {
        total
    } else {
        per_place
    };
    let late_filter = plant("code-allowed-after-cut");
    let key_ties = plant("code-tie-by-key");
    let mut candidates = Groups::default();
    let mut counts = CodeCounts::default();
    for cut in [cut_version(), crate::prefix_cut()] {
        if cut == crate::prefix_cut()
            && (!ledger.has_prefix_codes()
                || plant("meaning-coded-search-excludes-prefix")
                || (allowed.is_none() && counts.passages == ledger.current_passages()))
        {
            break;
        }
        ledger.each_code(maker, cut, allowed.filter(|_| !late_filter), |row| {
            let CodeRow {
                place,
                path,
                folder,
                group,
                value,
            } = row;
            let (record, codes) = code::split_group(&value).map_err(Error::Damage)?;
            let mut estimate = f64::NEG_INFINITY;
            let mut estimated_passage = 0;
            for (i, passage) in codes.iter().enumerate() {
                let value = code::estimate(&side, passage, constants).map_err(Error::Damage)?;
                if value > estimate {
                    estimate = value;
                    estimated_passage = i;
                }
            }
            counts.rows += 1;
            counts.passages += codes.len() as u64;
            candidates.offer(
                RankedGroup {
                    path: if key_ties { place.clone() } else { path },
                    place,
                    folder: if key_ties { &[] } else { folder },
                    group,
                    record: *record,
                    passages: codes.len(),
                    estimate,
                    estimated_passage,
                    ordinal: counts.rows,
                    cut,
                },
                total,
                per_place,
            );
            Ok(())
        })?;
    }
    if allowed.is_none()
        && counts.passages != ledger.current_passages()
        && !plant("code-summary-unchecked")
    {
        return Err(damage(
            "code passage count disagrees with the meaning summary",
        ));
    }
    let walked = started.map(|started| {
        let finished = Instant::now();
        figures.walk = Some(finished - started);
        finished
    });
    let mut chosen: Vec<_> = candidates
        .ranked
        .into_iter()
        .filter(|group| !late_filter || allowed.is_none_or(|set| set.contains(&group.place)))
        .collect();
    chosen.sort_unstable_by_key(|group| group.ordinal);
    let mut places = BTreeMap::new();
    for group in &chosen {
        let (remaining, _) = places.entry(group.place.as_slice()).or_insert((0, None));
        *remaining += 1;
    }
    let mut best = BinaryHeap::new();
    for group in &chosen {
        let (remaining, own) = places
            .get_mut(group.place.as_slice())
            .ok_or_else(|| damage("candidate place is missing"))?;
        *remaining -= 1;
        let (mut place, passage) = match score_group(ledger, question, group) {
            Err(_) if plant("code-damaged-candidate-skipped") => continue,
            result => result?,
        };
        counts.groups_scored += 1;
        if own
            .as_ref()
            .is_none_or(|old: &Best| passage.score > old.score)
        {
            *own = Some(passage);
        }
        if *remaining == 0 {
            counts.places_scored += 1;
            place.state.groups = Vec::new();
            let best_passage = own
                .take()
                .ok_or_else(|| damage("candidate passage is missing"))?;
            keep_best(
                &mut best,
                Candidate {
                    place,
                    best: best_passage,
                },
                limit,
            );
        }
    }
    if let Some(walked) = walked {
        figures.score = figures.begin_hits(walked);
    }
    Ok((hits(ledger, best)?, counts))
}

fn score_group<L: CodeLedger>(
    ledger: &L,
    question: &[f32],
    group: &RankedGroup<'_>,
) -> Result<(SearchPlace, Best), Error<L::Error>> {
    let place = ledger.code_place(&group.place).map_err(Error::Ledger)?;
    let state = &place.state;
    state.check_counts()?;
    if !state.current() || state.cut != group.cut {
        return Err(damage("code candidate uses another maker or cut"));
    }
    let i = group.group as usize;
    let given = state
        .groups
        .get(i)
        .ok_or_else(|| damage("code candidate has no served group"))?;
    let key = group_key(place.version.fingerprint, *given).map_err(Error::Damage)?;
    if checksum(&key) != group.record {
        return Err(damage("code candidate does not name its served record"));
    }
    let bytes = required(ledger, &key)?;
    let vectors = read_vectors(&bytes, &key).map_err(Error::Damage)?;
    let expected = (state.passages - u64::from(group.group) * GROUP_SIZE as u64)
        .min(GROUP_SIZE as u64) as usize;
    if vectors.sources.len() != expected || vectors.sources.len() != group.passages {
        return Err(damage(
            "code candidate passage count disagrees with its record",
        ));
    }
    let mut best = None::<Best>;
    let estimated_only = plant("code-best-passage-only");
    let use_estimate = plant("code-estimate-as-score");
    let first = i
        .checked_mul(GROUP_SIZE)
        .ok_or_else(|| damage("code passage number"))?;
    for (offset, ((hash, tokens), passage)) in vectors
        .sources
        .into_iter()
        .zip(vectors.tokens)
        .zip(vectors.vectors.as_chunks::<DIMENSIONS>().0)
        .enumerate()
    {
        if estimated_only && offset != group.estimated_passage {
            continue;
        }
        let value = if use_estimate {
            group.estimate
        } else {
            score(question, passage)
        };
        if best.as_ref().is_none_or(|best| value > best.score) {
            best = Some(Best {
                score: value,
                passage: first + offset,
                hash,
                over_limit: tokens > TOKEN_LIMIT,
            });
        }
    }
    Ok((
        place,
        best.ok_or_else(|| damage("code candidate has no vector passages"))?,
    ))
}
