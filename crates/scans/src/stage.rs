//! The loop that carries out the stage's decisions for one file: draw a planned page, hand
//! its pixels to the runner, settle each final outcome, commit portions, and at the end
//! compose and serve.
use crate::{
    Coverage, Ledger, NOT_SUPPLIED, Opened, Options, Place, Records, Result, Route, StageError,
    WAITING,
    ahead::{self, Ahead, Early},
    cheap::{Cheap, Reading},
    damage,
    decide::{
        self, Attempts, Entry, Item, Outcome, PORTION, Plan, Request, attempt_key, drawing_bounds,
        drawn_pixels, not_in_form, pixel_hash, recognition, recognized_bytes, text,
    },
    drawing::{self, Page, Pixels, Refused},
    photo, plant,
    runner::{PageResult, Runner, Stop},
    scan_model, trouble,
};
use jsr_record::{
    Bounds, Composed, Drawing, Drawn, PageSource, Recognition, Recognized, Record, cheap_maker,
    one_reader,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};

#[path = "photo_pages.rs"]
pub(crate) mod photo_pages;

/// A guess covering the observed 14.35 s p90 at one thread, with room for model startup.
const PAGE_MS: u64 = 60_000;
/// Why a stage stopped where one page after another ran out of time.
const LATE: &str = "recogniser time bound";
/// Why a page waits whose reading was ended before its time was up.
const STOPPED: &str = "recognition stopped early";
/// The usual time of one page for a reader.
pub(crate) fn page_time(options: &Options) -> Duration {
    Duration::from_millis(PAGE_MS.min(options.bounds.ms.max(1)))
}

/// The processor time a page may take after so many time-outs (README, "A page's time"): what one
/// computer reads in seconds takes another minutes, and only the second try knows.
pub(crate) fn page_work(options: &Options, timeouts: u64) -> Duration {
    const MOST: Duration = Duration::from_secs(900);
    let first = page_time(options);
    if !options.default || plant("page-time-never-grows") {
        return first;
    }
    first
        .saturating_mul(4_u32.saturating_pow(timeouts.min(8) as u32))
        .min(MOST.max(first))
}

/// What the stage asks of a recognition runner (the runner's owner, `runner::Runner`).
pub trait Recognizer {
    fn prepare(&mut self) -> std::result::Result<Option<PageResult>, String>;
    fn recognize(
        &mut self,
        width: u32,
        height: u32,
        gray: &[u8],
    ) -> std::result::Result<PageResult, String>;
    fn previous_answer_failed(&self) -> bool;
    fn finish(&mut self) -> std::result::Result<bool, String>;
    fn close(&mut self) -> std::result::Result<(), String>;
    /// The next page may take this much of the processor.
    fn allow(&mut self, _work: Duration) {}
    /// Asked while a page takes long: whether it is to end before its time is up.
    fn stop_when(&mut self, _stop: Stop) {}
}
impl Recognizer for Runner {
    fn allow(&mut self, work: Duration) {
        Runner::allow(self, work);
    }
    fn stop_when(&mut self, stop: Stop) {
        Runner::stop_when(self, stop);
    }
    fn prepare(&mut self) -> std::result::Result<Option<PageResult>, String> {
        Runner::prepare(self)
    }
    fn recognize(
        &mut self,
        width: u32,
        height: u32,
        gray: &[u8],
    ) -> std::result::Result<PageResult, String> {
        Runner::recognize(self, width, height, gray)
    }
    fn previous_answer_failed(&self) -> bool {
        Runner::previous_answer_failed(self)
    }
    fn finish(&mut self) -> std::result::Result<bool, String> {
        Runner::finish(self)
    }
    fn close(&mut self) -> std::result::Result<(), String> {
        Runner::close(self)
    }
}
/// What the stage asks of the drawing route: read a file within the file bound (None: over it).
pub trait Drawer<F> {
    type Pages: Pages;
    fn open(&self, file: F, fingerprint: [u8; 32], kind: &str) -> Result<Option<Self::Pages>>;
}
/// One file's drawing: start (again after a death or time-out), then a page.
pub trait Pages {
    fn expect_attachments(&mut self, _manifest: [u8; 32]) -> Result<()> {
        Err(crate::usage("attachment drawing unavailable"))
    }
    fn start(&mut self) -> Result<std::result::Result<(), Refused>>;
    /// How long the helper may take for one page.
    fn allow(&mut self, _time: Duration) {}
    fn page(&mut self, number: u64) -> Result<Page>;
}
/// The drawing helper of the options (`drawing::Drawing`).
pub struct Helper<'a>(pub &'a Options);
impl Drawer<std::fs::File> for Helper<'_> {
    type Pages = drawing::Drawing;
    fn open(
        &self,
        file: std::fs::File,
        fingerprint: [u8; 32],
        kind: &str,
    ) -> Result<Option<drawing::Drawing>> {
        let bounds = &self.0.bounds;
        Ok(drawing::Drawing::open(
            file,
            fingerprint,
            kind,
            &self.0.helper,
            bounds.clone(),
            bounds.pixels,
        )?
        .ok())
    }
}
impl Pages for drawing::Drawing {
    fn expect_attachments(&mut self, manifest: [u8; 32]) -> Result<()> {
        self.attachments = Some(manifest);
        Ok(())
    }
    fn start(&mut self) -> Result<std::result::Result<(), Refused>> {
        drawing::Drawing::start(self, |_| {})
    }
    fn allow(&mut self, time: Duration) {
        drawing::Drawing::allow(self, u64::try_from(time.as_millis()).unwrap_or(u64::MAX));
    }
    fn page(&mut self, number: u64) -> Result<Page> {
        drawing::Drawing::page(self, number)
    }
}

type Start<R> = Box<dyn FnMut() -> Result<std::result::Result<R, String>>>;
type Probe = Box<dyn FnOnce() -> std::result::Result<(Box<dyn Cheap>, String), String>>;
/// The default reading's cheap reader (README, "The default reading"): none for this run, not
/// asked for yet, or asked once: its language, or why there is none.
enum Fallback {
    Off,
    Ask(Probe),
    Asked(std::result::Result<String, String>),
}
/// What was read is saved after this time as well. Where a page takes a minute, sixteen of them
/// would neither be found nor outlive the computer being switched off for a quarter of an hour.
/// A save starts the reader anew, which costs about half a second of its work.
const SAVE_AFTER: Duration = Duration::from_secs(30);
/// One run's recognition: its runner, started on first need, what was tried and counted
/// since the last portion commit, and the page decisions in this portion.
pub struct Session<R> {
    runner: Option<R>,
    start: Start<R>,
    unavailable: Option<String>,
    /// The cheap reader of a cheap route, and why it cannot read.
    cheap: Option<Box<dyn Cheap>>,
    deferred_cheap: Option<Box<dyn FnOnce() -> Box<dyn Cheap>>>,
    cheap_unavailable: Option<String>,
    attempted: BTreeSet<Vec<u8>>,
    attempts: BTreeMap<Vec<u8>, Vec<u8>>,
    portion: usize,
    /// When this portion began, after what time it ends, and whether that was found to be over.
    since: Instant,
    pub(crate) save_after: Duration,
    due: bool,
    fallback: Fallback,
    slice: Option<Slice>,
    /// How many pages may be read ahead at once (none: 0), and the helpers once started.
    helpers: usize,
    ahead: Option<Ahead>,
    over: ahead::Over,
    /// Whether pages that once ran out of time are tried now, and the tries that ran out of it in
    /// this run. `slow` counts them in a row: from the second on, every page gets longer.
    late: bool,
    out_of_time: BTreeSet<Vec<u8>>,
    slow: u64,
    stop: Option<Stop>,
    turn: Option<Turn>,
}

/// The time this reading has: whether its share is over, and whether the whole run is.
struct Turn {
    share: Stop,
    whole: Stop,
    /// A page was given to the reader in it.
    began: bool,
}
/// What may end the page under way before its time is up.
pub(crate) struct Cut {
    pub(crate) stop: Stop,
    person: Option<Stop>,
    first: bool,
}
impl Cut {
    /// Whether a page that ended before its time was up had a full try all the same: the first
    /// one had all the time there was. Without this, one that needs more would begin for ever.
    pub(crate) fn full_try(&self) -> bool {
        self.first
            && !self.person.as_ref().is_some_and(|stop| stop())
            && !plant("a-page-begins-for-ever")
    }
}

struct Slice {
    interrupted: Box<dyn Fn() -> bool>,
    probing: bool,
    last_failure: String,
    result: SliceResult,
}

#[derive(Default)]
pub struct SliceResult {
    pub failed: u64,
    pub succeeded: bool,
    pub stopped: Option<String>,
    pub attempts: Vec<PendingAttempt>,
}

pub struct PendingAttempt {
    pub key: Vec<u8>,
    pub counts: Vec<u8>,
    pub record: Option<Vec<u8>>,
}
impl Session<Runner> {
    pub fn disabled() -> Self {
        Self::new(Box::new(|| Ok(Err("light run".into()))))
    }

    /// A runner of the supplied models, checked before it starts.
    pub fn runner(options: &Options) -> Self {
        Self::for_options(options, false)
    }

    pub fn runner_deferred(options: &Options) -> Self {
        Self::for_options(options, true)
    }

    fn for_options(options: &Options, defer_cheap: bool) -> Self {
        let cheap = options
            .cheap
            .clone()
            .filter(|_| options.route != Route::Heavy);
        let deadline = page_time(options);
        let default = options.default;
        let options = options.clone();
        let mut session = Self::new(Box::new(move || {
            let command = match scan_model::command(&options) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            Ok(Ok(Runner::new(
                command,
                page_time(&options),
                usize::try_from(options.bounds.pixels).map_err(|e| damage(e.to_string()))?,
            )
            .map_err(trouble)?))
        }));
        if default && !defer_cheap {
            session.fallback = Fallback::Ask(Box::new(move || {
                let (reader, language) = crate::cheap::default_reader(deadline)?;
                Ok((Box::new(reader) as Box<dyn Cheap>, language))
            }));
        }
        match cheap {
            Some(settings) if defer_cheap => {
                session.deferred_cheap = Some(Box::new(move || {
                    Box::new(crate::cheap::Tesseract::new(settings, deadline))
                }));
                session
            }
            Some(settings) => {
                session.with_cheap(Box::new(crate::cheap::Tesseract::new(settings, deadline)))
            }
            None => session,
        }
    }
}
impl<R: Recognizer> Session<R> {
    /// `start` gives a runner, or the reason none is available.
    pub fn new(start: Start<R>) -> Self {
        Self {
            runner: None,
            start,
            unavailable: None,
            cheap: None,
            deferred_cheap: None,
            cheap_unavailable: None,
            attempted: BTreeSet::new(),
            attempts: BTreeMap::new(),
            portion: 0,
            since: Instant::now(),
            save_after: SAVE_AFTER,
            due: false,
            fallback: Fallback::Off,
            slice: None,
            helpers: 0,
            ahead: None,
            over: Arc::new(|| true),
            late: true,
            out_of_time: BTreeSet::new(),
            slow: 0,
            stop: None,
            turn: None,
        }
    }
    /// Whether the pages that once ran out of time are tried in the next file. They may take many
    /// times as long, so they come after everything that was never tried.
    pub fn late(&mut self, late: bool) {
        self.late = late;
    }
    /// Whether the person wants the work to end, also asked while one page takes long.
    pub fn stop_when(&mut self, stop: impl Fn() -> bool + Send + Sync + 'static) {
        self.stop = Some(Arc::new(stop));
    }
    /// The time there is for these pages: whether their share of the run is over, and whether
    /// the run is. A page under way ends with its share once it had the usual time; the first
    /// one ends only with the run, so that a page that takes long gets through at all.
    pub fn turn(
        &mut self,
        share: impl Fn() -> bool + Send + Sync + 'static,
        whole: impl Fn() -> bool + Send + Sync + 'static,
    ) {
        self.turn = Some(Turn {
            share: Arc::new(share),
            whole: Arc::new(whole),
            began: false,
        });
    }
    /// A page goes to a reader that usually takes no longer than `usual`.
    pub(crate) fn cut(&mut self, usual: Duration) -> Cut {
        let person = self.stop.clone();
        let mut first = false;
        let over = self.turn.as_mut().map(|turn| {
            first = !std::mem::replace(&mut turn.began, true);
            Arc::clone(if first { &turn.whole } else { &turn.share })
        });
        let (asked, began) = (person.clone(), Instant::now());
        let stop: Stop = Arc::new(move || {
            asked.as_ref().is_some_and(|stop| stop())
                || began.elapsed() >= usual
                    && over.as_ref().is_some_and(|over| over())
                    && !plant("a-long-page-outlasts-its-run")
        });
        Cut {
            stop,
            person,
            first,
        }
    }
    pub fn limit(&mut self, interrupted: impl Fn() -> bool + 'static, probing: bool) {
        self.slice = Some(Slice {
            interrupted: Box::new(interrupted),
            probing,
            last_failure: String::new(),
            result: SliceResult::default(),
        });
    }

    /// From here on this many helpers read pages ahead of the stage (`read_ahead`); 0 ends it.
    /// They begin no page once the run is `over`.
    pub fn look_ahead(&mut self, helpers: usize, over: impl Fn() -> bool + Send + Sync + 'static) {
        self.ahead = None;
        self.helpers = helpers;
        self.over = Arc::new(over);
    }

    /// Whether the next file's pages are wanted (`read_ahead`). Starts the helpers when there
    /// is a cheap reader for them.
    pub fn wants_ahead(&mut self, options: &Options) -> bool {
        if self.helpers == 0 || self.stopped() {
            return false;
        }
        self.open_cheap();
        if self.ahead.is_none() && self.cheap_unavailable.is_none() {
            let helpers = self.helpers;
            self.ahead = self
                .cheap
                .as_deref()
                .and_then(|reader| Ahead::start(reader, options, helpers, Arc::clone(&self.over)));
        }
        self.ahead.as_ref().is_some_and(Ahead::hungry)
    }

    /// The stage is done with the file of this content.
    pub fn leave(&self, fingerprint: &[u8]) {
        if let (Some(ahead), Ok(fingerprint)) = (&self.ahead, fingerprint.try_into()) {
            ahead.leave(fingerprint);
        }
    }

    fn open_cheap(&mut self) {
        if let Some(start) = self.deferred_cheap.take() {
            let cheap = start();
            self.cheap_unavailable = cheap.maker().err();
            self.cheap = Some(cheap);
        }
    }

    pub fn stopped(&self) -> bool {
        self.slice
            .as_ref()
            .is_some_and(|slice| slice.result.stopped.is_some() || (slice.interrupted)())
    }

    pub fn take_slice_result(&mut self) -> SliceResult {
        self.slice
            .take()
            .map_or_else(SliceResult::default, |slice| slice.result)
    }

    fn unavailable(&mut self, reason: &str) {
        if let Some(slice) = &mut self.slice {
            slice.result.failed += 1;
            slice.result.attempts.clear();
            slice.result.stopped = Some(reason.to_owned());
        }
    }
    /// Personal runs select one directory, and never fall back to a
    /// different set of languages if none of the chosen ones are present.
    pub fn selected_languages(
        &mut self,
        settings: Option<crate::cheap::Settings>,
        deadline: Duration,
    ) {
        self.fallback = Fallback::Off;
        self.deferred_cheap = settings.map(|settings| {
            Box::new(move || {
                Box::new(crate::cheap::Tesseract::personal(settings, deadline)) as Box<dyn Cheap>
            }) as Box<dyn FnOnce() -> Box<dyn Cheap>>
        });
    }

    /// With this cheap reader for a cheap route.
    pub fn with_cheap(mut self, cheap: Box<dyn Cheap>) -> Self {
        self.cheap_unavailable = cheap.maker().err();
        self.cheap = Some(cheap);
        self
    }
    /// The cheap reader's maker, or why there is none to read with.
    pub fn cheap_maker(&self) -> Option<std::result::Result<String, String>> {
        self.cheap.as_ref().map(|c| c.maker())
    }
    pub fn heavy_maker(&self) -> Option<String> {
        self.runner.as_ref().map(|_| scan_model::maker())
    }
    /// The default reading's maker: its reader asked for once, at the first page it may read;
    /// None when this run has none, or it could not be had.
    fn default_maker(&mut self) -> Option<String> {
        self.fallback = match std::mem::replace(&mut self.fallback, Fallback::Off) {
            Fallback::Ask(probe) => Fallback::Asked(probe().map(|(reader, language)| {
                self.cheap_unavailable = None;
                self.cheap = Some(reader);
                language
            })),
            other => other,
        };
        match self.fallback {
            Fallback::Asked(Ok(_)) => self.cheap_maker().and_then(std::result::Result::ok),
            _ => None,
        }
    }
    /// The default reading's language, once its reader was had in this run.
    pub fn default_language(&self) -> Option<&str> {
        match &self.fallback {
            Fallback::Asked(Ok(language)) => Some(language),
            _ => None,
        }
    }
    /// Before drawing a page: the cheap reader can read, or the heavy runner is ready.
    fn prepare_for(&mut self, cheap: bool) -> Result<Option<PageResult>> {
        if !cheap {
            return self.prepare();
        }
        if self.cheap.is_none() {
            return Ok(Some(PageResult::Unavailable("no cheap reader".into())));
        }
        Ok(self.cheap_unavailable.clone().map(PageResult::Unavailable))
    }
    fn prepare(&mut self) -> Result<Option<PageResult>> {
        if let Some(reason) = &self.unavailable {
            return Ok(Some(PageResult::Unavailable(reason.clone())));
        }
        if self.runner.is_none() {
            match (self.start)()? {
                Ok(runner) => self.runner = Some(runner),
                Err(e) => {
                    self.unavailable = Some(e.clone());
                    return Ok(Some(PageResult::Unavailable(e)));
                }
            }
        }
        self.runner
            .as_mut()
            .ok_or_else(|| trouble("runner absent"))?
            .prepare()
            .map_err(trouble)
    }
    fn time_to_save(&mut self) {
        self.due |= self.since.elapsed() >= self.save_after && !plant("scans-saved-by-count-only");
    }
    /// A commit began the next portion.
    fn saved(&mut self) {
        self.portion = 0;
        self.attempts.clear();
        self.since = Instant::now();
        self.due = false;
    }
    /// End the run's runner.
    pub fn close(&mut self) -> Result<()> {
        if let Some(runner) = self.runner.as_mut() {
            // All that was read is confirmed and kept by now, and the runner starts no other one
            // beside a program that may still be there.
            if let Err(reason) = runner.close() {
                self.unavailable = Some(reason);
            }
        }
        Ok(())
    }
}

/// An answer is final only once the next exchange or the closing confirms it: pages go in
/// with a tag, final outcomes (the tag, and whether the answer stands) come out.
pub(crate) struct Answers<T> {
    pending: Option<T>,
    in_process: usize,
}
/// One exchange: the earlier answer it settles, and this page's own result (none when its
/// death belongs to the earlier answer it rejected).
pub(crate) struct Exchange<T> {
    pub(crate) earlier: Option<(T, bool)>,
    pub(crate) result: Option<PageResult>,
}
impl<T> Answers<T> {
    pub(crate) fn new() -> Self {
        Self {
            pending: None,
            in_process: 0,
        }
    }
    pub(crate) fn pending(&self) -> Option<&T> {
        self.pending.as_ref()
    }
    /// `prepared` is the result of the runner's setup for this page, when it gave one.
    pub(crate) fn exchange<R: Recognizer>(
        &mut self,
        runner: &mut Option<R>,
        prepared: Option<PageResult>,
        pixels: &Pixels,
    ) -> Result<Exchange<T>> {
        let result = match prepared {
            Some(result) => result,
            None => runner
                .as_mut()
                .ok_or_else(|| trouble("runner missing"))?
                .recognize(pixels.width, pixels.height, &pixels.gray)
                .map_err(trouble)?,
        };
        let previous_failed = runner.as_ref().is_some_and(R::previous_answer_failed);
        let earlier = self.pending.take().map(|t| (t, !previous_failed));
        let rejected = earlier.as_ref().is_some_and(|(_, stands)| !stands);
        Ok(Exchange {
            earlier,
            result: match result {
                PageResult::Died if rejected => None,
                other => Some(other),
            },
        })
    }
    /// This page's answer waits for its confirmation.
    pub(crate) fn hold(&mut self, tag: T) {
        self.pending = Some(tag);
    }
    /// Close the runner's exchanges and settle the answer still waiting.
    pub(crate) fn drain<R: Recognizer>(
        &mut self,
        runner: &mut Option<R>,
    ) -> Result<Option<(T, Option<bool>)>> {
        self.in_process = 0;
        let Some(tag) = self.pending.take() else {
            return Ok(None);
        };
        let runner = runner.as_mut().ok_or_else(|| trouble("runner missing"))?;
        // Whether the answer stands is not known where the program would not end.
        let stands = runner.finish();
        Ok(Some(if plant("slow-end-is-a-death") {
            (tag, Some(stands.unwrap_or(false)))
        } else {
            (tag, stands.ok())
        }))
    }
}
/// What settling left: the counts written, and the record kept.
type Settled = (Option<Attempts>, Option<Entry>);
/// A drawn page's pixels, by their SHA-256.
type Drew = ([u8; 32], Pixels);
/// A recognition answer waiting for its confirmation.
struct Pending {
    pixels: [u8; 32],
    attempt: Vec<u8>,
    bytes: Vec<u8>,
}

pub(crate) fn stored<L: Records>(
    records: &L,
    key: &[u8],
    missing: &str,
) -> std::result::Result<Vec<u8>, StageError<L::Error>> {
    records
        .bytes(key)
        .map_err(StageError::Ledger)?
        .ok_or_else(|| damage(missing).into())
}
/// The catalogue: one content's kept and staged records of the kinds the stage reads.
pub(crate) fn catalog<L: Records>(
    records: &L,
    fp: &[u8],
) -> std::result::Result<Vec<Entry>, StageError<L::Error>> {
    let mut entries = Vec::new();
    for key in records.keys(fp).map_err(StageError::Ledger)? {
        let (kind, form) = jsr_record::key_kind(&key)?;
        let known = match form {
            1 => matches!(kind, "text" | "composed" | "drawn" | "recognized"),
            2 => matches!(kind, "composed" | "recognized"),
            _ => false,
        };
        if !known {
            continue;
        }
        let bytes = stored(records, &key, "scan record missing")?;
        let entry = Entry::read(&bytes)?;
        if entry.key != key {
            return Err(damage("scan record key mismatch").into());
        }
        entries.push(entry);
    }
    Ok(entries)
}
fn counted<L: Ledger>(
    copy: &BTreeMap<Vec<u8>, Vec<u8>>,
    ledger: &L,
    key: &[u8],
) -> std::result::Result<Attempts, StageError<L::Error>> {
    let bytes = match copy.get(key) {
        Some(b) => Some(b.clone()),
        None => ledger.attempts(key).map_err(StageError::Ledger)?,
    };
    Ok(Attempts::decode(bytes.as_deref())?)
}

/// Give the session's helpers the pages of a file the stage will come to. This is a guess from
/// the kept records: a page read in vain costs time, never an answer.
pub fn read_ahead<L, R>(
    records: &L,
    place: &Place<'_>,
    attempts: impl Fn(&[u8]) -> Option<Vec<u8>>,
    session: &Session<R>,
    options: &Options,
    open: impl FnOnce() -> Option<std::fs::File>,
) -> std::result::Result<(), StageError<L::Error>>
where
    L: Records,
    R: Recognizer,
{
    // A speculative reader could recognise a forwarded page again before
    // we compare its pixels with committed and staged work.
    if crate::container(place.kind) {
        return Ok(());
    }
    let (Some(ahead), Some(Ok(maker))) = (&session.ahead, session.cheap_maker()) else {
        return Ok(());
    };
    let (fp, pages) = wanted_ahead(records, place, attempts, &session.attempted, options, maker)?;
    if !pages.is_empty()
        && let Some(file) = open()
    {
        ahead.offer(file, fp, place.kind, &pages);
    }
    Ok(())
}

/// The content of a place and those of its pages the stage will read with this cheap reader:
/// neither read yet, nor out of tries, nor tried in this run (`attempted`).
#[allow(clippy::type_complexity)]
pub(crate) fn wanted_ahead<L: Records>(
    records: &L,
    place: &Place<'_>,
    attempts: impl Fn(&[u8]) -> Option<Vec<u8>>,
    attempted: &BTreeSet<Vec<u8>>,
    options: &Options,
    maker: String,
) -> std::result::Result<([u8; 32], Vec<u64>), StageError<L::Error>> {
    let bytes = stored(records, place.reader, "scan record missing")?;
    let reader = Record::read(&bytes, bytes.len(), Some(place.reader))?;
    let mut pages: Vec<String> = text(&reader, "to-recognize")?
        .lines()
        .map(str::to_owned)
        .collect();
    if options.default && !options.explicit() && place.kind == "pdf" {
        pages = decide::bare_pages(&reader, &pages)?.0;
    }
    let fp: [u8; 32] = reader
        .fingerprint
        .try_into()
        .map_err(|_| damage("scan fingerprint"))?;
    let reader_maker = std::str::from_utf8(reader.maker).map_err(|_| damage("reader maker"))?;
    let catalog = catalog(records, &fp)?;
    let drawing = drawing_for(place.kind, &reader, &catalog);
    if photo::unread(&drawing) {
        return Ok((fp, Vec::new()));
    }
    let request = decide::with_drawing(drawing, reader_maker, options, maker);
    let tries = |key: &[u8]| {
        attempts(key)
            .and_then(|row| Attempts::decode(Some(&row)).ok())
            .unwrap_or_default()
    };
    let tried = |key: &Vec<u8>| attempted.contains(key) && !plant("ahead-reads-tried-pages");
    let spent = |pixels: &[u8; 32]| {
        let key = attempt_key(&fp, b"recognize", pixels, &request.model, &request.reset);
        tried(&key) || tries(&key).spent() && !plant("ahead-reads-spent-pages")
    };
    let undrawn = |page: &str| {
        let (page, drawing) = (page.as_bytes(), &request.drawing);
        let key = attempt_key(&fp, b"draw", page, drawing, &request.reset);
        tried(&key) || tries(&key).timeouts >= 3
    };
    let pages = decide::unread(&catalog, &pages, &request.model, &spent, &undrawn);
    Ok((fp, pages))
}

/// The drawing maker of a file of its own. A HEIC photo's depends on this system.
fn drawing_for(kind: &str, reader: &Record<'_>, catalog: &[Entry]) -> String {
    if !photo::is(reader) {
        return scan_model::drawing(kind);
    }
    let read_before = catalog
        .iter()
        .filter_map(Entry::drawn)
        .any(|d| drawn_pixels(&d.drawing).is_some());
    photo::drawing(read_before).into()
}

/// Recognise one place's pages, and serve its composition once every page is decided.
pub fn recognize<L, D, R>(
    ledger: &mut L,
    place: &Place<'_>,
    session: &mut Session<R>,
    drawer: &D,
    options: &Options,
) -> std::result::Result<(), StageError<L::Error>>
where
    L: Ledger,
    D: Drawer<L::File>,
    R: Recognizer,
{
    session.open_cheap();
    let bytes = stored(ledger, place.reader, "scan record missing")?;
    let reader = Record::read(&bytes, bytes.len(), Some(place.reader))?;
    reader.validate().map_err(|e| damage(e.to_string()))?;
    let pages: Vec<String> = text(&reader, "to-recognize")?
        .lines()
        .map(str::to_owned)
        .collect();
    if pages.is_empty()
        || !matches!(text(&reader, "outcome")?, "full" | "no-text")
            && !text(&reader, "outcome")?.starts_with("cut ")
    {
        return Ok(());
    }
    let fp: [u8; 32] = reader
        .fingerprint
        .try_into()
        .map_err(|_| damage("scan fingerprint"))?;
    let reader_maker = std::str::from_utf8(reader.maker).map_err(|_| damage("reader maker"))?;
    let catalog = catalog(ledger, &fp)?;
    // A served text of the earlier composing version is made again from its own pages first,
    // whatever this run asks for. Its pages and counts stay as they are.
    if let Some(bytes) = decide::recomposed(&catalog, &reader, place, &mut |key| {
        stored(ledger, key, "scan record missing")
    })? {
        let key = Record::read(&bytes, bytes.len(), None)?.key.to_vec();
        ledger
            .keep(&key, bytes.clone())
            .map_err(StageError::Ledger)?;
        ledger
            .serve(&key, &bytes, place.coverage)
            .map_err(StageError::Ledger)?;
        // This run may serve a text of its own next, and a commit takes one a place.
        ledger.commit().map_err(StageError::Ledger)?;
        session.saved();
        let place = Place {
            served: Some(&key),
            ..*place
        };
        return recognize(ledger, &place, session, drawer, options);
    }
    let bounds = drawing_bounds(&options.bounds);
    // The route that last won for this content, when none is asked for (README, "Routes").
    let winner = ledger
        .attempts(&winner_key(&fp))
        .map_err(StageError::Ledger)?
        .and_then(|b| String::from_utf8(b).ok());
    // An earlier program's two readers made this content's text: it stays until a run that
    // reads replaces it, and a copy of the file waits for that run.
    if !options.explicit() && winner.as_deref().is_some_and(|model| !one_reader(model)) {
        return Ok(());
    }
    let (drawing, attachments) = if crate::container(place.kind) {
        let list = decide::attachments(&reader)?;
        let hash = jsr_record::checksum(list.as_bytes());
        // Ordinals only have meaning under this manifest.
        let variant = if cfg!(feature = "scan-drawing") {
            "check"
        } else {
            "1"
        };
        let drawing = format!(
            "pictures attachments-{variant}-{}",
            jsr_record::lower_hex(&hash)
        );
        (drawing, Some(hash))
    } else {
        (drawing_for(place.kind, &reader, &catalog), None)
    };
    let request = decide::request(
        &catalog,
        place,
        reader_maker,
        &pages,
        options,
        session.cheap_maker(),
        winner,
        drawing,
    );
    // A run without options counts the place against the request last asked for explicitly
    // for this content (its pending work, counters and cause), never a generic wait.
    let counting = if options.explicit() {
        None
    } else {
        ledger
            .attempts(&preferred_key(&fp))
            .map_err(StageError::Ledger)?
            .and_then(|b| decide::Preferred::decode(&b, &request.drawing))
    };
    // A composition of this request that holds now.
    let existing = decide::sources(
        &catalog,
        place.reader,
        &pages,
        &request,
        &bounds,
        &BTreeSet::new(),
    )
    .and_then(|sources| {
        decide::existing(
            &catalog,
            &request,
            reader_maker,
            &sources,
            options.bounds.chars as u64,
            place.served,
        )
    });
    // A default reading's composition covers only the pages it read: a run given no recognition
    // option (a move, a copy, another locale) takes it as it is, reading nothing.
    // Any recognition option reuses as before the default.
    let mut split = None;
    let existing = match existing {
        None if options.default && place.kind == "pdf" && !plant("default-reuse-whole-list") => {
            let (bare, rest) = decide::bare_pages(&reader, &pages)?;
            let found = if bare.is_empty() || rest.is_empty() {
                None
            } else {
                decide::sources(
                    &catalog,
                    place.reader,
                    &bare,
                    &request,
                    &bounds,
                    &BTreeSet::new(),
                )
                .and_then(|sources| {
                    decide::existing(
                        &catalog,
                        &request,
                        reader_maker,
                        &sources,
                        options.bounds.chars as u64,
                        place.served,
                    )
                })
            };
            if found.is_some() {
                split = Some((bare, rest));
            }
            found
        }
        other => other,
    };
    let mut file = File {
        page: 0,
        attachments,
        ledger,
        session,
        fp,
        catalog,
        request,
        bounds,
        pages,
        rest: Vec::new(),
        served: &place.coverage.served,
        options,
        waiting: place.outcome == "waiting",
        counting,
    };
    // A refusal applies to this whole list, including on a later copy.
    // Older indexes can also contain a composition of the failed pages.
    if file.attachments.is_some()
        && file.catalog.iter().filter_map(Entry::drawn).any(|d| {
            d.maker == file.request.drawing
                && matches!(&d.drawing, Drawing::Failed(reason) if reason == crate::LIST_MISMATCH)
        })
    {
        let coverage = file.cover(crate::LIST_MISMATCH)?;
        return file.ledger.refused(&coverage).map_err(StageError::Ledger);
    }
    // A personal selection applies to every picture and every listed PDF page, also one with a
    // few native words: a scan often carries a typed page number. Classic index commands
    // retain their existing reuse rules.
    if options.default && options.explicit() {
        if plant("personal-skips-worded-pages") && place.kind == "pdf" {
            (file.pages, file.rest) = decide::bare_pages(&reader, &file.pages)?;
            if file.pages.is_empty() {
                return Ok(());
            }
        }
        if plant("languages-drop-old") && !file.served.is_empty() {
            file.ledger
                .serve(place.reader, &bytes, &Coverage::default())
                .map_err(StageError::Ledger)?;
        }
        // Do not turn a broken Tesseract into permission to use a
        // different reader halfway through the run.
        if options.route != Route::Heavy && file.session.cheap_unavailable.is_some() {
            let reason = file.session.cheap_unavailable.clone().unwrap_or_default();
            file.session.unavailable(&reason);
            return Ok(());
        }
        let language = options.cheap.as_ref().map(|s| s.language.as_str());
        let mut model = file.request.model.clone();
        let previous = place
            .coverage
            .requested
            .keys()
            .next()
            .or_else(|| file.served.keys().next());
        if let Some(current) = previous.filter(|m| options.route.serves(m, language)) {
            model.clone_from(current);
            if file.given_up_by_time(current, reader_maker, place.coverage)? {
                // Records are never replaced, so the pages read again need another maker: an
                // edition of the same reading, which takes over what was read (`take_over`).
                let lineage = Sha256::digest(current.as_bytes());
                model = edition(&model, &format!("-r{lineage:x}"));
            }
        } else if let Some(earlier) = file.served.keys().next()
            && !plant("reader-reuses-earlier-route")
        {
            // Both readers' records are immutable. Derive a new edition
            // from the previous complete composition and, if interrupted,
            // the partial request too. Later slices resume that edition.
            // Summaries group files by maker. Never put a unique
            // per-file key in that map: the catalogue already scopes
            // every link to a single content fingerprint.
            let lineage = if plant("reader-one-maker-per-file") {
                place.served.unwrap_or_default()
            } else {
                earlier.as_bytes()
            };
            let mut follows = format!("-r{:x}", Sha256::digest(lineage));
            if let Some(partial) = previous.filter(|m| !file.served.contains_key(*m)) {
                follows.push_str(&format!("-p{:x}", Sha256::digest(partial.as_bytes())));
            }
            model = edition(&model, &follows);
        }
        file.request = decide::with_drawing(file.request.drawing, reader_maker, options, model);
        file.take_over()?;
        return file.draw_and_recognize(&reader, place.reader, drawer, place.kind);
    }
    // The place serves a composition of this content now.
    let served = file
        .catalog
        .iter()
        .any(|e| matches!(e.item, Item::Composed(_)) && place.served == Some(e.key.as_slice()));
    if let Some(existing) = existing
        && !(options.default && served && plant("default-counted-as-explicit"))
    {
        if let Some((bare, rest)) = split {
            file.pages = bare;
            file.rest = rest;
        }
        let coverage = file.cover("")?;
        if jsr_record::needs_recomposition(&existing) && !plant("scan-serves-joined-words") {
            return file.compose_and_serve(&reader, place.reader, &coverage);
        }
        let bytes = stored(file.ledger, &existing, "scan record missing")?;
        return file.serve(&existing, &bytes, &coverage);
    }
    // A cheap route whose reader cannot read: pages wait, a complete composition serves.
    if file.request.model.is_empty() {
        let reason = file
            .session
            .cheap_unavailable
            .clone()
            .unwrap_or_else(|| "no cheap reader".into());
        let coverage = file.cover(&format!("cheap reader unavailable: {reason}"))?;
        return file.compose_and_serve(&reader, place.reader, &coverage);
    }
    // No supplied model: retained complete text keeps serving. Unfinished
    // decisions stay available, without opening files or starting a process.
    if !options.explicit() {
        // The default reading (README): a PDF place with no explicit request on record and no
        // composition of its content served reads its pages without native words cheaply;
        // its other pages wait as before.
        if options.default
            && place.kind == "pdf"
            && file.counting.is_none()
            && (!served || plant("default-counted-as-explicit"))
        {
            let (bare, rest) = decide::bare_pages(&reader, &file.pages)?;
            if !bare.is_empty()
                && let Some(maker) = file.session.default_maker()
            {
                let drawing = file.request.drawing.clone();
                file.request = decide::with_drawing(drawing, reader_maker, options, maker);
                file.pages = bare;
                file.rest = rest;
                return file.draw_and_recognize(&reader, place.reader, drawer, place.kind);
            }
        }
        let coverage = file.cover(NOT_SUPPLIED)?;
        return file.compose_and_serve(&reader, place.reader, &coverage);
    }
    file.draw_and_recognize(&reader, place.reader, drawer, place.kind)
}

/// The maker of this reading made after an earlier one, which `follows` names.
pub(crate) fn edition(model: &str, follows: &str) -> String {
    // It follows the version of the steps, also of a reading that is an edition itself.
    model
        .split(';')
        .map(|field| {
            let steps = ["tesseract ", "recognize="];
            if steps.iter().any(|steps| field.starts_with(steps)) {
                format!("{field}{follows}")
            } else {
                field.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// One file under way.
struct File<'a, L, R> {
    /// The page drawn last.
    page: u64,
    attachments: Option<[u8; 32]>,
    ledger: &'a mut L,
    session: &'a mut Session<R>,
    fp: [u8; 32],
    catalog: Vec<Entry>,
    request: Request,
    bounds: Bounds,
    pages: Vec<String>,
    /// The default reading's pages left to wait: listed with native words.
    rest: Vec<String>,
    served: &'a BTreeMap<String, u64>,
    options: &'a Options,
    waiting: bool,
    /// Without options: the request last asked for explicitly, which the coverage counts.
    counting: Option<decide::Preferred>,
}
impl<L: Ledger, R: Recognizer> File<'_, L, R> {
    fn attempts(&self, key: &[u8]) -> std::result::Result<Attempts, StageError<L::Error>> {
        counted(&self.session.attempts, &*self.ledger, key)
    }
    /// Keep a record unless the content holds it.
    fn keep(&mut self, bytes: Vec<u8>) -> std::result::Result<Entry, StageError<L::Error>> {
        let entry = Entry::read(&bytes)?;
        if !self.catalog.iter().any(|r| r.key == entry.key) {
            self.ledger
                .keep(&entry.key, bytes)
                .map_err(StageError::Ledger)?;
            // Only confirmed, successful answers can seed a later mail.
            // Keep a pointer, never another copy of text in a stage row.
            if self.attachments.is_some()
                && let Some(r) = entry.recognized()
                && r.outcome != Recognition::Died
            {
                let key = attempt_key(&r.pixels, b"attachment", &[], &r.maker, "");
                self.session.attempts.insert(key.clone(), entry.key.clone());
                self.ledger
                    .count(&key, &entry.key)
                    .map_err(StageError::Ledger)?;
            }
            self.catalog.push(entry.clone());
        }
        Ok(entry)
    }
    /// Settle one outcome of a drawing or a recognition (`decide::settle`), counted under
    /// `attempt`; the record kept, if one is.
    fn settle(
        &mut self,
        attempt: &[u8],
        outcome: Outcome,
        died: impl FnOnce() -> Result<Vec<u8>>,
    ) -> std::result::Result<Settled, StageError<L::Error>> {
        self.settle_by(attempt, outcome, died, true)
    }
    /// `settle`, of a recognition (`reading`) or a drawing.
    fn settle_by(
        &mut self,
        attempt: &[u8],
        outcome: Outcome,
        died: impl FnOnce() -> Result<Vec<u8>>,
        reading: bool,
    ) -> std::result::Result<Settled, StageError<L::Error>> {
        let failure = match outcome {
            Outcome::Kept(_) => None,
            Outcome::Died => Some("recogniser died"),
            Outcome::Timeout => Some(LATE),
        };
        if matches!(outcome, Outcome::Timeout) {
            self.session.out_of_time.insert(attempt.to_vec());
        }
        if reading {
            self.session.slow = match outcome {
                Outcome::Timeout => self.session.slow + 1,
                Outcome::Kept(_) if self.session.slow < 2 => 0,
                // On a computer this slow the next page needs the longer time as well.
                _ => self.session.slow,
            };
        }
        let old = match outcome {
            Outcome::Kept(_) => Attempts::default(),
            _ => self.attempts(attempt)?,
        };
        let terminal = reading
            && self.options.default
            && self.options.explicit()
            && matches!(outcome, Outcome::Timeout)
            && old.timeouts == 2
            && self.keeps_earlier();
        let settled = if terminal {
            // A terminal time-out must be a decision too: otherwise one
            // page with spent attempts can pin every other page forever.
            let mut attempts = old;
            attempts.timeouts += 1;
            decide::Settled {
                counts: Some(attempts),
                keep: Some(died()?),
            }
        } else {
            decide::settle(outcome, old, died)?
        };
        if reading && let Some(slice) = &mut self.session.slice {
            let result = &mut slice.result;
            if let Some(reason) = failure {
                result.failed += 1;
                let streak_ended = slice.last_failure != reason;
                if streak_ended {
                    for attempt in std::mem::take(&mut result.attempts) {
                        self.ledger
                            .count(&attempt.key, &attempt.counts)
                            .map_err(StageError::Ledger)?;
                        if let Some(bytes) = attempt.record {
                            let key = Entry::read(&bytes)?.key;
                            self.ledger.keep(&key, bytes).map_err(StageError::Ledger)?;
                        }
                    }
                    slice.last_failure = reason.to_owned();
                }
                // After a stop, the first answer decides whether the reader works. That a page
                // took too long says nothing of it: the next one gets more.
                let late = reason == LATE && !plant("a-late-page-ends-the-retry");
                if slice.probing && !late
                    || (result.attempts.len() == 19 && !plant("run-never-stops-broken-recognition"))
                {
                    result.attempts.clear();
                    result.stopped = Some(reason.to_owned());
                } else if let Some(counts) = settled.counts {
                    result.attempts.push(PendingAttempt {
                        key: attempt.to_vec(),
                        counts: counts.encode(),
                        record: settled.keep,
                    });
                }
                return Ok((None, None));
            }
            slice.probing = false;
            result.succeeded = true;
            for attempt in std::mem::take(&mut result.attempts) {
                self.ledger
                    .count(&attempt.key, &attempt.counts)
                    .map_err(StageError::Ledger)?;
                if let Some(bytes) = attempt.record {
                    let key = Entry::read(&bytes)?.key;
                    self.ledger.keep(&key, bytes).map_err(StageError::Ledger)?;
                }
            }
        }
        if let Some(a) = settled.counts {
            let bytes = a.encode();
            self.session
                .attempts
                .insert(attempt.to_vec(), bytes.clone());
            self.ledger
                .count(attempt, &bytes)
                .map_err(StageError::Ledger)?;
        }
        let kept = match settled.keep {
            Some(bytes) => Some(self.keep(bytes)?),
            None => None,
        };
        Ok((settled.counts, kept))
    }
    fn drawn(&self, page: &str, drawing: Drawing, size: Option<(u32, u32)>) -> Result<Vec<u8>> {
        Ok(Drawn {
            page: page.into(),
            maker: self.request.drawing.clone(),
            bounds: self.bounds.clone(),
            drawing,
        }
        .encode_sized(self.fp, size)?)
    }
    /// Settle a drawing's outcome; the drawing kept, if one is.
    fn settle_drawing(
        &mut self,
        page: &str,
        attempt: &[u8],
        outcome: Option<Drawing>,
        timeout: bool,
    ) -> std::result::Result<Option<Drawn>, StageError<L::Error>> {
        self.settle_sized(page, attempt, outcome, timeout, None)
    }
    /// `settle_drawing`, keeping the pixels' size with a full drawing.
    fn settle_sized(
        &mut self,
        page: &str,
        attempt: &[u8],
        outcome: Option<Drawing>,
        timeout: bool,
        size: Option<(u32, u32)>,
    ) -> std::result::Result<Option<Drawn>, StageError<L::Error>> {
        let died = self.drawn(page, Drawing::Died, None);
        let outcome = match outcome {
            Some(drawing) => Outcome::Kept(self.drawn(page, drawing, size)?),
            None if timeout => Outcome::Timeout,
            None => Outcome::Died,
        };
        let (_, kept) = self.settle_by(attempt, outcome, || died, false)?;
        kept.map(|e| {
            e.drawn()
                .cloned()
                .ok_or_else(|| damage("drawn record").into())
        })
        .transpose()
    }
    /// A drawing helper's death or time-out for this page.
    fn drawing_failed(
        &mut self,
        page: &str,
        attempt: &[u8],
        timeout: bool,
    ) -> std::result::Result<Option<Drawn>, StageError<L::Error>> {
        self.session.attempted.insert(attempt.to_vec());
        self.settle_drawing(page, attempt, None, timeout)
    }
    /// Settle a recognition answer: kept when it stands, else a death against its pixels.
    fn settle_answer(
        &mut self,
        answer: Pending,
        stands: bool,
    ) -> std::result::Result<Option<String>, StageError<L::Error>> {
        let fp = self.fp;
        let (a, _) = if stands {
            self.settle(&answer.attempt, Outcome::Kept(answer.bytes), || {
                Err(damage("kept answer"))
            })?
        } else {
            let bytes = answer.bytes;
            self.settle(&answer.attempt, Outcome::Died, || {
                let r = Record::read(&bytes, bytes.len(), None)?;
                let recognized = r
                    .recognized()
                    .map_err(not_in_form)?
                    .ok_or_else(|| damage("recognized answer"))?;
                Ok(Recognized {
                    outcome: Recognition::Died,
                    ..recognized
                }
                .encode(fp, "", &[])?)
            })?
        };
        Ok(a.map(|a| a.reason().into()))
    }
    fn drain(
        &mut self,
        answers: &mut Answers<Pending>,
    ) -> std::result::Result<Option<String>, StageError<L::Error>> {
        match answers.drain(&mut self.session.runner)? {
            Some((answer, Some(stands))) => self.settle_answer(answer, stands),
            // The page waits as before, and so does all that is left: no second program starts
            // beside one that may still be there.
            Some((_, None)) => Ok(Some("the reader did not end".into())),
            None => Ok(None),
        }
    }
    /// Write the place's coverage, `unavailable` naming why a waiting page waits.
    fn cover(&mut self, unavailable: &str) -> std::result::Result<Coverage, StageError<L::Error>> {
        // Without options, the request last asked for explicitly is counted, with its cause.
        let (request, unavailable) = match &self.counting {
            Some(p) if !p.cause.is_empty() => (&p.request, p.cause.as_str()),
            Some(p) => (&p.request, unavailable),
            None => (&self.request, unavailable),
        };
        let coverage = {
            let (copy, ledger) = (&self.session.attempts, &*self.ledger);
            // A run counts a page's try only at its end, and says so of that page alone before.
            let late = &self.session.out_of_time;
            let mut tries = |key: &[u8]| {
                counted(copy, ledger, key).map(|mut tries: Attempts| {
                    if tries.timeouts == 0 && late.contains(key) {
                        tries.timeouts = 1;
                    }
                    tries
                })
            };
            let mut coverage = decide::coverage(
                self.served,
                &self.fp,
                &self.pages,
                &self.catalog,
                request,
                &self.bounds,
                unavailable,
                &mut tries,
            )?;
            // The default reading's other pages wait as without it, counted under its request
            // as a later run without options counts them.
            if !self.rest.is_empty() {
                let rest = decide::coverage(
                    self.served,
                    &self.fp,
                    &self.rest,
                    &self.catalog,
                    request,
                    &self.bounds,
                    NOT_SUPPLIED,
                    &mut |key| counted(copy, ledger, key),
                )?;
                coverage.recognized += rest.recognized;
                coverage.waiting += rest.waiting;
                coverage.failed += rest.failed;
                for (map, more) in [
                    (&mut coverage.reasons, rest.reasons),
                    (&mut coverage.requested, rest.requested),
                ] {
                    for (k, n) in more {
                        *map.entry(k).or_default() += n;
                    }
                }
            }
            coverage
        };
        self.ledger.cover(&coverage).map_err(StageError::Ledger)?;
        // An explicit run's request is the content's preference: written when it changes.
        if self.options.explicit() {
            // Its cause only while a page waits or failed: a settled run writes nothing new.
            let cause = if (coverage.waiting > 0 || coverage.failed > 0) && unavailable != WAITING {
                unavailable.to_owned()
            } else {
                String::new()
            };
            let row = decide::Preferred {
                request: self.request.clone(),
                cause,
            }
            .encode();
            let key = preferred_key(&self.fp);
            if counted_row(&self.session.attempts, &*self.ledger, &key)?.as_deref()
                != Some(row.as_slice())
            {
                self.session.attempts.insert(key.clone(), row.clone());
                self.ledger.count(&key, &row).map_err(StageError::Ledger)?;
            }
        }
        Ok(coverage)
    }
    fn serve(
        &mut self,
        key: &[u8],
        bytes: &[u8],
        coverage: &Coverage,
    ) -> std::result::Result<(), StageError<L::Error>> {
        let coverage = decide::served_coverage(coverage, bytes)?;
        self.ledger
            .serve(key, bytes, &coverage)
            .map_err(StageError::Ledger)?;
        // The content's winning route: kept with the composition it serves, written only when
        // it changes, so a settled run writes nothing.
        let r = Record::read(bytes, bytes.len(), None)?;
        if let Some(c) = r.composition().map_err(not_in_form)? {
            let key = winner_key(&self.fp);
            let model = c.maker.model.into_bytes();
            if self
                .ledger
                .attempts(&key)
                .map_err(StageError::Ledger)?
                .as_deref()
                != Some(model.as_slice())
            {
                self.ledger
                    .count(&key, &model)
                    .map_err(StageError::Ledger)?;
            }
        }
        Ok(())
    }
    /// Compose and serve when every page is decided.
    fn compose_and_serve(
        &mut self,
        reader: &Record<'_>,
        reader_key: &[u8],
        coverage: &Coverage,
    ) -> std::result::Result<(), StageError<L::Error>> {
        let late = self.late_pages()?;
        let sources = decide::sources(
            &self.catalog,
            reader_key,
            &self.pages,
            &self.request,
            &self.bounds,
            &late,
        );
        let Some(sources) = sources else {
            return Ok(());
        };
        let maker = Composed::new(
            std::str::from_utf8(reader.maker).map_err(|_| damage("reader maker"))?,
            &self.request.drawing,
            &self.request.model,
        );
        let bytes = {
            let (ledger, catalog) = (&*self.ledger, &self.catalog);
            decide::compose(
                catalog,
                reader,
                &maker,
                &sources,
                self.options.bounds.chars as u64,
                &mut |pixels, m| match recognition(catalog, pixels, m) {
                    Some((key, _)) => stored(ledger, key, "scan record missing").map(Some),
                    None => Ok(None),
                },
            )?
        };
        // A composition the store cannot hold: the reader's own text keeps serving.
        if bytes.len() >= self.options.max_item_bytes && !plant("large-composition-ends-run") {
            return Ok(());
        }
        let entry = self.keep(bytes.clone())?;
        self.serve(&entry.key, &bytes, coverage)
    }
    /// An earlier program gave a page up here because its computer was slow: three time-outs, each
    /// after a minute by the clock, were kept like a death of the reader.
    fn given_up_by_time(
        &self,
        model: &str,
        reader_maker: &str,
        before: &Coverage,
    ) -> std::result::Result<bool, StageError<L::Error>> {
        // Once only: such an edition is what this made.
        let made = decide::same_reader_before(model).is_some() || model.contains("-photo");
        if made
            || plant("given-up-pages-stay-given-up")
            || decide::predecessor(model).is_some() && plant("given-up-in-a-second-reading")
        {
            return Ok(false);
        }
        let drawing = self.request.drawing.clone();
        let request = decide::with_drawing(drawing, reader_maker, self.options, model.into());
        for r in self.catalog.iter().filter_map(Entry::recognized) {
            if r.outcome == Recognition::Died && r.maker == model {
                let key = attempt_key(&self.fp, b"recognize", &r.pixels, model, &request.reset);
                let tries = self.attempts(&key)?;
                if tries.timeouts >= 3 && tries.deaths < 2 {
                    return Ok(true);
                }
            }
        }
        // Or it could not draw one in that time, which hid the whole file.
        let undrawn = decide::given_up_before(before.reasons.keys())
            && !before.reasons.contains_key(decide::UNDRAWN_NOW);
        for page in self.pages.iter().filter(|_| undrawn) {
            let key = attempt_key(
                &self.fp,
                b"draw",
                page.as_bytes(),
                &request.drawing,
                &request.reset,
            );
            if self.attempts(&key)?.timeouts >= 3 && !plant("undrawn-pages-stay-given-up") {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// Under an edition of the same reader's reading, what that reading read is taken over: only
    /// the pages it gave up are read again.
    fn take_over(&mut self) -> std::result::Result<(), StageError<L::Error>> {
        let Some(earlier) = decide::same_reader_before(&self.request.model) else {
            return Ok(());
        };
        if plant("an-edition-reads-everything-again") {
            return Ok(());
        }
        let known: Vec<_> = self
            .catalog
            .iter()
            .filter(|e| {
                e.recognized().is_some_and(|r| {
                    r.maker == earlier
                        && r.outcome != Recognition::Died
                        && recognition(&self.catalog, &r.pixels, &self.request.model).is_none()
                })
            })
            .map(|e| e.key.clone())
            .collect();
        for key in known {
            let bytes = stored(self.ledger, &key, "scan record missing")?;
            let r = Record::read(&bytes, bytes.len(), Some(&key))?;
            let taken = jsr_record::encode(
                &jsr_record::Key {
                    fingerprint: self.fp,
                    kind: r.kind,
                    form: r.form,
                    given: r.given,
                    maker: self.request.model.as_bytes(),
                    bounds: r.bounds,
                },
                &r.parts,
            )?;
            self.keep(taken)?;
        }
        Ok(())
    }
    /// The file has an earlier complete text by another reading: it keeps serving, also page by
    /// page, until this reading is through (README, "Personal reading").
    fn keeps_earlier(&self) -> bool {
        decide::predecessor(&self.request.model).is_some()
            && (!self.served.is_empty() || plant("hidden-file-waits-for-all-its-pages"))
    }
    /// The pages a personal run could not read in their time. The text is made without them, so the
    /// other pages are found today and not only when the slowest one is through.
    fn late_pages(&self) -> std::result::Result<BTreeSet<String>, StageError<L::Error>> {
        let mut late = BTreeSet::new();
        if !self.options.default
            || !self.options.explicit()
            || self.keeps_earlier()
            || plant("a-late-page-hides-its-file")
        {
            return Ok(late);
        }
        let Request {
            drawing,
            model,
            reset,
        } = &self.request;
        for page in &self.pages {
            let drawn = decide::drawn_choice(&self.catalog, page, drawing, model, &self.bounds);
            let draw = attempt_key(&self.fp, b"draw", page.as_bytes(), drawing, reset);
            let mut keys = vec![draw];
            match drawn.map(|d| drawn_pixels(&d.drawing)) {
                None => {}
                Some(Some(pixels)) if recognition(&self.catalog, pixels, model).is_none() => {
                    keys.push(attempt_key(&self.fp, b"recognize", pixels, model, reset));
                }
                Some(_) => continue,
            }
            for key in keys {
                if self.session.out_of_time.contains(&key) || self.attempts(&key)?.timeouts > 0 {
                    late.insert(page.clone());
                }
            }
        }
        Ok(late)
    }
    /// Whether every page is decided, so the text comes next. No commit may come between: after
    /// a kill the file would count as recognized without its text, and nothing would be due.
    fn text_due(&self, coverage: &Coverage) -> bool {
        #[cfg(feature = "planted")]
        if plant("scan-commits-before-text")
            || std::env::var("JSR_STOP_RUN").as_deref() == Ok("rebuild-scan-page-committed")
        {
            return false;
        }
        coverage.waiting <= self.rest.len() as u64
    }
    /// A portion ends after `PORTION` page decisions, at the commit's byte budget or after
    /// `SAVE_AFTER`, and never between a file's last decision and its text.
    fn flush(&mut self, coverage: &Coverage) -> std::result::Result<(), StageError<L::Error>> {
        let portion = if plant("scan-portion-of-seventeen") {
            PORTION + 1
        } else {
            PORTION
        };
        if self.text_due(coverage) {
            return Ok(());
        }
        self.end_portion(portion)
    }
    fn end_portion(&mut self, portion: usize) -> std::result::Result<(), StageError<L::Error>> {
        if self.session.portion >= portion || self.session.due || self.ledger.full() {
            self.ledger.commit().map_err(StageError::Ledger)?;
            self.session.saved();
        }
        Ok(())
    }
    /// Open the place's file for drawing, checked. True when the file's pages stop here: no
    /// file under the file bound, or a changed or missing file (the place waits).
    fn open_drawing<D: Drawer<L::File>>(
        &mut self,
        drawing_session: &mut Option<D::Pages>,
        drawer: &D,
        kind: &str,
        number: &str,
        draw_attempt: &[u8],
        reason: &mut String,
    ) -> std::result::Result<bool, StageError<L::Error>> {
        let fp = self.fp;
        let tries = self.attempts(draw_attempt)?.timeouts;
        let more = (tries > 0 && !plant("first-page-drawn-in-the-usual-time"))
            .then(|| page_work(self.options, tries));
        let opened = self.ledger.open(|file| {
            let mut pages = drawer.open(file, fp, kind)?;
            if let (Some(pages), Some(hash)) = (&mut pages, self.attachments) {
                pages.expect_attachments(hash)?;
            }
            if let (Some(pages), Some(time)) = (&mut pages, more) {
                pages.allow(time);
            }
            Ok(pages)
        })?;
        let refused = match opened {
            Opened::File(mut opened) => match opened.start()? {
                Ok(()) => {
                    *drawing_session = Some(opened);
                    None
                }
                Err(Refused::Changed) => Some("source fingerprint changed"),
                // Gone since this run asked for it. The page waits for the next.
                Err(Refused::NoReader(_)) => {
                    *reason = photo::NO_READER.into();
                    return Ok(true);
                }
                Err(refused) => {
                    let timeout = refused == Refused::Timeout;
                    self.drawing_failed(number, draw_attempt, timeout)?;
                    *reason = format!("drawing {refused:?}");
                    None
                }
            },
            Opened::Unavailable => Some("source unavailable or replaced by a link"),
            Opened::ChangedBefore => Some("source changed before drawing"),
            Opened::ChangedDuring => Some("source changed during drawing opening"),
            Opened::OverFileBound => {
                *reason = "source unavailable under file bound".into();
                return Ok(true);
            }
        };
        if let Some(refused) = refused {
            *reason = refused.into();
            self.ledger.wait().map_err(StageError::Ledger)?;
            self.waiting = true;
            return Ok(true);
        }
        Ok(false)
    }
    /// Draw one page and settle the drawing's outcome; its pixels, when it gave some.
    #[allow(clippy::too_many_arguments)]
    fn draw_page<P: Pages>(
        &mut self,
        active: &mut P,
        number: &str,
        mut draw: Option<Drawn>,
        draw_attempt: &[u8],
        renders: bool,
        reason: &mut String,
    ) -> std::result::Result<Option<Drew>, StageError<L::Error>> {
        let page = match active.start()? {
            Ok(()) => {
                self.page = number
                    .parse()
                    .map_err(|_| damage("page number exceeds drawing interface"))?;
                active.page(self.page)?
            }
            Err(failed) => {
                let timeout = failed == Refused::Timeout;
                self.drawing_failed(number, draw_attempt, timeout)?;
                *reason = format!("drawing {failed:?}");
                return Ok(None);
            }
        };
        match page {
            Page::Pixels(p) => {
                let hash = pixel_hash(&p);
                if let Some(kept) = &draw
                    && drawn_pixels(&kept.drawing) != Some(&hash)
                {
                    if plant("changed-pixels-are-damage") {
                        return Err(damage("drawing maker changed pixels").into());
                    }
                    if kept.bounds == self.bounds {
                        // The kept drawing stays as it is: records are never replaced. The page
                        // cannot be read from these pixels, which is this page's trouble alone.
                        self.drawing_failed(number, draw_attempt, true)?;
                        *reason = "drawing time-out".into();
                        return Ok(None);
                    }
                    // Under other bounds a page can be drawn at another resolution. Keep this
                    // fresh decision separately.
                    draw = None;
                }
                if draw.is_none() {
                    // Only rendered pages carry notes (a fitted dpi).
                    let dpi = if renders {
                        Drawing::dpi_note(&p.notes).map_err(not_in_form)?
                    } else {
                        None
                    };
                    self.settle_sized(
                        number,
                        draw_attempt,
                        Some(Drawing::Full { pixels: hash, dpi }),
                        false,
                        Some((p.width, p.height)),
                    )?;
                }
                return Ok(Some((hash, p)));
            }
            Page::OverPixels => {
                self.settle_drawing(number, draw_attempt, Some(Drawing::OverPixels), false)?;
            }
            Page::Failed(failure)
                if self.attachments.is_some() && failure == crate::LIST_MISMATCH =>
            {
                *reason = failure;
            }
            Page::Failed(failure) => {
                self.settle_drawing(number, draw_attempt, Some(Drawing::Failed(failure)), false)?;
            }
            failed => {
                let timeout = failed == Page::Timeout;
                self.drawing_failed(number, draw_attempt, timeout)?;
                *reason = format!("drawing {failed:?}");
            }
        }
        Ok(None)
    }
    /// Hand one page's pixels to the runner: the earlier answer this exchange confirms or
    /// rejects is settled, this page's answer waits for its confirmation, and a failure of
    /// the runner is settled against these pixels.
    #[allow(clippy::too_many_arguments)]
    fn exchange_page(
        &mut self,
        answers: &mut Answers<Pending>,
        prepared: Option<PageResult>,
        hash: [u8; 32],
        pixels: &Pixels,
        reason: &mut String,
        maker: &str,
    ) -> std::result::Result<(), StageError<L::Error>> {
        let attempt = attempt_key(&self.fp, b"recognize", &hash, maker, &self.request.reset);
        let tries = self.attempts(&attempt)?;
        if tries.spent() || !self.session.attempted.insert(attempt.clone()) {
            return Ok(());
        }
        let work = page_work(self.options, tries.timeouts.max(self.session.slow / 2));
        if let Some(runner) = self.session.runner.as_mut() {
            runner.allow(work);
        }
        // A whole PDF shares a session. Bound native allocator growth
        // independently of the commit budget, isolating large pages on
        // both sides. A clean close must still confirm the last reply.
        let personal = self.options.default;
        let large = personal && pixels.gray.len() as u64 >= self.options.bounds.pixels / 2;
        if large && let Some(failure) = self.drain(answers)? {
            *reason = failure;
        }
        let cut = self.session.cut(page_time(self.options));
        if let Some(runner) = self.session.runner.as_mut() {
            runner.stop_when(Arc::clone(&cut.stop));
        }
        let exchange = answers.exchange(&mut self.session.runner, prepared, pixels)?;
        answers.in_process += 1;
        if let Some((answer, stands)) = exchange.earlier
            && let Some(failure) = self.settle_answer(answer, stands)?
        {
            *reason = failure;
        }
        let failure = match exchange.result {
            None => None,
            Some(PageResult::Lines(lines)) => {
                match recognized_bytes(self.fp, &hash, maker, &lines) {
                    Ok(bytes)
                        if bytes.len() <= self.options.max_item_bytes
                            && bytes.len() as u64 + 8 <= self.options.upkeep_bytes =>
                    {
                        let answer = Pending {
                            pixels: hash,
                            attempt: attempt.clone(),
                            bytes,
                        };
                        if plant("scan-answer-before-exchange-clean") {
                            self.settle_answer(answer, true)?;
                        } else {
                            answers.hold(answer);
                            if personal && (large || answers.in_process >= 4) {
                                if plant("reader-recycles-before-admission") {
                                    answers.pending.take();
                                    self.session.close()?;
                                } else if let Some(failure) = self.drain(answers)? {
                                    *reason = failure;
                                }
                            }
                        }
                        None
                    }
                    Ok(_) | Err(_) => {
                        self.session.close()?;
                        Some(Outcome::Died)
                    }
                }
            }
            Some(PageResult::Unavailable(unavailable)) => {
                self.session.unavailable(&unavailable);
                self.session.unavailable = Some(unavailable.clone());
                *reason = unavailable;
                None
            }
            Some(PageResult::Stopped) if cut.full_try() => Some(Outcome::Timeout),
            Some(PageResult::Stopped) => {
                *reason = STOPPED.into();
                None
            }
            Some(PageResult::Died) => Some(Outcome::Died),
            Some(PageResult::Timeout) => {
                if plant("reader-timeout-stops-run") {
                    self.session.unavailable("page time-out");
                    self.session.unavailable = Some("page time-out".into());
                }
                Some(Outcome::Timeout)
            }
        };
        if let Some(failure) = failure {
            self.settle_runner_failure(&attempt, hash, failure, reason, maker)?;
        }
        Ok(())
    }
    /// Import a matching immutable answer into this file's catalogue so
    /// checking, retirement and replay need no cross-file dependencies.
    fn reuse_attachment(
        &mut self,
        hash: &[u8; 32],
        model: &str,
    ) -> std::result::Result<bool, StageError<L::Error>> {
        let row = attempt_key(hash, b"attachment", &[], model, "");
        let Some(key) = counted_row(&self.session.attempts, &*self.ledger, &row)? else {
            return Ok(false);
        };
        let Some(bytes) = self.ledger.bytes(&key).map_err(StageError::Ledger)? else {
            return Ok(false);
        };
        let r = Record::read(&bytes, bytes.len(), Some(&key))?;
        let Some(known) = r.recognized().map_err(not_in_form)? else {
            return Ok(false);
        };
        if known.pixels != *hash || known.maker != model || known.outcome == Recognition::Died {
            return Ok(false);
        }
        let local = jsr_record::encode(
            &jsr_record::Key {
                fingerprint: self.fp,
                kind: r.kind,
                form: r.form,
                given: r.given,
                maker: r.maker,
                bounds: r.bounds,
            },
            &r.parts,
        )?;
        self.keep(local)?;
        Ok(true)
    }

    /// Read one page's pixels with the request's reader, unless they are read already.
    fn read_pixels(
        &mut self,
        answers: &mut Answers<Pending>,
        prepared: Option<PageResult>,
        hash: [u8; 32],
        pixels: &Pixels,
        dpi: Option<u16>,
        reason: &mut String,
    ) -> std::result::Result<(), StageError<L::Error>> {
        let maker = self.request.model.clone();
        if self.session.stopped() || recognition(&self.catalog, &hash, &maker).is_some() {
            return Ok(());
        }
        if self.attachments.is_some()
            && !plant("attachments-repeat-reading")
            && self.reuse_attachment(&hash, &maker)?
        {
            return Ok(());
        }
        if cheap_maker(&maker) {
            return self.cheap_page(hash, pixels, dpi, &maker, reason);
        }
        self.exchange_page(answers, prepared, hash, pixels, reason, &maker)
    }
    /// One cheap reading of these pixels, settled at once.
    fn cheap_page(
        &mut self,
        hash: [u8; 32],
        pixels: &Pixels,
        dpi: Option<u16>,
        maker: &str,
        reason: &mut String,
    ) -> std::result::Result<(), StageError<L::Error>> {
        let attempt = attempt_key(&self.fp, b"recognize", &hash, maker, &self.request.reset);
        let a = self.attempts(&attempt)?;
        if a.timeouts >= 3 || !self.session.attempted.insert(attempt.clone()) {
            return Ok(());
        }
        let work = page_work(self.options, a.timeouts.max(self.session.slow / 2));
        let times = work.as_millis() / page_time(self.options).as_millis().max(1);
        let cut = self.session.cut(page_time(self.options));
        let Some(cheap) = self.session.cheap.as_mut() else {
            *reason = "no cheap reader".into();
            return Ok(());
        };
        cheap.allow(u32::try_from(times).unwrap_or(u32::MAX));
        cheap.stop_when(Arc::clone(&cut.stop));
        let fp = self.fp;
        let died = |notes: &str| {
            Recognized {
                pixels: hash,
                maker: maker.into(),
                outcome: Recognition::Died,
            }
            .encode_cheap(fp, "", &[], Some(notes))
        };
        let slice = self.session.slice.as_ref();
        let stopped = || slice.is_some_and(|slice| (slice.interrupted)());
        let ahead = self.session.ahead.as_ref();
        let early = ahead.map_or(Early::Nothing, |a| {
            a.take(&fp, self.page, &hash, dpi, &stopped)
        });
        let (width, height, gray) = (pixels.width, pixels.height, &pixels.gray);
        let ours = matches!(early, Early::Nothing);
        let mut reading = match early {
            Early::Read(reading) => reading,
            // Not tried, so not counted: the page waits for the next run.
            Early::Stopped => return Ok(()),
            Early::Nothing if ahead.is_some_and(Ahead::sharing) => {
                cheap.read_shared(width, height, gray, dpi, &stopped)
            }
            // A page a helper failed on had more than the usual time already.
            _ => cheap.read(width, height, gray, dpi),
        };
        // Also a text that a stop cut short between two looks at the page is none.
        if ours && (cut.stop)() && !plant("a-stopped-page-is-a-try") {
            if !cut.full_try() {
                *reason = STOPPED.into();
                return Ok(());
            }
            reading = Reading::Timeout;
        }
        let outcome = match reading {
            Reading::Read(lines) => match recognized_bytes(fp, &hash, maker, &lines) {
                Ok(bytes)
                    if bytes.len() <= self.options.max_item_bytes
                        && bytes.len() as u64 + 8 <= self.options.upkeep_bytes =>
                {
                    Outcome::Kept(bytes)
                }
                _ => Outcome::Died,
            },
            Reading::Died => Outcome::Died,
            Reading::Timeout => Outcome::Timeout,
            Reading::Unavailable(u) => {
                self.session.unavailable(&u);
                *reason = format!("cheap reader unavailable: {u}");
                self.session.cheap_unavailable = Some(u);
                return Ok(());
            }
        };
        let (counts, kept) = self.settle(&attempt, outcome, || Ok(died("died twice")?))?;
        if let Some(a) = counts {
            *reason = format!("cheap {}", a.reason());
            // The third time-out is lasting: kept as the reading's death, with its cause. A
            // personal text names such a page by itself (`late_pages`).
            let named = self.options.default && self.options.explicit() && !self.keeps_earlier();
            if a.timeouts >= 3 && kept.is_none() && !named {
                self.keep(died("time-out limit: three time-outs")?)?;
            }
        }
        Ok(())
    }
    /// Settle a runner's death or time-out against these pixels: counted, and `died` kept at
    /// the second death.
    fn settle_runner_failure(
        &mut self,
        attempt: &[u8],
        hash: [u8; 32],
        failure: Outcome,
        reason: &mut String,
        maker: &str,
    ) -> std::result::Result<(), StageError<L::Error>> {
        let died = Recognized {
            pixels: hash,
            maker: maker.into(),
            outcome: Recognition::Died,
        }
        .encode(self.fp, "", &[])?;
        let (a, _) = self.settle(attempt, failure, || Ok(died))?;
        // A slice counts it only at its end, and until then `cover` says it of this page alone:
        // the others were not tried, and are not to wait behind every other file for it.
        if let Some(a) = a {
            *reason = a.reason().into();
        } else if plant("one-late-page-holds-back-its-file") {
            *reason = "recognition time-out".into();
        }
        Ok(())
    }
    fn draw_and_recognize<D: Drawer<L::File>>(
        &mut self,
        reader: &Record<'_>,
        reader_key: &[u8],
        drawer: &D,
        kind: &str,
    ) -> std::result::Result<(), StageError<L::Error>> {
        // One container can mix photos and fitted PDF pages. Only the
        // latter carry rendering resolution and depend on raised bounds.
        let mut sources = self
            .attachments
            .map(|_| text(reader, "field-attachments"))
            .transpose()?
            .unwrap_or_default()
            .lines();
        let mut drawing_session: Option<D::Pages> = None;
        let mut answers: Answers<Pending> = Answers::new();
        let mut reason = String::from(WAITING);
        let pages = self.pages.clone();
        for number in &pages {
            let renders = kind == "pdf"
                || sources
                    .next()
                    .is_some_and(|row| row.split(' ').nth(1) == Some("pdf"));
            if self.session.stopped() {
                break;
            }
            let plan = {
                let (copy, ledger) = (&self.session.attempts, &*self.ledger);
                decide::plan(
                    &self.catalog,
                    &self.fp,
                    number,
                    &self.request,
                    &self.bounds,
                    &self.session.attempted,
                    self.session.late || plant("late-pages-come-first"),
                    &mut |key| counted(copy, ledger, key),
                )?
            };
            let Plan::Draw(draw) = plan else {
                continue;
            };
            let draw_attempt = attempt_key(
                &self.fp,
                b"draw",
                number.as_bytes(),
                &self.request.drawing,
                &self.request.reset,
            );
            if self.options.default && self.session.portion > 0 && plant("reader-changes-mid-run") {
                self.request.model = scan_model::maker();
            }
            let cheap = cheap_maker(&self.request.model);
            let prepared = self.session.prepare_for(cheap)?;
            if let Some(PageResult::Unavailable(unavailable)) = prepared {
                self.session.unavailable(&unavailable);
                if cheap {
                    reason = format!("cheap reader unavailable: {unavailable}");
                } else {
                    self.session.unavailable = Some(unavailable.clone());
                    reason = unavailable;
                }
                break;
            }
            if self.session.stopped() {
                break;
            }
            // Settled without opening the file. A run on a system that reads such photos asks
            // under another maker (`photo::drawing`).
            if photo::unread(&self.request.drawing) {
                let failed = Drawing::Failed(photo::NO_READER.into());
                self.settle_drawing(number, &draw_attempt, Some(failed), false)?;
                continue;
            }
            // Setup deaths/timeouts cannot be attributed to pixels that have not been
            // drawn. Still draw through the checked second opening; count against those
            // pixels below, without starting the failed runner again this page.
            if drawing_session.is_none()
                && self.open_drawing(
                    &mut drawing_session,
                    drawer,
                    kind,
                    number,
                    &draw_attempt,
                    &mut reason,
                )?
            {
                break;
            }
            let pixels = match drawing_session.as_mut() {
                Some(active) => {
                    let tries = self.attempts(&draw_attempt)?.timeouts;
                    if tries > 0 {
                        active.allow(page_work(self.options, tries));
                    }
                    self.draw_page(active, number, draw, &draw_attempt, renders, &mut reason)?
                }
                None => None,
            };
            if self.attachments.is_some() && reason == crate::LIST_MISMATCH {
                // Refusal applies to the whole ordered list. No page from it
                // can be drawn. Do not spend one helper death per ordinal.
                let retry = format!("{kind}-scan-retries=1");
                if !reader
                    .bounds
                    .split(|&b| b == b';')
                    .any(|b| b == retry.as_bytes())
                    && !plant("attachments-reuse-refused")
                {
                    let maker =
                        std::str::from_utf8(reader.maker).map_err(|_| damage("reader maker"))?;
                    self.ledger
                        .count(&relist_key(&self.fp, maker), b"1")
                        .map_err(StageError::Ledger)?;
                    self.ledger.wait().map_err(StageError::Ledger)?;
                    self.waiting = true;
                } else {
                    for page in &pages {
                        self.keep(self.drawn(page, Drawing::Failed(reason.clone()), None)?)?;
                    }
                }
                break;
            }
            // Repeated pixels need the same answer, not another exchange. Drain it
            // before consulting the catalog so the kept decision can serve this page.
            if pixels.as_ref().is_some_and(|(hash, _)| {
                answers
                    .pending()
                    .is_some_and(|answer| answer.pixels == *hash)
            }) && !plant("scan-reuse-not-drained")
                && let Some(failure) = self.drain(&mut answers)?
            {
                reason = failure;
            }
            // Pixels recognised in an earlier run (a page drawn again) go to no runner.
            if let Some((hash, pixels)) = pixels {
                // Said while the pixels are here: the second look needn't draw a scan again.
                if self.options.second
                    && kind == "picture"
                    && pages.len() == 1
                    && !photo_pages::camera(&pixels)
                {
                    let key = photo_pages::photo_key(&self.fp);
                    self.ledger
                        .count(&key, photo_pages::PLAIN)
                        .map_err(StageError::Ledger)?;
                }
                if plant("scan-recognised-pixels-sent-again") {
                    let model = self.request.model.clone();
                    self.exchange_page(&mut answers, prepared, hash, &pixels, &mut reason, &model)?;
                } else {
                    let dpi = ahead::dpi(if renders { "pdf" } else { kind }, &pixels);
                    self.read_pixels(&mut answers, prepared, hash, &pixels, dpi, &mut reason)?;
                }
            }
            // No provisional answer crosses a portion commit. The next portion
            // starts a fresh runner; all exchanges within it share the loaded model.
            // Whether it is time is asked here alone: once it is, the answers are drained too.
            self.session.time_to_save();
            if (pages.last() == Some(number)
                || self.session.due
                || self.session.portion + 1 >= PORTION && !plant("scan-portion-not-drained")
                || self.ledger.full())
                && let Some(failure) = self.drain(&mut answers)?
            {
                reason = failure;
            }
            let coverage = self.cover(&reason)?;
            // Count a physical decision, including an attempt-only page. Each portion is
            // published before any call for the seventeenth page.
            self.session.portion += 1;
            self.flush(&coverage)?;
        }
        drop(drawing_session);
        // The last exchange can precede an over-pixel, failed, retained or missing
        // physical tail. It still must be drained before its answer is admitted.
        if let Some(failure) = self.drain(&mut answers)? {
            reason = failure;
        }
        let coverage = self.cover(&reason)?;
        if self.waiting {
            return Ok(());
        }
        if self.attachments.is_some()
            && reason == crate::LIST_MISMATCH
            && !plant("attachments-drop-old-text")
        {
            self.ledger.refused(&coverage).map_err(StageError::Ledger)?;
        } else {
            self.compose_and_serve(reader, reader_key, &coverage)?;
        }
        self.session.time_to_save();
        self.end_portion(PORTION)
    }
}

/// One replacement list for this content and reader, shared across paths.
pub fn relist_key(fp: &[u8], reader: &str) -> Vec<u8> {
    attempt_key(fp, b"relist", b"", reader, "")
}

/// The row holding the model of the composition that last served this content.
pub fn winner_key(fp: &[u8]) -> Vec<u8> {
    attempt_key(fp, b"winner", b"", "", "")
}
/// The row holding the request last asked for explicitly for this content, and its cause.
pub fn preferred_key(fp: &[u8]) -> Vec<u8> {
    attempt_key(fp, b"preferred", b"", "", "")
}
/// A stage row as this run's uncommitted copy or the last commit holds it.
fn counted_row<L: Ledger>(
    copy: &BTreeMap<Vec<u8>, Vec<u8>>,
    ledger: &L,
    key: &[u8],
) -> std::result::Result<Option<Vec<u8>>, StageError<L::Error>> {
    match copy.get(key) {
        Some(b) => Ok(Some(b.clone())),
        None => ledger.attempts(key).map_err(StageError::Ledger),
    }
}
/// The model of a served composition; None for a reader's own text or a missing record.
pub fn served_model<L: Records>(
    records: &L,
    key: &[u8],
) -> std::result::Result<Option<String>, StageError<L::Error>> {
    let Some(bytes) = records.bytes(key).map_err(StageError::Ledger)? else {
        return Ok(None);
    };
    let record = Record::read(&bytes, bytes.len(), Some(key))?;
    Ok(Composed::parse(record.maker)
        .filter(|_| record.known())
        .map(|maker| maker.model))
}

/// `check` of a composition: composed again from what its `sources` name, under its own
/// bounds, it has the same bytes; and every page line has a `drawn` record of that outcome
/// (an `over pixels`, `died` or `failed` line names no record that composing reads). False when
/// it is not judged: another composing version, an earlier program's two readers, or a text
/// that retained a page from those.
pub fn check<L: Records>(
    records: &L,
    record: &Record<'_>,
) -> std::result::Result<bool, StageError<L::Error>> {
    let Some(composition) = record.composition().map_err(not_in_form)? else {
        return Ok(record.kind != "composed");
    };
    if plant("scan-links-unchecked") {
        return Ok(true);
    }
    let catalog = catalog(records, record.fingerprint)?;
    let maker = &composition.maker;
    for (page, source) in &composition.sources.pages {
        // It names no record: the page was not read when this text was made.
        if matches!(source, PageSource::Failed(reason) if reason == decide::NOT_IN_TIME) {
            continue;
        }
        if !catalog
            .iter()
            .filter_map(Entry::drawn)
            .any(|d| d.page == *page && d.maker == maker.drawing && source.drawn(&d.drawing))
        {
            return Err(damage(format!(
                "composition page {page} has no drawn record of that outcome"
            ))
            .into());
        }
    }
    let reader_key = catalog
        .iter()
        .find(|e| {
            matches!(e.item, Item::Text)
                && <[u8; 32]>::from(Sha256::digest(&e.key)) == composition.sources.reader
        })
        .ok_or_else(|| damage("composition reader record missing"))?
        .key
        .clone();
    let bytes = stored(records, &reader_key, "composition reader record missing")?;
    let reader = Record::read(&bytes, bytes.len(), Some(&reader_key))?;
    if reader.maker != maker.reader.as_bytes() {
        return Err(damage("composition reader maker differs").into());
    }
    let again = decide::compose(
        &catalog,
        &reader,
        maker,
        &composition.sources,
        composition.chars,
        &mut |pixels, m| match recognition(&catalog, pixels, m) {
            Some((key, _)) => stored(records, key, "composition recognition missing").map(Some),
            None => Ok(None),
        },
    )?;
    if again != record.bytes {
        let retained = text(record, "notes")?.contains(decide::RETAINED);
        if retained && catalog.iter().any(|e| matches!(e.item, Item::TwoReaders)) {
            return Ok(false);
        }
        return Err(
            damage("composition differs from the one composed again from its sources").into(),
        );
    }
    Ok(true)
}
