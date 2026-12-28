use super::{
    listening, looks,
    meaning_ledger::{Turn, pending_vectors},
    *,
};
use std::{collections::BTreeSet, time::Duration};

const READING_LIMIT: usize = 20;
/// Text that was read is served after `publish_ms`, then after gaps twice as long each, up to so
/// many times that: a slow disk can take minutes for the bytes that make a commit due.
const PUBLISH_MOST: u32 = 15;
/// The turns that scans get while a first index still reads files: after how many times
/// `publish_ms` (4 s to 10 min), and for how long. Without them the first scan would wait until
/// everything else was read.
const SCAN_TURNS: [u32; 6] = [1, 7, 22, 52, 97, 142];
const SCAN_TURN: Duration = Duration::from_secs(15);
const TIMES: &[u8] = b"T";
const TIMES_END: &[u8] = b"U";

type ReadPlan = VecDeque<(usize, Vec<u8>)>;
/// The waiting files of each folder with their order (`nearest::turn`).
type Waits = Vec<((u8, std::cmp::Reverse<i128>), Vec<u8>)>;
type FolderWaits = BTreeMap<usize, Waits>;

/// One queue per folder for each run in which files began to wait. Files that began in the
/// same run go in the order a person looks for them, not by path.
#[derive(Default)]
pub(super) struct WaitingFiles {
    files: BTreeMap<u64, FolderWaits>,
    /// Those of them that are over `LARGE` bytes.
    large: BTreeSet<Vec<u8>>,
}
pub(crate) const LARGE: u64 = 1 << 20;

impl WaitingFiles {
    fn push(&mut self, folder: usize, key: &[u8], place: &Place) {
        let age = if plant("slice-reads-in-path-order") {
            0
        } else {
            place.waiting_since
        };
        if place.size > LARGE {
            self.large.insert(key.to_vec());
        }
        self.files
            .entry(age)
            .or_default()
            .entry(folder)
            .or_default()
            .push((nearest::turn(key, &place.kind, place.mtime), key.to_vec()));
    }

    pub(super) fn ordered(self, run: u64) -> ReadPlan {
        let path_order = plant("slice-reads-in-path-order");
        let mut order = ReadPlan::new();
        for group in self.files.into_values() {
            let mut queues: VecDeque<_> = group
                .into_iter()
                .map(|(i, mut files)| {
                    // Equal ones keep their path order.
                    if !path_order && !plant("slice-reads-hidden-first") {
                        files.sort_by_key(|(turn, _)| *turn);
                        files = quick_ones_first(files, &self.large);
                    }
                    (i, VecDeque::from(files))
                })
                .collect();
            if !path_order {
                let turn = run.saturating_sub(1) % queues.len() as u64;
                queues.rotate_left(turn as usize);
            }
            while let Some((i, mut files)) = queues.pop_front() {
                if let Some((_, key)) = files.pop_front() {
                    order.push_back((i, key));
                }
                if !files.is_empty() {
                    if path_order {
                        queues.push_front((i, files));
                    } else {
                        queues.push_back((i, files));
                    }
                }
            }
        }
        order
    }
}

/// Papers over a megabyte come after the others: on a slow disk a few hundred old presentations
/// otherwise keep thousands of notes waiting for minutes. Of the first papers every fifth is a
/// PDF while there are any: only its reading tells that a PDF is a scan.
fn quick_ones_first(files: Waits, large: &BTreeSet<Vec<u8>>) -> Waits {
    if plant("slice-reads-scans-behind-notes") {
        return files;
    }
    let mut files = files;
    let rest = files.split_off(files.partition_point(|((class, _), _)| *class == 0));
    let (late, files): (Waits, Waits) = files.into_iter().partition(|(_, key)| large.contains(key));
    let (pdfs, others): (Waits, Waits) = files.into_iter().partition(|(_, key)| is_pdf(key));
    let mut others = others.into_iter();
    let mut order = Waits::new();
    for pdf in pdfs {
        order.push(pdf);
        order.extend(others.by_ref().take(4));
    }
    order.extend(others);
    order.extend(late);
    order.extend(rest);
    order
}

/// Tests name the file after which the text is served, so that they need no clock.
fn test_publishes_after(_files: usize) -> bool {
    #[cfg(feature = "planted")]
    return std::env::var("JSR_TEST_PUBLISH_AFTER")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        == Some(_files);
    #[cfg(not(feature = "planted"))]
    false
}

fn is_pdf(key: &[u8]) -> bool {
    key.len() > 4 && key[key.len() - 4..].eq_ignore_ascii_case(b".pdf")
}

pub(super) fn check_time() -> u64 {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u64::try_from(ms).unwrap_or(u64::MAX)
}

/// One report of two turns of the same slice.
pub(super) fn joined(
    mut first: jsr_meaning::Report,
    mut next: jsr_meaning::Report,
) -> jsr_meaning::Report {
    next.groups_found += first.groups_found;
    next.groups_made += first.groups_made;
    next.requests += first.requests;
    next.runner_starts += first.runner_starts;
    first.diagnostics.append(&mut next.diagnostics);
    next.diagnostics = first.diagnostics;
    next
}

fn time_key(place: &[u8], prefix: u8) -> Vec<u8> {
    let mut key = Vec::with_capacity(place.len());
    key.push(prefix);
    key.extend_from_slice(&place[1..]);
    key
}

fn age_key(place: &[u8], time: u64) -> Vec<u8> {
    let mut key = Vec::with_capacity(place.len() + 9);
    key.push(b'T');
    key.extend_from_slice(&time.to_be_bytes());
    key.extend_from_slice(place);
    key
}

fn time_value(bytes: &[u8]) -> Result<u64> {
    let value = bytes
        .try_into()
        .map_err(|_| damage("fingerprint check time width"))?;
    Ok(u64::from_be_bytes(value))
}

pub(super) fn failed_read(outcome: &str) -> bool {
    outcome == "died" || outcome.starts_with("failed ") || outcome.starts_with("unopened ")
}

impl Engine {
    pub(super) fn set_last_check(&mut self, place: &[u8], at: u64) -> Result<()> {
        let key = time_key(place, b'S');
        // The commit orders checks even when the wall clock moves backwards.
        let order = self.writer.commit_number().saturating_add(1);
        self.clear_last_check(place)?;
        self.writer.put(&key, &order.to_be_bytes())?;
        self.writer.put(&age_key(place, order), &at.to_be_bytes())?;
        self.bookkeeping = true;
        self.staged_bytes += 2 * key.len() + 32;
        Ok(())
    }

    pub(super) fn last_check(reader: &jsr_store::Reader, place: &[u8]) -> Result<Option<u64>> {
        for &prefix in b"St" {
            if let Some(time) = reader.get(&time_key(place, prefix))? {
                let key = age_key(place, time_value(&time)?);
                return reader.get(&key)?.as_deref().map(time_value).transpose();
            }
        }
        Ok(None)
    }

    pub(super) fn clear_last_check(&mut self, place: &[u8]) -> Result<()> {
        if self.personal_form {
            // Both current keys are adjacent in table order, so a quiet
            // fingerprint publication can compact independently of place rows.
            // An earlier form-7 run wrote the reverse key at lowercase t.
            for &prefix in b"St" {
                let key = time_key(place, prefix);
                let Some(old) = self.writer.reader().get(&key)? else {
                    continue;
                };
                self.writer.delete(&age_key(place, time_value(&old)?))?;
                self.writer.delete(&key)?;
                break;
            }
        }
        Ok(())
    }

    fn stale_pages(&self) -> u64 {
        let options = &self.options;
        let language = options.language.as_deref().filter(|s| !s.is_empty());
        if !options.default_reading
            || match options.route {
                jsr_scans::Route::Heavy => options.models.is_none(),
                _ => language.is_none(),
            }
        {
            return 0;
        }
        self.summary
            .recognition
            .served
            .iter()
            .filter(|(maker, _)| !options.route.serves(maker, language))
            .map(|(_, n)| *n)
            .sum()
    }

    pub(super) fn scans_due(&self) -> bool {
        self.summary.recognition.waiting != 0
            || self.stale_pages() != 0
            || plant("slice-looks-for-lost-texts")
    }

    /// An earlier program gave pages up (`ledger::given_up_before`).
    fn given_up_before(&self) -> bool {
        self.summary.recognition.failed != 0
            && self.options.default_reading
            && jsr_scans::given_up_before(self.summary.recognition.reasons.keys())
    }

    /// Photos were settled for want of a program that reads them, and now there is one.
    fn photos_due(&self) -> bool {
        self.summary.recognition.failed != 0
            && jsr_scans::photo::unsupported(self.summary.recognition.reasons.keys())
            && jsr_scans::photo::available()
            && !plant("photo-waits-for-other-work")
    }

    /// The aggregate already records the models serving complete files. A
    /// rereading in progress is a wait, not a second copy of the same pages.
    pub(super) fn language_wait(&self) -> (u64, Vec<String>) {
        if self.wanted_languages.is_empty() {
            return (0, Vec::new());
        }
        let scans = &self.summary.recognition;
        // No probe, or a probe cut off by the slice: this is not a
        // determination that any language is absent. Carry the last
        // completed observation instead of publishing a guessed downgrade.
        if scans.recognized == 0 && scans.waiting == 0 && scans.served.is_empty() {
            return (0, Vec::new());
        }
        let selected = self.options.language.as_deref();
        let Some(selected) = selected.or_else(|| plant("languages-invent-absence").then_some(""))
        else {
            return self.previous_language_wait.clone().unwrap_or_default();
        };
        // Read by the own reader in place of these languages.
        let of_photos = |maker: &str| {
            jsr_scans::photo_for(maker, selected) && !plant("photo-pages-wait-for-a-language")
        };
        let stale = scans
            .served
            .iter()
            .filter(|(maker, _)| !of_photos(maker))
            .filter(|(maker, _)| {
                ledger::languages(maker)
                    != Some(&*jsr_scans::cheap::recorded_language(maker, selected))
            })
            .map(|(_, n)| *n)
            .sum::<u64>();
        let missing = |code: &str| !selected.split('+').any(|s| s == code);
        let pages = if self.wanted_languages.iter().any(|l| missing(l)) {
            scans.recognized.saturating_add(scans.waiting).max(stale)
        } else {
            stale
        };
        if pages == 0 {
            return (0, Vec::new());
        }
        let mut languages = self
            .wanted_languages
            .iter()
            .filter(|l| {
                missing(l)
                    || (stale > 0
                        && scans.served.keys().filter(|m| !of_photos(m)).any(|m| {
                            !ledger::languages(m)
                                .unwrap_or("")
                                .split('+')
                                .any(|s| s == jsr_scans::cheap::recorded_language(m, l))
                        }))
            })
            .cloned()
            .collect::<Vec<_>>();
        if languages.is_empty() {
            languages.clone_from(&self.wanted_languages);
        }
        (pages, languages)
    }

    pub(super) fn reader_wait(&self) -> u64 {
        if self.options.default_reading
            && self.options.route == jsr_scans::Route::Heavy
            && self.options.models.is_none()
            && self.slice.as_ref().is_some_and(|s| !s.light)
        {
            self.summary.recognition.waiting
        } else {
            0
        }
    }

    // Age ordering is by commit, not by wall time. This is only an inexpensive
    // floor for optional hints: a reversed clock retains the normal rotation.
    pub(super) fn oldest_check_ms(&self) -> Result<Option<u64>> {
        self.writer
            .reader()
            .range(Some(TIMES), Some(TIMES_END), 1)?
            .first()
            .map(|(_, time)| time_value(time))
            .transpose()
    }

    pub fn run_totals(&self) -> Result<()> {
        if let Some(slice) = &self.slice {
            let mut facts = slice.facts.borrow_mut();
            facts.oldest_check = self
                .oldest_check_ms()?
                .and_then(|ms| UNIX_EPOCH.checked_add(Duration::from_millis(ms)));
            let (pages, languages) = self.language_wait();
            facts.waiting_pages = self
                .summary
                .recognition
                .waiting
                .max(pages)
                .max(self.stale_pages());
            facts.waiting_reader_pages = self.reader_wait();
            facts.waiting_language_pages = pages;
            facts.waiting_languages = languages;
            facts.waiting_vectors = self.summary.meaning_coverage().waiting();
        }
        Ok(())
    }

    fn read_action(&self, place: &Place) -> decide::Action {
        // What is known of a recording or a video comes from a stage of its own.
        if !place.seen || own_stage::is(&place.kind) {
            return decide::Action::Keep;
        }
        decide::action(
            Some(place),
            place.size,
            place.mtime,
            self.options.fingerprint_all,
            &self.options.maker(&place.kind),
            &self.options.bounds,
        )
    }

    fn recognition_work_due(&self) -> bool {
        self.summary.recognition.waiting != 0
            && (self.options.models.is_some()
                || self.options.default_reading
                || self.options.route != jsr_scans::Route::Heavy)
    }

    /// Count what is left of each kind of work, so that somebody can be told when it is done.
    /// Every place is looked at once, and only where files, scans or texts wait.
    fn count_ahead(&mut self, slice: &Slice, folders: &[Folder]) -> Result<()> {
        use ahead::Class;
        let pages = &self.summary.recognition;
        let scans = pages.waiting + pages.recognized + pages.failed != 0;
        let mut meter = slice.meter.borrow_mut();
        meter.begin(slice.light);
        meter.has(WorkStage::Reading, self.summary.places != 0);
        meter.has(WorkStage::Recognition, scans);
        meter.has(WorkStage::Vectors, self.summary.documents != 0);
        meter.has(WorkStage::Looks, self.pictures.any());
        meter.has(
            WorkStage::Listening,
            self.options.listen.is_some() && self.sounds.any(),
        );
        if !slice.light {
            let options = &self.options;
            meter.able(WorkStage::Recognition, self.reader_wait() == 0);
            meter.able(WorkStage::Vectors, options.meaning.model.is_some());
            meter.able(WorkStage::Looks, options.look.is_some());
            meter.able(WorkStage::Listening, options.listen.is_some());
            meter.able(WorkStage::Photos, options.second.is_some());
            meter.able(WorkStage::Scenes, options.look.is_some());
        }
        if self.options.listen.is_some() {
            meter.set(Class::Sounds, self.sounds.units());
        }
        let waits = self.summary.outcomes.contains_key("waiting")
            || pages.waiting != 0
            || self.stale_pages() != 0
            || pending_vectors(&self.summary.meaning_coverage()) != 0;
        if waits {
            for folder in folders {
                let prefix = model::place_prefix(folder.id);
                let mut page = Page::new(prefix.clone(), model::end(&prefix));
                while let Some((key, row)) = page.next(self.writer.reader())? {
                    if slice.interrupted() {
                        meter.counted = false;
                        return Ok(());
                    }
                    meter.count(&key, &Place::decode(&row)?);
                }
            }
            self.count_pictures(slice, &mut meter)?;
        }
        meter.aside();
        drop(meter);
        slice.ahead(true);
        Ok(())
    }

    /// Pictures are met with the folders, and new ones while files are read. Once the scans' reader
    /// has read one, the photos' reader looks at it too.
    fn count_pictures(&self, slice: &Slice, meter: &mut ahead::Meter) -> Result<()> {
        use ahead::Class;
        if self.options.look.is_some() {
            let (pictures, films) = self.pictures_left()?;
            meter.has(WorkStage::Looks, self.pictures.any());
            meter.set(Class::Pictures, pictures);
            meter.set(Class::Films, films);
        }
        if !slice.light {
            let mut photos = self.photos_left()?;
            if self.photo_languages().is_some() && !plant("ahead-forgets-second-looks") {
                photos += meter.note.counts[Class::PicturePages as usize].left;
            }
            meter.set(Class::Photos, photos);
            meter.set(Class::Scenes, self.scenes_left()?);
        }
        Ok(())
    }

    /// How many of the last stages have something to do and a program that worked so far.
    fn last_stages_due(&self) -> Result<u32> {
        let due = |stage| {
            self.slice
                .as_ref()
                .is_some_and(|s| !s.light && !s.prior_stops.contains_key(&stage))
        };
        let looks = self.options.look.is_some() && due(WorkStage::Looks) && self.pictures_wait()?;
        let sounds =
            self.options.listen.is_some() && due(WorkStage::Listening) && self.sounds.wait();
        let photos = due(WorkStage::Photos) && self.photos_wait()?;
        Ok(u32::from(looks) + u32::from(sounds) + u32::from(photos))
    }

    fn vector_work_due(&self) -> bool {
        let coverage = self.summary.meaning_coverage();
        let pending = pending_vectors(&coverage);
        pending != 0
            && self.options.meaning.model.is_some()
            && (self.options.meaning.runtime.is_some() || self.options.runtime.is_some())
    }

    // A second reading pass can encounter the first scan of this slice.
    // Resolve the selection there too, at most once in all.
    pub(super) fn ready_to_read<R: jsr_scans::Recognizer>(
        &mut self,
        slice: &Slice,
        session: &mut jsr_scans::Session<R>,
    ) -> Result<bool> {
        if slice.interrupted() {
            return Ok(false);
        }
        const LANGUAGE_PROBE: &str = "language probe timed out";
        let probe_stopped = slice
            .prior_stops
            .get(&WorkStage::Recognition)
            .is_some_and(|stop| stop.reason == LANGUAGE_PROBE);
        let pages = &self.summary.recognition;
        if !slice.light
            && (pages.waiting > 0 || pages.recognized > 0 || !pages.served.is_empty())
            && let Some(select) = self.choose_languages.take()
        {
            let jsr_scans::cheap::Selection::Ready(choice) = select() else {
                if !slice.interrupted() && !slice.prior_stops.contains_key(&WorkStage::Recognition)
                {
                    slice.stopped_stage(WorkStage::Recognition, LANGUAGE_PROBE.into());
                }
                return Ok(false);
            };
            if slice.interrupted() {
                return Ok(false);
            }
            self.options.tessdata = choice.as_ref().map(|s| s.tessdata.clone());
            self.options.tesseract = choice.as_ref().map(|s| s.program.clone());
            self.options.language = Some(
                choice
                    .as_ref()
                    .map(|s| s.language.clone())
                    .unwrap_or_default(),
            );
            slice.facts.borrow_mut().languages = Some(choice.as_ref().map_or_else(Vec::new, |s| {
                s.language.split('+').map(str::to_owned).collect()
            }));
            session.selected_languages(
                choice,
                Duration::from_millis(self.options.bounds.ms.clamp(1, 30_000)),
            );
        }
        // A successful decision can need no new OCR. Clear only a probe
        // stop, never another reader's stop, even on a quiet run.
        if probe_stopped && !slice.light {
            slice.retried_stage(WorkStage::Recognition);
        }
        Ok(self.scans_due()
            || (!slice.light && (self.recompose || self.photos_due() || self.given_up_before()))
            || plant("run-reads-finished-scan-records"))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn slice_work<D: jsr_scans::Drawer<File>, R: jsr_scans::Recognizer>(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        now: i128,
        drawer: &D,
        session: &mut jsr_scans::Session<R>,
        out: &mut dyn Write,
    ) -> Result<jsr_meaning::Report> {
        let walked = !slice.interrupted();
        self.return_sounds(slice, folders, source, out)?;
        self.count_ahead(slice, folders)?;
        let mut pending = if walked {
            std::mem::take(&mut self.read_plan).ordered(slice.number)
        } else {
            ReadPlan::new()
        };
        self.read_asked(
            slice,
            folders,
            source,
            now,
            &mut pending,
            drawer,
            session,
            out,
        )?;
        if let Some(focus) = &self.focus
            && focus.applies(slice)
            && !plant("slice-ignores-read-folder-priority")
            && let Some((chosen, _)) = focus.spans(folders, self.writer.reader().max_item_bytes())
        {
            // Keep the existing fair order within each side. In an ordinary turn above,
            // all roots keep their original share even when the chosen library keeps growing.
            pending
                .make_contiguous()
                .sort_by_key(|(_, key)| !(key >= &chosen.start && key < &chosen.end));
        }
        let recognition_due = !slice.light && self.recognition_work_due();
        let vectors_due = !slice.light && self.vector_work_due();
        slice.in_order();
        slice.work(
            WorkStage::Reading,
            shares::files(recognition_due, vectors_due),
        );
        // Give older vector work a chance to drain faster than new reads fill its
        // queue. This limits the first reading pass, after which spare time can
        // go back to reading within the same slice.
        let reserve_vectors = vectors_due && !plant("slice-gives-words-all-time");
        // A first index: no scan was known when it began, and nothing older waits for its share.
        let first = !slice.light && !recognition_due && !vectors_due;
        let publish = Duration::from_millis(slice.bounds.publish_ms);
        let mut turns = SCAN_TURNS.map(|n| publish * n).into_iter().peekable();
        let mut scans = |engine: &mut Self, read: Duration, out: &mut dyn Write| -> Result<()> {
            if !first
                || turns.peek().is_none_or(|at| read < *at)
                || plant("slice-scans-wait-for-all-text")
            {
                return Ok(());
            }
            while turns.next_if(|at| read >= *at).is_some() {}
            if engine.scan_turn(slice, folders, source, drawer, session, out)? {
                turns.by_ref().for_each(drop);
            }
            Ok(())
        };
        self.read_slice(
            folders,
            source,
            now,
            &mut pending,
            reserve_vectors,
            &mut scans,
            out,
        )?;

        let failed = || slice.facts.borrow().failed;
        // Scans can take a whole slice. The short files, most of all files, need little time
        // for their vectors and go first.
        let mut early = None;
        let mut early_failed = false;
        // Asked again: a first index finds its scans only while reading.
        if (self.recognition_work_due() && !plant("slice-early-vectors-from-old-count")
            || recognition_due)
            && self.vector_work_due()
            && Turn::of(Some(slice)) == Turn::ShortFirst
            && (slice.left() >= shares::EARLY || plant("slice-early-vectors-in-a-short-slice"))
            && !plant("slice-scans-before-short-vectors")
        {
            let before = failed();
            slice.work(WorkStage::Vectors, shares::EARLY_TEXTS);
            early = Some(self.meaning_turn(Turn::Short, out)?);
            early_failed = failed() != before;
        }

        let last = self.last_stages_due()?;
        slice.last_stages(last);
        let texts = !slice.light && self.vector_work_due();
        // Where neither is due nothing of it is left, and a quiet run looks no picture up for this.
        if (last > 0 || self.recognition_work_due()) && !plant("ahead-forgets-new-pictures") {
            self.count_pictures(slice, &mut slice.meter.borrow_mut())?;
        }
        slice.work(
            WorkStage::Recognition,
            shares::scans(texts, early.is_some()),
        );
        // A reader that a turn during the reading found broken isn't tried twice in a slice. A
        // stop from an earlier run had no such turn: this stage is its retry.
        let broken = first
            && !slice.prior_stops.contains_key(&WorkStage::Recognition)
            && slice
                .facts
                .borrow()
                .stopped
                .contains_key(&WorkStage::Recognition);
        if !broken && self.ready_to_read(slice, session)? {
            self.recognize_all(folders, source, drawer, session, false, out)?;
        }
        let recognition_yielded = slice.stage_over();
        let failed_before_vectors = failed();
        slice.work(WorkStage::Vectors, 1);
        let mut report = match early {
            // A model that only fails isn't tried twice in a slice.
            Some(early)
                if early_failed && early.groups_made == 0
                    || slice
                        .facts
                        .borrow()
                        .stopped
                        .contains_key(&WorkStage::Vectors) =>
            {
                early
            }
            Some(early) => joined(early, self.meaning_all(out)?),
            None => self.meaning_all(out)?,
        };
        let vectors_failed = early_failed || failed() != failed_before_vectors;

        let read_again = !pending.is_empty()
            && !self.reading_stopped
            && !plant("slice-ends-after-first-reading-pass");
        if !slice.interrupted() && (read_again || recognition_yielded) {
            slice.work(WorkStage::Reading, 1);
            if read_again {
                let mut none = |_: &mut Self, _: Duration, _: &mut dyn Write| Ok(());
                self.read_slice(folders, source, now, &mut pending, false, &mut none, out)?;
            }
            if !slice.interrupted()
                && !slice
                    .facts
                    .borrow()
                    .stopped
                    .contains_key(&WorkStage::Recognition)
                && self.ready_to_read(slice, session)?
            {
                slice.work(
                    WorkStage::Recognition,
                    shares::scans(!slice.light && self.vector_work_due(), false),
                );
                self.recognize_all(folders, source, drawer, session, false, out)?;
            }
            if !slice.interrupted()
                && !vectors_failed
                && !slice
                    .facts
                    .borrow()
                    .stopped
                    .contains_key(&WorkStage::Vectors)
                && (slice.light || self.vector_work_due())
            {
                slice.work(WorkStage::Vectors, 1);
                report = joined(report, self.meaning_all(out)?);
            }
        }
        if plant("slice-ends-after-first-reading-pass") && !pending.is_empty() {
            slice.test_expire();
        }
        if pending.is_empty() {
            self.fingerprint_in_turn(folders, source, now, out)?;
            // One with other content than was heard may have been heard elsewhere.
            self.return_sounds(slice, folders, source, out)?;
        }
        let mut eyes = looks::Programs::new(&self.options);
        let looked = self.look_at_pictures(
            slice,
            folders,
            source,
            eyes.as_mut().map(|eyes| eyes as &mut dyn looks::Eyes),
            out,
        )?;
        let mut ears = listening::Programs::new(&self.options);
        let heard = self.listen_to_recordings(
            slice,
            folders,
            source,
            ears.as_mut().map(|ears| ears as &mut dyn listening::Ears),
            out,
        )?;
        // Time the pictures and recordings left over is for the long files again.
        if slice.long_files_yielded()
            && !vectors_failed
            && !slice.interrupted()
            && self.vector_work_due()
        {
            slice.last_stages(0);
            slice.work(WorkStage::Vectors, 1);
            report = joined(report, self.meaning_all(out)?);
        }
        let mut second = jsr_scans::Session::runner(&self.options.second_reader());
        let turn = pending.is_empty()
            && looked
            && heard
            && !self.scans_in_reach(folders)?
            && (vectors_failed || !self.vector_work_due());
        let photos =
            self.read_photos_again(slice, folders, source, drawer, &mut second, turn, out)?;
        // Their new texts have no vectors yet.
        if turn && !vectors_failed && !slice.interrupted() && self.vector_work_due() {
            slice.last_stages(0);
            slice.work(WorkStage::Vectors, 1);
            report = joined(report, self.meaning_all(out)?);
        }
        let turn = turn && photos && (vectors_failed || !self.vector_work_due());
        let scenes = self.look_at_scenes(
            slice,
            folders,
            source,
            eyes.as_mut().map(|eyes| eyes as &mut dyn looks::Eyes),
            turn,
            out,
        )?;
        slice.ahead(true);
        let coverage = self.summary.meaning_coverage();
        report.not_reached = report
            .not_reached
            .saturating_add(coverage.waiting().saturating_sub(report.coverage.waiting()));
        report.coverage = coverage;
        if pending.is_empty()
            && slice.facts.borrow().walks.len() == folders.len()
            && walked
            && (slice.light
                || (!self.scans_due()
                    && !self.photos_due()
                    && !self.vector_work_due()
                    && looked
                    && heard
                    && photos
                    && scenes
                    && !slice
                        .facts
                        .borrow()
                        .stopped
                        .contains_key(&WorkStage::Recognition)))
        {
            slice.finished();
        }
        Ok(report)
    }

    /// The walk already read the place row, so an unchanged look doesn't scan it again.
    pub(super) fn plan_read(&mut self, folder: usize, key: &[u8], p: &mut Place) -> Result<()> {
        self.recompose |= ledger::needs_recomposition(p);
        self.meet_picture(key, p);
        self.meet_photo(key, p);
        self.meet_own(key, p)?;
        self.meet_film(key, p)?;
        self.meet_sound(key, p)?;
        if self.read_action(p) == decide::Action::Keep {
            self.unchanged_count += usize::from(own_stage::has_content(p));
            p.waiting_since = 0;
        } else {
            if p.waiting_since == 0 || plant("slice-forgets-waiting-age") {
                p.waiting_since = self.waiting_epoch;
            }
            self.read_plan.push(folder, key, p);
        }
        Ok(())
    }

    /// Renew the wait only if the failed attempt can be retried under these options.
    pub(super) fn wait_after_try(&self, p: &mut Place) {
        if self.slice.is_some()
            && !plant("slice-does-not-renew-failed-wait")
            && self.read_action(p) != decide::Action::Keep
        {
            p.waiting_since = self.waiting_epoch;
        }
    }

    /// One bounded turn for the scans known so far, short ones first. True when no further one
    /// may follow: there is no reader for it, or it failed on its last pages.
    fn scan_turn<D: jsr_scans::Drawer<File>, R: jsr_scans::Recognizer>(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        drawer: &D,
        session: &mut jsr_scans::Session<R>,
        out: &mut dyn Write,
    ) -> Result<bool> {
        if !self.recognition_work_due() {
            return Ok(false);
        }
        // A stop an earlier run left behind is retried by the stage itself, once.
        if slice.prior_stops.contains_key(&WorkStage::Recognition) {
            return Ok(true);
        }
        // The choice of the languages has its own time, so the turn begins after it.
        if !self.ready_to_read(slice, session)? {
            return Ok(slice.interrupted());
        }
        // Another reader would load its models anew for every turn.
        if self.options.tesseract.is_none() || self.options.route == jsr_scans::Route::Heavy {
            return Ok(true);
        }
        slice.turn(SCAN_TURN);
        let result = self.recognize_all(folders, source, drawer, session, true, out);
        slice.turn_ended();
        let clean = result?;
        Ok(!clean)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_slice(
        &mut self,
        folders: &[Folder],
        source: &dyn Source,
        now: i128,
        pending: &mut ReadPlan,
        reserve_vectors: bool,
        between: &mut dyn FnMut(&mut Self, Duration, &mut dyn Write) -> Result<()>,
        out: &mut dyn Write,
    ) -> Result<()> {
        let started = Instant::now();
        let first = self.slice.as_ref().map_or(Duration::MAX, |s| {
            Duration::from_millis(s.bounds.publish_ms)
        });
        let (mut publish, mut gap) = (first, first);
        let mut window = VecDeque::new();
        let allowance = if reserve_vectors {
            self.slice.as_ref().map_or(usize::MAX, |slice| {
                usize::try_from((slice.bounds.slice_ms / 100).max(1)).unwrap_or(usize::MAX)
            })
        } else {
            usize::MAX
        };
        let result = (|| {
            let mut admitted = 0;
            while admitted < allowance {
                if self.reading_stopped || self.slice.as_ref().is_some_and(|s| s.stage_over()) {
                    break;
                }
                let Some((i, key)) = pending.front() else {
                    break;
                };
                let p = self.load_place(key)?;
                if reserve_vectors
                    && plant("slice-puts-edits-behind-vectors")
                    && p.served.as_ref().is_some_and(|served| {
                        served
                            .meaning
                            .as_ref()
                            .is_some_and(jsr_meaning::State::current)
                    })
                {
                    pending.pop_front();
                    continue;
                }
                if !self.admit_read(&folders[*i], key, &p, source, now, false, &mut window, out)? {
                    break;
                }
                pending.pop_front();
                admitted += 1;
                let mut read = started.elapsed();
                if test_publishes_after(admitted) {
                    read = read.max(publish);
                }
                if read >= publish && !plant("slice-publishes-by-size-only") {
                    while !window.is_empty() {
                        self.land(&mut window, out)?;
                    }
                    self.commit(out)?;
                    between(self, read, out)?;
                    gap = (gap * 2).min(first * PUBLISH_MOST);
                    publish = started.elapsed() + gap;
                }
            }
            while !window.is_empty() {
                self.land(&mut window, out)?;
            }
            self.flush_read_failures()?;
            self.commit(out)
        })();
        Self::join_helpers(window);
        result
    }

    pub(super) fn load_place(&self, key: &[u8]) -> Result<Place> {
        let bytes = self
            .writer
            .reader()
            .get(key)?
            .ok_or_else(|| damage("queued place missing"))?;
        Place::decode(&bytes)
    }

    // Keep only the newest few metadata hints from ALL chosen folders. A quiet
    // million-file walk does not perform two extra index lookups per file.
    pub(super) fn note_change_hint(&mut self, folder: u64, key: &[u8], at: u64) {
        const NEWEST: usize = 8;
        if plant("restore-skips-change-hint") {
            return;
        }
        if self.change_hints.len() == NEWEST {
            if self
                .change_hints
                .first_key_value()
                .is_some_and(|((ms, _), _)| *ms >= at)
            {
                return;
            }
            self.change_hints.pop_first();
        }
        self.change_hints.insert((at, key.to_vec()), folder);
    }

    pub(super) fn fingerprint_in_turn(
        &mut self,
        folders: &[Folder],
        source: &dyn Source,
        now: i128,
        out: &mut dyn Write,
    ) -> Result<()> {
        let Some(slice) = self.slice.clone() else {
            return Ok(());
        };
        let share = slice.bounds.share(self.unchanged_count);
        if share == 0 || self.reading_stopped {
            return Ok(());
        }
        slice.more_work();
        if slice.interrupted() {
            return Ok(());
        }
        slice.work(WorkStage::Reading, 1);
        // The share counts files we saw. An unseen place keeps its old check
        // time, but cannot take a turn: look() would decline to open it.
        let include_unseen = plant("slice-spends-recheck-on-unseen");
        let lookup: BTreeMap<_, _> = folders
            .iter()
            .filter(|f| f.seen || include_unseen)
            .map(|f| (f.id, f))
            .collect();
        let mut rows = Page::new(TIMES.to_vec(), TIMES_END.to_vec());
        rows.size = share.min(Page::FIRST);
        let mut due = Vec::new();
        // At least one place a run has its turn, however few there are. A recording or video is
        // long to read, so it also waits for its time, and for a full run.
        let (time, every) = (check_time(), slice.bounds.period_ms);
        let own_turn = |p: &Place, checked: Option<u64>| {
            !own_stage::is(&p.kind)
                || plant("own-stage-due-in-every-run")
                || !slice.light && checked.is_none_or(|at| at.abs_diff(time) >= every)
        };
        while due.len() < share && !slice.interrupted() {
            let Some((entry, checked)) = rows.next(self.writer.reader())? else {
                break;
            };
            let id = entry
                .get(10..18)
                .and_then(|b| b.try_into().ok())
                .map(u64::from_be_bytes)
                .ok_or_else(|| damage("fingerprint age place key"))?;
            let Some(folder) = lookup.get(&id) else {
                continue;
            };
            let key = &entry[9..];
            let p = self.load_place(key)?;
            if (p.seen || include_unseen)
                && own_stage::has_content(&p)
                && own_turn(&p, Some(time_value(&checked)?))
                && self.read_action(&p) == decide::Action::Keep
            {
                due.push((*folder, key.to_vec(), p));
            }
        }
        // The entire normal rotation stays first. A clock tie, a stale observation,
        // or a restore outside this small sample still has its ordinary turn.
        for ((at, key), folder_id) in std::mem::take(&mut self.change_hints).into_iter().rev() {
            let Some(folder) = lookup.get(&folder_id) else {
                continue;
            };
            if due.iter().any(|(_, k, _)| k == &key)
                || !Self::last_check(self.writer.reader(), &key)?
                    .is_some_and(|checked| at > checked)
            {
                continue;
            }
            let p = self.load_place(&key)?;
            if p.seen
                && self.read_action(&p) == decide::Action::Keep
                && matches!(p.outcome.as_str(), "full" | "no-text")
                && own_stage::has_content(&p)
                // Something was done to the file since its last check.
                && own_turn(&p, None)
            {
                due.push((*folder, key, p));
                break; // At most one extra fingerprint in the entire personal run.
            }
        }
        let mut window = VecDeque::new();
        let result: Result<()> = (|| {
            for (folder, key, p) in due {
                if slice.interrupted() || self.reading_stopped {
                    slice.more_work();
                    break;
                }
                if own_stage::is(&p.kind) {
                    if !plant("own-stage-never-rechecked") {
                        self.recheck_own(folder, &key, &p, source)?;
                    }
                    continue;
                }
                if !plant("run-never-rechecks-fingerprints")
                    && !self.admit_read(folder, &key, &p, source, now, true, &mut window, out)?
                {
                    // Admission can publish a previous file while draining the window.
                    slice.more_work();
                    break;
                }
            }
            Ok(())
        })();
        if result.is_err() {
            Self::join_helpers(window);
        } else {
            while !window.is_empty() {
                if let Err(error) = self.land(&mut window, out) {
                    Self::join_helpers(window);
                    return Err(error);
                }
            }
        }
        result?;
        self.flush_read_failures()?;
        self.commit(out)?;
        // Files that wait for nothing were looked at: no measure of those that do.
        slice.meter.borrow_mut().aside();
        Ok(())
    }

    pub(super) fn join_helpers(window: VecDeque<Flight>) {
        for flight in window {
            if let Work::Read { from, .. } = flight.work
                && let From::Helper(handle) = *from
            {
                let _ = handle.join();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn admit_read(
        &mut self,
        folder: &Folder,
        key: &[u8],
        p: &Place,
        source: &dyn Source,
        now: i128,
        recheck: bool,
        window: &mut VecDeque<Flight>,
        out: &mut dyn Write,
    ) -> Result<bool> {
        let Some(slice) = self.slice.clone() else {
            return Ok(false);
        };
        let limit = if plant("run-never-stops-broken-reading") {
            usize::MAX
        } else {
            READING_LIMIT
        };
        while !window.is_empty()
            && (window.len() >= self.options.helpers
                || window.len() >= limit.saturating_sub(self.reading_failures.len())
                || slice
                    .facts
                    .borrow()
                    .stopped
                    .contains_key(&WorkStage::Reading))
        {
            self.land(window, out)?;
        }
        if self.reading_stopped || slice.stage_over() {
            return Ok(false);
        }
        let Some(mut flight) = self.look(folder, key, p, source, now, recheck)? else {
            return Ok(!slice.stage_over());
        };
        if let Some(fingerprint) = flight.fingerprint() {
            while window.iter().any(|f| f.fingerprint() == Some(fingerprint)) {
                self.land(window, out)?;
            }
        }
        if !self.reading_stopped {
            self.launch(&mut flight)?;
            window.push_back(flight);
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    pub(super) fn settle_reading(&mut self, mut flight: Flight) -> Result<()> {
        let Some(slice) = self.slice.clone() else {
            return self.apply(flight);
        };
        slice.more_work();
        let mut reason = None;
        let mut helper_ran = false;
        let mut file_failed = false;
        if let Work::Read { input, from, .. } = &mut flight.work {
            let answer = match std::mem::replace(&mut **from, From::Unset) {
                From::Helper(handle) => {
                    let (file, result) =
                        handle.join().map_err(|_| damage("helper thread ended"))?;
                    *input = Some(Input::File(file));
                    From::Now(result?)
                }
                answer => answer,
            };
            if let From::Now(result) = &answer {
                helper_ran = true;
                // A helper that returned a format or file error is healthy.
                // Only failures of the helper itself can stop this stage.
                file_failed = match result {
                    HelperResult::Unread(_) => true,
                    HelperResult::Answer(answer) => failed_read(answer.outcome()?),
                    _ => false,
                };
                reason = match result {
                    HelperResult::Timeout => Some("time bound".into()),
                    HelperResult::Died => Some("helper died".into()),
                    HelperResult::Answer(answer)
                        if file_failed && plant("reader-stops-on-corrupt-documents") =>
                    {
                        Some(answer.outcome()?.to_owned())
                    }
                    _ => None,
                };
            }
            **from = answer;
        }
        if helper_ran {
            let mut facts = slice.facts.borrow_mut();
            facts.read += 1;
            facts.failed += u64::from(reason.is_some() || file_failed);
        } else if flight.p.outcome.starts_with("unopened ") {
            slice.facts.borrow_mut().failed += 1;
        }
        if let Some(reason) = reason {
            // A replacement is final even if subsequent failures stop
            // this stage. Make it visible to duplicates in the same window.
            let pending = if matches!(flight.work, Work::Read { relist: true, .. })
                && !plant("attachments-delay-retry")
            {
                self.apply(flight)?;
                None
            } else {
                Some(flight)
            };
            let probing = slice
                .facts
                .borrow()
                .stopped
                .contains_key(&WorkStage::Reading);
            if probing
                || (reason == self.reading_reason
                    && self.reading_failures.len() + 1 >= READING_LIMIT
                    && !plant("run-never-stops-broken-reading"))
            {
                self.reading_reason = reason.clone();
                for failed in std::mem::take(&mut self.reading_failures)
                    .into_iter()
                    .chain([pending])
                    .flatten()
                {
                    if failed.old.waiting_since != 0 {
                        let mut p = failed.old.clone();
                        self.wait_after_try(&mut p);
                        self.put_recheck(&failed.key, &failed.old, &p)?;
                    }
                }
                self.reading_stopped = true;
                slice.stopped_stage(WorkStage::Reading, reason);
                return Ok(());
            }
            if reason != self.reading_reason {
                self.flush_read_failures()?;
                self.reading_reason = reason;
            }
            self.reading_failures.push(pending);
            return Ok(());
        }
        if helper_ran {
            self.flush_read_failures()?;
            slice.retried_stage(WorkStage::Reading);
        }
        self.apply(flight)
    }

    fn flush_read_failures(&mut self) -> Result<()> {
        for failed in std::mem::take(&mut self.reading_failures)
            .into_iter()
            .flatten()
        {
            self.apply(failed)?;
        }
        self.reading_reason.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsr_store::memory::MemoryDisk;

    #[test]
    fn a_quiet_recheck_can_finish_without_a_progress_notice() -> Result<()> {
        let slice = Slice::new(
            crate::RunBounds::default(),
            true,
            1,
            Instant::now(),
            BTreeMap::new(),
            || false,
            |_| Ok(()),
        )?;
        let mut engine = Engine::on_disk_at(
            Arc::new(MemoryDisk::new()),
            Options::default(),
            Some(slice.clone()),
            |_| Ok(()),
        )?;
        let key = model::place_key(1, b"example.txt");
        engine.set_last_check(&key, 1)?;
        let before = engine.writer.commit_number();
        engine.commit(&mut std::io::sink())?;
        assert!(engine.writer.commit_number() > before);
        assert!(!slice.facts().did_work);
        slice.test_expire();
        slice.finished();
        assert_eq!(slice.end(), None);
        Ok(())
    }

    #[test]
    fn waiting_order_is_by_age_then_by_folder_turn() -> Result<()> {
        let slice = Slice::new(
            crate::RunBounds::default(),
            true,
            1,
            Instant::now(),
            BTreeMap::new(),
            || false,
            |_| Ok(()),
        )?;
        let mut engine = Engine::on_disk_at(
            Arc::new(MemoryDisk::new()),
            Options::default(),
            Some(slice),
            |_| Ok(()),
        )?;
        engine.waiting_epoch = 9;
        let pending = Place {
            reader_record: Vec::new(),
            recognition: Default::default(),
            size: 12,
            mtime: 1,
            kind: "text".into(),
            outcome: "waiting".into(),
            seen: true,
            again: false,
            tries: 0,
            deaths: 0,
            attempt: String::new(),
            attempted_fingerprint: Vec::new(),
            served: None,
            waiting_since: 7,
        };
        let mut edited = pending.clone();
        edited.attempted_fingerprint = vec![1; 32];
        decide::whole_version(&mut edited, vec![1; 32], Vec::new(), [0; 2])?;
        let mut vectors = edited.clone();
        vectors.waiting_since = 8;
        vectors
            .served
            .as_mut()
            .ok_or_else(|| damage("fixture"))?
            .meaning = Some(jsr_meaning::State {
            maker: jsr_meaning::MAKER.into(),
            cut: jsr_meaning::cut_version(),
            passages: 1,
            over_limit: 0,
            groups: vec![[2; 32]],
        });
        let mut failed = edited.clone();
        failed.outcome = "unopened reading".into();
        engine.wait_after_try(&mut failed);
        let mut new = pending.clone();
        new.waiting_since = 0;
        for (folder, key, mut p) in [
            (0, "edited", edited),
            (0, "new-a", pending.clone()),
            (0, "vectors", vectors),
            (1, "new-b", pending),
            (0, "failed", failed),
            (1, "newest", new),
        ] {
            p = Place::decode(&p.encode())?;
            engine.plan_read(folder, key.as_bytes(), &mut p)?;
        }
        let order = engine.read_plan.ordered(1);
        let names: Vec<_> = order.iter().map(|(_, key)| key.as_slice()).collect();
        assert_eq!(
            names,
            ["edited", "new-b", "new-a", "vectors", "failed", "newest"].map(str::as_bytes)
        );
        Ok(())
    }

    #[test]
    fn a_first_index_reads_papers_before_photos_and_hidden_folders() {
        let place = |kind: &str, mtime| Place {
            reader_record: Vec::new(),
            recognition: Default::default(),
            size: 12,
            mtime,
            kind: kind.into(),
            outcome: "waiting".into(),
            seen: true,
            again: false,
            tries: 0,
            deaths: 0,
            attempt: String::new(),
            attempted_fingerprint: Vec::new(),
            served: None,
            waiting_since: 7,
        };
        let mut waiting = WaitingFiles::default();
        for (path, kind, mtime) in [
            (".cache/app/notes.txt", "text", 9),
            ("Bilder/IMG_1.jpg", "picture", 8),
            ("Dokumente/Alt.pdf", "pdf", 1),
            ("Dokumente/Neu.pdf", "pdf", 2),
        ] {
            waiting.push(
                0,
                &model::place_key(1, path.as_bytes()),
                &place(kind, mtime),
            );
        }
        let order: Vec<_> = waiting
            .ordered(1)
            .into_iter()
            .map(|(_, key)| String::from_utf8_lossy(&key[10..]).replace('\0', "/"))
            .collect();
        assert_eq!(
            order,
            [
                "Dokumente/Neu.pdf",
                "Dokumente/Alt.pdf",
                "Bilder/IMG_1.jpg",
                ".cache/app/notes.txt"
            ]
        );
    }

    #[test]
    fn the_first_full_reader_opens_the_preferred_folder() -> Result<()> {
        struct Opened(std::cell::RefCell<Vec<Vec<u8>>>);
        impl Source for Opened {
            fn events(
                &self,
                folder: &Folder,
                options: &Options,
            ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
                // Own the one event rather than borrowing a temporary generator.
                let one = GeneratedSource {
                    files: 1,
                    changed: 0,
                };
                let events: Vec<_> = one.events(folder, options)?.collect();
                Ok(Box::new(events.into_iter()))
            }

            fn open(&self, folder: &Folder, path: &[u8]) -> std::io::Result<Input> {
                self.0.borrow_mut().push(folder.path.clone());
                GeneratedSource {
                    files: 1,
                    changed: 0,
                }
                .open(folder, path)
            }
        }
        let order = |chosen: Option<Vec<u8>>| -> Result<Vec<Vec<u8>>> {
            let slice = Slice::new(
                crate::RunBounds::default(),
                false,
                2,
                Instant::now(),
                BTreeMap::new(),
                || false,
                |_| Ok(()),
            )?;
            let mut e = Engine::on_disk_at(
                Arc::new(MemoryDisk::new()),
                Options::default(),
                Some(slice),
                |_| Ok(()),
            )?;
            e.focus = chosen.map(|root| priority::Focus {
                root,
                relative: Vec::new(),
            });
            let source = Opened(std::cell::RefCell::new(Vec::new()));
            e.run(
                &[PathBuf::from("left"), PathBuf::from("right")],
                &source,
                &mut std::io::sink(),
            )?;
            Ok(source.0.into_inner())
        };
        let baseline = order(None)?;
        assert_eq!(baseline.len(), 2, "fixture must open both roots");
        let chosen = baseline[1].clone();
        assert_ne!(baseline[0], chosen);
        assert_eq!(order(Some(chosen.clone()))?.first(), Some(&chosen));
        Ok(())
    }
}
