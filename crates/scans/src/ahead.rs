//! Reading ahead (README, "Reading ahead"): helpers draw and cheaply read the next pages while
//! the stage decides one page after another. The stage draws each page itself and takes a
//! helper's answer only for exactly those pixels, so a helper decides, counts and keeps nothing.
use crate::{
    Options,
    cheap::{Cheap, Reading},
    decide::pixel_hash,
    drawing::{Drawing, Page, Pixels},
    plant,
    stage::page_time,
};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

/// Closing waits this long for helpers. One stuck on a lost file is left to the process's end.
const CLOSE: Duration = Duration::from_secs(5);

/// After this many failed readings in a row the reader seems broken. The stage goes on alone,
/// so a broken reader isn't started more often than it must be.
const BROKEN: usize = 6;

/// Pages a helper: as many may be under way or read and not used yet. A further file is opened
/// only while these and the pages waiting to be read are fewer.
const AHEAD: usize = 3;

/// While the stage waits for a helper it asks this often whether it must stop.
const ASK: Duration = Duration::from_millis(50);

type PageKey = ([u8; 32], u64);

/// Whether the run must stop, asked by every helper.
pub(crate) type Over = Arc<dyn Fn() -> bool + Send + Sync>;

/// The resolution given to the cheap reader: only a rendered page has one.
pub(crate) fn dpi(kind: &str, pixels: &Pixels) -> Option<u16> {
    (kind == "pdf").then(|| {
        jsr_record::Drawing::dpi_note(&pixels.notes)
            .ok()
            .flatten()
            .unwrap_or(300)
    })
}

/// A file's bytes are read once, by the first helper that needs them.
enum Source {
    File(File),
    Open(Box<Drawing>),
    Gone,
}

/// One file whose pages are still to be read. The helpers draw its pages one after another with
/// one process, because each such process holds all the file's bytes. It ends with the job, when
/// the last page is drawn. Drawing is quick, so they seldom wait for each other.
struct Job {
    source: Mutex<Source>,
    fingerprint: [u8; 32],
    kind: String,
}

/// A page has a slot from the moment a helper begins it. It goes only when the helper has ended
/// its work and the reading is used or dropped, so the slots count everything there is.
enum Slot {
    Working,
    /// Still under way, and nobody wants the reading any more.
    Abandoned,
    Failed,
    Read {
        pixels: [u8; 32],
        dpi: Option<u16>,
        reading: Reading,
    },
}

#[derive(Default)]
struct State {
    queue: VecDeque<(Arc<Job>, u64)>,
    pages: BTreeMap<PageKey, Slot>,
    helpers: usize,
    /// The page the stage waits for.
    awaited: Option<PageKey>,
    /// Failed readings since the last good one.
    failed: usize,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    stop: Arc<AtomicBool>,
    over: Over,
    options: Options,
}
impl State {
    /// Pages under way and readings not used yet.
    fn ahead(&self) -> usize {
        let counts = |slot: &&Slot| match slot {
            Slot::Read { .. } => true,
            Slot::Working | Slot::Abandoned => !plant("ahead-counts-only-finished"),
            Slot::Failed => false,
        };
        self.pages.values().filter(counts).count()
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the helpers have for the stage's page.
pub(crate) enum Early {
    Read(Reading),
    /// A helper began the page and gave no reading.
    Failed,
    Nothing,
    /// The stage was told to stop while it waited.
    Stopped,
}

/// A page under way. Whatever ends the work, the stage never waits for it in vain.
struct Work<'a> {
    shared: &'a Shared,
    key: PageKey,
    read: Option<Slot>,
}
impl Drop for Work<'_> {
    fn drop(&mut self) {
        let mut state = self.shared.state();
        // The stage may have left this content meanwhile.
        match state.pages.get_mut(&self.key) {
            Some(slot @ Slot::Working) => *slot = self.read.take().unwrap_or(Slot::Failed),
            _ => {
                state.pages.remove(&self.key);
            }
        }
        self.shared.changed.notify_all();
    }
}

struct Helper(Arc<Shared>);
impl Drop for Helper {
    fn drop(&mut self) {
        self.0.state().helpers -= 1;
        self.0.changed.notify_all();
    }
}

pub(crate) struct Ahead {
    shared: Arc<Shared>,
    helpers: usize,
    /// What a page of the stage's own gets after a stop.
    usual: Duration,
}
impl Ahead {
    /// None when this reader can't be used by several at once, or no helper could start.
    pub(crate) fn start(
        reader: &dyn Cheap,
        options: &Options,
        helpers: usize,
        over: Over,
    ) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            changed: Condvar::new(),
            stop: Arc::clone(&stop),
            over,
            options: options.clone(),
        });
        let mut ahead = Self {
            shared,
            helpers: 0,
            usual: page_time(options),
        };
        for _ in 0..helpers {
            let reader = reader.another(&stop)?;
            ahead.shared.state().helpers += 1;
            let helper = Helper(Arc::clone(&ahead.shared));
            if thread::Builder::new()
                .name("scan-ahead".into())
                .spawn(move || work(&helper.0, reader))
                .is_err()
            {
                break;
            }
            ahead.helpers += 1;
        }
        (ahead.helpers > 0).then_some(ahead)
    }
    /// Whether the helpers could run out of pages before the stage comes back.
    pub(crate) fn hungry(&self) -> bool {
        let state = self.shared.state();
        let ahead = if plant("ahead-opens-files-when-full") {
            0
        } else {
            state.ahead()
        };
        state.failed < BROKEN && state.queue.len() + ahead < self.helpers * AHEAD
    }
    /// Whether the helpers work, so that pages are read at the same time.
    pub(crate) fn sharing(&self) -> bool {
        self.shared.state().failed < BROKEN
    }
    /// Read these pages of a file when a helper is free.
    pub(crate) fn offer(&self, file: File, fingerprint: [u8; 32], kind: &str, pages: &[u64]) {
        let job = Arc::new(Job {
            source: Mutex::new(Source::File(file)),
            fingerprint,
            kind: kind.into(),
        });
        let mut state = self.shared.state();
        for &page in pages {
            let key = (fingerprint, page);
            if !state.pages.contains_key(&key)
                && !state.queue.iter().any(|(j, n)| (j.fingerprint, *n) == key)
            {
                state.queue.push_back((Arc::clone(&job), page));
            }
        }
        self.shared.changed.notify_all();
    }
    /// The helper's reading of this page, if it read exactly these pixels. A page no helper has
    /// begun is the stage's own. One under way is waited for. Once the stage is `stopped` this
    /// wait gets the usual time of a page, as the stage's own page would: else a run with
    /// little time for scans would never finish one. A page that fails in this time is not read
    /// again, because that would take the usual time once more.
    pub(crate) fn take(
        &self,
        fingerprint: &[u8; 32],
        page: u64,
        pixels: &[u8; 32],
        dpi: Option<u16>,
        stopped: &dyn Fn() -> bool,
    ) -> Early {
        let key = (*fingerprint, page);
        let mut state = self.shared.state();
        state
            .queue
            .retain(|(job, number)| (job.fingerprint, *number) != key);
        let asked = Instant::now();
        let waits = matches!(state.pages.get(&key), Some(Slot::Working));
        state.awaited = waits.then_some(key);
        while matches!(state.pages.get(&key), Some(Slot::Working)) {
            if stopped() {
                let late = asked.elapsed() >= self.usual && !plant("ahead-waits-after-a-stop");
                if late || plant("ahead-gives-up-at-a-stop") {
                    state.awaited = None;
                    return Early::Stopped;
                }
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, ASK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        state.awaited = None;
        let slot = match state.pages.get(&key) {
            Some(Slot::Abandoned) => None,
            _ => state.pages.remove(&key),
        };
        drop(state);
        // A helper may have waited for a reading to be used.
        self.shared.changed.notify_all();
        match slot {
            Some(Slot::Read {
                pixels: read,
                dpi: at,
                reading,
            }) if read == *pixels && at == dpi || plant("ahead-takes-other-pixels") => {
                Early::Read(reading)
            }
            _ if waits && stopped() && !plant("ahead-reads-again-after-a-stop") => Early::Stopped,
            Some(Slot::Failed) => Early::Failed,
            _ => Early::Nothing,
        }
    }
    /// The stage is done with this content: what is left of it is of no use.
    pub(crate) fn leave(&self, fingerprint: &[u8; 32]) {
        let mut state = self.shared.state();
        state
            .queue
            .retain(|(job, _)| job.fingerprint != *fingerprint);
        state.pages.retain(|(content, _), slot| {
            if content != fingerprint {
                return true;
            }
            let working = matches!(slot, Slot::Working | Slot::Abandoned);
            *slot = Slot::Abandoned;
            working && !plant("ahead-forgets-pages-under-way")
        });
        self.shared.changed.notify_all();
    }
}
impl Drop for Ahead {
    fn drop(&mut self) {
        if plant("ahead-left-running") {
            return;
        }
        self.shared.stop.store(true, Relaxed);
        self.shared.changed.notify_all();
        let end = Instant::now() + CLOSE;
        let mut state = self.shared.state();
        state.queue.clear();
        while state.helpers > 0
            && let Some(left) = end.checked_duration_since(Instant::now())
        {
            state = self
                .shared
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

fn work(shared: &Shared, mut reader: Box<dyn Cheap + Send>) {
    let over = || (shared.over)() && !plant("ahead-begins-after-a-stop");
    loop {
        let mut state = shared.state();
        let (job, number) = loop {
            if shared.stop.load(Relaxed) {
                return;
            }
            let broken = state.failed >= BROKEN && !plant("ahead-keeps-failing");
            if broken || over() {
                state.queue.clear();
            }
            // A stop loses the readings not used yet, so there are never many.
            let full = state.ahead() >= state.helpers * AHEAD && !plant("ahead-runs-away");
            match (!full).then(|| state.queue.pop_front()).flatten() {
                Some(next) => break next,
                None => state = shared.wait(state),
            }
        };
        let key = (job.fingerprint, number);
        state.pages.insert(key, Slot::Working);
        drop(state);
        let mut work = Work {
            shared,
            key,
            read: None,
        };
        // Once the run is over only the stage's last page is still of use.
        let useless = || over() && shared.state().awaited != Some(key);
        let Some(pixels) = draw(&job, number, shared, &useless) else {
            continue;
        };
        let dpi = dpi(&job.kind, &pixels);
        // With its last page drawn the file's process ends before the long part.
        drop(job);
        if shared.stop.load(Relaxed) {
            return;
        }
        if useless() {
            continue;
        }
        let reading = reader.read(pixels.width, pixels.height, &pixels.gray, dpi);
        // A death or time-out is for the stage to find by itself, undisturbed, and to count.
        let good = matches!(reading, Reading::Read(..));
        {
            let mut state = shared.state();
            state.failed = if good { 0 } else { state.failed + 1 };
        }
        if good || plant("ahead-failure-counts") {
            work.read = Some(Slot::Read {
                pixels: pixel_hash(&pixels),
                dpi,
                reading,
            });
        }
    }
}

fn draw(job: &Job, number: u64, shared: &Shared, useless: &dyn Fn() -> bool) -> Option<Pixels> {
    let mut source = job.source.lock().unwrap_or_else(PoisonError::into_inner);
    // The run may have ended while another helper drew.
    if shared.stop.load(Relaxed) || useless() && !plant("ahead-draws-after-a-stop") {
        return None;
    }
    *source = match std::mem::replace(&mut *source, Source::Gone) {
        Source::File(file) => {
            let options = &shared.options;
            let (bounds, pixels) = (options.bounds.clone(), options.bounds.pixels);
            let (kind, helper) = (&job.kind, &options.helper);
            match Drawing::open(file, job.fingerprint, kind, helper, bounds, pixels) {
                Ok(Ok(drawing)) => Source::Open(Box::new(drawing.until(&shared.stop))),
                _ => Source::Gone,
            }
        }
        open => open,
    };
    let Source::Open(drawing) = &mut *source else {
        return None;
    };
    drawing.start(|_| {}).ok()?.ok()?;
    let page = drawing.page(number).ok()?;
    if plant("ahead-draws-apart") {
        drawing.close();
    }
    match page {
        Page::Pixels(pixels) => Some(pixels),
        _ => None,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::runner::Line;
    use sha2::{Digest, Sha256};
    use std::sync::atomic::AtomicUsize;

    /// A drawing helper: page n is a one-by-n picture of the value n.
    const DRAW: &str = r#"
import struct, sys
i, o = sys.stdin.buffer, sys.stdout.buffer
i.read(struct.unpack("<Q", i.read(8))[0] + 1)
o.write(b"R"); o.flush()
while n := i.read(8):
    n, = struct.unpack("<Q", n)
    o.write(struct.pack("<BIIHQ", 0, 1, n, 0, n) + bytes([n]) * n); o.flush()
"#;
    type Result = std::result::Result<(), Box<dyn std::error::Error>>;

    #[derive(Default)]
    struct Seen {
        pages: Mutex<Vec<u8>>,
        now: AtomicUsize,
        most: AtomicUsize,
    }
    /// Reads page n as no lines; `broken` dies; `slow` goes on until it is stopped.
    #[derive(Clone)]
    struct Reader {
        seen: Arc<Seen>,
        broken: bool,
        slow: bool,
        stop: Arc<AtomicBool>,
        /// Whether the run is over.
        over: Arc<AtomicBool>,
        /// Reads of these pages go on until they are taken out.
        held: Arc<Mutex<Vec<u8>>>,
    }
    impl Reader {
        fn hold(&self, pages: &[u8]) {
            *self.held.lock().unwrap_or_else(PoisonError::into_inner) = pages.to_vec();
        }
        fn holds(&self, page: Option<&u8>) -> bool {
            let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            page.is_some_and(|page| held.contains(page))
        }
        /// Pages under way and pages read, a moment after as many were read.
        fn after(&self, read: usize) -> (usize, usize) {
            let end = Instant::now() + Duration::from_secs(60);
            while self.pages().len() < read && Instant::now() < end {
                thread::sleep(Duration::from_millis(5));
            }
            thread::sleep(Duration::from_millis(400));
            (self.seen.now.load(Relaxed), self.pages().len())
        }
        fn new(broken: bool, slow: bool) -> Self {
            Self {
                seen: Arc::default(),
                broken,
                slow,
                stop: Arc::default(),
                over: Arc::default(),
                held: Arc::default(),
            }
        }
        fn pages(&self) -> Vec<u8> {
            let mut pages = self
                .seen
                .pages
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            pages.sort_unstable();
            pages
        }
    }
    impl Cheap for Reader {
        fn maker(&self) -> std::result::Result<String, String> {
            Ok("reader".into())
        }
        fn read(&mut self, _: u32, _: u32, gray: &[u8], _: Option<u16>) -> Reading {
            let now = self.seen.now.fetch_add(1, Relaxed) + 1;
            self.seen.most.fetch_max(now, Relaxed);
            thread::sleep(Duration::from_millis(40));
            while (self.slow || self.holds(gray.first())) && !self.stop.load(Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            self.seen.now.fetch_sub(1, Relaxed);
            if let (Ok(mut pages), Some(&page)) = (self.seen.pages.lock(), gray.first()) {
                pages.push(page);
            }
            if self.broken {
                return Reading::Died;
            }
            Reading::Read(Vec::<Line>::new())
        }
        fn another(&self, stop: &Arc<AtomicBool>) -> Option<Box<dyn Cheap + Send>> {
            Some(Box::new(Self {
                stop: Arc::clone(stop),
                ..self.clone()
            }))
        }
    }

    impl Ahead {
        fn given(
            &self,
            content: &[u8; 32],
            page: u64,
            pixels: &[u8; 32],
            dpi: Option<u16>,
        ) -> Option<Reading> {
            match self.take(content, page, pixels, dpi, &|| false) {
                Early::Read(reading) => Some(reading),
                _ => None,
            }
        }
    }
    fn pixels(n: u8) -> [u8; 32] {
        pixel_hash(&Pixels {
            width: 1,
            height: u32::from(n),
            gray: vec![n; usize::from(n)],
            notes: String::new(),
        })
    }
    /// Helpers offered one picture's pages.
    fn ahead(
        reader: &Reader,
        helpers: usize,
        pages: &[u64],
    ) -> std::result::Result<(Ahead, [u8; 32]), Box<dyn std::error::Error>> {
        drawn_by(DRAW, reader, helpers, pages)
    }
    fn drawn_by(
        draw: &str,
        reader: &Reader,
        helpers: usize,
        pages: &[u64],
    ) -> std::result::Result<(Ahead, [u8; 32]), Box<dyn std::error::Error>> {
        let mut options = crate::tests::options();
        options.helper = ["python3", "-I", "-c", draw].map(Into::into).into();
        let over = Arc::clone(&reader.over);
        let over: Over = Arc::new(move || over.load(Relaxed));
        let ahead = Ahead::start(reader, &options, helpers, over).ok_or("no helpers")?;
        let path = std::env::temp_dir().join(format!(
            "jsr-ahead-{}-{:?}",
            std::process::id(),
            thread::current().id()
        ));
        std::fs::write(&path, b"picture")?;
        let file = File::open(&path)?;
        std::fs::remove_file(&path)?;
        let content = Sha256::digest(b"picture").into();
        ahead.offer(file, content, "picture", pages);
        Ok((ahead, content))
    }
    /// Wait until the helpers have begun every page.
    fn begun(ahead: &Ahead) {
        let end = Instant::now() + Duration::from_secs(20);
        while !ahead.shared.state().queue.is_empty() && Instant::now() < end {
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn helpers_read_pages_at_the_same_time_and_answer_only_for_their_pixels() -> Result {
        let reader = Reader::new(false, false);
        let pages: Vec<u64> = (1..=12).collect();
        let (ahead, content) = ahead(&reader, 4, &pages)?;
        begun(&ahead);
        for n in 1..=8 {
            let reading = ahead.given(&content, n, &pixels(n as u8), None);
            assert!(matches!(reading, Some(Reading::Read(..))), "page {n}");
            // An answer is given once.
            assert!(ahead.given(&content, n, &pixels(n as u8), None).is_none());
        }
        assert!(ahead.given(&content, 9, &pixels(10), None).is_none());
        assert!(ahead.given(&content, 10, &pixels(10), Some(300)).is_none());
        assert!(ahead.given(&[1; 32], 11, &pixels(11), None).is_none());
        // A page still being drawn when the helpers close is never read.
        reader.after(12);
        ahead.leave(&content);
        assert!(ahead.given(&content, 11, &pixels(11), None).is_none());
        drop(ahead);
        assert_eq!(reader.pages(), (1..=12).collect::<Vec<u8>>());
        assert!(reader.seen.most.load(Relaxed) > 1);
        Ok(())
    }

    #[test]
    fn a_page_no_helper_has_begun_is_left_to_the_stage() -> Result {
        let reader = Reader::new(false, false);
        let (ahead, content) = ahead(&reader, 1, &[1, 2, 3])?;
        assert!(ahead.given(&content, 3, &pixels(3), None).is_none());
        begun(&ahead);
        assert!(ahead.given(&content, 2, &pixels(2), None).is_some());
        drop(ahead);
        assert_eq!(reader.pages(), [1, 2]);
        Ok(())
    }

    #[test]
    fn a_failed_reading_is_no_answer_and_a_broken_reader_is_left_alone() -> Result {
        let reader = Reader::new(true, false);
        let pages: Vec<u64> = (1..=40).collect();
        let (ahead, content) = ahead(&reader, 2, &pages)?;
        begun(&ahead);
        assert!(ahead.given(&content, 1, &pixels(1), None).is_none());
        assert!(!ahead.hungry());
        drop(ahead);
        assert!(reader.pages().len() <= BROKEN + 1, "{:?}", reader.pages());
        Ok(())
    }

    #[test]
    fn helpers_stay_a_few_pages_ahead_of_the_stage() -> Result {
        let reader = Reader::new(false, false);
        let pages: Vec<u64> = (1..=40).collect();
        // One helper hangs at page 1. The other fills what is left of the limit and waits.
        reader.hold(&[1]);
        let (ahead, content) = ahead(&reader, 2, &pages)?;
        assert_eq!(reader.after(2 * AHEAD - 1), (1, 2 * AHEAD - 1));
        // With the limit used up no further file is wanted, also when no page waits any more.
        ahead.shared.state().queue.truncate(1);
        assert!(!ahead.hungry());
        // The stage leaves the file. The page under way still counts, its reading is dropped.
        ahead.leave(&content);
        assert!(ahead.hungry());
        assert_eq!(ahead.shared.state().ahead(), 1);
        reader.hold(&[]);
        assert_eq!(reader.after(2 * AHEAD), (0, 2 * AHEAD));
        assert!(ahead.shared.state().pages.is_empty());
        Ok(())
    }

    #[test]
    fn a_page_under_way_counts_after_its_file_is_gone() -> Result {
        let reader = Reader::new(false, false);
        reader.hold(&[41]);
        let (ahead, gone) = ahead(&reader, 2, &[41])?;
        begun(&ahead);
        let path = std::env::temp_dir().join(format!("jsr-ahead-gone-{}", std::process::id()));
        std::fs::write(&path, b"next")?;
        let file = File::open(&path)?;
        std::fs::remove_file(&path)?;
        let next = Sha256::digest(b"next").into();
        ahead.offer(file, next, "picture", &(1..=40).collect::<Vec<u64>>());
        assert_eq!(reader.after(2 * AHEAD - 1), (1, 2 * AHEAD - 1));
        ahead.leave(&gone);
        assert_eq!(reader.after(2 * AHEAD - 1), (1, 2 * AHEAD - 1));
        // The same content comes again: nobody waits for the page and no helper reads it twice.
        let file = File::open("/dev/null")?;
        ahead.offer(file, gone, "picture", &[41]);
        let queued = |state: &State| state.queue.iter().any(|(_, page)| *page == 41);
        assert!(!queued(&ahead.shared.state()));
        assert!(matches!(
            ahead.take(&gone, 41, &pixels(41), None, &|| false),
            Early::Nothing
        ));
        assert_eq!(ahead.shared.state().ahead(), 2 * AHEAD);
        reader.hold(&[]);
        assert_eq!(reader.after(2 * AHEAD + 1), (0, 2 * AHEAD + 1));
        assert!(ahead.given(&gone, 41, &pixels(41), None).is_none());
        Ok(())
    }

    #[test]
    fn helpers_go_on_as_the_stage_uses_their_readings() -> Result {
        let reader = Reader::new(false, false);
        let (ahead, content) = ahead(&reader, 2, &(1..=40).collect::<Vec<u64>>())?;
        assert_eq!(reader.after(2 * AHEAD), (0, 2 * AHEAD));
        for n in 1..=40 {
            // The stage may be quicker than a helper that just woke up.
            while ahead
                .shared
                .state()
                .queue
                .iter()
                .any(|(_, page)| *page == n)
            {
                thread::sleep(Duration::from_millis(1));
            }
            assert!(ahead.given(&content, n, &pixels(n as u8), None).is_some());
        }
        assert_eq!(reader.pages(), (1..=40).collect::<Vec<u8>>());
        Ok(())
    }

    #[test]
    fn closing_ends_a_drawing_process_that_hangs() -> Result {
        let reader = Reader::new(false, false);
        let hung = DRAW.replace(
            "while n := i.read(8):",
            "import time; time.sleep(60)\nwhile 0:",
        );
        assert_ne!(hung, DRAW);
        let (ahead, _) = drawn_by(&hung, &reader, 3, &[1, 2, 3])?;
        begun(&ahead);
        thread::sleep(Duration::from_millis(300));
        let shared = Arc::clone(&ahead.shared);
        drop(ahead);
        // A helper ends after its process, which it kills and reaps.
        assert_eq!(shared.state().helpers, 0);
        Ok(())
    }

    #[test]
    fn one_process_draws_all_pages_of_a_file() -> Result {
        let reader = Reader::new(false, false);
        let name = format!("jsr-ahead-starts-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, b"")?;
        let draw = DRAW.replacen(
            "import struct, sys",
            &format!("import struct, sys\nopen({path:?}, 'a').write('x')"),
            1,
        );
        let (ahead, content) = drawn_by(&draw, &reader, 4, &(1..=12).collect::<Vec<u64>>())?;
        begun(&ahead);
        for n in 1..=12 {
            assert!(ahead.given(&content, n, &pixels(n as u8), None).is_some());
        }
        let starts = std::fs::read(&path)?.len();
        std::fs::remove_file(&path)?;
        assert_eq!(starts, 1);
        Ok(())
    }

    #[test]
    fn a_page_under_way_at_a_stop_is_still_finished() -> Result {
        let reader = Reader::new(false, false);
        reader.hold(&[1]);
        let (ahead, content) = ahead(&reader, 1, &[1, 2, 3])?;
        while reader.seen.now.load(Relaxed) == 0 {
            thread::sleep(Duration::from_millis(1));
        }
        reader.over.store(true, Relaxed);
        let early = thread::scope(|scope| {
            let early = scope.spawn(|| ahead.take(&content, 1, &pixels(1), None, &|| true));
            thread::sleep(Duration::from_millis(300));
            reader.hold(&[]);
            early.join()
        });
        assert!(matches!(early, Ok(Early::Read(_))));
        drop(ahead);
        assert_eq!(reader.pages(), [1]);
        Ok(())
    }

    #[test]
    fn no_page_is_begun_after_a_stop() -> Result {
        let reader = Reader::new(false, false);
        reader.hold(&[1, 2]);
        // The stage is at a page of its own and asks for nothing.
        let (ahead, _) = ahead(&reader, 2, &[1, 2, 3, 4, 5])?;
        while reader.seen.now.load(Relaxed) < 2 {
            thread::sleep(Duration::from_millis(1));
        }
        reader.over.store(true, Relaxed);
        reader.hold(&[]);
        assert_eq!(reader.after(2), (0, 2));
        assert_eq!(reader.pages(), [1, 2]);
        drop(ahead);
        Ok(())
    }

    /// Helpers that wait for the file's one drawing process when the run ends draw nothing more.
    #[test]
    fn no_page_is_drawn_after_a_stop() -> Result {
        let reader = Reader::new(false, false);
        let dir = std::env::temp_dir().join(format!("jsr-ahead-draws-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let (drawn, go) = (dir.join("drawn"), dir.join("go"));
        // Each page asked for is noted, then held until `go` is there.
        let draw = DRAW.replacen(
            "    n, = struct.unpack(\"<Q\", n)",
            &format!(
                "    n, = struct.unpack(\"<Q\", n)\n    open({drawn:?}, 'a').write('x')\n    \
                 while not os.path.exists({go:?}): time.sleep(0.005)"
            ),
            1,
        );
        let draw = draw.replacen("import struct, sys", "import os, struct, sys, time", 1);
        let (ahead, _) = drawn_by(&draw, &reader, 4, &[1, 2, 3, 4, 5, 6])?;
        let drawings = || std::fs::read(&drawn).map_or(0, |seen| seen.len());
        let end = Instant::now() + Duration::from_secs(20);
        while (drawings() == 0 || ahead.shared.state().pages.len() < 4) && Instant::now() < end {
            thread::sleep(Duration::from_millis(1));
        }
        reader.over.store(true, Relaxed);
        std::fs::write(&go, b"")?;
        assert_eq!(reader.after(0), (0, 0));
        assert_eq!(drawings(), 1);
        drop(ahead);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_page_that_fails_after_a_stop_is_not_read_again() -> Result {
        for stop in [false, true] {
            let reader = Reader::new(true, false);
            reader.hold(&[1]);
            let (ahead, content) = ahead(&reader, 1, &[1])?;
            while reader.seen.now.load(Relaxed) == 0 {
                thread::sleep(Duration::from_millis(1));
            }
            let early = thread::scope(|scope| {
                let early = scope.spawn(|| ahead.take(&content, 1, &pixels(1), None, &|| stop));
                thread::sleep(Duration::from_millis(200));
                reader.hold(&[]);
                early.join()
            });
            let early = early.map_err(|_| "the stage panicked")?;
            assert_eq!(matches!(early, Early::Stopped), stop);
            assert_eq!(matches!(early, Early::Failed), !stop);
        }
        Ok(())
    }

    #[test]
    fn a_stage_told_to_stop_waits_a_page_s_usual_time_at_most() -> Result {
        let reader = Reader::new(false, true);
        let (mut ahead, content) = ahead(&reader, 1, &[1])?;
        begun(&ahead);
        ahead.usual = Duration::from_millis(500);
        let asked = Instant::now();
        let stopped = || asked.elapsed() > Duration::from_millis(200);
        // The helper goes on until it is closed. Without the question this would never end.
        let early = thread::scope(|scope| {
            let early = scope.spawn(|| {
                let give_up = || stopped() && asked.elapsed() < Duration::from_secs(20);
                ahead.take(&content, 1, &pixels(1), None, &give_up)
            });
            while !early.is_finished() && asked.elapsed() < Duration::from_secs(10) {
                thread::sleep(Duration::from_millis(5));
            }
            ahead.shared.stop.store(true, Relaxed);
            early.join()
        });
        assert!(matches!(early, Ok(Early::Stopped)));
        assert!(asked.elapsed() < Duration::from_secs(10));
        Ok(())
    }

    #[test]
    fn closing_ends_the_readings_under_way() -> Result {
        let reader = Reader::new(false, true);
        let (ahead, _) = ahead(&reader, 3, &[1, 2, 3, 4, 5, 6])?;
        let end = Instant::now() + Duration::from_secs(20);
        while reader.seen.now.load(Relaxed) < 3 && Instant::now() < end {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(reader.seen.now.load(Relaxed), 3);
        let closing = Instant::now();
        drop(ahead);
        assert!(closing.elapsed() < CLOSE);
        assert_eq!(reader.seen.now.load(Relaxed), 0);
        assert_eq!(reader.pages().len(), 3);
        Ok(())
    }
}
