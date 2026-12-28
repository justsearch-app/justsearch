//! What the engine lends the recognition stage (`jsr_scans`): one content's records, also of
//! a read-only index, and the writing operations of a run for one
//! place. The engine keeps the walk over the places, the relabelling pass and the last commit.
use super::nearest::{PhotoOrder, photo_only_the_system_reads};
use super::*;
use crate::{model::Recognition, scan_error};
use jsr_record::Record;
use jsr_scans::{
    Coverage, Drawer, Ledger, NOT_SUPPLIED, Opened, Pages, Recognizer, Records, Session,
    StageError, WAITING,
};

/// So often a commit falls between the looks at photos.
const LOOKS_SAVED: Duration = Duration::from_secs(10);
/// With less time than this for the scans nothing is read ahead.
const AHEAD_TURN: Duration = Duration::from_secs(10);

/// The stage's failures keep their kinds; the engine's own pass through unchanged.
fn stage_error(error: StageError<Error>) -> Error {
    match error {
        StageError::Own(e) => scan_error(e),
        StageError::Ledger(e) => e,
    }
}
/// Where a run looks for the pages that come next: along the places of its folder, or along
/// the queue it made.
enum Scout<'a> {
    Rows(Option<(u64, super::Page)>),
    Queue(std::slice::Iter<'a, Waiting>),
}
/// A place of the queue: its folder's position, its key, and for a camera's photo whether it
/// lies outside the folder chosen for this turn.
type Waiting = (usize, Vec<u8>, Option<bool>);
/// A read-only index.
struct Stored<'a>(&'a Reader);
impl Records for Stored<'_> {
    type Error = Error;
    fn keys(&self, fingerprint: &[u8]) -> Result<Vec<Vec<u8>>> {
        self.0.record_keys(fingerprint)
    }
    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.0.record(key)
    }
}
/// The model of the composition a place serves; None for a reader's own text.
pub(crate) fn served_model(reader: &Reader, key: &[u8]) -> Result<Option<String>> {
    jsr_scans::served_model(&Stored(reader), key).map_err(stage_error)
}
pub(crate) fn composition_outcome(reader: &Reader, key: &[u8]) -> Result<Option<String>> {
    let Some(bytes) = reader.record(key)? else {
        return Ok(None);
    };
    let record = Record::read(&bytes, bytes.len(), Some(key))?;
    record.text().map_err(|e| damage(e.to_string()))?;
    if record.kind != "composed" || !record.known() {
        return Ok(None);
    }
    let outcome = record
        .parts
        .iter()
        .find(|p| p.name == "outcome")
        .ok_or_else(|| damage("composition without an outcome"))?;
    Ok(Some(
        std::str::from_utf8(outcome.bytes)
            .map_err(|_| damage("scan record UTF-8"))?
            .to_owned(),
    ))
}
/// A composition equals the one composed again from its sources (`jsr_scans::check`); false
/// when it is not judged.
pub(crate) fn check_composition(reader: &Reader, record: &Record<'_>) -> Result<bool> {
    jsr_scans::check(&Stored(reader), record).map_err(stage_error)
}

fn coverage(r: &Recognition) -> Coverage {
    Coverage {
        recognized: r.recognized,
        waiting: r.waiting,
        failed: r.failed,
        reasons: r.reasons.clone(),
        served: r.served.clone(),
        requested: r.requested.clone(),
    }
}
fn recognition(c: &Coverage) -> Recognition {
    Recognition {
        recognized: c.recognized,
        waiting: c.waiting,
        failed: c.failed,
        reasons: c.reasons.clone(),
        served: c.served.clone(),
        requested: c.requested.clone(),
    }
}

pub(super) fn needs_recomposition(p: &Place) -> bool {
    !p.reader_record.is_empty()
        && p.served
            .as_ref()
            .is_some_and(|s| jsr_record::needs_recomposition(&s.record))
}

/// Pages an earlier program gave up, perhaps only because the computer was slow: looked at once.
fn given_up_before(p: &Place, options: &jsr_scans::Options) -> bool {
    options.default
        && p.recognition.failed != 0
        && jsr_scans::given_up_before(p.recognition.reasons.keys())
        && p.seen
        && p.outcome != "waiting"
        && !failed_read(&p.outcome)
}

/// All that still waits here once ran out of time. It may take many times as long as other pages,
/// so it comes after everything that was never tried.
fn out_of_time(p: &Place) -> bool {
    let r = &p.recognition;
    let late = r
        .reasons
        .iter()
        .filter(|(why, _)| why.ends_with("time-out"));
    r.waiting != 0 && late.map(|(_, n)| n).sum::<u64>() >= r.waiting
}

fn waiting_pages(p: &Place, options: &jsr_scans::Options) -> bool {
    let stale = options.default
        && options.explicit()
        && p.recognition.served.keys().any(|m| {
            !options
                .route
                .serves(m, options.cheap.as_ref().map(|s| s.language.as_str()))
        });
    (p.recognition.waiting != 0 || stale || needs_recomposition(p))
        && p.seen
        && p.outcome != "waiting"
        && !failed_read(&p.outcome)
}

/// Pages are recognized that the served text lacks. Earlier versions could commit between a
/// file's last page and its text, and a kill right after it left the file like this.
fn unserved_pages(p: &Place) -> bool {
    p.recognition.recognized > p.recognition.served.values().sum::<u64>()
        && p.recognition.waiting == 0
        // With a page given up there may be no text to make.
        && p.recognition.failed == 0
        && p.seen
        && p.outcome != "waiting"
        && !failed_read(&p.outcome)
        && !plant("scan-text-lost-at-a-kill")
}

pub(super) fn scan_due(p: &Place, options: &jsr_scans::Options) -> bool {
    waiting_pages(p, options)
        || options.explicit()
            && (unserved_pages(p)
                || readable_photo(p, jsr_scans::photo::available)
                || given_up_before(p, options))
}

/// A HEIC photo settled on a system without a program for it, once there is one. Asking the
/// system is left to such a place, and is answered once for the run.
fn readable_photo(p: &Place, reader: impl Fn() -> bool) -> bool {
    p.recognition.failed != 0
        && jsr_scans::photo::unsupported(p.recognition.reasons.keys())
        && p.seen
        && p.outcome != "waiting"
        && !failed_read(&p.outcome)
        && reader()
        && !plant("photo-stays-unread")
}

pub(super) fn languages(maker: &str) -> Option<&str> {
    maker.split(';').find_map(|p| p.strip_prefix("language="))
}

/// A run's writing, at one place.
struct PlaceLedger<'a> {
    engine: &'a mut Engine,
    folder: &'a Folder,
    key: &'a [u8],
    place: Place,
    source: &'a dyn Source,
    out: &'a mut dyn Write,
}
impl Records for PlaceLedger<'_> {
    type Error = Error;
    fn keys(&self, fingerprint: &[u8]) -> Result<Vec<Vec<u8>>> {
        let mut keys = self.engine.writer.reader().record_keys(fingerprint)?;
        let staged: Vec<_> = self
            .engine
            .scan_records
            .keys()
            .filter(|key| key.starts_with(fingerprint) && !keys.contains(key))
            .cloned()
            .collect();
        keys.extend(staged);
        Ok(keys)
    }
    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        match self.engine.scan_records.get(key) {
            Some(b) => Ok(Some(b.clone())),
            None => self.engine.writer.reader().record(key),
        }
    }
}
impl Ledger for PlaceLedger<'_> {
    type File = File;
    fn keep(&mut self, key: &[u8], bytes: Vec<u8>) -> Result<()> {
        self.engine.keep_scan_record(key, bytes)
    }
    fn attempts(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.engine.writer.reader().get(key)
    }
    fn count(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        self.engine.writer.put(key, value)?;
        self.engine.dirty = true;
        Ok(())
    }
    fn cover(&mut self, coverage: &Coverage) -> Result<()> {
        let old = self.place.clone();
        self.place.recognition = recognition(coverage);
        self.engine.put_recheck(self.key, &old, &self.place)
    }
    fn refused(&mut self, coverage: &Coverage) -> Result<()> {
        let old = self.place.clone();
        self.place.recognition = recognition(coverage);
        self.place.outcome = FAILED_REFRESH.into();
        self.engine.put_recheck(self.key, &old, &self.place)
    }
    fn serve(&mut self, record: &[u8], bytes: &[u8], coverage: &Coverage) -> Result<()> {
        let old = self.place.clone();
        let p = &mut self.place;
        p.recognition = recognition(coverage);
        let r = Record::read(bytes, bytes.len(), Some(record))?;
        if old.served.as_ref().is_some_and(|s| s.record == record) {
            p.outcome = if plant("scan-served-outcome-stale") {
                old.outcome.clone()
            } else {
                let outcome = r.parts.iter().find(|p| p.name == "outcome");
                let outcome = std::str::from_utf8(outcome.map_or(&[][..], |p| p.bytes))
                    .map_err(|_| damage("scan record UTF-8"))?;
                let lengths = old.served.as_ref().map_or([0; 2], |s| s.lengths);
                crate::run::indexed_outcome(outcome, lengths)
            };
            return self.engine.put_recheck(self.key, &old, p);
        }
        let answer = Answer {
            parts: r
                .parts
                .iter()
                .map(|part| (part.name.into(), part.bytes.to_vec()))
                .collect(),
        };
        let path = model::path_bytes(self.key)?;
        let path = String::from_utf8_lossy(&path);
        let fields = [name_words(&path), answer.text()?];
        let map = answer.string(crate::messages::PART)?;
        let e = &mut *self.engine;
        // The words take room in the commit, also when the record itself was there before.
        if !plant("copied-scan-text-uncounted") {
            e.staged_bytes += fields[1].len();
        }
        let lengths = e
            .docs
            .push(
                model::identity(self.key)?,
                crate::run::field_words(),
                |field, emit| crate::run::body_words(field, fields[field], map, emit),
            )
            .map_err(word_error)?;
        if old.served.is_some() {
            e.marks.retire(&model::identity(self.key)?);
        }
        p.outcome = crate::run::indexed_outcome(answer.outcome()?, lengths);
        decide::whole_version(p, r.fingerprint.to_vec(), record.to_vec(), lengths)?;
        e.put(self.key, Some(&old), Some(p), None, None)
    }
    fn wait(&mut self) -> Result<()> {
        let old = self.place.clone();
        self.place.again = true;
        self.place.outcome = "waiting".into();
        self.engine.put_recheck(self.key, &old, &self.place)
    }
    fn open<D>(
        &mut self,
        read: impl FnOnce(File) -> jsr_scans::Result<Option<D>>,
    ) -> std::result::Result<Opened<D>, StageError<Error>> {
        let ledger = |e: std::io::Error| StageError::Ledger(Error::from(e));
        let path = model::path_bytes(self.key).map_err(StageError::Ledger)?;
        let file = match self.source.open(self.folder, &path) {
            Ok(Input::File(file)) => file,
            _ => return Ok(Opened::Unavailable),
        };
        let committed = (self.place.size, self.place.mtime);
        let before = file.metadata().map_err(ledger)?;
        if (before.len(), ns(before.modified().map_err(ledger)?)) != committed {
            return Ok(Opened::ChangedBefore);
        }
        let after = file.try_clone().map_err(ledger)?;
        let Some(read) = read(file)? else {
            return Ok(Opened::OverFileBound);
        };
        let stable = after.metadata().map_err(ledger)?;
        if (stable.len(), ns(stable.modified().map_err(ledger)?)) != committed {
            return Ok(Opened::ChangedDuring);
        }
        Ok(Opened::File(read))
    }
    fn full(&self) -> bool {
        self.engine.staged_bytes >= self.engine.options.commit_bytes
    }
    fn commit(&mut self) -> Result<()> {
        self.engine.commit(self.out)
    }
}

impl Engine {
    fn keep_scan_record(&mut self, key: &[u8], bytes: Vec<u8>) -> Result<()> {
        self.writer.add_record(&bytes)?;
        self.retain_record(key, Some(bytes.len() as u64))?;
        self.staged_bytes += bytes.len();
        self.scan_records.insert(key.to_vec(), bytes);
        self.dirty = true;
        Ok(())
    }

    /// `early`: a short turn while files are still read. False when it ended on pages that
    /// failed: too few to call the reader broken, so the pages are charged nothing.
    pub(super) fn recognize_all<D: Drawer<File>, R: Recognizer>(
        &mut self,
        selected: &[Folder],
        source: &dyn Source,
        drawer: &D,
        session: &mut Session<R>,
        early: bool,
        out: &mut dyn Write,
    ) -> Result<bool> {
        let mut options = self.options.scans();
        if self.slice.as_ref().is_some_and(|slice| slice.light) {
            options.default = false;
            options.route = jsr_scans::Route::Heavy;
            options.models = None;
            options.runtime = None;
            options.cheap = None;
        }
        // Pages queued under an earlier run without models are relabelled before the
        // first recognition, so no answer claims models are missing while they are supplied.
        if self.slice.is_none() && jsr_scans::waiting_reason(&options) == WAITING {
            let mut changed = false;
            for folder in selected {
                self.with_pages(folder, |e, key, old| {
                    let mut p = old.clone();
                    if let Some(n) = p.recognition.reasons.remove(NOT_SUPPLIED) {
                        *p.recognition.reasons.entry(WAITING.into()).or_default() += n;
                        e.put_recheck(&key, &old, &p)?;
                        changed = true;
                    }
                    Ok(true)
                })?;
            }
            if changed {
                self.commit(out)?;
            }
        }
        let slice = self.slice.clone();
        let prior = slice
            .as_ref()
            .filter(|slice| {
                slice
                    .facts
                    .borrow()
                    .stopped
                    .contains_key(&WorkStage::Recognition)
            })
            .and_then(|slice| slice.prior_stops.get(&WorkStage::Recognition));
        if let Some(slice) = &slice {
            let control = slice.clone();
            session.limit(move || control.stage_over(), prior.is_some());
            session.stop_when(slice.stop_watch());
            if early {
                session.turn(slice.stage_watch(), slice.stage_watch());
            } else {
                session.turn(slice.stage_watch(), slice.whole_watch());
            }
        }
        // A retry after a stopped stage goes page by page: its first answers decide the run.
        let light = slice.as_ref().is_some_and(|slice| slice.light);
        // With little time the helpers' readings would mostly be lost at its end.
        let time = slice
            .as_ref()
            .is_none_or(|slice| slice.stage_left() >= AHEAD_TURN)
            || plant("ahead-in-a-short-turn");
        if (prior.is_none() || plant("ahead-during-a-retry")) && !light && time && !early {
            let over = slice.as_ref().map(|slice| slice.stage_watch());
            session.look_ahead(self.options.scan_helpers, move || {
                over.as_ref().is_some_and(|over| over())
            });
        }
        // A personal run takes the pages in the order a person looks for them, those of the
        // chosen folder first, not by path.
        let queue = if light || slice.is_none() || prior.is_some() {
            None
        } else {
            Some(self.scan_queue(selected, &options, early)?)
        };
        let mut scout = queue
            .as_deref()
            .map_or(Scout::Rows(None), |queue| Scout::Queue(queue.iter()));
        let ordered = queue.is_some();
        let mut visit =
            |e: &mut Self, folder: &Folder, key: &[u8], p: Place, out: &mut dyn Write| {
                if !session.stopped()
                // Cached scans must not clear a pending read or publish the
                // previous contents with an unverified file's new timestamp.
                && (slice.is_none() && p.outcome != "waiting" && !failed_read(&p.outcome)
                    || scan_due(&p, &options)
                    || plant("run-reads-finished-scan-records"))
                {
                    e.scan_visits += 1;
                    // A turn during the reading is short and counts no try.
                    session.late(!early && (!ordered || out_of_time(&p)));
                    e.look_ahead(&mut scout, selected, folder, key, source, session, &options);
                    // A record's key begins with the fingerprint of its content.
                    let content = p.reader_record.get(..32).map(<[u8]>::to_vec);
                    e.recognize_place(folder, key, p, source, drawer, session, &options, out)?;
                    session.leave(&content.unwrap_or_default());
                    if e.staged_bytes >= e.options.commit_bytes {
                        e.commit(out)?;
                    }
                }
                Ok(!session.stopped())
            };
        // Without a reader the scans of the queue only stay counted.
        let reads = options.explicit() || plant("slice-begins-for-nothing");
        if let Some(prior) = prior.filter(|_| !plant("slice-repeats-failed-probe")) {
            let mut queue = Vec::new();
            for folder in selected {
                self.with_pages(folder, |_, key, p| {
                    if scan_due(&p, &options) {
                        queue.push((folder, key));
                    }
                    Ok(true)
                })?;
            }
            if !queue.is_empty() {
                let offset = prior.probe_offset(queue.len());
                queue.rotate_left(offset);
                if reads {
                    slice.as_ref().map_or(Ok(()), |slice| slice.begins())?;
                }
            }
            for (folder, key) in queue {
                let p = self.load_place(&key)?;
                if !visit(self, folder, &key, p, out)? {
                    break;
                }
            }
        } else if let Some(control) = slice.as_ref().filter(|_| !light) {
            let queue = queue.as_deref().unwrap_or_default();
            if reads && !queue.is_empty() {
                control.begins()?;
            }
            // Helpers that read ahead follow the queue as it is.
            let looks =
                reads && self.options.scan_helpers == 0 && !plant("photos-in-order-of-time-only");
            let mut photos = PhotoOrder::default();
            let mut group = None;
            let mut saved: Option<Instant> = None;
            let mut rest = queue.iter().peekable();
            loop {
                if control.stage_over() {
                    break;
                }
                // One after the other, the photos that stand together in the queue in the
                // order of what they look like. Those of the chosen folder stay before the others.
                if photos.is_empty() && looks {
                    let next = rest.peek().and_then(|(.., photo)| *photo);
                    if next.is_some() && next != group {
                        group = next;
                        photos = PhotoOrder::default();
                    }
                    while let Some(place) = rest.next_if(|(_, key, photo)| {
                        photo.is_some() && *photo == group && !photo_only_the_system_reads(key)
                    }) {
                        photos.wait((place.0, place.1.clone()));
                    }
                }
                let next = match photos.next(|(i, key)| {
                    if control.stage_over() {
                        return Ok(None);
                    }
                    // Thousands of looks take minutes. What was read before them and their
                    // counts outlast a computer switched off meanwhile. No file is half done here.
                    if saved.is_none_or(|at| at.elapsed() >= LOOKS_SAVED) {
                        if !plant("photo-looks-save-nothing") {
                            self.commit(out)?;
                        }
                        saved = Some(Instant::now());
                    }
                    self.signs(&selected[*i], key, source, drawer).map(Some)
                })? {
                    Some(place) => place,
                    None if photos.is_empty() => match rest.next() {
                        Some((i, key, _)) => (*i, key.clone()),
                        None => break,
                    },
                    None => break,
                };
                let (i, key) = next;
                let p = self.load_place(&key)?;
                if !visit(self, &selected[i], &key, p, out)? {
                    break;
                }
            }
        } else {
            for folder in selected {
                self.with_pages(folder, |e, key, p| visit(e, folder, &key, p, out))?;
            }
        }
        session.look_ahead(0, || true);
        session.close().map_err(scan_error)?;
        let mut clean = true;
        if let Some(slice) = slice {
            let mut result = session.take_slice_result();
            if early && !plant("early-turn-charges-pages") {
                clean = result.stopped.is_none() && result.attempts.is_empty();
                result.attempts.clear();
            }
            slice.facts.borrow_mut().failed += result.failed;
            if let Some(reason) = result.stopped {
                slice.stopped_stage(WorkStage::Recognition, reason);
            } else if result.succeeded {
                slice.retried_stage(WorkStage::Recognition);
            }
            for attempt in result.attempts {
                self.writer.put(&attempt.key, &attempt.counts)?;
                self.dirty = true;
                if let Some(bytes) = attempt.record {
                    let key = Record::read(&bytes, bytes.len(), None)?.key.to_vec();
                    self.keep_scan_record(&key, bytes)?;
                }
            }
        }
        self.commit(out)?;
        Ok(clean)
    }
    /// The places whose pages a personal run may recognise now: those of the folder chosen for
    /// this turn first, then as `nearest::turn` orders them.
    fn scan_queue(
        &mut self,
        selected: &[Folder],
        options: &jsr_scans::Options,
        early: bool,
    ) -> Result<Vec<Waiting>> {
        // A long scan is found only when its last page was read: in a short turn it would keep
        // the letters waiting and still not be done. Scans inside mails and archives have their
        // text beside them and come after the scans a person kept as files.
        const SHORT: u64 = 4;
        let chosen = self
            .focus
            .as_ref()
            .zip(self.slice.as_ref())
            .filter(|(focus, slice)| {
                focus.applies(slice) && !plant("slice-ignores-scan-folder-priority")
            })
            .and_then(|(focus, _)| focus.spans(selected, self.writer.reader().max_item_bytes()))
            .map(|(chosen, _)| chosen);
        let mut queue = Vec::new();
        for (i, folder) in selected.iter().enumerate() {
            self.with_pages(folder, |e, key, p| {
                if e.only.as_ref().is_some_and(|only| !only.contains(&key)) {
                    return Ok(true);
                }
                if scan_due(&p, options) || plant("run-reads-finished-scan-records") {
                    let outside = chosen
                        .as_ref()
                        .is_some_and(|span| !(key >= span.start && key < span.end));
                    let turn = if plant("slice-scans-in-path-order") {
                        (0, std::cmp::Reverse(0))
                    } else {
                        nearest::turn(&key, &p.kind, p.mtime)
                    };
                    let long = early
                        && (p.recognition.waiting > SHORT || p.kind != "pdf")
                        && !plant("early-turn-begins-with-long-scans");
                    let late = out_of_time(&p) && !plant("late-files-keep-their-turn");
                    queue.push(((late, outside, long, turn), (i, key)));
                }
                Ok(true)
            })?;
        }
        // Equal ones keep their folder and path order.
        queue.sort_by_key(|(turn, _)| *turn);
        Ok(queue
            .into_iter()
            .map(|((_, outside, _, turn), (i, key))| {
                (i, key, (turn.0 == nearest::PHOTO).then_some(outside))
            })
            .collect())
    }
    /// How much a photo looks like writing (`jsr_scans::signs`), kept by content so that no run
    /// looks twice; None where that is not known. A photo that cannot be drawn is looked at
    /// once: its reading, in the usual order, finds out why.
    fn signs<D: Drawer<File>>(
        &mut self,
        folder: &Folder,
        key: &[u8],
        source: &dyn Source,
        drawer: &D,
    ) -> Result<Option<u32>> {
        const UNKNOWN: u32 = u32::MAX;
        let p = self.load_place(key)?;
        let Some(fingerprint) = p.reader_record.first_chunk::<32>() else {
            return Ok(None);
        };
        let row = jsr_scans::signs::signs_key(fingerprint);
        if let Some(kept) = self.writer.reader().get(&row)? {
            let count = kept
                .try_into()
                .map(u32::from_le_bytes)
                .map_err(|_| damage("a photo's count"))?;
            return Ok((count != UNKNOWN).then_some(count));
        }
        #[cfg(feature = "planted")]
        if std::env::var_os("JSR_TEST_LOOKS_HANG").is_some() {
            std::thread::sleep(Duration::from_secs(60));
        }
        let Ok(Input::File(file)) = source.open(folder, &model::path_bytes(key)?) else {
            return Ok(None);
        };
        let now = file.metadata()?;
        if (now.len(), ns(now.modified()?)) != (p.size, p.mtime) {
            return Ok(None);
        }
        let drawn = drawer
            .open(file, *fingerprint, &p.kind)
            .ok()
            .flatten()
            .and_then(|mut pages| match pages.start() {
                Ok(Ok(())) => pages.page(1).ok(),
                _ => None,
            });
        let count = match drawn {
            Some(jsr_scans::drawing::Page::Pixels(pixels)) => jsr_scans::signs::signs(&pixels),
            _ => UNKNOWN,
        };
        self.writer.put(&row, &count.to_le_bytes())?;
        self.staged_bytes += row.len() + 4;
        self.dirty = true;
        Ok((count != UNKNOWN).then_some(count))
    }
    /// Keep the session's helpers supplied with the pages of the files that come next in this
    /// folder or queue, starting at the place the run is at. Whatever is wrong with a later file ends
    /// this look only (None): the run finds it when it gets there.
    #[allow(clippy::too_many_arguments)]
    fn look_ahead<R: Recognizer>(
        &self,
        scout: &mut Scout<'_>,
        selected: &[Folder],
        folder: &Folder,
        key: &[u8],
        source: &dyn Source,
        session: &mut Session<R>,
        options: &jsr_scans::Options,
    ) -> Option<()> {
        let reader = self.writer.reader();
        while session.wants_ahead(options) {
            let (folder, next) = match scout {
                Scout::Queue(queue) => {
                    let (i, next, _) = queue.next()?;
                    (&selected[*i], next.clone())
                }
                Scout::Rows(rows) => {
                    let rows = match rows {
                        Some((id, rows)) if *id == folder.id => rows,
                        _ => {
                            let end =
                                model::end(&model::pages_key(&model::place_prefix(folder.id)));
                            let start = super::Page::new(model::pages_key(key), end);
                            &mut rows.insert((folder.id, start)).1
                        }
                    };
                    let (row, _) = rows.next(reader).ok()??;
                    (folder, row[1..].to_vec())
                }
            };
            let place = Place::decode(&reader.get(&next).ok()??).ok()?;
            if !waiting_pages(&place, options) {
                continue;
            }
            let path = model::path_bytes(&next).ok()?;
            let open = || match source.open(folder, &path) {
                Ok(Input::File(file)) => Some(file),
                _ => None,
            };
            let tries = |key: &[u8]| reader.get(key).ok().flatten();
            let covered = coverage(&place.recognition);
            let wanted = jsr_scans::Place {
                kind: &place.kind,
                reader: &place.reader_record,
                served: None,
                outcome: &place.outcome,
                coverage: &covered,
            };
            jsr_scans::read_ahead(&Stored(reader), &wanted, tries, session, options, open).ok()?;
        }
        Some(())
    }
    /// The places of a folder that have pages, found through their pages rows: no other place
    /// row is read.
    fn with_pages(
        &mut self,
        folder: &Folder,
        f: impl FnMut(&mut Self, Vec<u8>, Place) -> Result<bool>,
    ) -> Result<()> {
        let prefix = model::pages_key(&model::place_prefix(folder.id));
        let end = model::end(&prefix);
        self.with_page_range(prefix, end, f)
    }
    fn with_page_range(
        &mut self,
        start: Vec<u8>,
        end: Vec<u8>,
        mut f: impl FnMut(&mut Self, Vec<u8>, Place) -> Result<bool>,
    ) -> Result<()> {
        let mut rows = super::Page::new(start, end);
        while let Some((row, _)) = rows.next(self.writer.reader())? {
            if self.slice.as_ref().is_some_and(|slice| slice.stage_over()) {
                break;
            }
            let key = row[1..].to_vec();
            let bytes = self
                .writer
                .reader()
                .get(&key)?
                .ok_or_else(|| damage("a pages row without its place"))?;
            if !f(self, key, Place::decode(&bytes)?)? {
                break;
            }
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    fn recognize_place<D: Drawer<File>, R: Recognizer>(
        &mut self,
        folder: &Folder,
        key: &[u8],
        p: Place,
        source: &dyn Source,
        drawer: &D,
        session: &mut Session<R>,
        options: &jsr_scans::Options,
        out: &mut dyn Write,
    ) -> Result<()> {
        let covered = coverage(&p.recognition);
        let served = p.served.as_ref().map(|s| s.record.clone());
        let (kind, reader, outcome) = (p.kind.clone(), p.reader_record.clone(), p.outcome.clone());
        let place = jsr_scans::Place {
            kind: &kind,
            reader: &reader,
            served: served.as_deref(),
            outcome: &outcome,
            coverage: &covered,
        };
        let mut ledger = PlaceLedger {
            engine: self,
            folder,
            key,
            place: p,
            source,
            out,
        };
        jsr_scans::recognize(&mut ledger, &place, session, drawer, options).map_err(stage_error)
    }
    /// The own reader's look at a picture Tesseract has read (`jsr_scans::second_look`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn look_again<D: Drawer<File>, R: Recognizer>(
        &mut self,
        folder: &Folder,
        key: &[u8],
        p: Place,
        source: &dyn Source,
        drawer: &D,
        session: &mut Session<R>,
        options: &jsr_scans::Options,
        languages: &str,
        out: &mut dyn Write,
    ) -> Result<jsr_scans::Looked> {
        let covered = coverage(&p.recognition);
        let served = p.served.as_ref().map(|s| s.record.clone());
        let (kind, reader, outcome) = (p.kind.clone(), p.reader_record.clone(), p.outcome.clone());
        let place = jsr_scans::Place {
            kind: &kind,
            reader: &reader,
            served: served.as_deref(),
            outcome: &outcome,
            coverage: &covered,
        };
        let mut ledger = PlaceLedger {
            engine: self,
            folder,
            key,
            place: p,
            source,
            out,
        };
        jsr_scans::second_look(&mut ledger, &place, session, drawer, options, languages)
            .map_err(stage_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use jsr_record::{Drawing, Drawn};
    #[cfg(target_os = "linux")]
    use jsr_scans::scan_model;
    use jsr_store::memory::MemoryDisk;

    fn engine() -> Result<Engine> {
        Engine::on_disk(Arc::new(MemoryDisk::new()), Options::default())
    }

    /// The system is asked for a photo it could not read, never for any other place.
    #[test]
    fn a_photo_without_a_reader_is_due_once_there_is_one() {
        let mut place = Place {
            reader_record: Vec::new(),
            recognition: Recognition::default(),
            size: 0,
            mtime: 0,
            kind: "picture".into(),
            outcome: "no-text".into(),
            seen: true,
            again: false,
            tries: 0,
            deaths: 0,
            attempt: String::new(),
            attempted_fingerprint: Vec::new(),
            served: None,
            waiting_since: 0,
        };
        let failed = |why: &str| [(format!("drawing failed {why}"), 1)].into();
        place.recognition.failed = 1;
        place.recognition.reasons = failed(jsr_scans::photo::NO_READER);
        assert!(readable_photo(&place, || true));
        assert!(!readable_photo(&place, || false));
        place.recognition.reasons = failed("the picture is broken");
        assert!(!readable_photo(&place, || panic!("asked in vain")));
    }
    #[cfg(target_os = "linux")]
    fn record_bytes(
        fp: [u8; 32],
        kind: &str,
        maker: &str,
        bounds: &str,
        parts: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let parts: Vec<_> = parts
            .iter()
            .map(|(name, bytes)| jsr_record::Part { name, bytes })
            .collect();
        Ok(jsr_record::encode(
            &jsr_record::Key {
                fingerprint: fp,
                kind,
                form: 1,
                given: b"",
                maker: maker.as_bytes(),
                bounds: bounds.as_bytes(),
            },
            &parts,
        )?)
    }
    /// The one place of a run over one generated file.
    fn one_place(e: &mut Engine) -> Result<(Vec<u8>, Place)> {
        e.run(
            &[PathBuf::from("root")],
            &GeneratedSource {
                files: 1,
                changed: 0,
            },
            &mut std::io::sink(),
        )?;
        let (key, bytes) = e
            .writer
            .reader()
            .range(Some(b"p"), Some(b"q"), 1)?
            .into_iter()
            .next()
            .ok_or_else(|| damage("test place"))?;
        Ok((key.clone(), Place::decode(&bytes)?))
    }
    #[cfg(target_os = "linux")]
    fn add(e: &mut Engine, bytes: Vec<u8>) -> Result<Vec<u8>> {
        let key = Record::read(&bytes, bytes.len(), None)?.key.to_vec();
        e.writer.add_record(&bytes)?;
        e.retain_record(&key, Some(bytes.len() as u64))?;
        e.dirty = true;
        Ok(key)
    }

    #[test]
    fn a_serving_complete_record_clears_a_source_wait() -> Result<()> {
        let mut e = engine()?;
        let (key, mut p) = one_place(&mut e)?;
        let old = p.clone();
        p.outcome = "waiting".into();
        e.put(&key, Some(&old), Some(&p), None, None)?;
        e.commit(&mut std::io::sink())?;
        let record = p
            .served
            .as_ref()
            .ok_or_else(|| damage("test served"))?
            .record
            .clone();
        let bytes = e
            .writer
            .reader()
            .record(&record)?
            .ok_or_else(|| damage("test record"))?;
        let covered = coverage(&p.recognition);
        let folder = Folder {
            id: 0,
            path: b"root".to_vec(),
            seen: true,
            complete: true,
        };
        let source = GeneratedSource {
            files: 1,
            changed: 0,
        };
        let mut sink = std::io::sink();
        PlaceLedger {
            engine: &mut e,
            folder: &folder,
            key: &key,
            place: p,
            source: &source,
            out: &mut sink,
        }
        .serve(&record, &bytes, &covered)?;
        e.commit(&mut std::io::sink())?;
        let bytes = e
            .writer
            .reader()
            .get(&key)?
            .ok_or_else(|| damage("test place missing"))?;
        assert_eq!(Place::decode(&bytes)?.outcome, "full");
        Ok(())
    }

    /// A death and a time-out counted for a page survive a real store commit and the
    /// opening of the index again.
    #[test]
    fn attempt_counts_survive_a_store_commit() -> Result<()> {
        let disk = Arc::new(MemoryDisk::new());
        let mut e = Engine::on_disk(disk.clone(), Options::default())?;
        let (key, p) = one_place(&mut e)?;
        let folder = Folder {
            id: 0,
            path: b"root".to_vec(),
            seen: true,
            complete: true,
        };
        let source = GeneratedSource {
            files: 1,
            changed: 0,
        };
        let mut attempt = vec![b'a'];
        attempt.extend([7; 32]);
        attempt.extend([9; 32]);
        let counts: Vec<u8> = [1u64, 2].iter().flat_map(|n| n.to_le_bytes()).collect();
        let mut sink = std::io::sink();
        let mut ledger = PlaceLedger {
            engine: &mut e,
            folder: &folder,
            key: &key,
            place: p,
            source: &source,
            out: &mut sink,
        };
        assert_eq!(ledger.attempts(&attempt)?, None);
        ledger.count(&attempt, &counts)?;
        ledger.commit()?;
        assert_eq!(ledger.attempts(&attempt)?, Some(counts.clone()));
        drop(e);
        let e = Engine::on_disk(disk, Options::default())?;
        assert_eq!(e.writer.reader().get(&attempt)?, Some(counts));
        Ok(())
    }

    /// Row form 3: a place has a pages row exactly while its reader record key is not
    /// empty; the stage visits those places only (none over files without pages), and
    /// `check` holds rows and places equal in both directions.
    #[test]
    fn pages_rows_follow_places_and_the_stage_visits_only_them() -> Result<()> {
        let disk = Arc::new(MemoryDisk::new());
        let mut e = Engine::on_disk(disk.clone(), Options::default())?;
        let (key, p) = one_place(&mut e)?;
        assert_eq!(e.scan_visits, 0);
        let rows = |e: &Engine| -> Result<usize> {
            Ok(e.writer.reader().range(Some(b"g"), Some(b"h"), 10)?.len())
        };
        assert_eq!(rows(&e)?, 0);
        let check = || -> Result<u64> {
            crate::Index::reader(jsr_store::Reader::open(
                disk.clone(),
                Options::default().store(),
            )?)?
            .check()
        };
        check()?;
        let mut with_pages = p.clone();
        with_pages.reader_record = p
            .served
            .as_ref()
            .map(|s| s.record.clone())
            .unwrap_or_default();
        e.put(&key, Some(&p), Some(&with_pages), None, None)?;
        e.commit(&mut std::io::sink())?;
        assert_eq!(
            e.writer.reader().get(&model::pages_key(&key))?,
            Some(Vec::new())
        );
        check()?;
        // The stage visits the place with pages; its reader record names no page to draw.
        e.run(
            &[PathBuf::from("root")],
            &GeneratedSource {
                files: 1,
                changed: 0,
            },
            &mut std::io::sink(),
        )?;
        assert_eq!(e.scan_visits, 1);
        // A row without its place, and a place without its row, are damage.
        e.writer.delete(&model::pages_key(&key))?;
        e.writer.commit()?;
        assert_eq!(check().map_err(|e| e.kind), Err(Kind::Damaged));
        e.writer.put(&model::pages_key(&key), b"")?;
        let mut ghost = key.clone();
        ghost.push(b'x');
        e.writer.put(&model::pages_key(&ghost), b"")?;
        e.writer.commit()?;
        assert_eq!(check().map_err(|e| e.kind), Err(Kind::Damaged));
        e.writer.delete(&model::pages_key(&ghost))?;
        e.writer.commit()?;
        check()?;
        // Removing the place removes its row.
        let row = Place::decode(&e.writer.reader().get(&key)?.unwrap())?;
        e.remove(&key, &row)?;
        e.commit(&mut std::io::sink())?;
        assert_eq!(rows(&e)?, 0);
        check()?;
        Ok(())
    }

    /// The real drawing helper and runner processes: an answer is kept only once the next
    /// exchange or the closing confirms it; a rejected one is a death of its own pixels.
    #[test]
    #[cfg(target_os = "linux")]
    fn last_recognition_exchange_is_clean_before_keeping_any_answer() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("jsr-scan-exchange-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("00000000"))?;
        let path = dir.join("00000000/00000000.txt");
        std::fs::write(&path, b"scan bytes")?;
        let helper = r#"
import struct,sys
f=sys.stdin.buffer;o=sys.stdout.buffer
n,=struct.unpack('<Q',f.read(8));f.read(n);assert f.read(1)==b'\1'
o.write(b'R');o.flush()
while True:
 b=f.read(8)
 if not b:break
 page,=struct.unpack('<Q',b)
 if page==2 and sys.argv[1]=='tail':o.write(b'\1')
 else:
  note=b'dpi 150' if sys.argv[1]=='fitted' else b''
  o.write(b'\0'+struct.pack('<IIH',8,8,len(note))+note+struct.pack('<Q',64)+bytes([page])*64)
 o.flush()
"#;
        let peer = r#"
import struct,sys
f=sys.stdin.buffer;o=sys.stdout.buffer
mode=sys.argv[1]
def frame(b):o.write(struct.pack('<Q',len(b))+b);o.flush()
def request():
 h=f.read(28)
 if not h:return None
 number,w,h,n=struct.unpack('<QIIQ',h[4:]);f.read(n);return number
frame(b'\0');first=None
while True:
 number=request()
 if number is None:
  if mode=='tail':frame(first)
  break
 text=b'pageoneword' if number==1 else b'pagetwoword'
 answer=b'\2'+struct.pack('<QI',number,1)+struct.pack('<I',len(text))+text+struct.pack('<9f',0,0,1,0,1,1,0,1,1)
 if number==2 and mode=='next':frame(first);break
 frame(answer);first=answer
"#;
        let count = |e: &Engine, fp: &[u8], kind: &str| -> Result<usize> {
            let mut n = 0;
            for key in e.writer.reader().record_keys(fp)? {
                let bytes = e.writer.reader().record(&key)?.unwrap_or_default();
                n += usize::from(Record::read(&bytes, bytes.len(), Some(&key))?.kind == kind);
            }
            Ok(n)
        };
        for mode in ["tail", "next", "clean", "fitted"] {
            let clean = matches!(mode, "clean" | "fitted");
            let mut e = engine()?;
            let (key, mut p) = one_place(&mut e)?;
            let old = p.clone();
            let metadata = std::fs::metadata(&path)?;
            p.size = metadata.len();
            p.mtime = ns(metadata.modified()?);
            p.kind = "pdf".into();
            let fp = jsr_record::checksum(b"scan bytes");
            let reader = record_bytes(
                fp,
                "text",
                "pdf 3",
                &e.options.bounds.key(),
                &BTreeMap::from([
                    ("outcome".into(), b"no-text".to_vec()),
                    ("to-recognize".into(), b"1\n2\n".to_vec()),
                ]),
            )?;
            p.reader_record = add(&mut e, reader)?;
            if mode == "fitted" {
                // A retained fitted drawing can predate this model. Drawing under a
                // lowered ceiling can change its pixels without changing its maker.
                for number in ["1", "2"] {
                    let drawn = Drawn {
                        page: number.into(),
                        maker: "render 2".into(),
                        bounds: jsr_record::Bounds::parse(&format!(
                            "file-bytes={};memory-bytes={};pixels=128",
                            e.options.bounds.file_bytes, e.options.bounds.memory_bytes
                        )),
                        drawing: Drawing::Full {
                            pixels: [4; 32],
                            dpi: Some(200),
                        },
                    };
                    add(&mut e, drawn.encode(fp)?)?;
                }
                e.options.bounds.pixels = 64;
            }
            e.put(&key, Some(&old), Some(&p), None, None)?;
            e.commit(&mut std::io::sink())?;
            e.options.models = Some(dir.clone());
            e.options.runtime = Some(path.clone());
            e.options.helper = vec!["python3".into(), "-c".into(), helper.into(), mode.into()];
            let argv: Vec<std::ffi::OsString> =
                vec!["python3".into(), "-c".into(), peer.into(), mode.into()];
            let mut session = Session::new(Box::new(move || {
                Ok(Ok(jsr_scans::runner::Runner::new(
                    argv.clone(),
                    std::time::Duration::from_secs(120),
                    64,
                )
                .map_err(jsr_scans::Error::Damaged)?))
            }));
            let folder = Folder {
                id: 0,
                path: dir.as_os_str().as_encoded_bytes().to_vec(),
                seen: true,
                complete: true,
            };
            let options = e.options.scans();
            e.recognize_place(
                &folder,
                &key,
                p,
                &FolderSource,
                &jsr_scans::Helper(&options),
                &mut session,
                &options,
                &mut std::io::sink(),
            )?;
            e.commit(&mut std::io::sink())?;
            if mode == "fitted" {
                assert_eq!(count(&e, &fp, "drawn")?, 4);
            }
            assert_eq!(
                count(&e, &fp, "recognized")?,
                if clean { 2 } else { 0 },
                "{mode}"
            );
            let p = Place::decode(&e.writer.reader().get(&key)?.unwrap())?;
            assert_eq!(
                p.recognition.recognized,
                if clean { 2 } else { 0 },
                "{mode}"
            );
            if !clean {
                // The attempt key as the engine has always written it (M7): page one's
                // pixels, 8 by 8 of byte 1, under this request.
                let reset = format!(
                    "{};pdf 3;render 2;{};ms={};pixels={}",
                    e.options.bounds.key(),
                    scan_model::maker(),
                    e.options.bounds.ms,
                    e.options.bounds.pixels
                );
                let mut pixels = Sha256::new();
                pixels.update(8u32.to_le_bytes());
                pixels.update(8u32.to_le_bytes());
                pixels.update(1u32.to_le_bytes());
                pixels.update([1; 64]);
                let pixels: [u8; 32] = pixels.finalize().into();
                let mut given = Encoder::default();
                given.b(b"recognize");
                given.b(&pixels);
                given.s(&scan_model::maker());
                given.s(&reset);
                let mut attempt = vec![b'a'];
                attempt.extend(fp);
                attempt.extend(Sha256::digest(given.0));
                let row = e
                    .writer
                    .reader()
                    .get(&attempt)?
                    .ok_or_else(|| damage("{mode}: no attempt row for page one"))?;
                let mut d = Decoder(&row);
                assert_eq!(
                    (d.n()?, d.n()?),
                    (1, 0),
                    "{mode}: death belongs to page one"
                );
            }
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    /// Drive the actual bounded page walk with two invented input files. A
    /// simulated reader and recognizer make the drawing order deterministic.
    fn drawn(name: &str, files: &[(&str, &str, u64)], chosen: Option<&str>) -> Result<Vec<u8>> {
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        struct Scanned;
        impl Readers for Scanned {
            fn read(
                &self,
                _: &[u8],
                _: &mut File,
                _: &str,
                _: &crate::Bounds,
            ) -> Result<HelperResult> {
                Ok(HelperResult::Answer(Answer {
                    parts: vec![
                        ("outcome".into(), b"no-text".to_vec()),
                        ("to-recognize".into(), b"1\n".to_vec()),
                    ],
                }))
            }
        }
        struct Draw(std::cell::RefCell<Vec<u8>>);
        struct PageBytes(u8);
        impl jsr_scans::Drawer<File> for Draw {
            type Pages = PageBytes;
            fn open(
                &self,
                mut file: File,
                _: [u8; 32],
                _: &str,
            ) -> jsr_scans::Result<Option<PageBytes>> {
                let mut byte = [0];
                std::io::Read::read_exact(&mut file, &mut byte)?;
                self.0.borrow_mut().push(byte[0]);
                Ok(Some(PageBytes(byte[0])))
            }
        }
        impl jsr_scans::Pages for PageBytes {
            fn start(
                &mut self,
            ) -> jsr_scans::Result<std::result::Result<(), jsr_scans::drawing::Refused>>
            {
                Ok(Ok(()))
            }
            fn page(&mut self, _: u64) -> jsr_scans::Result<jsr_scans::drawing::Page> {
                Ok(jsr_scans::drawing::Page::Pixels(
                    jsr_scans::drawing::Pixels {
                        width: 8,
                        height: 8,
                        gray: vec![self.0; 64],
                        notes: String::new(),
                    },
                ))
            }
        }
        struct Recognized;
        impl Recognizer for Recognized {
            fn prepare(
                &mut self,
            ) -> std::result::Result<Option<jsr_scans::runner::PageResult>, String> {
                Ok(None)
            }
            fn recognize(
                &mut self,
                _: u32,
                _: u32,
                _: &[u8],
            ) -> std::result::Result<jsr_scans::runner::PageResult, String> {
                Ok(jsr_scans::runner::PageResult::Lines(vec![
                    jsr_scans::runner::Line {
                        text: "recognised fixture".to_owned(),
                        corners: [[0.0, 0.0]; 4],
                        confidence: 1.0,
                    },
                ]))
            }
            fn previous_answer_failed(&self) -> bool {
                false
            }
            fn finish(&mut self) -> std::result::Result<bool, String> {
                Ok(true)
            }
            fn close(&mut self) -> std::result::Result<(), String> {
                Ok(())
            }
        }
        let path = std::env::temp_dir().join(format!("jsr-{name}-{}", std::process::id()));
        std::fs::create_dir(&path)?;
        let temp = Temp(path);
        let root = std::fs::canonicalize(&temp.0)?;
        for (path, content, days) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().ok_or_else(|| damage("fixture"))?)?;
            std::fs::write(&path, content)?;
            File::options().write(true).open(&path)?.set_modified(
                std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + days * 86_400),
            )?;
        }
        let folders = match chosen {
            Some(_) => vec![root.join("a-ordinary"), root.join("z-chosen")],
            None => vec![root.clone()],
        };
        let opts = Options {
            models: Some(root.join("model")),
            runtime: Some(root.join("runtime")),
            scan_helpers: 0,
            ..Options::default()
        };
        let told = Rc::new(std::cell::RefCell::new(Vec::new()));
        let full = |number| {
            let notes = Rc::clone(&told);
            Slice::new(
                crate::RunBounds::default(),
                false,
                number,
                Instant::now(),
                BTreeMap::new(),
                || false,
                move |note| {
                    notes.borrow_mut().push((note.work, note.last_commit));
                    Ok(())
                },
            )
        };
        let mut e =
            Engine::on_disk_at(
                Arc::new(MemoryDisk::new()),
                opts,
                Some(full(2)?),
                |_| Ok(()),
            )?;
        e.focus = chosen.map(|chosen| priority::Focus {
            root: root.join(chosen).as_os_str().as_encoded_bytes().to_vec(),
            relative: Vec::new(),
        });
        e.readers = Arc::new(Scanned);
        let drawer = Draw(std::cell::RefCell::new(Vec::new()));
        let mut session = Session::new(Box::new(|| Ok(Ok(Recognized))));
        e.run_with(
            &folders,
            &FolderSource,
            &drawer,
            &mut session,
            &mut std::io::sink(),
        )?;
        assert_eq!(e.summary.recognition.recognized, files.len() as u64);
        // That scans are read is told when it begins, not only with their first commit.
        let reading = |told: &[(WorkStage, Option<SystemTime>)]| {
            told.windows(2).any(|two| {
                two[1].0 == WorkStage::Recognition
                    && two[0].0 != WorkStage::Recognition
                    && two[0].1 == two[1].1
            })
        };
        assert!(reading(&told.take()));
        // And not of a run that finds none to read.
        e.slice = Some(full(3)?);
        e.run_with(
            &folders,
            &FolderSource,
            &drawer,
            &mut session,
            &mut std::io::sink(),
        )?;
        assert!(
            told.take()
                .iter()
                .all(|(work, _)| *work != WorkStage::Recognition)
        );
        Ok(drawer.0.into_inner())
    }

    #[test]
    fn recognition_draws_the_preferred_folder_before_the_ordinary_one() -> Result<()> {
        let files = [
            ("a-ordinary/page.pdf", "aardvark", 9),
            ("z-chosen/page.pdf", "zebra... ", 1),
        ];
        assert_eq!(drawn("priority-scans", &files, Some("z-chosen"))?, b"za");
        Ok(())
    }

    #[test]
    fn recognition_draws_scanned_papers_before_photos_and_hidden_pictures() -> Result<()> {
        let files = [
            (".cache/thumb.png", "4 a thumbnail", 9),
            ("Bilder/IMG_0001.jpg", "3 a photo", 8),
            ("Dokumente/Scans/alt.pdf", "2 an old letter", 1),
            ("Dokumente/Scans/neu.pdf", "1 a new letter", 2),
        ];
        assert_eq!(drawn("nearest-scans", &files, None)?, b"1234");
        Ok(())
    }
}
