//! The very last stage of a full personal run: long videos once more, at places between the four
//! that every video was looked at first (README, "Long videos"). What is missing is seen from the
//! looks themselves, so nothing else is kept about it.
use super::looks::{Content, Eyes, FAILURES, FILM, FRAMES, LEAST, Shown, UNDECODED, Work};
use super::*;
use crate::ahead::Class;
use crate::model::place_prefix;
use jsr_scans::film;
use std::time::Instant;

/// Videos with their first looks that this run met: when each was made, its content and its record.
#[derive(Default)]
pub(super) struct Met(BTreeMap<Vec<u8>, (i128, Content, Vec<u8>)>);

/// A video with places nobody has looked at.
struct Long {
    key: Vec<u8>,
    content: Content,
    missing: Vec<u32>,
}

impl Engine {
    /// The walk met a video that has its first looks, or this run just gave it them.
    pub(super) fn meet_scenes(&mut self, key: &[u8], place: &Place) {
        let Some(served) = place.served.as_ref().filter(|_| {
            self.slice.as_ref().is_some_and(|slice| !slice.light) && self.options.look.is_some()
        }) else {
            return;
        };
        if let Ok(content) = Content::try_from(served.fingerprint.as_slice()) {
            let video = (place.mtime, content, served.record.clone());
            self.scenes.0.insert(key.to_vec(), video);
        }
    }

    /// Those with something missing, the newest first, each content once.
    fn long_videos(&self) -> Result<Vec<Long>> {
        let mut met: Vec<_> = self.scenes.0.iter().collect();
        met.sort_by_key(|(key, (time, ..))| (std::cmp::Reverse(*time), *key));
        let mut seen = std::collections::BTreeSet::new();
        let mut long = Vec::new();
        for (key, (_, content, record)) in met {
            if !seen.insert(content) {
                continue;
            }
            let answer = stored_answer(self.writer.reader(), record)?;
            let length = answer.string("field-video")?;
            let seconds = length.and_then(|s| s.strip_prefix("seconds ")?.parse().ok());
            let mut missing = Vec::new();
            for n in FRAMES + 1..=film::frames(seconds.unwrap_or(0.0)) {
                if !self.has_look(*content, n)? {
                    missing.push(n);
                }
            }
            if !missing.is_empty() {
                long.push(Long {
                    key: key.clone(),
                    content: *content,
                    missing,
                });
            }
        }
        Ok(long)
    }

    /// How many places still wait.
    pub(super) fn scenes_left(&self) -> Result<u64> {
        let long = self.long_videos()?;
        Ok(long.iter().map(|one| one.missing.len() as u64).sum())
    }

    /// Whether the slice has nothing more to do here. `turn`: nothing else waits.
    pub(super) fn look_at_scenes(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        eyes: Option<&mut dyn Eyes>,
        turn: bool,
        out: &mut dyn Write,
    ) -> Result<bool> {
        if slice.light {
            return Ok(true);
        }
        let mut waiting = self.long_videos()?;
        self.scenes = Met::default();
        // After a stop the same one isn't tried first again.
        if let Some(prior) = slice.prior_stops.get(&WorkStage::Scenes)
            && !waiting.is_empty()
        {
            let offset = prior.probe_offset(waiting.len());
            waiting.rotate_left(offset);
        }
        let mut left: usize = waiting.iter().map(|one| one.missing.len()).sum();
        let count = |left: usize| slice.meter.borrow_mut().set(Class::Scenes, left as u64);
        count(left);
        let mut done = left == 0;
        if done {
            slice.retried_stage(WorkStage::Scenes);
        }
        if let Some(eyes) = eyes
            && !done
            && (turn || plant("scenes-before-the-rest"))
        {
            slice.work_a_third(WorkStage::Scenes);
            let (work, gone) = self.look_closer(slice, folders, source, eyes, waiting, out)?;
            left = left.saturating_sub(work.kept + gone);
            count(left);
            done = left == 0 || work.why.is_some();
            slice.tried_stage(WorkStage::Scenes, work.kept, work.why.or(work.waits_why));
        }
        if !done {
            slice.part_over();
        }
        slice.facts.borrow_mut().waiting_scenes = left as u64;
        Ok(done)
    }

    /// What came of `waiting`, and how many places are no work of this run any more: their video
    /// went or changed, or nothing here decodes it now.
    fn look_closer(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        eyes: &mut dyn Eyes,
        waiting: Vec<Long>,
        out: &mut dyn Write,
    ) -> Result<(Work, usize)> {
        let mut work = Work::default();
        work.published = Some(Instant::now());
        let (mut gone, mut told) = (0, 0);
        'videos: for long in waiting {
            if slice.stage_over() || slice.stage_left() < LEAST {
                break;
            }
            let all = long.missing.len();
            let place = self.load_place(&long.key)?;
            let met = (place.size, place.mtime);
            let path = model::path_bytes(&long.key)?;
            let input = folders
                .iter()
                .find(|folder| long.key.starts_with(&place_prefix(folder.id)))
                .and_then(|folder| source.open(folder, &path).ok());
            let known = |place: &Place| {
                let served = place.served.as_ref();
                place.kind == FILM && served.is_some_and(|s| s.fingerprint == long.content)
            };
            let Some(input) = input.filter(|_| known(&place)) else {
                gone += all;
                continue;
            };
            let Input::File(file) = &input else {
                gone += all;
                continue;
            };
            if !unchanged(&input, met)? {
                gone += all;
                continue;
            }
            if work.lost >= UNDECODED {
                gone += all;
                continue;
            }
            if let Err(why) = eyes.film(file.try_clone()?)? {
                work.waits(why);
                gone += all;
                continue;
            }
            for (done, n) in long.missing.into_iter().enumerate() {
                if slice.stage_over() || slice.stage_left() < LEAST {
                    break 'videos;
                }
                let shown = eyes.frame(n)?;
                // Its program went away, or it was written to: this frame is not of that content.
                if shown == Shown::Changed
                    || !unchanged(&input, met)? && !plant("scenes-keep-changed-frames")
                {
                    gone += all - done;
                    break;
                }
                self.take_picture(&mut work, long.content, Some(n), shown)?;
                if work.ready.len() >= eyes.at_once() && !self.ask_model(slice, eyes, &mut work)? {
                    break 'videos;
                }
                slice.did(Class::Scenes, work.kept - told);
                told = work.kept;
                // Every frame of one video may fail, and then it is one content only.
                if work.failed.len() >= 2 * FAILURES {
                    break 'videos;
                }
                self.publish(&mut work, out)?;
            }
        }
        if !work.ready.is_empty() && !slice.interrupted() {
            self.ask_model(slice, eyes, &mut work)?;
        }
        slice.did(Class::Scenes, work.kept - told);
        slice.work(WorkStage::Scenes, 1);
        self.commit(out)?;
        Ok((work, gone))
    }
}
