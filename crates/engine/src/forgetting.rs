//! What no place names any more is kept for a while and then forgotten: a deleted file, an
//! earlier version of a changed one, a folder that was taken out. Only for the personal index;
//! an index of the person's own making keeps everything until `jsr forget`.
//!
//! A place that is only not seen now (an unplugged drive, a folder that can't be read) still
//! names its content, so nothing of it is ever noted here.
use super::*;
use std::collections::BTreeSet;

const DAY: u64 = 86_400_000;
/// A file that comes back or moves within this time is not read again.
const WAIT: u64 = 7 * DAY;
/// Where so many went at once, a synchronised folder may only have been signed out.
const MANY: usize = 100;
const LONG_WAIT: u64 = 30 * DAY;
/// Free space left over beside everything the clean-up may write anew.
const ROOM: u64 = 64 << 20;

/// One row for each content without a place: programs before this one leave these rows alone.
const NOTES: (&[u8], &[u8]) = (b"x", b"y");
const STATE: &[u8] = b"X";
/// A listed file whose bytes are not on this computer now, and the content it had here.
const ELSEWHERE: (&[u8], &[u8]) = (b"y", b"z");
/// A place that serves an earlier version of its file, which the person asked to forget: what
/// it was read from. It goes as soon as the file is read anew.
const ASKED: (&[u8], &[u8]) = (b"z", b"{");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Why {
    /// An earlier version of a file that is still there, or what an earlier program left.
    Replaced,
    Deleted,
    ManyDeleted,
    TakenOut,
    /// Pieces of a recording or a video that is still being heard or looked at.
    Unfinished,
}

/// The file a content was last read from.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Gone {
    /// Its place; empty where a program before this one left the content.
    place: Vec<u8>,
    size: u64,
    mtime: i128,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Note {
    since: u64,
    why: Why,
    file: Gone,
}

fn note_key(fingerprint: &[u8]) -> Vec<u8> {
    [NOTES.0, fingerprint].concat()
}

impl Gone {
    fn row(fingerprint: &[u8], size: u64, mtime: i128) -> Vec<u8> {
        let mut e = Encoder::default();
        e.b(fingerprint);
        e.n(size);
        e.time(mtime);
        e.0
    }

    /// The file as it was when what the place serves was read.
    fn of(place: &[u8], p: &Place) -> Self {
        let earlier = p.serves_earlier().map(|s| (s.size, s.mtime));
        let (size, mtime) = earlier.unwrap_or((p.size, p.mtime));
        Self {
            place: place.to_vec(),
            size,
            mtime,
        }
    }
}

impl Note {
    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::default();
        e.n(self.since);
        e.n(match self.why {
            Why::Replaced => 0,
            Why::ManyDeleted => 1,
            Why::TakenOut => 2,
            Why::Deleted => 3,
            Why::Unfinished => 4,
        });
        e.b(&self.file.place);
        e.n(self.file.size);
        e.time(self.file.mtime);
        e.0
    }

    fn decode(bytes: &[u8], now: u64) -> Result<Self> {
        let mut d = Decoder(bytes);
        let note = Self {
            // A clock that was ahead must not keep a text for years.
            since: d.n()?.min(now),
            why: match d.n()? {
                1 => Why::ManyDeleted,
                2 => Why::TakenOut,
                3 => Why::Deleted,
                4 => Why::Unfinished,
                _ => Why::Replaced,
            },
            file: Gone {
                place: d.b()?,
                size: d.n()?,
                mtime: d.time()?,
            },
        };
        d.done()?;
        Ok(note)
    }

    fn due(&self, now: u64) -> bool {
        let wait = match self.why {
            Why::TakenOut => 0,
            Why::ManyDeleted if !plant("many-gone-wait-like-one") => LONG_WAIT,
            Why::Unfinished => LONG_WAIT,
            _ => WAIT,
        };
        now >= self.since.saturating_add(wait) || plant("forgets-without-waiting")
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct State {
    looked: u64,
    cleaned: u64,
    /// Since when words of files that are gone may stand in the index; 0 for none.
    unclean: u64,
    /// Records were removed and the files that held them are not all written anew.
    unfinished: bool,
    taken_out: bool,
}

impl State {
    fn read(reader: &Reader, now: u64) -> Result<Self> {
        let Some(bytes) = reader.get(STATE)? else {
            return Ok(Self::default());
        };
        let mut d = Decoder(&bytes);
        let state = Self {
            // A time ahead of the clock says nothing; a long time ago lets both happen again.
            looked: Some(d.n()?).filter(|at| *at <= now).unwrap_or(1),
            cleaned: Some(d.n()?).filter(|at| *at <= now).unwrap_or(1),
            unclean: d.n()?.min(now),
            unfinished: d.n()? != 0,
            taken_out: d.n()? != 0,
        };
        d.done()?;
        Ok(state)
    }

    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::default();
        e.n(self.looked);
        e.n(self.cleaned);
        e.n(self.unclean);
        e.n(u64::from(self.unfinished));
        e.n(u64::from(self.taken_out));
        e.0
    }
}

/// What a run is asked to forget, and what came of it.
#[derive(Clone, Debug, Default)]
pub struct Forgetting {
    /// The person asked: everything without a place, whatever it still had to wait.
    pub now: bool,
    /// Nothing is read in this run.
    pub only: bool,
    /// Free bytes beside the index, where they are known.
    pub free: Option<u64>,
    /// Contents removed in this run.
    pub contents: u64,
    /// Nothing that was due is left, in no file of the index.
    pub finished: bool,
    /// Texts asked for that stay until a file is read: one that changed and still has its earlier
    /// text, or one that may be the file that is gone from its old place.
    pub unread: u64,
}

/// Milliseconds since 1970. Tests of a planted build are days ahead.
pub fn time_now() -> u64 {
    let now = slice_work::check_time();
    #[cfg(feature = "planted")]
    if let Some(days) = std::env::var("JSR_TEST_DAYS_LATER")
        .ok()
        .and_then(|days| days.parse::<u64>().ok())
    {
        return now + days * DAY;
    }
    now
}

/// Whether the place a content was last at belongs to nothing that is chosen now.
fn taken_out(source: &dyn Source, chosen: &[Folder], file: &Gone) -> Result<bool> {
    if file.place.is_empty() {
        return Ok(false);
    }
    let folder = chosen
        .iter()
        .find(|folder| file.place.starts_with(&model::place_prefix(folder.id)));
    Ok(match folder {
        Some(folder) => source.excludes(folder, &model::path_bytes(&file.place)?),
        None => true,
    })
}

/// The times, first and last and in order, between which so many files went within a week that it
/// may have been one event. Each week is looked at, however long ago: the computer may have been off.
fn many_within_a_week<'a>(notes: impl Iterator<Item = &'a Note>, now: u64) -> Vec<(u64, u64)> {
    let mut gone: Vec<_> = notes
        .filter(|note| matches!(note.why, Why::Deleted | Why::ManyDeleted))
        .filter(|note| now - note.since < WAIT || !plant("many-gone-counted-in-this-week-only"))
        .map(|note| note.since)
        .collect();
    gone.sort_unstable();
    let mut many: Vec<(u64, u64)> = Vec::new();
    for week in gone.windows(MANY) {
        let (first, last) = (week[0], week[MANY - 1]);
        if last - first >= WAIT {
            continue;
        }
        match many.last_mut() {
            Some(before) if first <= before.1 => before.1 = last,
            _ => many.push((first, last)),
        }
    }
    many
}

fn within(many: &[(u64, u64)], at: u64) -> bool {
    let next = many.partition_point(|(first, _)| *first <= at);
    next > 0 && at <= many[next - 1].1
}

/// The sizes of files no run has opened as they are now. A file with a content that is gone from
/// its place has its size, whatever its name and time: only then may it be one of these.
#[derive(Default)]
struct Unopened {
    waiting: BTreeSet<u64>,
    /// Those a run tried and couldn't open, or that are out of reach.
    tried: BTreeSet<u64>,
}

impl Unopened {
    fn may_be(&self, note: &Note, now: u64) -> bool {
        // A program before this one left the content, and its size is not known here.
        let any = note.file.place.is_empty();
        let one_of =
            |files: &BTreeSet<u64>| any && !files.is_empty() || files.contains(&note.file.size);
        // What can't be opened, is out of reach or can't be told holds nothing back for ever.
        let long = note.due(now.saturating_sub(WAIT));
        (!any || !long) && one_of(&self.waiting) || !long && one_of(&self.tried)
    }
}

/// Contents the files had before they were changed, newest first, by the place of the file.
pub(super) fn replaced_contents(reader: &Reader) -> Result<BTreeMap<Vec<u8>, Vec<Vec<u8>>>> {
    let mut found: BTreeMap<Vec<u8>, Vec<(u64, Vec<u8>)>> = BTreeMap::new();
    let mut notes = Page::new(NOTES.0.to_vec(), NOTES.1.to_vec());
    while let Some((key, bytes)) = notes.next(reader)? {
        let note = Note::decode(&bytes, u64::MAX)?;
        if note.why == Why::Replaced && !note.file.place.is_empty() {
            let versions = found.entry(note.file.place).or_default();
            versions.push((note.since, key[1..].to_vec()));
        }
    }
    Ok(found
        .into_iter()
        .map(|(place, mut versions)| {
            versions.sort_unstable_by(|a, b| b.cmp(a));
            (
                place,
                versions.into_iter().map(|(_, content)| content).collect(),
            )
        })
        .collect())
}

impl Engine {
    /// Remove the files of earlier states of the index that no program holds open any more.
    /// False while one does.
    pub fn let_go(&mut self) -> Result<bool> {
        self.writer.clean()
    }

    fn clock(&self) -> u64 {
        self.options
            .now
            .map_or_else(time_now, |now| u64::try_from(now / 1_000_000).unwrap_or(0))
    }

    /// Notes go with the commit that takes a content its last place, or gives it one again.
    pub(super) fn note_places(&mut self) -> Result<()> {
        let now = self.clock();
        let mut taken_out = false;
        for (fingerprint, lost) in std::mem::take(&mut self.lost) {
            let Some(content) = self.contents.get(&fingerprint) else {
                continue;
            };
            let (why, file) = match lost {
                Some(lost) if content.count == 0 && content.records > 0 => lost,
                None if content.count > 0 => {
                    self.writer.delete(&note_key(&fingerprint))?;
                    continue;
                }
                _ => continue,
            };
            // Asked for while its file was not read anew yet: it goes without a further wait.
            let asked = self.writer.reader().get(&[ASKED.0, &file.place].concat())?;
            let version = Gone::row(&fingerprint, file.size, file.mtime);
            let why = if asked == Some(version) && !plant("asked-forgets-who-asked") {
                Why::TakenOut
            } else {
                why
            };
            taken_out |= why == Why::TakenOut;
            let since = now;
            let note = Note { since, why, file };
            self.writer.put(&note_key(&fingerprint), &note.encode())?;
        }
        if taken_out {
            let mut state = State::read(self.writer.reader(), now)?;
            if !state.taken_out {
                state.taken_out = true;
                self.writer.put(STATE, &state.encode())?;
            }
        }
        Ok(())
    }

    /// A content lost its last place, or has one again (`None`).
    pub(super) fn content_moved(&mut self, fingerprint: &[u8], lost: bool) {
        if self.personal_form && (!lost || self.losing.is_some()) {
            let file = self.losing.clone().filter(|_| lost);
            self.lost.insert(fingerprint.to_vec(), file);
        }
    }

    /// Removes a place for a reason: deleted, on a drive that was swapped, or taken out.
    pub(super) fn remove_for(&mut self, why: Why, key: &[u8], old: &Place) -> Result<()> {
        self.lose(why, key, old);
        let removed = self.remove(key, old);
        self.losing = None;
        removed
    }

    /// The content this place serves goes from it, for this reason.
    pub(super) fn lose(&mut self, why: Why, key: &[u8], old: &Place) {
        self.losing = Some((why, Gone::of(key, old)));
    }

    /// The file is listed and its bytes are elsewhere: what was read of it is not given up.
    pub(super) fn keep_for_elsewhere(&mut self, key: &[u8], old: &Place) -> Result<()> {
        let content = old.served.as_ref().map(|s| s.fingerprint.clone());
        let content = content.or_else(|| old.reader_record.get(..32).map(<[u8]>::to_vec));
        if let Some(content) = content.filter(|_| self.personal_form)
            && !plant("online-only-is-given-up")
        {
            self.writer.put(&[ELSEWHERE.0, key].concat(), &content)?;
        }
        Ok(())
    }

    /// After a walk that ended: note what has no place, and forget what has waited long enough.
    /// Everything stops between two steps when the slice is over; the next run goes on.
    pub(super) fn forget_gone(&mut self, source: &dyn Source) -> Result<()> {
        // A light run only looks at the folders; what they lost is noted with that.
        let light = self.slice.as_ref().is_some_and(|slice| slice.light);
        if !self.personal_form
            || self.interrupted()
            || light && !self.forgetting.now
            || plant("nothing-is-forgotten")
        {
            return Ok(());
        }
        // The rows of this run's walk first: what is looked at below is what is committed.
        self.dirty |= self.bookkeeping;
        self.commit(&mut std::io::sink())?;
        let worked = self.slice.as_ref().map(|s| s.facts.borrow().did_work);
        let cleaning = self.look_and_forget(source)?;
        // To look for what is gone once a day is no work anybody waited for: the run still
        // ends with nothing to do.
        if let (Some(slice), Some(worked), false) = (&self.slice, worked, cleaning)
            && !plant("a-look-counts-as-work")
        {
            slice.facts.borrow_mut().did_work = worked;
        }
        Ok(())
    }

    /// Whether something was cleaned up, to its end or not.
    fn look_and_forget(&mut self, source: &dyn Source) -> Result<bool> {
        let now = self.clock();
        let before = State::read(self.writer.reader(), now)?;
        let mut state = before.clone();
        let asked = self.forgetting.now;
        if asked {
            self.ask_for_earlier()?;
        }
        let any_note = !self
            .writer
            .reader()
            .range(Some(NOTES.0), Some(NOTES.1), 1)?
            .is_empty();
        let marked = pieces::any_marked(self.writer.reader())?;
        if self.summary.held_records == 0 && !any_note && !marked && !state.unfinished {
            self.forgetting.finished = true;
            if state.looked == 0 {
                state.looked = now;
                // Only with a commit made for something else: a table of its own would be opened by
                // every check after, and a check with nothing to do stays one.
                self.writer.put(STATE, &state.encode())?;
            }
            return Ok(false);
        }
        // What waits for room on the disk is not looked for again by each check until there is some.
        if !asked
            && now - state.looked < DAY
            && !self.room_to_clean()?
            && !plant("forgetting-without-room-looks-each-time")
        {
            return Ok(false);
        }
        if asked || state.taken_out || now - state.looked >= DAY {
            // Every place is looked at for this: once a day, not in every quiet check.
            let unheard = self.unheard_waits()?;
            self.note_what_is_gone(now, unheard)?;
            state.looked = now;
            if state.unclean == 0 {
                state.unclean = now.max(1);
            }
        }
        let mut unopened = None;
        let chosen = folders(self.writer.reader())?;
        let mut due = Vec::new();
        let mut taken_out_left = false;
        let mut taken_out_due = false;
        let mut notes = Page::new(NOTES.0.to_vec(), NOTES.1.to_vec());
        while let Some((key, bytes)) = notes.next(self.writer.reader())? {
            let mut note = Note::decode(&bytes, now)?;
            // Of a folder that was taken out also its deleted files and earlier versions go,
            // and nothing of another one.
            if matches!(note.why, Why::Replaced | Why::Deleted | Why::ManyDeleted)
                && (taken_out(source, &chosen, &note.file)?
                    || state.taken_out && plant("taken-out-takes-every-folder-along"))
                && !plant("taken-out-leaves-earlier-versions")
            {
                note.why = Why::TakenOut;
            }
            let due_now = asked && note.why != Why::Unfinished || note.due(now);
            // One of the files no run has opened yet may be this one, under another name.
            let moved = due_now
                && match &unopened {
                    Some(files) => files,
                    None => unopened.insert(self.unopened_files()?),
                }
                .may_be(&note, now)
                && !plant(if asked {
                    "asked-ignores-a-move"
                } else {
                    "taken-out-goes-before-its-new-place"
                });
            if moved {
                // It goes as soon as that file was opened and is another one.
                if asked {
                    self.forgetting.unread += 1;
                    note.why = Why::TakenOut;
                    self.writer.put(&key, &note.encode())?;
                    self.staged_note()?;
                }
                taken_out_left |= note.why == Why::TakenOut;
            } else if due_now {
                taken_out_due |= note.why == Why::TakenOut;
                due.push(key[1..].to_vec());
            } else {
                taken_out_left |= note.why == Why::TakenOut;
            }
        }
        state.taken_out = taken_out_left || taken_out_due;
        let rested = now - state.cleaned >= WAIT;
        let words_due = state.unclean != 0 && now - state.unclean >= WAIT;
        let clean =
            asked || state.unfinished || taken_out_due || rested && (!due.is_empty() || words_due);
        if !clean || !self.room_to_clean()? {
            self.save_state(&before, &state)?;
            return Ok(false);
        }
        if let Some(slice) = &self.slice {
            slice.work(WorkStage::Removing, 1);
            slice.facts.borrow_mut().did_work = true;
        }
        state.unfinished = true;
        self.save_state(&before, &state)?;
        for fingerprint in due {
            if self.stop_here() {
                self.commit(&mut std::io::sink())?;
                return Ok(true);
            }
            self.forget_content(&fingerprint)?;
            if self.staged >= self.options.walk_batch {
                self.commit(&mut std::io::sink())?;
            }
        }
        self.commit(&mut std::io::sink())?;
        if !self.write_anew()? {
            return Ok(true);
        }
        let unfinished = state.clone();
        state.unfinished = false;
        state.cleaned = now;
        state.taken_out = taken_out_left;
        state.unclean = 0;
        self.save_state(&unfinished, &state)?;
        self.forgetting.finished = true;
        Ok(true)
    }

    /// Whether to stop between two steps of the clean-up.
    fn stop_here(&mut self) -> bool {
        #[cfg(test)]
        if let Some(left) = &mut self.stop_forgetting_after {
            if *left == 0 {
                return true;
            }
            *left -= 1;
        }
        self.interrupted()
    }

    fn save_state(&mut self, before: &State, state: &State) -> Result<()> {
        if before != state {
            self.writer.put(STATE, &state.encode())?;
            self.dirty = true;
        }
        self.commit(&mut std::io::sink())
    }

    /// A note for each content without a place, and none for one that has a place again.
    fn note_what_is_gone(&mut self, now: u64, unheard: bool) -> Result<()> {
        let mut elsewhere = BTreeSet::new();
        let mut rows = Page::new(ELSEWHERE.0.to_vec(), ELSEWHERE.1.to_vec());
        while let Some((key, content)) = rows.next(self.writer.reader())? {
            let place = self.writer.reader().get(&key[1..])?;
            let place = place.map(|bytes| Place::decode(&bytes)).transpose()?;
            if place.is_some_and(|p| p.outcome == model::OFFLINE) {
                elsewhere.insert(content);
            } else {
                self.writer.delete(&key)?;
                self.staged_note()?;
            }
        }
        let mut rows = Page::new(ASKED.0.to_vec(), ASKED.1.to_vec());
        while let Some((key, version)) = rows.next(self.writer.reader())? {
            let place = self.writer.reader().get(&key[1..])?;
            let place = place.map(|bytes| Place::decode(&bytes)).transpose()?;
            let earlier = place.as_ref().and_then(Place::serves_earlier);
            if earlier.map(|s| Gone::row(&s.fingerprint, s.size, s.mtime)) != Some(version) {
                self.writer.delete(&key)?;
                self.staged_note()?;
            }
        }
        let mut noted = BTreeMap::new();
        let mut notes = Page::new(NOTES.0.to_vec(), NOTES.1.to_vec());
        while let Some((key, bytes)) = notes.next(self.writer.reader())? {
            // One made while the clock was ahead counts from today.
            noted.insert(key[1..].to_vec(), (Note::decode(&bytes, now)?, bytes));
        }
        let many = many_within_a_week(noted.values().map(|(note, _)| note), now);
        let mut contents = Page::new(b"c".to_vec(), b"d".to_vec());
        while let Some((key, bytes)) = contents.next(self.writer.reader())? {
            let fingerprint = &key[1..];
            if Content::decode(&bytes)?.count != 0 || elsewhere.contains(fingerprint) {
                continue;
            }
            let (mut note, was) = noted.remove(fingerprint).unwrap_or((
                Note {
                    since: now,
                    why: Why::Replaced,
                    file: Gone::default(),
                },
                Vec::new(),
            ));
            if note.why == Why::Deleted && within(&many, note.since) {
                note.why = Why::ManyDeleted;
            }
            if unheard && self.half_heard(fingerprint)? {
                note.why = Why::Unfinished;
            } else if note.why == Why::Unfinished {
                note.why = Why::Replaced;
            }
            let row = note.encode();
            if row != was {
                self.writer.put(&note_key(fingerprint), &row)?;
                self.staged_note()?;
            }
        }
        for fingerprint in noted.into_keys() {
            self.writer.delete(&note_key(&fingerprint))?;
            self.staged_note()?;
        }
        self.commit(&mut std::io::sink())
    }

    /// The person asked: earlier versions that places still serve, for their files were not read
    /// anew, go as soon as they are.
    fn ask_for_earlier(&mut self) -> Result<()> {
        if plant("asked-ignores-a-change") {
            return Ok(());
        }
        let mut places = Page::new(b"p".to_vec(), b"q".to_vec());
        while let Some((key, bytes)) = places.next(self.writer.reader())? {
            let place = Place::decode(&bytes)?;
            let Some(earlier) = place.serves_earlier() else {
                continue;
            };
            let version = Gone::row(&earlier.fingerprint, earlier.size, earlier.mtime);
            self.writer.put(&[ASKED.0, &key].concat(), &version)?;
            self.forgetting.unread += 1;
            self.staged_note()?;
        }
        self.commit(&mut std::io::sink())
    }

    /// Whether a recording or a video still waits for its stage. Its minutes are kept one by
    /// one, long before a place names them.
    fn unheard_waits(&self) -> Result<bool> {
        self.any_place(|e, key, p| e.waits_unheard(key, p))
    }

    fn waits_unheard(&self, key: &[u8], p: &Place) -> Result<bool> {
        let path = model::path_bytes(key)?;
        Ok(p.kind == "unread-kind"
            && ((self.options.listen.is_some() && jsr_listen::is_sound(&path, p.size))
                || (self.options.look.is_some() && jsr_scans::film::is_film(&path, p.size))))
    }

    /// Whether nothing but such pieces is kept of a content.
    fn half_heard(&self, fingerprint: &[u8]) -> Result<bool> {
        if plant("half-heard-is-forgotten") {
            return Ok(false);
        }
        for key in self.writer.reader().record_keys(fingerprint)? {
            if !matches!(jsr_record::key_kind(&key)?.0, "heard" | "look") {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn any_place(&self, is: impl Fn(&Self, &[u8], &Place) -> Result<bool>) -> Result<bool> {
        let mut places = Page::new(b"p".to_vec(), b"q".to_vec());
        while let Some((key, bytes)) = places.next(self.writer.reader())? {
            if is(self, &key, &Place::decode(&bytes)?)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn staged_note(&mut self) -> Result<()> {
        self.dirty = true;
        self.staged += 1;
        if self.staged >= self.options.walk_batch {
            self.commit(&mut std::io::sink())?;
        }
        Ok(())
    }

    /// The sizes of files no run has opened as they are now.
    fn unopened_files(&self) -> Result<Unopened> {
        let mut files = Unopened::default();
        if !plant("held-mailbox-is-unseen") {
            files.waiting.clone_from(&self.held);
        }
        let mut places = Page::new(b"p".to_vec(), b"q".to_vec());
        while let Some((key, bytes)) = places.next(self.writer.reader())? {
            let p = Place::decode(&bytes)?;
            let known = p.served.is_some() || !p.attempted_fingerprint.is_empty();
            let (unread, comes) = if p.kind == "unread-kind" {
                (self.waits_unheard(&key, &p)?, true)
            } else {
                let unseen = known && plant("moved-over-another-is-unseen");
                (
                    p.unopened() && p.outcome != model::OFFLINE && !unseen,
                    p.outcome == "waiting",
                )
            };
            if !unread {
                continue;
            }
            // No run reads what is out of reach, perhaps never again.
            if comes && (p.seen || plant("out-of-reach-is-waited-for")) {
                files.waiting.insert(p.size);
            } else {
                files.tried.insert(p.size);
            }
        }
        Ok(files)
    }

    /// Whether the index fits beside itself on the disk, as writing it anew needs.
    pub fn room_to_clean(&self) -> Result<bool> {
        let Some(free) = self.forgetting.free else {
            return Ok(true);
        };
        let files = self.writer.reader().files()?;
        let whole = files.iter().fold(0u64, |n, f| n.saturating_add(f.2));
        Ok(free >= whole.saturating_add(ROOM))
    }

    fn forget_content(&mut self, fingerprint: &[u8]) -> Result<()> {
        self.writer.delete(&note_key(fingerprint))?;
        self.dirty = true;
        self.staged += 1;
        if self.content(fingerprint)?.count != 0 && !plant("forgets-what-has-a-place") {
            return Ok(());
        }
        for key in self.writer.reader().record_keys(fingerprint)? {
            let mut row = b"r".to_vec();
            row.extend(&key);
            let Some(bytes) = self.writer.reader().get(&row)? else {
                continue;
            };
            let bytes = Reference::decode(&bytes)?.bytes;
            self.writer.remove_record(&key)?;
            self.writer.delete(&row)?;
            let c = self.content(fingerprint)?;
            c.records -= 1;
            c.bytes -= bytes;
            if c.count == 0 {
                self.summary.held_records -= 1;
                self.summary.held_bytes -= bytes;
            }
            self.staged += 1;
        }
        let mut attempt = b"a".to_vec();
        attempt.extend(fingerprint);
        let mut attempts = Page::new(attempt.clone(), model::end(&attempt));
        while let Some((key, _)) = attempts.next(self.writer.reader())? {
            self.writer.delete(&key)?;
        }
        self.forgetting.contents += 1;
        Ok(())
    }

    /// Every file of the index that still holds something removed is written again without it.
    /// False when the slice ended before the last one.
    fn write_anew(&mut self) -> Result<bool> {
        if plant("forgotten-words-stay-in-files") {
            return Ok(true);
        }
        self.forget_continuations()?;
        while self.writer.upkeep()?.more {
            if self.stop_here() {
                return Ok(false);
            }
        }
        while pieces::rewrite_marked(
            &mut self.writer,
            self.disk.clone(),
            self.options.store(),
            self.options.merge_limits(),
        )? {
            if self.stop_here() {
                return Ok(false);
            }
        }
        // Last: the rows of the marks and pointers removed above go with it.
        self.writer.rewrite_table()?;
        Ok(true)
    }
}

#[cfg(test)]
#[path = "forgetting_tests.rs"]
mod tests;
