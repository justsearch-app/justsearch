//! A personal run's deadline, settings checks and publication notices.
use crate::{Result, plant, usage};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum WorkStage {
    Walking,
    Reading,
    Recognition,
    Vectors,
    Looks,
    Listening,
    Removing,
}

impl WorkStage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Walking => "walking",
            Self::Reading => "reading",
            Self::Recognition => "recognition",
            Self::Vectors => "vectors",
            Self::Looks => "looks",
            Self::Listening => "listening",
            Self::Removing => "removing",
        }
    }

    pub fn named(stage: &str) -> Option<Self> {
        match stage {
            "reading" => Some(Self::Reading),
            "recognition" => Some(Self::Recognition),
            "vectors" => Some(Self::Vectors),
            "looks" => Some(Self::Looks),
            "listening" => Some(Self::Listening),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RunBounds {
    pub slice_ms: u64,
    pub period_ms: u64,
    pub interval_ms: u64,
}

impl Default for RunBounds {
    fn default() -> Self {
        Self {
            slice_ms: 900_000,
            period_ms: 1_209_600_000,
            interval_ms: 300_000,
        }
    }
}

impl RunBounds {
    pub fn set(&mut self, pair: &str) -> Result<bool> {
        let Some((name, value)) = pair.split_once('=') else {
            return Ok(false);
        };
        let bound = match name {
            "slice-ms" => &mut self.slice_ms,
            "period-ms" => &mut self.period_ms,
            "interval-ms" => &mut self.interval_ms,
            _ => return Ok(false),
        };
        *bound = value
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| usage(format!("{name} must be a positive number of milliseconds")))?;
        Ok(true)
    }

    pub(crate) fn share(self, files: usize) -> usize {
        ((files as u128 * u128::from(self.interval_ms)).div_ceil(u128::from(self.period_ms)))
            .min(files as u128) as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SliceEnd {
    SliceOver,
    SettingsChanged,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub work: WorkStage,
    pub since: SystemTime,
    pub last_commit: Option<SystemTime>,
}

#[derive(Clone, Default)]
pub struct RunFacts {
    pub listed: u64,
    pub read: u64,
    pub failed: u64,
    pub did_work: bool,
    pub walks: BTreeMap<Vec<u8>, (bool, Option<SystemTime>)>,
    pub gone: BTreeSet<Vec<u8>>,
    /// The chosen directory itself proved absent on the same present filesystem
    /// (not an empty directory or an unavailable volume).
    pub no_longer_here: BTreeSet<Vec<u8>>,
    pub oldest_check: Option<SystemTime>,
    pub stopped: BTreeMap<WorkStage, String>,
    pub recogniser: Option<String>,
    pub languages: Option<Vec<String>>,
    pub waiting_pages: u64,
    pub waiting_reader_pages: u64,
    pub waiting_language_pages: u64,
    pub waiting_languages: Vec<String>,
    pub waiting_vectors: u64,
    /// Pictures the picture model has not looked at yet; none where it is not set up.
    pub waiting_looks: u64,
    /// Recordings the speech model has not heard yet; none where it is not set up.
    pub waiting_sounds: u64,
}

#[derive(Clone)]
pub struct PriorStop {
    pub reason: String,
    pub runs: usize,
}

impl PriorStop {
    pub(crate) fn probe_offset(&self, len: usize) -> usize {
        // Start beyond the head of the queue that stopped, and test a different
        // item on each subsequent run. Leave all its failed tries uncharged.
        let start = len - len.div_ceil(4);
        (start + self.runs.saturating_sub(1) % len) % len
    }
}

type Publication = dyn Fn(&Progress) -> Result<()>;

pub struct Slice {
    pub bounds: RunBounds,
    pub light: bool,
    pub(crate) number: u64,
    started: Instant,
    end: Cell<Option<SliceEnd>>,
    finished: Cell<bool>,
    part_over: Cell<bool>,
    published_in_time: Cell<bool>,
    stage_end: Cell<Option<Duration>>,
    /// How many of the last stages have work, and whether a long file has made room for them.
    last_stages: Cell<u32>,
    long_bound: Cell<bool>,
    long_yielded: Cell<bool>,
    progress: RefCell<Progress>,
    /// The work the last note told.
    told: Cell<Option<WorkStage>>,
    pub(crate) facts: RefCell<RunFacts>,
    pub(crate) prior_stops: BTreeMap<WorkStage, PriorStop>,
    settings_changed: Arc<dyn Fn() -> bool + Send + Sync>,
    changed: Arc<AtomicBool>,
    expired: Arc<AtomicBool>,
    stop_watching: mpsc::Sender<()>,
    watcher: Option<JoinHandle<()>>,
    published: Box<Publication>,
    #[cfg(feature = "planted")]
    test_walk_events: Cell<u64>,
}

impl Slice {
    pub fn new(
        bounds: RunBounds,
        light: bool,
        number: u64,
        started: Instant,
        prior_stops: BTreeMap<WorkStage, PriorStop>,
        settings_changed: impl Fn() -> bool + Send + Sync + 'static,
        published: impl Fn(&Progress) -> Result<()> + 'static,
    ) -> Result<Rc<Self>> {
        let settings_changed = Arc::new(settings_changed);
        let changed = Arc::new(AtomicBool::new(false));
        let expired = Arc::new(AtomicBool::new(false));
        let (stop_watching, stop) = mpsc::channel();
        let watcher = if plant("slice-ignores-settings") {
            None
        } else {
            let check = settings_changed.clone();
            let changed = changed.clone();
            let expired = expired.clone();
            let watch_time = !plant("slice-ignores-clock");
            let duration = Duration::from_millis(bounds.slice_ms);
            let interval = Duration::from_millis((bounds.slice_ms / 10).clamp(1, 1_000));
            Some(
                thread::Builder::new()
                    .name("jsr-settings-watch".into())
                    .spawn(move || {
                        loop {
                            if watch_time && started.elapsed() >= duration {
                                expired.store(true, Ordering::Relaxed);
                            }
                            if check() {
                                changed.store(true, Ordering::Relaxed);
                                break;
                            }
                            if stop.recv_timeout(interval) != Err(mpsc::RecvTimeoutError::Timeout) {
                                break;
                            }
                        }
                    })?,
            )
        };
        Ok(Rc::new(Self {
            bounds,
            light,
            number,
            started,
            end: Cell::new(None),
            finished: Cell::new(false),
            part_over: Cell::new(false),
            published_in_time: Cell::new(false),
            stage_end: Cell::new(None),
            last_stages: Cell::new(0),
            long_bound: Cell::new(false),
            long_yielded: Cell::new(false),
            progress: RefCell::new(Progress {
                work: WorkStage::Walking,
                since: SystemTime::now(),
                last_commit: None,
            }),
            told: Cell::new(None),
            facts: RefCell::new(RunFacts {
                stopped: prior_stops
                    .iter()
                    .map(|(&stage, stop)| (stage, stop.reason.clone()))
                    .collect(),
                ..RunFacts::default()
            }),
            prior_stops,
            settings_changed,
            changed,
            expired,
            stop_watching,
            watcher,
            published: Box::new(published),
            #[cfg(feature = "planted")]
            test_walk_events: Cell::new(0),
        }))
    }

    pub fn facts(&self) -> RunFacts {
        self.facts.borrow().clone()
    }

    pub fn end(&self) -> Option<SliceEnd> {
        self.check(true);
        if self.end.get() == Some(SliceEnd::SettingsChanged) {
            return self.end.get();
        }
        let part_over = self.part_over.get() && !plant("looks-part-ends-as-done");
        self.end
            .get()
            .or(part_over.then_some(SliceEnd::SliceOver))
            .filter(|_| !self.finished.get())
    }

    pub(crate) fn more_work(&self) {
        self.published_in_time.set(false);
    }

    pub(crate) fn committed_at(&self, published: Instant) {
        // Check the durable point, not the end of cleanup. A quiet fingerprint
        // commit also reaches this point but has no user-visible progress notice.
        self.published_in_time.set(
            self.end.get().is_none()
                && (plant("slice-ignores-clock")
                    || published.duration_since(self.started)
                        < Duration::from_millis(self.bounds.slice_ms)),
        );
    }

    pub(crate) fn finished(&self) {
        // The last commit can already be searchable while cleanup or its notice blocks.
        // It covers only the work it published, not a later file or recheck.
        if self.published_in_time.get()
            || !self.interrupted()
            || plant("run-reports-timed-out-slice-as-done")
        {
            self.finished.set(true);
        }
    }

    pub(crate) fn test_expire(&self) {
        self.end.set(Some(SliceEnd::SliceOver));
    }

    pub(crate) fn interrupted(&self) -> bool {
        self.check(false)
    }

    pub(crate) fn walk_entry(&self) -> bool {
        #[cfg(feature = "planted")]
        if let Some(ms) = std::env::var("JSR_TEST_WALK_ENTRY_MS")
            .ok()
            .and_then(|ms| ms.parse::<u64>().ok())
        {
            std::thread::sleep(Duration::from_millis(ms));
        }
        #[cfg(feature = "planted")]
        if let Some(after) = std::env::var("JSR_TEST_WALK_CUT_AFTER")
            .ok()
            .and_then(|after| after.parse::<u64>().ok())
        {
            let seen = self.test_walk_events.get();
            if seen == after {
                self.end.set(Some(SliceEnd::SliceOver));
            }
            self.test_walk_events.set(seen.saturating_add(1));
        }
        self.interrupted()
    }

    fn check(&self, force: bool) -> bool {
        if self.end.get() == Some(SliceEnd::SettingsChanged) {
            return true;
        }
        if self.changed.load(Ordering::Relaxed)
            || (force && !plant("slice-ignores-settings") && (self.settings_changed)())
        {
            self.end.set(Some(SliceEnd::SettingsChanged));
            return true;
        }
        if self.end.get().is_some()
            || self.expired.load(Ordering::Relaxed)
            || (!plant("slice-ignores-clock")
                && self.started.elapsed() >= Duration::from_millis(self.bounds.slice_ms))
        {
            self.end.set(Some(SliceEnd::SliceOver));
            return true;
        }
        false
    }

    pub(crate) fn work(&self, work: WorkStage, stages: u32) {
        let elapsed = self.started.elapsed();
        let duration = Duration::from_millis(self.bounds.slice_ms);
        if self.long_bound.replace(false) && self.stage_over() {
            self.long_yielded.set(true);
        }
        self.stage_end.set(
            (stages > 1 && !plant("slice-gives-words-all-time"))
                .then(|| elapsed + duration.saturating_sub(elapsed) / stages),
        );
        let mut progress = self.progress.borrow_mut();
        if progress.work != work {
            progress.work = work;
            progress.since = SystemTime::now();
        }
    }

    /// One of the last stages gets no more than a third of a slice, however little else waits:
    /// files that come meanwhile are found only by the next run.
    pub(crate) fn work_a_third(&self, work: WorkStage) {
        self.work(work, 1);
        let whole = match work {
            WorkStage::Listening => plant("sounds-take-the-whole-slice"),
            _ => plant("looks-take-the-whole-slice"),
        };
        if !whole {
            let third = Duration::from_millis(self.bounds.slice_ms) / 3;
            self.stage_end.set(Some(self.started.elapsed() + third));
        }
    }

    /// Pictures and recordings wait for so many of the last stages.
    pub(crate) fn last_stages(&self, waiting: u32) {
        self.last_stages.set(waiting);
    }

    /// The meaning of a long file is made next. A few huge workbooks can take hours, so from
    /// the first one on the last stages with work keep their thirds of the slice, or an equal
    /// part of what is left of it.
    pub(crate) fn long_file(&self) {
        let waiting = self.last_stages.get();
        if waiting == 0 || self.long_bound.replace(true) || plant("long-files-take-the-whole-slice")
        {
            return;
        }
        let whole = Duration::from_millis(self.bounds.slice_ms);
        let (elapsed, left) = (self.started.elapsed(), self.left());
        let end = whole
            .saturating_sub(whole / 3 * waiting)
            .max(elapsed + left / (waiting + 1));
        self.stage_end
            .set(Some(self.stage_end.get().map_or(end, |was| was.min(end))));
    }

    /// Whether long files ran out of the time they had beside the last stages.
    pub(crate) fn long_files_yielded(&self) -> bool {
        self.long_yielded.get()
    }

    /// Such a stage used up its part with work left. The next stage still gets its own; after
    /// it another run follows as after a slice that is over.
    pub(crate) fn part_over(&self) {
        self.part_over.set(true);
        if plant("a-part-over-ends-the-slice") {
            self.test_expire();
        }
    }

    /// How much time the slice still has.
    pub(crate) fn left(&self) -> Duration {
        Duration::from_millis(self.bounds.slice_ms).saturating_sub(self.started.elapsed())
    }

    /// How much time the stage under way still has.
    pub(crate) fn stage_left(&self) -> Duration {
        let end = self.stage_end.get().unwrap_or(Duration::MAX);
        self.left().min(end.saturating_sub(self.started.elapsed()))
    }

    /// `stage_over` of the stage under way, for other threads.
    pub(crate) fn stage_watch(&self) -> impl Fn() -> bool + Send + Sync + 'static {
        let (changed, expired) = (Arc::clone(&self.changed), Arc::clone(&self.expired));
        let end = Instant::now() + self.stage_left();
        move || {
            changed.load(Ordering::Relaxed)
                || expired.load(Ordering::Relaxed)
                || Instant::now() >= end
        }
    }

    pub(crate) fn stage_over(&self) -> bool {
        self.interrupted()
            || self
                .stage_end
                .get()
                .is_some_and(|end| self.started.elapsed() >= end)
    }

    pub(crate) fn reserved(&self) -> bool {
        self.stage_end.get().is_some()
    }

    /// Tell what begins now. Its first commit can take minutes, and until then the note
    /// still named the work before it. This is no commit and changes nothing else.
    pub(crate) fn begins(&self) -> Result<()> {
        let progress = self.progress.borrow();
        if self.told.get() == Some(progress.work) || plant("slice-begins-untold") {
            return Ok(());
        }
        self.told.set(Some(progress.work));
        (self.published)(&progress)
    }

    pub(crate) fn published(&self) -> Result<()> {
        // A timely notice itself proves publication, but a delayed one
        // doesn't invalidate the store's earlier receipt.
        if !self.interrupted() {
            self.published_in_time.set(true);
        }
        self.facts.borrow_mut().did_work = true;
        let mut progress = self.progress.borrow_mut();
        progress.last_commit = Some(SystemTime::now());
        self.told.set(Some(progress.work));
        (self.published)(&progress)
    }

    pub(crate) fn retried_stage(&self, stage: WorkStage) {
        self.facts.borrow_mut().stopped.remove(&stage);
    }

    pub(crate) fn stopped_stage(&self, stage: WorkStage, why: String) {
        self.facts.borrow_mut().stopped.insert(stage, why);
    }
}

impl Drop for Slice {
    fn drop(&mut self) {
        let _ = self.stop_watching.send(());
        if let Some(watcher) = self.watcher.take() {
            let _ = watcher.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Result<Rc<Slice>> {
        Slice::new(
            RunBounds::default(),
            true,
            1,
            Instant::now(),
            BTreeMap::new(),
            || false,
            |_| Ok(()),
        )
    }

    #[test]
    fn looking_at_pictures_gets_a_third_of_a_slice() -> Result<()> {
        let slice = fresh()?;
        slice.work_a_third(WorkStage::Looks);
        let whole = Duration::from_millis(RunBounds::default().slice_ms);
        assert!(slice.stage_left() <= whole / 3 && slice.stage_left() > whole / 4);
        assert!(slice.left() > whole / 2);
        Ok(())
    }

    #[test]
    fn a_long_file_leaves_the_last_stages_their_time() -> Result<()> {
        let whole = Duration::from_millis(RunBounds::default().slice_ms);
        for (waiting, part) in [(0, 3), (1, 2), (2, 1)] {
            let slice = fresh()?;
            slice.last_stages(waiting);
            slice.work(WorkStage::Vectors, 1);
            assert!(
                slice.stage_left() > whole / 10 * 9,
                "short files have it all"
            );
            slice.long_file();
            let left = slice.stage_left();
            assert!(
                left <= whole / 3 * part && left > whole / 4 * part,
                "{waiting}: {left:?}"
            );
            // Another long file gets no new time.
            let end = slice.stage_end.get();
            slice.long_file();
            assert_eq!(slice.stage_end.get(), end);
            // Nor does it take from a stage that has less.
            slice.work(WorkStage::Vectors, 9);
            let less = slice.stage_end.get();
            slice.long_file();
            assert_eq!(slice.stage_end.get(), less);
        }
        Ok(())
    }

    /// Many pictures must not keep recordings waiting until the last one was looked at.
    #[test]
    fn a_stage_that_used_up_its_part_leaves_the_next_one_its_own() -> Result<()> {
        let slice = fresh()?;
        slice.work_a_third(WorkStage::Looks);
        slice.part_over();
        slice.work_a_third(WorkStage::Listening);
        assert!(!slice.stage_over());
        assert_eq!(slice.end(), Some(SliceEnd::SliceOver));
        assert!(!slice.stage_over());
        Ok(())
    }

    #[test]
    fn the_directory_flush_not_cleanup_decides_the_deadline() -> Result<()> {
        for (shift, expected) in [(1, None), (0, Some(SliceEnd::SliceOver))] {
            for notify in [false, true] {
                let slice = fresh()?;
                let at = slice.started + Duration::from_millis(slice.bounds.slice_ms - shift);
                // The watcher saw expiry by the time the writer returned.
                slice.expired.store(true, Ordering::Relaxed);
                slice.committed_at(at);
                if notify {
                    slice.published()?;
                }
                slice.finished();
                assert_eq!(slice.end(), expected);
                assert_eq!(slice.facts().did_work, notify);
            }
        }
        Ok(())
    }

    #[test]
    fn only_a_final_commit_published_in_time_can_outlast_the_notice() -> Result<()> {
        let early = fresh()?;
        early.published()?;
        early.test_expire();
        // A commit alone does not say whether another file was due.
        assert_eq!(early.end(), Some(SliceEnd::SliceOver));
        early.finished();
        assert_eq!(early.end(), None);
        early.changed.store(true, Ordering::Relaxed);
        assert_eq!(early.end(), Some(SliceEnd::SettingsChanged));

        let late = fresh()?;
        late.test_expire();
        late.published()?;
        late.finished();
        assert_eq!(late.end(), Some(SliceEnd::SliceOver));
        Ok(())
    }

    #[test]
    fn beginning_work_is_told_once_and_is_no_commit() -> Result<()> {
        let told = Rc::new(RefCell::new(Vec::new()));
        let notes = Rc::clone(&told);
        let slice = Slice::new(
            RunBounds::default(),
            false,
            1,
            Instant::now(),
            BTreeMap::new(),
            || false,
            move |note| {
                notes
                    .borrow_mut()
                    .push((note.work, note.last_commit.is_some()));
                Ok(())
            },
        )?;
        slice.work(WorkStage::Recognition, 1);
        slice.begins()?;
        slice.begins()?;
        assert_eq!(told.take(), [(WorkStage::Recognition, false)]);
        assert!(!slice.facts().did_work);
        slice.test_expire();
        slice.finished();
        assert_eq!(slice.end(), Some(SliceEnd::SliceOver));
        // After a commit of the same work there is nothing new to tell.
        slice.published()?;
        slice.begins()?;
        slice.work(WorkStage::Vectors, 1);
        slice.begins()?;
        assert_eq!(
            told.take(),
            [(WorkStage::Recognition, true), (WorkStage::Vectors, true)]
        );
        Ok(())
    }

    #[test]
    fn expiry_during_work_is_not_hidden_by_an_empty_queue() -> Result<()> {
        let slice = fresh()?;
        // A periodic check can time out before it even starts a file.
        slice.test_expire();
        slice.finished();
        assert_eq!(slice.end(), Some(SliceEnd::SliceOver));
        Ok(())
    }

    #[test]
    fn expiry_after_work_is_different_from_a_settings_change() -> Result<()> {
        let slice = fresh()?;
        slice.finished();
        slice.test_expire();
        assert_eq!(slice.end(), None);
        slice.changed.store(true, Ordering::Relaxed);
        assert_eq!(slice.end(), Some(SliceEnd::SettingsChanged));
        Ok(())
    }
}
