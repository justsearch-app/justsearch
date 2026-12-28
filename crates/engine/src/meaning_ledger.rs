use super::*;
use jsr_meaning::{Coverage, LastTry, Ledger, Portion, Records, Report, State, Version};

#[cfg(test)]
#[path = "light_reuse_tests.rs"]
mod light_reuse_tests;
#[cfg(test)]
#[path = "meaning_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "meaning_turn_tests.rs"]
mod turn_tests;

struct MeaningLedger<'a> {
    engine: &'a mut Engine,
    out: &'a mut dyn Write,
    folders: std::vec::IntoIter<Folder>,
    page: Option<VecDeque<Page>>,
    turn: Turn,
    /// Long files put back until the short ones are done.
    long: VecDeque<Vec<u8>>,
    summary_bytes: usize,
    /// What the files held before they were changed, once a passage is missing.
    replaced: Option<BTreeMap<Vec<u8>, Vec<Vec<u8>>>>,
}

/// In which order waiting files get their vectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    /// As they are listed.
    Listed,
    /// Short files before long ones.
    ShortFirst,
    /// Short files only.
    Short,
    /// Long files before short ones.
    LongFirst,
    /// Long files only.
    Long,
}

impl Turn {
    /// An ordinary full slice takes short files first, so most files are ready early. Roughly
    /// every fourth takes long ones first, so they are finished too while new short ones keep
    /// coming. A probe, a light slice and a plain index keep their order.
    pub(super) fn of(slice: Option<&Slice>) -> Self {
        match slice {
            Some(slice)
                if !slice.light
                    && !slice.prior_stops.contains_key(&WorkStage::Vectors)
                    && !plant("slice-vectors-as-listed") =>
            {
                if !long_first(slice.number) || plant("slice-always-short-first") {
                    Self::ShortFirst
                } else {
                    Self::LongFirst
                }
            }
            _ => Self::Listed,
        }
    }
}

/// About 64 passages of 200 words. In a test folder nine of ten files were shorter, and they
/// held a tenth of all passages.
pub(crate) const SHORT_WORDS: u64 = 12_800;
/// Put back at most this many. A longer list would only cost memory.
const PUT_BACK: usize = 10_000;

/// A slice may stop after one place. A plain run % count can pin the same choice when light
/// and full alternate. Step around the unit circle by the golden ratio's fractional part in
/// fixed point.
fn golden(run: u64) -> u64 {
    run.saturating_sub(1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// Whether a full run of this number takes the long texts first.
pub(crate) fn long_first(run: u64) -> bool {
    golden(run) >= u64::MAX / 4 * 3
}

/// The served version of a place whose vectors this run may make.
fn waiting(place: &[u8], slice: Option<&Slice>) -> Result<Option<crate::model::Served>> {
    Ok(Place::decode(place)?.served.filter(|served| {
        !served.meaning.as_ref().is_some_and(State::complete)
            && (slice.is_none()
                || served
                    .meaning_last_try
                    .as_ref()
                    .is_none_or(|last_try| startup_failure(&last_try.reason)))
    }))
}

fn folder_page(folder: Folder) -> Page {
    let prefix = model::place_prefix(folder.id);
    Page::new(prefix.clone(), model::end(&prefix))
}

// Only an ordinary full slice needs several live cursors. Leave the other
// walks (including the list used for a failed-runner probe) sequential.
fn first_turns(
    folders: &mut std::vec::IntoIter<Folder>,
    slice: Option<&Slice>,
    focus: Option<&priority::Focus>,
    limit: usize,
) -> VecDeque<Page> {
    let mut pages = VecDeque::new();
    if let (Some(s), Some(f)) = (slice, focus)
        && !s.light
        && f.applies(s)
        && let Some((chosen, rest)) = f.spans(folders.as_slice(), limit)
    {
        pages.extend(rest.into_iter().map(|r| Page::new(r.start, r.end)));
        if !pages.is_empty() {
            let first = (u128::from(golden(s.number)) * pages.len() as u128) >> 64;
            pages.rotate_left(first as usize);
        }
        let mut selected = Page::new(chosen.start, chosen.end);
        selected.preferred = true;
        pages.push_front(selected);
        // Every original folder is represented exactly once in these disjoint ranges.
        folders.by_ref().for_each(drop);
        return pages;
    }
    if let Some(slice) = slice
        && !slice.light
        && !slice.prior_stops.contains_key(&WorkStage::Vectors)
        && folders.len() > 1
    {
        pages.extend(folders.map(folder_page));
        let first = (u128::from(golden(slice.number)) * pages.len() as u128) >> 64;
        if !plant("slice-fixed-vector-start") {
            pages.rotate_left(first as usize);
        }
    }
    pages
}

#[derive(Default)]
pub(super) struct VectorWork {
    probe: VecDeque<(Vec<u8>, Version)>,
    failures: Vec<(Vec<u8>, LastTry)>,
    failure_reason: String,
    failure_streak: usize,
    succeeded: bool,
    listed_prefix: usize,
    listed_preferred: bool,
    carry_only: bool,
    /// When a real runner can publish them, admit one untouched long book among a handful of short files.
    offer_prefix: bool,
    short_credit: u8,
}

const SHORTS_PER_PREVIEW: u8 = 4;

/// Of a file that changes all day, only so many earlier versions are looked for, and the
/// passages of only so many that have vectors are used.
const VERSIONS_BEFORE: usize = 64;
const VERSIONS_USED: usize = 4;

fn startup_failure(reason: &str) -> bool {
    reason.starts_with("runner not started:")
        || reason.starts_with("runtime not loadable:")
        || reason.starts_with("runtime not admitted")
}

pub(super) fn pending_vectors(coverage: &Coverage) -> u64 {
    coverage.waiting().saturating_sub(
        coverage
            .failed_last_try
            .iter()
            .filter(|(reason, _)| !startup_failure(reason))
            .map(|(_, count)| *count)
            .fold(0, u64::saturating_add),
    )
}

impl Engine {
    pub(super) fn meaning_all(&mut self, out: &mut dyn Write) -> Result<Report> {
        let turn = Turn::of(self.slice.as_deref());
        if turn != Turn::LongFirst {
            return self.meaning_turn(turn, out);
        }
        let facts = |e: &Self| {
            e.slice.as_ref().map(|slice| {
                let facts = slice.facts.borrow();
                let stopped = facts.stopped.contains_key(&WorkStage::Vectors);
                (facts.failed, stopped)
            })
        };
        let before = facts(self);
        let long = self.meaning_turn(Turn::Long, out)?;
        // A model that only fails isn't tried twice in a slice.
        if long.groups_made == 0 && facts(self) != before {
            return Ok(long);
        }
        Ok(super::slice_work::joined(
            long,
            self.meaning_turn(Turn::Listed, out)?,
        ))
    }

    pub(super) fn meaning_turn(&mut self, turn: Turn, out: &mut dyn Write) -> Result<Report> {
        let coverage = self.summary.meaning_coverage();
        if self.interrupted() {
            return Ok(Report::unavailable(coverage, "run interrupted".into()));
        }
        let mut options = self.options.meaning.clone();
        // A personal run chooses its embedding library independently of the OCR route.
        if options.runtime.is_none() {
            options.runtime.clone_from(&self.options.runtime);
        }
        let light = self.slice.as_ref().is_some_and(|slice| slice.light);
        if light && plant("light-checks-every-record") {
            self.writer.reader().record_keys(b"")?;
        }
        let model = if light {
            None
        } else if coverage.waiting() != 0 {
            match options.model() {
                Ok(mut model) => {
                    if self.slice.is_some() {
                        model.bound_index(self.options.bounds.ms);
                    }
                    Some(model)
                }
                Err(reason) if !self.kept_directly => {
                    if let Some(slice) = &self.slice
                        && matches!(reason, crate::MeaningUnavailable::Pins)
                    {
                        slice.stopped_stage(WorkStage::Vectors, reason.reason(false).into());
                    }
                    return Ok(Report::unavailable(coverage, reason.reason(false).into()));
                }
                Err(_) => None,
            }
        } else {
            if !self.kept_directly && options.model.is_none() {
                return Ok(Report::unavailable(coverage, "model not supplied".into()));
            }
            None
        };
        let mut session = model.map(|model| model.session(options.threads));
        // What failed for good still counts as waiting, but nothing is made of it.
        if session.is_some()
            && (pending_vectors(&coverage) != 0 || plant("slice-begins-for-nothing"))
            && let Some(slice) = &self.slice
        {
            slice.begins()?;
        }
        let folders = if coverage.waiting() != 0 {
            folders(self.writer.reader())?
        } else {
            Vec::new()
        };
        self.vector_work = VectorWork {
            carry_only: session.is_none(),
            offer_prefix: session.is_some() && turn == Turn::ShortFirst,
            short_credit: SHORTS_PER_PREVIEW,
            ..VectorWork::default()
        };
        let mut ledger = MeaningLedger {
            engine: self,
            out,
            folders: folders.into_iter(),
            page: None,
            turn,
            long: VecDeque::new(),
            summary_bytes: 0,
            replaced: None,
        };
        if let Some(prior) = ledger
            .engine
            .slice
            .as_ref()
            .filter(|slice| !slice.light && session.is_some())
            .and_then(|slice| slice.prior_stops.get(&WorkStage::Vectors))
            .cloned()
            .filter(|_| !plant("slice-repeats-failed-probe"))
        {
            let mut queue = VecDeque::new();
            while let Some(item) = ledger.next_waiting()? {
                queue.push_back(item);
            }
            if !queue.is_empty() {
                let offset = prior.probe_offset(queue.len());
                queue.rotate_left(offset);
            }
            ledger.engine.vector_work.probe = queue;
        }
        let result =
            jsr_meaning::run(&mut ledger, session.as_mut()).map_err(crate::meaning::engine_error);
        if result.is_err()
            && let Some(session) = &mut session
        {
            for diagnostic in session.take_diagnostics() {
                let _ = writeln!(ledger.out, "{diagnostic}");
            }
        }
        let result = result.and_then(|mut report| {
            if ledger.engine.slice.is_some() {
                if ledger.engine.vector_work.succeeded
                    || plant("slice-charges-unproven-vector-failures")
                {
                    ledger.flush_failures()?;
                }
                ledger.commit()?;
                report.coverage = ledger.coverage()?;
            }
            Ok(report)
        });
        match result {
            Err(error) if ignore_publication_error(&error) => Ok(Report::unavailable(
                ledger.engine.summary.meaning_coverage(),
                error.to_string(),
            )),
            result => result,
        }
    }
}

fn ignore_publication_error(error: &Error) -> bool {
    match error.kind {
        Kind::Io => plant("meaning-ignore-before-write") || plant("meaning-ignore-during-write"),
        Kind::Full => plant("meaning-ignore-before-full") || plant("meaning-ignore-during-full"),
        _ => false,
    }
}

#[cfg(test)]
thread_local! {
    static MEANING_TEXT_READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl Records for MeaningLedger<'_> {
    type Error = Error;

    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        #[cfg(test)]
        if jsr_record::key_kind(key).is_ok_and(|(kind, _)| kind != "vectors") {
            MEANING_TEXT_READS.set(MEANING_TEXT_READS.get() + 1);
        }
        match self.engine.scan_records.get(key) {
            Some(bytes) => Ok(Some(bytes.clone())),
            None => self.engine.writer.reader().record(key),
        }
    }
}

impl MeaningLedger<'_> {
    fn next_group_retained(
        engine: &Engine,
        key: &[u8],
        served: &crate::Served,
    ) -> Result<Option<bool>> {
        let reader = engine.writer.reader();
        let Some(given) = crate::meaning::continuation(reader, key, served)? else {
            return Ok(None);
        };
        let group = jsr_meaning::group_key(served.meaning_version()?.fingerprint, given)?;
        Ok(Some(
            engine.scan_records.contains_key(&group) || reader.has_record(&group)?,
        ))
    }

    /// The next long file put back, as it is now.
    fn next_long(&mut self) -> Result<Option<(Vec<u8>, Version)>> {
        let slice = self.engine.slice.as_deref();
        while let Some(key) = self.long.pop_front() {
            if slice.is_some_and(Slice::stage_over) || plant("slice-forgets-long-files") {
                return Ok(None);
            }
            if let Some(row) = self.engine.writer.reader().get(&key)?
                && let Some(served) = waiting(&row, slice)?
            {
                self.engine.vector_work.listed_prefix = served
                    .meaning
                    .as_ref()
                    .filter(|s| s.prefix())
                    .map_or(0, |s| s.groups.len());
                return Ok(Some((key, served.meaning_version()?)));
            }
        }
        Ok(None)
    }

    fn flush_failures(&mut self) -> Result<()> {
        for (key, last_try) in std::mem::take(&mut self.engine.vector_work.failures) {
            self.save_try(&key, last_try)?;
        }
        Ok(())
    }

    fn save_try(&mut self, key: &[u8], last_try: LastTry) -> Result<bool> {
        let old = self.place(key)?;
        let mut new = old.clone();
        let served = new
            .served
            .as_mut()
            .ok_or_else(|| damage("meaning place has no served text"))?;
        served.meaning_last_try = Some(last_try);
        if !self.place_fits(key, &old, &new)? {
            return Ok(false);
        }
        self.write_place(key, &old, &new, None)?;
        Ok(true)
    }

    fn write_place(
        &mut self,
        key: &[u8],
        old: &Place,
        new: &Place,
        codes: Option<&[Vec<u8>]>,
    ) -> Result<()> {
        let e = &mut *self.engine;
        let staged = e.staged;
        e.put(key, Some(old), Some(new), None, codes)?;
        if e.staged != staged {
            let summary = b"summary".len() + e.summary.encode().len();
            e.staged_bytes -= self.summary_bytes;
            e.staged_bytes += summary;
            self.summary_bytes = summary;
        }
        Ok(())
    }

    fn place(&self, key: &[u8]) -> Result<Place> {
        let bytes = self
            .engine
            .writer
            .reader()
            .get(key)?
            .ok_or_else(|| damage("meaning place disappeared"))?;
        Place::decode(&bytes)
    }

    fn fits(&self, key: &[u8], len: usize) -> Result<bool> {
        match self.engine.writer.check_put(key, len) {
            Ok(()) => Ok(true),
            Err(error) if error.kind == Kind::Usage => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn serve_with_continuation(
        &mut self,
        key: &[u8],
        state: State,
        codes: &[Vec<u8>],
        next: Option<jsr_meaning::Hash>,
    ) -> Result<bool> {
        let old = self.place(key)?;
        let prefix = model::code_prefix(&state.maker, state.cut);
        let mut new = old.clone();
        let served = new
            .served
            .as_mut()
            .ok_or_else(|| damage("meaning place has no served text"))?;
        let witness =
            next.map(|given| crate::meaning::continuation_value(&served.record, &state, given));
        served.meaning = Some(state);
        served.meaning_last_try = None;
        if !self.place_fits(key, &old, &new)? {
            return Ok(false);
        }
        if !plant("code-place-before-fit") {
            for (group, value) in codes.iter().enumerate() {
                if !self.fits(&model::code_key(&prefix, key, group)?, value.len())? {
                    return Ok(false);
                }
            }
        }
        self.write_place(key, &old, &new, Some(codes))?;
        if let Some(value) = witness {
            let witness = crate::meaning::continuation_key(key);
            self.engine.writer.put(&witness, &value)?;
            self.engine.staged_bytes += witness.len() + value.len();
        }
        Ok(true)
    }

    fn place_fits(&self, key: &[u8], old: &Place, new: &Place) -> Result<bool> {
        if !self.fits(key, new.encode().len())? {
            return Ok(false);
        }
        let mut summary = self.engine.summary.clone();
        summary.change(Some(old), Some(new))?;
        self.fits(b"summary", summary.encode().len())
    }
}

impl Ledger for MeaningLedger<'_> {
    fn coverage(&self) -> Result<Coverage> {
        Ok(self.engine.summary.meaning_coverage())
    }

    fn next_waiting(&mut self) -> Result<Option<(Vec<u8>, Version)>> {
        self.engine.vector_work.listed_preferred = false;
        if let Some(item) = self.engine.vector_work.probe.pop_front() {
            return Ok(Some(item));
        }
        if self.engine.vector_work.offer_prefix
            && self.engine.vector_work.short_credit >= SHORTS_PER_PREVIEW
            && !self.long.is_empty()
        {
            self.engine.vector_work.short_credit = 0;
            if let Some(item) = self.next_long()? {
                return Ok(Some(item));
            }
        }
        let slice = self.engine.slice.as_deref();
        let pages = self.page.get_or_insert_with(|| {
            first_turns(
                &mut self.folders,
                slice,
                self.engine.focus.as_ref(),
                self.engine.writer.reader().max_item_bytes(),
            )
        });
        loop {
            if pages.is_empty()
                && let Some(folder) = self.folders.next()
            {
                pages.push_back(folder_page(folder));
            }
            let count = pages.len();
            let Some(page) = pages.front_mut() else {
                break;
            };
            if page.rows.is_empty() {
                if slice.is_some_and(Slice::stage_over) {
                    return Ok(None);
                }
                // Share one long walk's row allowance among the live cursors.
                page.size = page.size.min((Page::LARGEST / count).max(1));
            }
            let Some((key, value)) = page.next(self.engine.writer.reader())? else {
                pages.pop_front();
                continue;
            };
            if slice.is_some_and(Slice::stage_over) {
                return Ok(None);
            }
            let ready = waiting(&value, slice)?;
            let preferred = page.preferred;
            // Yield after one waiting place or one page of ineligible rows.
            if count > 1
                && !preferred
                && ((ready.is_some() && !plant("slice-drains-vector-folder"))
                    || (page.rows.is_empty() && !plant("slice-drains-vector-prefix")))
            {
                pages.rotate_left(1);
            }
            let Some(served) = ready else {
                continue;
            };
            let carry = if self.engine.vector_work.carry_only
                && !plant("meaning-light-ignores-continuation")
            {
                Self::next_group_retained(self.engine, &key, &served)?
            } else {
                None
            };
            if carry == Some(false) {
                continue;
            }
            if carry.is_none() && slice.is_some_and(|s| s.light) {
                let mut prefix = served.fingerprint.clone();
                prefix.extend_from_slice(b"\x07vectors");
                if self.engine.writer.reader().record_keys(&prefix)?.is_empty() {
                    continue;
                }
            }
            let long = served.lengths[1] > SHORT_WORDS;
            if self.turn == Turn::Long && !long && !preferred {
                continue;
            }
            let work = &mut self.engine.vector_work;
            if !long && work.offer_prefix {
                work.short_credit = work.short_credit.saturating_add(1).min(SHORTS_PER_PREVIEW);
            }
            let preview = long
                && work.offer_prefix
                && work.short_credit >= SHORTS_PER_PREVIEW
                && served.meaning.as_ref().is_none_or(|s| !s.prefix());
            if preview {
                work.short_credit = 0;
            }
            if matches!(self.turn, Turn::Short | Turn::ShortFirst) && long && !preferred && !preview
            {
                if self.turn == Turn::Short {
                    continue;
                }
                if self.long.len() < PUT_BACK {
                    self.long.push_back(key);
                    continue;
                }
            }
            // A first look into a long file among short ones is short itself.
            if long
                && !preview
                && let Some(slice) = slice
            {
                slice.long_file();
            }
            self.engine.vector_work.listed_preferred = preferred;
            self.engine.vector_work.listed_prefix = served
                .meaning
                .as_ref()
                .filter(|s| s.prefix())
                .map_or(0, |s| s.groups.len());
            return Ok(Some((key, served.meaning_version()?)));
        }
        let long = self.next_long()?;
        if long.is_some()
            && !plant("long-files-unnoticed")
            && let Some(slice) = &self.engine.slice
        {
            slice.long_file();
        }
        Ok(long)
    }

    fn spread_prefixes(&self) -> bool {
        self.engine
            .slice
            .as_ref()
            .is_some_and(|s| !s.light && !s.prior_stops.contains_key(&WorkStage::Vectors))
            && !plant("meaning-engine-disables-prefix-rounds")
    }

    fn carry_prefixes(&self) -> bool {
        self.engine.slice.is_some()
    }

    fn listed_prefix(&self, _: &[u8]) -> usize {
        self.engine.vector_work.listed_prefix
    }

    fn listed_preferred(&self, _: &[u8]) -> bool {
        self.engine.vector_work.listed_preferred && !plant("meaning-engine-loses-preferred-label")
    }

    fn blocked_before_text(&self, key: &[u8], version: &Version) -> Result<bool> {
        let Some(served) = self.place(key)?.served.filter(|s| {
            s.meaning.as_ref().is_some_and(State::prefix)
                && s.record == version.record
                && s.fingerprint.as_slice() == version.fingerprint
        }) else {
            return Ok(false);
        };
        Ok(!plant("meaning-engine-ignores-the-next-gap")
            && Self::next_group_retained(self.engine, key, &served)? == Some(false))
    }

    fn earlier_groups(&mut self, key: &[u8]) -> Result<Vec<Vec<u8>>> {
        let reader = self.engine.writer.reader();
        let replaced = match &mut self.replaced {
            Some(replaced) => replaced,
            None => self.replaced.insert(forgetting::replaced_contents(reader)?),
        };
        // Changed in this very run, or an index that keeps no notes.
        let now = self.engine.replaced.get(key);
        let now = now.filter(|_| !plant("meaning-forgets-what-this-run-changed"));
        let noted = replaced.get(key).into_iter().flatten();
        let noted = noted.filter(|_| !plant("meaning-ignores-the-notes-of-changes"));
        let noted = noted.filter(|content| now != Some(*content));
        let mut groups = Vec::new();
        let mut used = 0;
        for content in now.into_iter().chain(noted).take(VERSIONS_BEFORE) {
            let of = reader.record_keys(&[content, b"\x07vectors".as_slice()].concat())?;
            used += usize::from(!of.is_empty() || plant("meaning-counts-versions-without-vectors"));
            groups.extend(of);
            if used == VERSIONS_USED {
                break;
            }
        }
        Ok(groups)
    }

    fn interrupted(&self) -> bool {
        self.engine
            .slice
            .as_ref()
            .is_some_and(|slice| slice.stage_over())
    }

    fn group_succeeded(&mut self) -> Result<()> {
        if let Some(slice) = self.engine.slice.clone() {
            self.flush_failures()?;
            self.engine.vector_work.failure_streak = 0;
            self.engine.vector_work.failure_reason.clear();
            self.engine.vector_work.succeeded = true;
            slice.retried_stage(WorkStage::Vectors);
        }
        Ok(())
    }

    fn group_failed(&mut self, reason: &str) -> Result<Option<bool>> {
        let Some(slice) = self.engine.slice.clone() else {
            return Ok(None);
        };
        slice.facts.borrow_mut().failed += 1;
        if self.engine.vector_work.failure_reason != reason {
            self.engine.vector_work.failure_reason = reason.to_owned();
            self.engine.vector_work.failure_streak = 0;
        }
        self.engine.vector_work.failure_streak += 1;
        let probing = slice
            .facts
            .borrow()
            .stopped
            .contains_key(&WorkStage::Vectors);
        if probing
            || (self.engine.vector_work.failure_streak == 20
                && !plant("run-never-stops-broken-vectors"))
        {
            self.engine.vector_work.failures.clear();
            slice.stopped_stage(WorkStage::Vectors, reason.to_owned());
            return Ok(Some(false));
        }
        Ok(Some(true))
    }

    fn retry_group(&self) -> bool {
        self.engine.slice.is_none()
    }

    fn keep(&mut self, key: &[u8], bytes: Vec<u8>) -> Result<()> {
        let e = &mut *self.engine;
        e.writer.add_record(&bytes)?;
        let fingerprint = key
            .get(..32)
            .ok_or_else(|| damage("vector key fingerprint"))?;
        let new_content = !e.contents.contains_key(fingerprint);
        e.retain_record(key, Some(bytes.len() as u64))?;
        if !plant("meaning-vector-bytes-not-counted") {
            e.staged_bytes += bytes.len();
        }
        let reference = e
            .refs
            .get(key)
            .ok_or_else(|| damage("vector reference is missing"))?;
        e.staged_bytes += 1 + key.len() + reference.encode().len();
        if new_content {
            let content = e.content(fingerprint)?;
            e.staged_bytes += 33 + content.encode().len();
        }
        if self.summary_bytes == 0 {
            self.summary_bytes = b"summary".len() + e.summary.encode().len();
            e.staged_bytes += self.summary_bytes;
        }
        e.scan_records.insert(key.to_vec(), bytes);
        e.dirty = true;
        Ok(())
    }

    fn serve(&mut self, key: &[u8], state: State, codes: &[Vec<u8>]) -> Result<bool> {
        self.serve_with_continuation(key, state, codes, None)
    }

    fn serve_prefix(
        &mut self,
        key: &[u8],
        state: State,
        codes: &[Vec<u8>],
        given: jsr_meaning::Hash,
    ) -> Result<bool> {
        self.serve_with_continuation(key, state, codes, Some(given))
    }

    fn tried(&mut self, key: &[u8], last_try: LastTry) -> Result<bool> {
        if self.engine.slice.is_some() && self.engine.vector_work.failure_reason == last_try.reason
        {
            self.engine
                .vector_work
                .failures
                .push((key.to_vec(), last_try));
            return Ok(true);
        }
        self.save_try(key, last_try)
    }

    fn portion(&self) -> Portion {
        Portion {
            staged_bytes: self.engine.staged_bytes,
            byte_budget: self.engine.options.commit_bytes,
            row_budget: self.engine.options.commit_every,
        }
    }

    fn commit(&mut self) -> Result<()> {
        self.engine.commit(self.out)?;
        self.summary_bytes = 0;
        Ok(())
    }
}
