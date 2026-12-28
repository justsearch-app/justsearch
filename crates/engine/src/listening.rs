//! The very last stage of a full personal run: what is said in recordings, as the text of the
//! file with its minutes as places (README, "Listening").
use super::own_stage::Own;
use super::*;
use crate::ahead::Class;
use crate::{ListenOptions, model::place_prefix};
use jsr_listen::{Failure, Piece, Runner, Sound, Word};
use jsr_record::{Heard, Mark, MarkKind};
use std::{
    collections::BTreeSet,
    fmt::Write as _,
    time::{Duration, Instant},
};

type Content = [u8; 32];

const OWN: Own = Own { kind: KIND, maker };

/// The kind of a place whose recording was heard. Until then it is `unread-kind`: a name.
pub const KIND: &str = "sound";
/// The reader of the text made from the heard minutes: which minutes, what is believed, and the
/// lines. The first word names it, as other readers' bounds begin with theirs.
const READER: &str = "sound 1";
/// A recording longer than what was heard of it is cut at this bound.
const BOUND: &str = "sound-minutes";

/// With less than this left another minute is not begun: 8 s on one core, and the model takes
/// two to load.
const LEAST: Duration = Duration::from_secs(12);
/// Minutes heard are published at least this often: a killed run loses no more.
const PUBLISH: Duration = Duration::from_secs(30);
/// The model program failed on this many recordings in a row: it is the program, not they.
const FAILURES: usize = 3;
/// Less sound than this at the end of a recording is no minute of its own: half a second.
const LEAST_SAMPLES: usize = jsr_listen::RATE as usize / 2;
/// Words of this many milliseconds stand on one line.
const LINE: u32 = 15_000;

const OVER: &str = "over";

pub(super) fn maker() -> String {
    format!("{READER};{}", jsr_listen::MAKER)
}

/// A recording that waits: whether one of its size was heard, when it was made, and where.
type Waiting = (bool, std::cmp::Reverse<i128>, Vec<u8>);

/// What the walk met.
#[derive(Default)]
pub(super) struct Met {
    waiting: Vec<(i128, u64, Vec<u8>)>,
    /// Sizes of recordings already heard, here now or until lately: another of that size may
    /// be the same one, copied or moved, and then takes no listening.
    heard: BTreeSet<u64>,
}

/// A heard recording that was moved, removed or written to. It is a row of the index, saved with
/// the loss of its words, until a run has looked for it everywhere: the run that saw it go can be
/// ended before.
struct Gone {
    row: Vec<u8>,
    size: u64,
    time: i128,
}

const GONE: &[u8] = b"L";
const GONE_END: &[u8] = b"M";

/// The place without its name: a file that was deleted leaves no name behind.
fn unnamed(place: &[u8]) -> [u8; 32] {
    Sha256::digest(place).into()
}

/// The programs the stage needs. All read what may come from strangers.
pub(super) trait Ears {
    /// Take up a recording; the minutes are then asked of it.
    fn open(&mut self, file: File) -> std::result::Result<(), Piece>;
    fn minute(&mut self, minute: u32, stop: &dyn Fn() -> bool) -> Piece;
    fn words(&mut self, samples: &[i16], end: Instant) -> std::result::Result<Vec<Word>, Failure>;
}

pub(super) struct Programs {
    options: ListenOptions,
    helper: Vec<std::ffi::OsString>,
    sound: Option<Sound>,
    runner: Option<Runner>,
}

impl Programs {
    pub(super) fn new(options: &Options) -> Option<Self> {
        Some(Self {
            options: options.listen.clone()?,
            helper: options.helper.clone(),
            sound: None,
            runner: None,
        })
    }
}

impl Ears for Programs {
    fn open(&mut self, file: File) -> std::result::Result<(), Piece> {
        // The last one goes first: the system's decoder has it held in memory.
        self.sound = None;
        self.sound = Some(Sound::open(file, &self.helper));
        Ok(())
    }

    fn minute(&mut self, minute: u32, stop: &dyn Fn() -> bool) -> Piece {
        match &mut self.sound {
            Some(sound) => sound.minute(minute, stop),
            None => Piece::Wait("no recording".into()),
        }
    }

    fn words(&mut self, samples: &[i16], end: Instant) -> std::result::Result<Vec<Word>, Failure> {
        let mut runner = match self.runner.take() {
            Some(runner) => runner,
            None => self.options.start()?,
        };
        runner.ready(end, jsr_meaning::ADMITTED_LIBRARIES)?;
        let words = runner.ask(samples, end)?;
        self.runner = Some(runner);
        Ok(words)
    }
}

/// What came of one recording.
enum Took {
    /// It has its text now, or its place is no longer what the walk met.
    Settled,
    /// Not in this run: it cannot be opened.
    Waits(String),
    /// Nothing on this computer decodes it. A later run asks again, but it is no work that waits.
    Unknown(String),
    /// The time is up.
    Stopped,
    /// The model program failed on this minute of it.
    Failed(Content, u32, Failure),
}

#[derive(Default)]
struct Work {
    settled: usize,
    /// The model failed on these. They are to blame only once it takes another.
    failed: Vec<(Content, u32)>,
    waits: Option<String>,
}

/// Whether this is a recording nobody heard yet, whether or not the speech model is here. One that
/// nothing on this computer decodes waits for nothing.
pub fn unheard(place: &Place, path: &[u8]) -> bool {
    maybe_unheard(place) && jsr_listen::is_sound(path, place.size) && !jsr_listen::is_beyond(path)
}

fn maybe_unheard(place: &Place) -> bool {
    let heard = place.attempt == maker() && !plant("sounds-heard-again");
    place.kind == KIND && !heard || place.kind == "unread-kind"
}

impl Met {
    /// Whether the person has recordings at all.
    pub(super) fn any(&self) -> bool {
        !self.waiting.is_empty() || !self.heard.is_empty()
    }

    /// Whether the recording at this place still waits.
    pub(super) fn waits(&self, key: &[u8]) -> bool {
        self.waiting.iter().any(|(.., waits)| waits == key)
    }

    /// What is left to hear, as `ahead` measures it.
    pub(super) fn units(&self) -> u64 {
        let of = |(_, size, key): &(i128, u64, Vec<u8>)| ahead::sound_units(key, *size);
        self.waiting.iter().map(of).sum()
    }

    /// Whether a recording this run met still waits to be heard.
    pub(super) fn wait(&self) -> bool {
        self.waiting
            .iter()
            .any(|(_, size, _)| !self.heard.contains(size))
    }
}

impl Engine {
    /// The walk met this place.
    pub(super) fn meet_sound(&mut self, key: &[u8], place: &Place) -> Result<()> {
        if self.slice.is_none() {
            return Ok(());
        }
        if maybe_unheard(place) {
            if unheard(place, &model::path_bytes(key)?) {
                self.sounds
                    .waiting
                    .push((place.mtime, place.size, key.to_vec()));
            }
        } else if place.kind == KIND {
            self.sounds.heard.insert(place.size);
        }
        Ok(())
    }

    /// A place goes or was written to; its recording may be there still, or at another.
    pub(super) fn leave_sound(&mut self, key: &[u8], place: &Place) -> Result<()> {
        if self.slice.is_some() && place.kind == KIND && !plant("moved-words-wait-for-listening") {
            let row = [GONE, &unnamed(key)].concat();
            let seen = [&place.size.to_be_bytes()[..], &place.mtime.to_be_bytes()].concat();
            self.writer.put(&row, &seen)?;
            self.bookkeeping = true;
            self.sounds.heard.insert(place.size);
            self.staged_bytes += row.len() + seen.len();
        }
        Ok(())
    }

    fn left_sounds(&self) -> Result<Vec<Gone>> {
        let mut left = Vec::new();
        let mut page = Page::new(GONE.to_vec(), GONE_END.to_vec());
        while let Some((row, seen)) = page.next(self.writer.reader())? {
            let gone = seen.split_first_chunk().and_then(|(size, time)| {
                Some(Gone {
                    size: u64::from_be_bytes(*size),
                    time: i128::from_be_bytes(time.try_into().ok()?),
                    row,
                })
            });
            left.push(gone.ok_or_else(|| damage("a moved recording's row"))?);
        }
        Ok(left)
    }

    /// Recordings heard before, under another name or only touched, have their words back in
    /// every run, also a light one and without the speech model: nobody took those words away.
    /// Only those that left a place are read for this, known by size and time or by their
    /// place. Right after the walk, so that nothing in the run comes before it.
    pub(super) fn return_sounds(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        out: &mut dyn Write,
    ) -> Result<()> {
        let left = self.left_sounds()?;
        if left.is_empty() {
            return Ok(());
        }
        self.sounds.heard.extend(left.iter().map(|gone| gone.size));
        for (time, size, key) in std::mem::take(&mut self.sounds.waiting) {
            let place = unnamed(&key);
            let same = left.iter().any(|gone| {
                gone.row[1..] == place
                    || gone.size == size
                        && (gone.time == time || plant("every-sound-of-a-size-read"))
            });
            if !same || slice.interrupted() || !self.known(folders, source, &key)? {
                self.sounds.waiting.push((time, size, key));
            }
        }
        // Not every folder was met: what left may lie in another one.
        let everywhere = !slice.interrupted() && slice.facts.borrow().walks.len() == folders.len();
        if everywhere || plant("cut-run-forgets-moved-words") {
            for gone in left {
                self.writer.delete(&gone.row)?;
                self.bookkeeping = true;
            }
        }
        self.commit(out)
    }

    /// Whether this recording was heard before, and has its words now.
    fn known(&mut self, folders: &[Folder], source: &dyn Source, key: &[u8]) -> Result<bool> {
        let old = self.load_place(key)?;
        let path = model::path_bytes(key)?;
        let input = folders
            .iter()
            .find(|folder| key.starts_with(&place_prefix(folder.id)))
            .and_then(|folder| source.open(folder, &path).ok());
        let Some(input @ Input::File(_)) = input else {
            return Ok(false);
        };
        if !unchanged(&input, (old.size, old.mtime))? {
            return Ok(false);
        }
        let Input::File(file) = input else {
            return Ok(false);
        };
        let Ok((file, content)) = fingerprint_file(file, old.size, self.options.bounds.ms) else {
            return Ok(false);
        };
        let Some((record, answer)) =
            self.reuse(&content, &maker(), Reuse::Reading { relist: false })?
        else {
            return Ok(false);
        };
        let input = Input::File(file);
        self.serve_own(OWN, key, &old, &input, content, &answer, record, None)?;
        Ok(true)
    }

    /// Those of them a person asked for come first, and have the time that is left.
    pub(super) fn hear_asked(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        keys: &BTreeSet<Vec<u8>>,
        out: &mut dyn Write,
    ) -> Result<()> {
        let mut first = Vec::new();
        for (time, _, key) in &self.sounds.waiting {
            if keys.contains(key) {
                first.push((false, std::cmp::Reverse(*time), key.clone()));
            }
        }
        let Some(mut ears) = Programs::new(&self.options).filter(|_| !first.is_empty()) else {
            return Ok(());
        };
        slice.work(WorkStage::Listening, 1);
        let (_, why) = self.listen_to(slice, folders, source, &mut ears, first, out)?;
        if let Some(why) = why {
            slice.stopped_stage(WorkStage::Listening, why);
        }
        let mut left = Vec::new();
        for one in std::mem::take(&mut self.sounds.waiting) {
            if !keys.contains(&one.2) || self.load_place(&one.2)?.attempt != maker() {
                left.push(one);
            }
        }
        self.sounds.waiting = left;
        let units = self.sounds.units();
        slice.meter.borrow_mut().set(Class::Sounds, units);
        Ok(())
    }

    /// Hear what the walk found waiting, as far as the time goes. False when that ran out.
    pub(super) fn listen_to_recordings(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        ears: Option<&mut dyn Ears>,
        out: &mut dyn Write,
    ) -> Result<bool> {
        let Met { waiting, heard, .. } = std::mem::take(&mut self.sounds);
        let mut waiting: Vec<Waiting> = waiting
            .into_iter()
            .map(|(time, size, key)| (!heard.contains(&size), std::cmp::Reverse(time), key))
            .collect();
        if !plant("sounds-in-any-order") {
            waiting.sort_unstable();
        }
        let mut left = waiting.len();
        let mut done = left == 0 || ears.is_none();
        if let Some(ears) = ears
            && left > 0
            && !slice.light
        {
            slice.work_a_third(WorkStage::Listening);
            let (settled, why) = self.listen_to(slice, folders, source, ears, waiting, out)?;
            left -= settled;
            done = left == 0 || why.is_some();
            slice.tried_stage(WorkStage::Listening, settled, why);
            if !done {
                slice.part_over();
            }
        }
        // Without the model nothing waits: nobody asked for it.
        if self.options.listen.is_some() {
            slice.facts.borrow_mut().waiting_sounds = left as u64;
        }
        Ok(done || slice.light)
    }

    /// How many of `waiting` are settled, and why others stay although there was time.
    fn listen_to(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        ears: &mut dyn Ears,
        waiting: Vec<Waiting>,
        out: &mut dyn Write,
    ) -> Result<(usize, Option<String>)> {
        let mut work = Work::default();
        let mut published = Instant::now();
        let mut why = None;
        let units = |(_, _, key): &Waiting, size| ahead::sound_units(key, size);
        let sizes: Vec<_> = waiting
            .iter()
            .map(|one| Ok(units(one, self.load_place(&one.2)?.size)))
            .collect::<Result<_>>()?;
        let mut left: u64 = sizes.iter().sum();
        slice.meter.borrow_mut().set(Class::Sounds, left);
        for ((_, _, key), units) in waiting.into_iter().zip(sizes) {
            if slice.stage_over() || slice.left() < LEAST {
                break;
            }
            let path = model::path_bytes(&key)?;
            let input = folders
                .iter()
                .find(|folder| key.starts_with(&place_prefix(folder.id)))
                .and_then(|folder| source.open(folder, &path).ok());
            let took = match input {
                Some(Input::File(file)) => {
                    self.hear(slice, &key, file, ears, &mut work, &mut published, out)?
                }
                // Gone or unreadable: the next walk says what it is now.
                _ => Took::Settled,
            };
            match took {
                Took::Settled => {
                    work.settled += 1;
                    left -= units;
                    slice.meter.borrow_mut().set(Class::Sounds, left);
                }
                Took::Waits(reason) => work.waits = Some(reason),
                Took::Unknown(reason) => {
                    if !plant("sounds-beyond-count") {
                        work.settled += 1;
                        left -= units;
                        slice.meter.borrow_mut().set(Class::Sounds, left);
                    }
                    work.waits = Some(reason);
                }
                Took::Stopped => break,
                Took::Failed(content, minute, failure) => {
                    work.failed.push((content, minute));
                    if matches!(failure, Failure::NotStarted(_)) || work.failed.len() >= FAILURES {
                        why = Some(failure.to_string());
                        break;
                    }
                }
            }
        }
        // The table's upkeep was put off by the commits before this one.
        slice.work(WorkStage::Listening, 1);
        self.commit(out)?;
        Ok((work.settled, why.or(work.waits)))
    }

    #[allow(clippy::too_many_arguments)]
    fn hear(
        &mut self,
        slice: &Slice,
        key: &[u8],
        file: File,
        ears: &mut dyn Ears,
        work: &mut Work,
        published: &mut Instant,
        out: &mut dyn Write,
    ) -> Result<Took> {
        let old = self.load_place(key)?;
        let input = Input::File(file);
        if !unchanged(&input, (old.size, old.mtime))? {
            return Ok(Took::Settled);
        }
        let Input::File(file) = input else {
            return Ok(Took::Settled);
        };
        let (file, content) = match fingerprint_file(file, old.size, self.options.bounds.ms) {
            Ok(read) => read,
            Err(error) => return Ok(Took::Waits(format!("a recording was not read: {error}"))),
        };
        let input = Input::File(file.try_clone()?);
        // The same sound under another name.
        if let Some((record, answer)) =
            self.reuse(&content, &maker(), Reuse::Reading { relist: false })?
        {
            self.serve_own(OWN, key, &old, &input, content, &answer, record, None)?;
            return Ok(Took::Settled);
        }
        let mut minutes = self.heard_minutes(content)?;
        let stop = || slice.stage_over();
        let mut file = Some(file);
        while let Some(minute) =
            jsr_listen::next_minute(|minute| minutes.contains_key(&minute), end(&minutes))
        {
            if slice.stage_over() || slice.left() < LEAST {
                return Ok(Took::Stopped);
            }
            if let Some(file) = file.take()
                && let Err(piece) = ears.open(file)
            {
                return match piece {
                    Piece::Broken(why) => self.unheard(key, &old, &input, content, &why),
                    Piece::Wait(why) => Ok(Took::Waits(why)),
                    Piece::Unknown(why) => Ok(Took::Unknown(why)),
                    _ => Ok(Took::Stopped),
                };
            }
            let none = |why: &str| Heard::None(why.into());
            let mut tenths = 1;
            let piece = ears.minute(minute, &stop);
            if let Piece::Samples(samples) = &piece {
                tenths = (samples.len() / (6 * jsr_listen::RATE as usize)).max(1);
            }
            let heard = match piece {
                Piece::Samples(samples) if samples.len() < LEAST_SAMPLES => none(OVER),
                Piece::Samples(samples) if jsr_listen::silent(&samples) => none("silent"),
                Piece::Samples(samples) => {
                    let mut ask = || {
                        let most = Duration::from_secs(jsr_listen::ANSWER_SECONDS);
                        ears.words(&samples, Instant::now() + most.min(slice.left()))
                    };
                    let mut words = ask();
                    // Something else may have ended the program, a lack of memory for one.
                    if matches!(&words, Err(failure) if !matches!(failure, Failure::NotStarted(_)))
                        && !slice.interrupted()
                        && !plant("sounds-blame-at-once")
                    {
                        words = ask();
                    }
                    match words {
                        Ok(words) => {
                            for (content, minute) in std::mem::take(&mut work.failed) {
                                self.keep_minute(content, minute, &none("model failed"))?;
                            }
                            if jsr_listen::said(&words) {
                                in_form(words)
                            } else {
                                none("no speech")
                            }
                        }
                        Err(_) if slice.interrupted() => return Ok(Took::Stopped),
                        Err(failure) => return Ok(Took::Failed(content, minute, failure)),
                    }
                }
                Piece::Broken(why) if minute == 0 => {
                    return self.unheard(key, &old, &input, content, &why);
                }
                Piece::Unknown(why) if minute == 0 => return Ok(Took::Unknown(why)),
                Piece::Broken(_) | Piece::Unknown(_) => none("unreadable"),
                Piece::Wait(why) => return Ok(Took::Waits(why)),
                Piece::Stopped => return Ok(Took::Stopped),
            };
            self.keep_minute(content, minute, &heard)?;
            slice.did(Class::Sounds, tenths);
            slice.went_well();
            minutes.insert(minute, heard);
            if published.elapsed() >= PUBLISH || self.staged_bytes >= self.options.commit_bytes {
                self.commit(out)?;
                *published = Instant::now();
            }
        }
        let answer = text(&minutes);
        self.settle_own(OWN, key, &old, &input, content, &answer)?;
        Ok(Took::Settled)
    }

    /// The recording cannot be read, and that will not change with this content.
    fn unheard(
        &mut self,
        key: &[u8],
        old: &Place,
        input: &Input,
        content: Content,
        why: &str,
    ) -> Result<Took> {
        self.settle_own(
            OWN,
            key,
            old,
            input,
            content,
            &Answer::failed(&format!("failed {why}")),
        )?;
        Ok(Took::Settled)
    }

    /// The minutes an earlier run, or another file with this content, has heard.
    fn heard_minutes(&self, content: Content) -> Result<BTreeMap<u32, Heard>> {
        if plant("sounds-forget-minutes") {
            return Ok(BTreeMap::new());
        }
        minutes_of(self.writer.reader(), content)
    }

    pub(super) fn keep_minute(
        &mut self,
        content: Content,
        minute: u32,
        heard: &Heard,
    ) -> Result<()> {
        let bytes = heard
            .encode(content, minute, jsr_listen::MAKER)
            .map_err(|e| damage(e.0))?;
        let key = Heard::key(content, minute, jsr_listen::MAKER).map_err(|e| damage(e.0))?;
        self.writer.add_record(&bytes)?;
        self.retain_record(&key, Some(bytes.len() as u64))?;
        self.staged_bytes += bytes.len();
        self.dirty = true;
        Ok(())
    }
}

/// The words as a record holds them. Speech written without spaces comes as one long word: it
/// is kept in pieces. What no record can hold is no speech, and never the run's end.
fn in_form(heard: Vec<jsr_listen::Word>) -> Heard {
    if plant("long-heard-word-ends-run") {
        return Heard::Words(heard.into_iter().map(|w| (w.start, w.text)).collect());
    }
    let mut words = Vec::new();
    for word in heard {
        let mut piece = String::new();
        for ch in word.text.chars().filter(|c| !c.is_control()) {
            if piece.len() + ch.len_utf8() > jsr_record::MAX_WORD_BYTES {
                words.push((word.start, std::mem::take(&mut piece)));
            }
            piece.push(ch);
        }
        if !piece.is_empty() {
            words.push((word.start, piece));
        }
    }
    let heard = Heard::Words(words);
    match heard.encode([0; 32], 0, jsr_listen::MAKER) {
        Ok(_) => heard,
        Err(_) => Heard::None("words out of form".into()),
    }
}

fn minutes_of(reader: &jsr_store::Reader, content: Content) -> Result<BTreeMap<u32, Heard>> {
    let mut minutes = BTreeMap::new();
    for key in reader.record_keys(&content)? {
        if jsr_record::key_kind(&key)? != ("heard", 1) {
            continue;
        }
        let bytes = reader
            .record(&key)?
            .ok_or_else(|| damage("record disappeared"))?;
        let record = jsr_record::Record::read(&bytes, bytes.len(), Some(&key))?;
        if record.maker != jsr_listen::MAKER.as_bytes() {
            continue;
        }
        let given = <[u8; 4]>::try_from(record.given).map_err(|_| damage("heard minute"))?;
        if let Some(heard) = record.heard().map_err(|e| damage(e.0))? {
            minutes.insert(u32::from_le_bytes(given), heard);
        }
    }
    Ok(minutes)
}

/// When each word of a heard recording begins, as they stand in its text: each minute with words,
/// counted from 0, and the milliseconds in it.
pub fn heard_times(reader: &jsr_store::Reader, content: Content) -> Result<Vec<(u32, Vec<u32>)>> {
    let minutes = minutes_of(reader, content)?.into_iter();
    Ok(minutes
        .filter_map(|(minute, heard)| match heard {
            Heard::Words(words) => Some((minute, words.into_iter().map(|(at, _)| at).collect())),
            Heard::None(_) => None,
        })
        .collect())
}

/// The first minute after the recording, once one was tried.
fn end(minutes: &BTreeMap<u32, Heard>) -> Option<u32> {
    minutes
        .iter()
        .find(|(_, heard)| matches!(heard, Heard::None(why) if why == OVER))
        .map(|(minute, _)| *minute)
}

/// The words of all heard minutes, a line for every quarter of a minute, each minute marked with
/// its number counted from 1.
fn text(minutes: &BTreeMap<u32, Heard>) -> Answer {
    let end = end(minutes);
    let there = |minute: u32| end.is_none_or(|end| minute < end);
    let heard = minutes.keys().filter(|minute| there(**minute)).count();
    let mut text = String::new();
    let mut marks = Vec::new();
    for (minute, heard) in minutes {
        let Heard::Words(words) = heard else { continue };
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        marks.push(Mark {
            offset: text.len(),
            kind: MarkKind::Page(*minute as usize + 1),
        });
        let mut line = None;
        for (start, word) in words {
            match line {
                None => {}
                Some(line) if line == start / LINE => text.push(' '),
                Some(_) => text.push('\n'),
            }
            line = Some(start / LINE);
            let _ = write!(text, "{word}");
        }
    }
    if text.is_empty() {
        return Answer::failed("no-text");
    }
    let whole = end == Some(heard as u32) || plant("sounds-in-part-called-whole");
    let mut parts = vec![
        ("marks".into(), jsr_record::marks_text(&marks).into_bytes()),
        ("outcome".into(), b"full".to_vec()),
        ("text".into(), text.into_bytes()),
    ];
    if !whole {
        parts[1].1 = format!("cut {BOUND}").into_bytes();
        parts.insert(
            0,
            ("bounds".into(), format!("{BOUND}={heard}").into_bytes()),
        );
    }
    Answer { parts }
}

#[cfg(test)]
mod listening_tests;
