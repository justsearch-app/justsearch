//! Files a person asked to have read next. They only change the order of what waits anyway:
//! each is looked up among the places the walk of the chosen folders left in the index, and
//! opened as every other one. What isn't there is passed over.
use super::*;
use std::collections::BTreeSet;

/// What was asked for, and whom to tell how much of it waited before and still waits.
pub(crate) struct Asked {
    /// A chosen folder and the way from there, as the index has them.
    pub files: Vec<(Vec<u8>, Vec<u8>)>,
    /// Nothing else is read in this run: the computer is on battery.
    pub only: bool,
    pub answer: Box<dyn Fn(u64, u64)>,
}

impl Engine {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_asked<D: jsr_scans::Drawer<File>, R: jsr_scans::Recognizer>(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        now: i128,
        pending: &mut VecDeque<(usize, Vec<u8>)>,
        drawer: &D,
        session: &mut jsr_scans::Session<R>,
        out: &mut dyn Write,
    ) -> Result<()> {
        let Some(asked) = slice.asked.take() else {
            return Ok(());
        };
        if slice.light || slice.interrupted() {
            return Ok(());
        }
        let mut keys = BTreeSet::new();
        for (root, path) in &asked.files {
            let Some(folder) = folders.iter().find(|folder| folder.path == *root) else {
                continue;
            };
            let key = model::place_key(folder.id, path);
            if self.writer.reader().get(&key)?.is_some() {
                keys.insert(key);
            }
        }
        let before = self.asked_left(&keys)?;
        if before != 0 {
            let (mut first, rest): (VecDeque<_>, VecDeque<_>) =
                pending.drain(..).partition(|(_, key)| keys.contains(key));
            *pending = rest;
            if !first.is_empty() {
                slice.work(WorkStage::Reading, 1);
                let mut none = |_: &mut Self, _: Duration, _: &mut dyn Write| Ok(());
                self.read_slice(folders, source, now, &mut first, false, &mut none, out)?;
                while let Some(one) = first.pop_back() {
                    pending.push_front(one);
                }
            }
            // A reader that stopped in an earlier run is tried again by its own stage.
            let broken = |stage| slice.prior_stops.contains_key(&stage);
            let mut scans = false;
            for key in &keys {
                scans |= self.load_place(key)?.recognition.waiting != 0;
            }
            if scans && !broken(WorkStage::Recognition) && self.ready_to_read(slice, session)? {
                slice.work(WorkStage::Recognition, 1);
                self.only = Some(keys.clone());
                let read = self.recognize_all(folders, source, drawer, session, false, out);
                self.only = None;
                read?;
            }
            if !broken(WorkStage::Listening) {
                self.hear_asked(slice, folders, source, &keys, out)?;
            }
        }
        (asked.answer)(before, self.asked_left(&keys)?);
        if asked.only {
            slice.end_early();
        }
        Ok(())
    }

    /// How much of them still waits: files to read or to hear, and pages of scans.
    fn asked_left(&self, keys: &BTreeSet<Vec<u8>>) -> Result<u64> {
        let mut left = 0;
        for key in keys {
            // Gone since: nothing waits any more.
            let Some(row) = self.writer.reader().get(key)? else {
                continue;
            };
            let place = Place::decode(&row)?;
            left += place.recognition.waiting
                + u64::from(place.outcome == "waiting")
                + u64::from(self.sounds.waits(key));
        }
        Ok(left)
    }
}
