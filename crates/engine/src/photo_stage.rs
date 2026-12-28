//! The very last stage of a full personal run: photographed pages Tesseract has read are looked at
//! once more by the program's own reader, where that is there too (README, "Photographed pages").
use super::*;
use crate::ahead::Class;
use crate::scan_error;
use jsr_scans::{Drawer, Looked, Recognizer, Session};
use std::time::Duration;

/// A picture this run met that Tesseract is done with.
struct Photo {
    time: i128,
    content: [u8; 32],
    /// The maker of its text, if that is the own reader's.
    own: Option<String>,
}
/// By their places.
#[derive(Default)]
pub(super) struct Met(BTreeMap<Vec<u8>, Photo>);

/// With less than this left, another photo is not begun: some seconds each, and the reader takes
/// one to load.
const LEAST: Duration = Duration::from_secs(10);
/// The reader failed on this many photos in a row: it is the reader, not they.
const FAILURES: usize = 3;

impl Engine {
    /// The walk or a reading met this place, as it is now.
    pub(super) fn meet_photo(&mut self, key: &[u8], p: &Place) {
        if self.options.second.is_none()
            || p.kind != "picture"
            || self.slice.as_ref().is_none_or(|slice| slice.light)
        {
            return;
        }
        let content = p.reader_record.get(..32).and_then(|c| c.try_into().ok());
        let (Some(content), true) = (
            content,
            p.seen
                && p.recognition.waiting == 0
                && p.recognition.recognized + p.recognition.failed == 1
                && p.outcome != "waiting"
                && !failed_read(&p.outcome),
        ) else {
            self.photos.0.remove(key);
            return;
        };
        let own = p.recognition.served.keys().next();
        let photo = Photo {
            time: p.mtime,
            content,
            own: own.filter(|m| !jsr_record::cheap_maker(m)).cloned(),
        };
        self.photos.0.insert(key.to_vec(), photo);
    }

    /// The languages of the second look: those chosen for Tesseract, if the own reader can write
    /// them all. One it can't write would be read as other letters.
    pub(super) fn photo_languages(&self) -> Option<String> {
        self.options.second.as_ref()?;
        let chosen = self.options.language.clone().filter(|l| !l.is_empty())?;
        let writes = jsr_scans::scan_model::writes;
        (self.options.route == jsr_scans::Route::Cheap
            && writes(&chosen)
            && self.wanted_languages.iter().all(|l| writes(l)))
        .then_some(chosen)
    }

    fn photo_waits(&self, photo: &Photo, maker: Option<&str>) -> Result<bool> {
        if photo.own.is_some() && (maker.is_none() || photo.own.as_deref() == maker) {
            return Ok(false);
        }
        let row = jsr_scans::photo_key(&photo.content);
        Ok(!jsr_scans::photo_settled(
            self.writer.reader().get(&row)?.as_deref(),
        ))
    }

    /// How many of them do, where all is there to read them.
    pub(super) fn photos_left(&self) -> Result<u64> {
        let mut left = 0;
        if !self.photos_wait()? {
            return Ok(left);
        }
        for photo in self.photos.0.values() {
            left += u64::from(self.photo_waits(photo, None)?);
        }
        Ok(left)
    }

    /// Whether a photo this run met may still wait. The languages may not be known yet.
    pub(super) fn photos_wait(&self) -> Result<bool> {
        if !self
            .wanted_languages
            .iter()
            .all(|l| jsr_scans::scan_model::writes(l))
        {
            return Ok(false);
        }
        for photo in self.photos.0.values() {
            if self.photo_waits(photo, None)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the slice has nothing more to do here. `turn`: everything else has been read.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_photos_again<D: Drawer<File>, R: Recognizer>(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        drawer: &D,
        session: &mut Session<R>,
        turn: bool,
        out: &mut dyn Write,
    ) -> Result<bool> {
        let met = std::mem::take(&mut self.photos).0;
        if slice.light {
            return Ok(true);
        }
        let Some(languages) = self.photo_languages() else {
            slice.retried_stage(WorkStage::Photos);
            slice.meter.borrow_mut().set(Class::Photos, 0);
            return Ok(true);
        };
        let maker = jsr_scans::photo_maker(&languages);
        let mut waiting = Vec::new();
        for (key, photo) in met {
            if self.photo_waits(&photo, Some(&maker))? {
                waiting.push((std::cmp::Reverse(photo.time), key));
            }
        }
        waiting.sort_unstable();
        // After a stop the same ones aren't tried first again.
        if let Some(prior) = slice.prior_stops.get(&WorkStage::Photos)
            && !waiting.is_empty()
        {
            let offset = prior.probe_offset(waiting.len());
            waiting.rotate_left(offset);
        }
        let mut left = waiting.len();
        let mut done = left == 0;
        let count = |left: usize| slice.meter.borrow_mut().set(Class::Photos, left as u64);
        count(left);
        if done && !plant("photo-pages-stop-outlives-the-last") {
            slice.retried_stage(WorkStage::Photos);
        }
        let turn = turn || plant("photo-pages-before-the-rest");
        if !done && turn {
            slice.work_a_third(WorkStage::Photos);
            let (settled, stopped) = self.photos_by_turns(
                slice, folders, source, drawer, session, waiting, &languages, out,
            )?;
            left -= settled;
            count(left);
            done = left == 0 || stopped.is_some();
            slice.tried_stage(WorkStage::Photos, settled, stopped);
        }
        // Without a turn the time was over, or what comes first can't go on: another run can't either.
        if !done && (turn || plant("photo-pages-ask-for-run-after-run")) {
            slice.part_over();
        }
        slice.facts.borrow_mut().waiting_photos = left as u64;
        Ok(done)
    }

    /// Whether pages wait that a run could read now, not only some on a drive that is away.
    pub(super) fn scans_in_reach(&self, folders: &[Folder]) -> Result<bool> {
        // Asked for the photos' turn: without one that waits the pages needn't be gone through.
        if !self.scans_due()
            || self.photos.0.is_empty()
            || plant("photo-pages-wait-for-what-is-away")
        {
            return Ok(self.scans_due());
        }
        let options = self.options.scans();
        let reader = self.writer.reader();
        for folder in folders {
            let start = model::pages_key(&model::place_prefix(folder.id));
            let mut rows = Page::new(start.clone(), model::end(&start));
            while let Some((row, _)) = rows.next(reader)? {
                let place = reader.get(&row[1..])?;
                let place = Place::decode(&place.ok_or_else(|| damage("a place with pages"))?)?;
                if ledger::scan_due(&place, &options) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// How many of them are settled, and why the stage stopped if it did.
    #[allow(clippy::too_many_arguments)]
    fn photos_by_turns<D: Drawer<File>, R: Recognizer>(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        drawer: &D,
        session: &mut Session<R>,
        waiting: Vec<(std::cmp::Reverse<i128>, Vec<u8>)>,
        languages: &str,
        out: &mut dyn Write,
    ) -> Result<(usize, Option<String>)> {
        slice.begins()?;
        let options = self.options.second_reader();
        let mut settled = 0;
        // One that runs out of time takes long, and that is counted. Where the reader ended, it
        // may be the reader: counted only once it worked on another photo, if they are few, or
        // when the stage stopped for it in several runs.
        let mut failed: Vec<jsr_scans::Failed> = Vec::new();
        let mut in_a_row = 0;
        let mut stopped = None;
        for (_, key) in waiting {
            if slice.interrupted() || slice.stage_left() < LEAST && !plant("photo-pages-too-late") {
                break;
            }
            let folder = folders
                .iter()
                .find(|folder| key.starts_with(&model::place_prefix(folder.id)));
            let (Some(folder), Some(row)) = (folder, self.writer.reader().get(&key)?) else {
                settled += 1;
                continue;
            };
            let place = Place::decode(&row)?;
            let looked = self.look_again(
                folder, &key, place, source, drawer, session, &options, languages, out,
            )?;
            match looked {
                Looked::Better { read } | Looked::Kept { read } => {
                    settled += 1;
                    slice.did(Class::Photos, 1);
                    if read {
                        in_a_row = 0;
                        self.count_photos(&mut failed)?;
                    }
                }
                // The next walk says what it is now.
                Looked::Later => settled += 1,
                Looked::Unavailable(why) => {
                    stopped = Some(why);
                    break;
                }
                Looked::Failed(failure) => {
                    let why = failure.reason;
                    slice.facts.borrow_mut().failed += 1;
                    in_a_row += 1;
                    if failure.timeout && !plant("photo-pages-slow-one-never-counted") {
                        self.count_photos(&mut vec![failure])?;
                    } else {
                        failed.push(failure);
                    }
                    if in_a_row >= FAILURES && !plant("photo-pages-never-stop") {
                        stopped = Some(why.to_owned());
                        break;
                    }
                }
            }
        }
        let prior = slice.prior_stops.get(&WorkStage::Photos);
        let often = prior.is_some_and(|prior| prior.runs >= FAILURES);
        if stopped.is_none() || often || plant("photo-pages-blamed-for-the-reader") {
            self.count_photos(&mut failed)?;
        }
        session.close().map_err(scan_error)?;
        // The table's upkeep was put off by the commits before this one.
        slice.work(WorkStage::Photos, 1);
        self.commit(out)?;
        Ok((settled, stopped))
    }

    fn count_photos(&mut self, failed: &mut Vec<jsr_scans::Failed>) -> Result<()> {
        for failure in failed.drain(..) {
            self.writer.put(&failure.key, &failure.counts)?;
            self.dirty = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod photo_stage_tests;
