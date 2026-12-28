use crate::earlier::{Earlier, Known};
use crate::ledger::{required, take_group, text_record};
use crate::{
    Coverage, DIMENSIONS, Error, ExchangeError, GROUP_SIZE, Group, Hash, LastTry, Ledger, MAKER,
    Session, Start, StartupError, State, TOKEN_LIMIT, Version, code, cut, cut_version, damage,
    group_key, plant, read_vectors,
};
use jsr_record::Vectors;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

pub const MAX_ROWS: usize = 5000;
pub const MAX_STARTS: u64 = 21;
const ROW_TOO_LARGE: &str = "meaning state exceeds the store item bound";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageStatus {
    Ran,
    Unavailable(String),
    EndedEarly,
}

impl fmt::Display for StageStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ran => f.write_str("ran"),
            Self::Unavailable(reason) => write!(f, "not run: {reason}"),
            Self::EndedEarly => f.write_str("ended early: model kept failing"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub stage: StageStatus,
    pub coverage: Coverage,
    pub waiting_reasons: BTreeMap<String, u64>,
    pub groups_found: u64,
    pub groups_made: u64,
    /// All attempted exchanges, including confirmations and retries.
    pub requests: u64,
    pub runner_starts: u64,
    pub not_reached: u64,
    pub diagnostics: Vec<String>,
}

impl Report {
    /// Report for a run whose caller found the required model or runtime unavailable.
    pub fn unavailable(coverage: Coverage, reason: String) -> Self {
        let mut report = Self::new(coverage);
        report.not_reached = report.coverage.waiting();
        report.unavailable_reason(reason);
        report
    }

    fn new(coverage: Coverage) -> Self {
        Self {
            stage: StageStatus::Ran,
            waiting_reasons: coverage.failed_last_try.clone(),
            coverage,
            groups_found: 0,
            groups_made: 0,
            requests: 0,
            runner_starts: 0,
            not_reached: 0,
            diagnostics: Vec::new(),
        }
    }

    fn unavailable_reason(&mut self, reason: String) {
        let known = self
            .waiting_reasons
            .values()
            .copied()
            .fold(0, u64::saturating_add);
        let unreported = self.coverage.waiting().saturating_sub(known);
        if unreported > 0 {
            *self.waiting_reasons.entry(reason.clone()).or_default() += unreported;
        }
        self.stage = StageStatus::Unavailable(reason);
    }
}

struct Progress {
    report: Report,
    rows: usize,
    dirty: bool,
    unstored_tries: BTreeMap<String, u64>,
}

impl Progress {
    fn checkpoint<L: Ledger>(
        &mut self,
        ledger: &mut L,
        final_commit: bool,
    ) -> Result<(), Error<L::Error>> {
        if !self.dirty {
            return Ok(());
        }
        let portion = ledger.portion();
        if final_commit
            || self.rows >= portion.row_budget.min(MAX_ROWS)
            || (portion.staged_bytes >= portion.byte_budget
                && !plant("meaning-portion-bytes-ignored"))
        {
            ledger.commit().map_err(Error::Ledger)?;
            self.rows = 0;
            self.dirty = false;
        }
        Ok(())
    }

    fn wrote_row(&mut self) {
        self.dirty = true;
        if !plant("meaning-rows-not-counted") {
            self.rows += 1;
        }
    }

    fn tried<L: Ledger>(
        &mut self,
        ledger: &mut L,
        place: &[u8],
        reason: String,
    ) -> Result<(), Error<L::Error>> {
        if ledger
            .tried(
                place,
                LastTry {
                    maker: MAKER.into(),
                    cut: cut_version(),
                    reason: reason.clone(),
                },
            )
            .map_err(Error::Ledger)?
        {
            self.wrote_row();
        } else {
            *self.unstored_tries.entry(reason).or_default() += 1;
        }
        Ok(())
    }

    fn serve<L: Ledger>(
        &mut self,
        ledger: &mut L,
        place: &[u8],
        state: State,
        codes: &[Vec<u8>],
        next: Option<Hash>,
    ) -> Result<bool, Error<L::Error>> {
        let written = match next {
            Some(given) => ledger.serve_prefix(place, state, codes, given),
            None => ledger.serve(place, state, codes),
        };
        if written.map_err(Error::Ledger)? || plant("meaning-row-bound-reason-lost") {
            self.wrote_row();
            Ok(true)
        } else {
            self.tried(ledger, place, ROW_TOO_LARGE.into())?;
            Ok(false)
        }
    }
}

/// Run over the ledger's waiting places. With no session, give states
/// using the groups the index already holds. A normal run without a usable model
/// skips this entry point. The session, if supplied, is closed before returning.
pub fn run<L: Ledger, F: Start>(
    ledger: &mut L,
    mut session: Option<&mut Session<'_, F>>,
) -> Result<Report, Error<L::Error>> {
    let result = run_places(ledger, session.as_deref_mut());
    if let Some(session) = session {
        session.close();
        let (requests, starts) = if plant("meaning-counts-cross-runs") {
            (session.requests, session.starts)
        } else {
            (
                std::mem::take(&mut session.requests),
                std::mem::take(&mut session.starts),
            )
        };
        return result.map(|mut report| {
            report.requests = requests;
            report.runner_starts = starts;
            report.diagnostics = session.take_diagnostics();
            report
        });
    }
    result
}

fn run_places<L: Ledger, F: Start>(
    ledger: &mut L,
    mut session: Option<&mut Session<'_, F>>,
) -> Result<Report, Error<L::Error>> {
    let coverage = ledger.coverage().map_err(Error::Ledger)?;
    let waiting = coverage.waiting();
    let mut progress = Progress {
        report: Report::new(coverage),
        rows: 0,
        dirty: false,
        unstored_tries: BTreeMap::new(),
    };
    if waiting == 0 && !plant("meaning-no-work-still-visits-rows") {
        return Ok(progress.report);
    }
    let mut reached = 0;
    let mut stop = StageStatus::Ran;
    let spread = session.is_some() && ledger.spread_prefixes();
    let carry = session.is_none() && ledger.carry_prefixes();
    // Only unfinished long texts occupy this queue, never their actual text or vectors.
    // Once full, finish the overflow book directly instead of retaining arbitrary work.
    const MAX_DEFERRED: usize = 2048;
    let mut queued = VecDeque::new();
    let mut listed = true;
    let mut preferred_segment = false;
    let mut first_ordinary = None;
    while !ledger.interrupted() {
        let (place, version, previous, already_reached) = if listed {
            let (place, version, previous, preferred) = if let Some((place, version, previous)) =
                first_ordinary.take()
            {
                (place, version, previous, false)
            } else {
                let Some((place, version)) = ledger.next_waiting().map_err(Error::Ledger)? else {
                    listed = false;
                    continue;
                };
                let previous = if spread || carry {
                    ledger.listed_prefix(&place)
                } else {
                    0
                };
                let preferred = spread && ledger.listed_preferred(&place);
                (place, version, previous, preferred)
            };
            // Spread first groups within the preferred folder, but finish that
            // folder's queued groups before using the same turn on other folders.
            // Only one ordinary place is retained to mark the boundary.
            if preferred_segment
                && !preferred
                && !queued.is_empty()
                && !plant("meaning-spreads-past-preferred-folder")
            {
                first_ordinary = Some((place, version, previous));
                preferred_segment = false;
                listed = false;
                continue;
            }
            preferred_segment = preferred;
            // Across slices, a book already giving answers can wait for an untouched one.
            if spread && previous != 0 && queued.len() < MAX_DEFERRED {
                queued.push_back((place, version, previous, false));
                continue;
            }
            (place, version, previous, false)
        } else if let Some(item) = queued.pop_front() {
            item
        } else if first_ordinary.is_some() {
            listed = true;
            continue;
        } else {
            break;
        };
        let limit = if spread && queued.len() < MAX_DEFERRED {
            previous.saturating_mul(2).max(1)
        } else {
            usize::MAX
        };
        reached += u64::from(!already_reached);
        let mut round = Round {
            previous,
            limit,
            saved: 0,
            // A new place may already own the bytes of a partly served copy.
            // can_extend still requires a nonempty contiguous beginning.
            enabled: spread
                || carry && (previous != 0 || !plant("meaning-light-needs-an-old-prefix")),
        };
        stop = process_place(
            ledger,
            session.as_deref_mut(),
            &mut progress,
            &place,
            &version,
            &mut round,
        )?;
        if stop != StageStatus::Ran {
            break;
        }
        if spread && round.saved > previous {
            queued.push_back((place, version, round.saved, true));
        }
    }
    if !matches!(stop, StageStatus::Unavailable(_)) || !plant("meaning-startup-discards-reuse") {
        progress.checkpoint(ledger, true)?;
    }
    let mut report = progress.report;
    report.coverage = ledger.coverage().map_err(Error::Ledger)?;
    report.waiting_reasons = report.coverage.failed_last_try.clone();
    for (reason, count) in progress.unstored_tries {
        *report.waiting_reasons.entry(reason).or_default() += count;
    }
    report.not_reached = waiting.saturating_sub(reached);
    match stop {
        StageStatus::Unavailable(reason) => report.unavailable_reason(reason),
        status => report.stage = status,
    }
    Ok(report)
}

struct Round {
    previous: usize,
    limit: usize,
    saved: usize,
    enabled: bool,
}

impl Round {
    fn can_extend(&self, state: &State) -> bool {
        self.enabled && state.groups.len() > self.previous && !plant("meaning-publishes-no-prefix")
    }

    /// The following group is known to exist. Publish only a verified, contiguous,
    /// strictly longer prefix. A refused state must not be queued for endless retries.
    fn publish<L: Ledger>(
        &mut self,
        ledger: &mut L,
        progress: &mut Progress,
        place: &[u8],
        mut state: State,
        codes: &mut CodeRows,
        next: Hash,
    ) -> Result<(), Error<L::Error>> {
        let count = state.groups.len();
        if self.can_extend(&state) {
            state.cut = crate::prefix_cut();
            codes.finish()?;
            if progress.serve(ledger, place, state, &codes.ready, Some(next))? {
                self.saved = count;
                // The next book's first expensive exchange must not hide this first hit.
                progress.checkpoint(ledger, true)?;
            }
        }
        Ok(())
    }
}

// On carry-only work, delay projection until there is a state to publish.
// A plain run can skip projection when a later group is absent.
// A large all-retained book falls back to one eager pass rather than keeping
// all its vectors in memory or reading the whole book a second time.
const CARRY_PROBE_GROUPS: usize = 8;

struct RetainedGroup {
    key: Vec<u8>,
    vectors: Vec<f32>,
}

struct CodeRows {
    ready: Vec<Vec<u8>>,
    probe: Option<Vec<RetainedGroup>>,
}

impl CodeRows {
    fn new(carry_only: bool) -> Self {
        Self {
            ready: Vec::new(),
            probe: (carry_only && !plant("meaning-carry-state-without-group")).then(Vec::new),
        }
    }

    fn retained<E>(
        &mut self,
        key: Vec<u8>,
        vectors: Vec<f32>,
        missing: bool,
    ) -> Result<(), Error<E>> {
        if missing && !plant("meaning-carry-state-without-group") {
            return Ok(());
        }
        if let Some(probe) = &mut self.probe {
            probe.push(RetainedGroup { key, vectors });
            if probe.len() == CARRY_PROBE_GROUPS {
                self.finish()?;
            }
        } else {
            self.ready.push(encode_group(&key, &vectors)?);
        }
        Ok(())
    }

    fn gap(&mut self) {
        if !plant("meaning-carry-state-without-group") {
            self.probe = None;
            self.ready.clear();
        }
    }

    fn finish<E>(&mut self) -> Result<(), Error<E>> {
        if let Some(probe) = self.probe.take() {
            for group in probe {
                self.ready.push(encode_group(&group.key, &group.vectors)?);
            }
        }
        Ok(())
    }
}

fn process_place<L: Ledger, F: Start>(
    ledger: &mut L,
    mut session: Option<&mut Session<'_, F>>,
    progress: &mut Progress,
    place: &[u8],
    version: &Version,
    round: &mut Round,
) -> Result<StageStatus, Error<L::Error>> {
    if let Some(worker) = session.as_deref_mut()
        && !worker.active()
        && !plant("meaning-opens-blocked-book-before-runner")
        && ledger
            .blocked_before_text(place, version)
            .map_err(Error::Ledger)?
    {
        if let Err(error) = worker.ready() {
            let reason = error.to_string();
            return match ledger.group_failed(&reason).map_err(Error::Ledger)? {
                Some(false) => Ok(StageStatus::EndedEarly),
                Some(true) => Ok(StageStatus::Ran),
                None => Ok(StageStatus::Unavailable(reason)),
            };
        }
        if ledger.interrupted() {
            return Ok(StageStatus::Ran);
        }
    }
    let bytes = required(ledger, &version.record)?;
    let text = text_record(&bytes, version)?;
    let mut passages = cut(text).peekable();
    let mut state = State {
        maker: MAKER.into(),
        cut: cut_version(),
        passages: 0,
        over_limit: 0,
        groups: Vec::new(),
    };
    let size = if plant("meaning-key-changes-with-portion")
        && ledger.portion().byte_budget < 8 * 1024 * 1024
    {
        GROUP_SIZE - 1
    } else {
        GROUP_SIZE
    };
    let mut missing = false;
    let mut codes = CodeRows::new(session.is_none());
    let mut earlier = None;
    while let Some(group) = take_group(&mut passages, size) {
        if ledger.interrupted() {
            if !missing {
                round.publish(ledger, progress, place, state, &mut codes, group.given)?;
            }
            return Ok(StageStatus::Ran);
        }
        let key = group_key(version.fingerprint, group.given).map_err(Error::Damage)?;
        let found = ledger.bytes(&key).map_err(Error::Ledger)?;
        let over_limit = if let Some(bytes) = found
            .as_deref()
            .filter(|_| !plant("meaning-copy-sent-again"))
        {
            let vectors = read_vectors(bytes, &key).map_err(Error::Damage)?;
            if vectors.sources != group.sources {
                return Err(damage("meaning sources disagree with served text"));
            }
            let count = over_limit(&vectors.tokens);
            codes.retained(key, vectors.vectors, missing)?;
            progress.report.groups_found += 1;
            count
        } else if let Some(session) = session.as_deref_mut() {
            // Finish the previous portion before another write can push it further.
            // Trailing reused groups need no write, so the row can share the last new group.
            progress.checkpoint(ledger, false)?;
            if plant("meaning-no-resume-after-load-hang")
                || plant("meaning-no-resume-after-request-hang")
                || plant("meaning-no-resume-after-confirm-hang")
            {
                progress.serve(ledger, place, state.clone(), &codes.ready, None)?;
                progress.checkpoint(ledger, true)?;
            }
            let before = match &earlier {
                Some(earlier) => earlier,
                None => earlier.insert(Earlier::of(ledger, place).map_err(Error::Ledger)?),
            };
            let known = before.known(ledger, &group);
            match make_group(
                session,
                &group,
                version,
                known,
                progress.report.groups_made == 0,
                ledger.retry_group(),
            ) {
                Ok((bytes, count, asked)) => {
                    // Only an answer says that the model works again.
                    if asked || plant("meaning-earlier-passages-prove-the-model") {
                        ledger.group_succeeded().map_err(Error::Ledger)?;
                    }
                    let standing = found.as_deref().unwrap_or(&bytes);
                    let vectors = read_vectors(standing, &key).map_err(Error::Damage)?;
                    codes.ready.push(encode_group(&key, &vectors.vectors)?);
                    if plant("meaning-state-before-last-group") && passages.peek().is_none() {
                        let mut premature = state.clone();
                        add_group(&mut premature, &group, count);
                        progress.serve(ledger, place, premature, &codes.ready, None)?;
                        progress.checkpoint(ledger, true)?;
                    }
                    ledger.keep(&key, bytes).map_err(Error::Ledger)?;
                    if asked {
                        progress.report.groups_made += 1;
                    } else {
                        progress.report.groups_found += 1;
                    }
                    progress.dirty = true;
                    count
                }
                Err(error) => {
                    if !missing {
                        round.publish(
                            ledger,
                            progress,
                            place,
                            state.clone(),
                            &mut codes,
                            group.given,
                        )?;
                        // A failed place is not retried repeatedly within this round.
                        round.saved = 0;
                    }
                    if plant("meaning-reuses-runner-death-group") {
                        let passages = group.sources.len();
                        let mut vectors = vec![0.0; passages * DIMENSIONS];
                        for row in vectors.as_chunks_mut::<DIMENSIONS>().0 {
                            row[0] = 1.0;
                        }
                        let bytes = Vectors {
                            maker: MAKER,
                            sources: group.sources,
                            numbers: DIMENSIONS as u32,
                            vectors,
                            tokens: vec![2; passages],
                            notes: None,
                        }
                        .encode(version.fingerprint)
                        .map_err(|e| damage(e.0))?;
                        ledger.keep(&key, bytes).map_err(Error::Ledger)?;
                        progress.dirty = true;
                    }
                    let (failure, status) = match error {
                        GroupError::Startup(error, failure) => {
                            (failure, StageStatus::Unavailable(error.to_string()))
                        }
                        GroupError::Exchange(error, true) => (Some(error), StageStatus::EndedEarly),
                        GroupError::Exchange(error, false) => (Some(error), StageStatus::Ran),
                        GroupError::Encoding(error) => return Err(damage(error.0)),
                    };
                    let why = failure.map(|error| error.to_string());
                    let detail = why.as_deref().unwrap_or_else(|| match &status {
                        StageStatus::Unavailable(reason) => reason,
                        _ => "model failed",
                    });
                    let startup = why.is_none() && matches!(status, StageStatus::Unavailable(_));
                    match ledger.group_failed(detail).map_err(Error::Ledger)? {
                        Some(false) => return Ok(StageStatus::EndedEarly),
                        Some(true) => {
                            if !startup {
                                progress.tried(ledger, place, detail.to_owned())?;
                            }
                            return Ok(StageStatus::Ran);
                        }
                        None => {}
                    }
                    if let Some(failure) = why
                        && !plant("meaning-group-last-try-lost")
                    {
                        progress.tried(ledger, place, failure)?;
                        progress.checkpoint(ledger, false)?;
                    }
                    return Ok(status);
                }
            }
        } else {
            if !missing {
                if round.can_extend(&state) && !plant("meaning-carry-state-without-group") {
                    round.publish(ledger, progress, place, state, &mut codes, group.given)?;
                    return Ok(StageStatus::Ran);
                }
                codes.gap();
            }
            missing = true;
            continue;
        };
        add_group(&mut state, &group, over_limit);
        if state.groups.len() >= round.limit
            && !missing
            && let Some(next) = take_group(&mut passages, size)
        {
            round.publish(ledger, progress, place, state, &mut codes, next.given)?;
            return Ok(StageStatus::Ran);
        }
    }
    if !missing || plant("meaning-carry-state-without-group") {
        codes.finish()?;
        if plant("meaning-inventory-omit-last-group") {
            state.groups.pop();
        }
        progress.serve(ledger, place, state, &codes.ready, None)?;
    }
    progress.checkpoint(ledger, false)?;
    Ok(StageStatus::Ran)
}

fn encode_group<E>(key: &[u8], vectors: &[f32]) -> Result<Vec<u8>, Error<E>> {
    code::group_value(key, vectors.as_chunks::<DIMENSIONS>().0).map_err(Error::Damage)
}

fn over_limit(tokens: &[u32]) -> u64 {
    tokens.iter().filter(|&&n| n > TOKEN_LIMIT).count() as u64
}

fn add_group(state: &mut State, group: &Group, count: u64) {
    state.passages += group.passages.len() as u64;
    state.over_limit += count;
    if !plant("meaning-repeat-group-loses-positions") || !state.groups.contains(&group.given) {
        state.groups.push(group.given);
    }
}

enum GroupError {
    Startup(StartupError, Option<ExchangeError>),
    Exchange(ExchangeError, bool),
    Encoding(jsr_record::NotInForm),
}

fn make_group<F: Start>(
    session: &mut Session<'_, F>,
    group: &Group,
    version: &Version,
    known: Known,
    first: bool,
    retry: bool,
) -> Result<(Vec<u8>, u64, bool), GroupError> {
    let unique: BTreeMap<_, _> = group
        .passages
        .iter()
        .filter(|p| !known.rows.contains_key(&p.hash))
        .map(|p| (p.hash, p.text.as_str()))
        .collect();
    let mut ordered: Vec<_> = unique.into_iter().collect();
    ordered.sort_unstable_by_key(|(hash, text)| (text.len(), *hash));
    let texts: Vec<_> = ordered.iter().map(|&(_, text)| text).collect();
    let asked = !texts.is_empty();
    let mut retried = false;
    if asked {
        session
            .ready()
            .map_err(|error| GroupError::Startup(error, None))?;
    }
    let rows = loop {
        if !asked {
            break (Vec::new(), known.notes);
        }
        let notes = Some(session.notes());
        match session.confirmed(&texts) {
            Ok(rows) => break (rows, notes),
            Err(error) => {
                let cap = MAX_STARTS - u64::from(plant("meaning-start-budget-twenty"))
                    + u64::from(plant("meaning-start-budget-twenty-two"));
                let stop = session.survived() || (!session.active() && session.starts >= cap);
                if stop || !retry || retried || plant("meaning-retry-skipped") {
                    return Err(GroupError::Exchange(error, stop));
                }
                session
                    .ready()
                    .map_err(|startup| GroupError::Startup(startup, Some(error)))?;
                retried = true;
            }
        }
    };
    let (rows, notes) = rows;
    let answers: BTreeMap<_, _> = ordered.iter().map(|(hash, _)| hash).zip(rows).collect();
    let mut vectors = Vec::with_capacity(group.sources.len() * DIMENSIONS);
    let mut tokens = Vec::with_capacity(group.sources.len());
    for source in &group.sources {
        if let Some(row) = known.rows.get(source) {
            vectors.extend(&row.numbers);
            tokens.push(row.tokens);
            continue;
        }
        let row = answers
            .get(source)
            .ok_or(GroupError::Encoding(jsr_record::NotInForm(
                "missing vector answer",
            )))?;
        vectors.extend(row.numbers);
        tokens.push(row.tokens);
    }
    if first && plant("meaning-reference-vector-bits-changed") {
        let value = &mut vectors[0];
        *value += 1e-5;
    }
    let count = over_limit(&tokens);
    let bytes = Vectors {
        maker: MAKER,
        sources: group.sources.clone(),
        numbers: DIMENSIONS as u32,
        vectors,
        tokens,
        notes: notes.as_deref(),
    }
    .encode(version.fingerprint)
    .map_err(GroupError::Encoding)?;
    Ok((bytes, count, asked))
}

#[cfg(test)]
mod code_rows_tests {
    use super::*;

    #[test]
    fn carry_probe_drops_unused_codes_and_bounds_buffered_vectors() -> Result<(), Error<()>> {
        let vector = || {
            let mut answer = vec![0.0; DIMENSIONS];
            answer[0] = 1.0;
            answer
        };
        let key = b"group".to_vec();
        let expected = encode_group::<()>(&key, &vector())?;
        let mut missing = CodeRows::new(true);
        for _ in 1..CARRY_PROBE_GROUPS {
            missing.retained(key.clone(), vector(), false)?;
        }
        assert!(missing.ready.is_empty());
        missing.gap();
        missing.retained(key.clone(), vector(), true)?;
        missing.finish()?;
        assert!(missing.ready.is_empty());

        let mut complete = CodeRows::new(true);
        complete.retained(key.clone(), vector(), false)?;
        assert!(complete.ready.is_empty());
        complete.finish()?;
        assert_eq!(complete.ready, vec![expected.clone()]);

        let mut long = CodeRows::new(true);
        for _ in 0..=CARRY_PROBE_GROUPS {
            long.retained(key.clone(), vector(), false)?;
        }
        assert!(long.probe.is_none());
        assert_eq!(long.ready, vec![expected; CARRY_PROBE_GROUPS + 1]);
        Ok(())
    }
}
