//! How long what is left still takes, for a person who waits. A run measures what each kind of
//! work takes on this computer while it does it, and counts what is left of it. Both stand in a
//! note beside the run's other notes, never in the index: it is a guess and nothing rests on it.
//!
//! The answer comes from playing the next runs forward, in the order and with the shares that
//! the runs themselves have (`shares`).
use crate::{
    Place, WorkStage, plant, run,
    shares::{self, Turn},
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// What a person tells apart, in the order the rows are shown.
pub const KINDS: [WorkStage; 7] = [
    WorkStage::Reading,
    WorkStage::Recognition,
    WorkStage::Vectors,
    WorkStage::Looks,
    WorkStage::Listening,
    WorkStage::Photos,
    WorkStage::Scenes,
];

/// Work whose pieces take about as long as each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Papers,
    LargeFiles,
    OtherFiles,
    ScanPages,
    PicturePages,
    ShortTexts,
    LongTexts,
    Pictures,
    Films,
    /// In tenths of a minute that is listened to.
    Sounds,
    Photos,
    /// Further places in long videos.
    Scenes,
}

use Class::*;

/// Each class: its name in the note, the kind it belongs to, and what one piece took on the
/// computer this was made on, in milliseconds. The last only says how the classes stand to each
/// other until this computer has done some of them.
pub const CLASSES: [(Class, &str, WorkStage, f64); 12] = [
    (Papers, "papers", WorkStage::Reading, 30.0),
    (LargeFiles, "large", WorkStage::Reading, 300.0),
    (OtherFiles, "others", WorkStage::Reading, 15.0),
    (ScanPages, "scans", WorkStage::Recognition, 5000.0),
    (PicturePages, "pictures", WorkStage::Recognition, 5000.0),
    (ShortTexts, "short", WorkStage::Vectors, 25.0),
    (LongTexts, "long", WorkStage::Vectors, 25.0),
    (Pictures, "looks", WorkStage::Looks, 700.0),
    (Films, "films", WorkStage::Looks, 15_000.0),
    (Sounds, "sounds", WorkStage::Listening, 1000.0),
    (Photos, "photos", WorkStage::Photos, 2500.0),
    (Scenes, "scenes", WorkStage::Scenes, 2000.0),
];
const N: usize = CLASSES.len();

fn kind_at(stage: WorkStage) -> Option<usize> {
    KINDS.iter().position(|kind| *kind == stage)
}

/// So much of one class is remembered: after a change the newest part soon counts most.
const REMEMBERED: f64 = 10.0 * 60_000.0;
/// So long one class has been worked on before its pace is told.
const ENOUGH: f64 = 10_000.0;
const WORDS_A_PASSAGE: u64 = 200;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Count {
    pub left: u64,
    /// Pieces done, and what they took in milliseconds.
    pub done: f64,
    pub ms: f64,
}

impl Count {
    fn took(&mut self, pieces: u64, ms: f64) {
        self.done += pieces as f64;
        self.ms += ms;
        if self.ms > REMEMBERED {
            let less = REMEMBERED / 2.0 / self.ms;
            self.ms *= less;
            self.done *= less;
        }
    }
    fn each(&self) -> Option<f64> {
        (self.ms >= ENOUGH && self.done >= 1.0 || plant("ahead-tells-at-once") && self.done > 0.0)
            .then(|| self.ms / self.done)
    }
}

/// How it stands with one kind of work.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Standing {
    /// The person has some of it.
    pub has: bool,
    /// Its reader or its model isn't here.
    pub lacks: bool,
    /// Its program is here and ended with a fault. A later run tries it again.
    pub stopped: bool,
}

impl Standing {
    fn can(self) -> bool {
        !self.lacks && !self.stopped
    }
}

/// What a run leaves behind for whoever wants to know how long the rest takes.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Note {
    pub run: u64,
    pub stage: WorkStage,
    /// The run's whole time, and what it had left of it.
    pub slice: Duration,
    pub slice_left: Duration,
    /// What looking through the folders took.
    pub walk: Duration,
    /// The milliseconds spent on reading files since none was left to read.
    pub read: f64,
    /// By `CLASSES`.
    pub counts: [Count; N],
    /// By `KINDS`.
    pub kinds: [Standing; KINDS.len()],
}

impl Note {
    pub(crate) fn stopped(&mut self, stage: WorkStage) {
        if let Some(at) = kind_at(stage) {
            if plant("ahead-calls-a-fault-missing") {
                self.kinds[at].lacks = true;
            }
            self.kinds[at].stopped = true;
        }
    }

    pub fn left(&self, kind: WorkStage) -> u64 {
        CLASSES
            .iter()
            .zip(&self.counts)
            .filter(|((_, _, of, _), _)| *of == kind)
            .fold(0, |sum, (_, count)| sum.saturating_add(count.left))
    }
}

/// What waits of one place, by class. Pictures, recordings and photos to read more closely are
/// counted by their stages.
fn waits(key: &[u8], place: &Place) -> [u64; N] {
    let mut left = [0; N];
    if !place.seen {
        return left;
    }
    if place.outcome == "waiting" {
        let class = match run::class_of(key, place) {
            0 if place.size > run::LARGE => LargeFiles,
            0 => Papers,
            _ => OtherFiles,
        };
        left[class as usize] = 1;
        return left;
    }
    let scans = &place.recognition;
    // Read once more by the next runs, as `state` counts them.
    let again = scans
        .served
        .iter()
        .filter(|(maker, _)| jsr_scans::earlier_steps(maker))
        .fold(0u64, |n, (_, pages)| n.saturating_add(*pages));
    let class = if place.kind == "picture" {
        PicturePages
    } else {
        ScanPages
    };
    left[class as usize] = scans.waiting.saturating_add(again);
    if let Some(served) = &place.served
        && served.meaning_last_try.is_none()
        && !served.meaning.as_ref().is_some_and(|m| m.complete())
    {
        let words = served.lengths[1];
        let done = served
            .meaning
            .as_ref()
            .filter(|m| m.prefix())
            .map_or(0, |m| m.passages);
        let class = if words > run::SHORT_WORDS {
            LongTexts
        } else {
            ShortTexts
        };
        left[class as usize] = words.div_ceil(WORDS_A_PASSAGE).saturating_sub(done).max(1);
    }
    left
}

/// About how many tenths of a minute are listened to of a recording of so many bytes.
pub(crate) fn sound_units(path: &[u8], size: u64) -> u64 {
    let end = path.rsplit(|b| *b == b'.').next().unwrap_or_default();
    let ends = |names: &[&str]| names.iter().any(|n| end.eq_ignore_ascii_case(n.as_bytes()));
    let a_minute: u64 = if ends(&["wav", "aif", "aiff"]) {
        8_000_000
    } else if ends(&["flac"]) {
        4_000_000
    } else if ends(&["opus", "amr", "ogg"]) {
        250_000
    } else {
        900_000
    };
    let tenths = (size.saturating_mul(10) / a_minute).max(1);
    let (whole, most) = (jsr_listen::WHOLE, jsr_listen::MOST);
    if tenths <= u64::from(whole) * 10 {
        tenths
    } else {
        (tenths / 5).clamp(u64::from(whole) * 10, u64::from(most) * 10)
    }
}

/// The measuring of one run.
pub(crate) struct Meter {
    pub note: Note,
    /// Whether what is left was counted. Until then nothing is told.
    pub counted: bool,
    since: Instant,
    /// The class the time since then belongs to, once a piece of it was done.
    last: Option<Class>,
    walked: f64,
}

impl Meter {
    pub fn new(note: Note, started: Instant) -> Self {
        Self {
            note,
            counted: false,
            since: started,
            last: None,
            walked: 0.0,
        }
    }

    /// Take over what earlier runs measured, and what they found left until this one counts.
    pub fn learned(&mut self, note: Note) {
        self.note = Note {
            stage: WorkStage::Walking,
            ..note
        };
        for kind in &mut self.note.kinds {
            kind.stopped = false;
        }
    }

    /// The counting begins: nothing is left but what is found now. A light run looks at no
    /// picture and reads no photo more closely, so their counts stay.
    pub fn begin(&mut self, light: bool) {
        if self.note.left(WorkStage::Reading) == 0 {
            self.note.read = 0.0;
        }
        for ((class, ..), count) in CLASSES.iter().zip(&mut self.note.counts) {
            if !(light && matches!(class, Photos | Scenes | Pictures | Films)) {
                count.left = 0;
            }
        }
        self.counted = true;
    }

    fn passed(&mut self) -> f64 {
        let now = Instant::now();
        let ms = now.duration_since(self.since).as_secs_f64() * 1000.0;
        self.since = now;
        ms
    }

    /// Other work begins. What the last piece's saving took still belongs to it.
    pub fn stage(&mut self, stage: WorkStage) {
        let ms = self.passed();
        if let Some(class) = self.last.take() {
            self.note.counts[class as usize].took(0, ms);
        } else if self.note.stage == WorkStage::Walking {
            // Folder after folder, up to the first other work.
            self.walked += ms;
            if stage == WorkStage::Reading {
                self.note.walk = rough(self.walked);
            }
        }
        self.note.stage = stage;
    }

    /// What passed since the last piece was no work on one.
    pub fn aside(&mut self) {
        self.passed();
        self.last = None;
    }

    pub fn done(&mut self, class: Class, pieces: u64) {
        let ms = self.passed();
        let count = &mut self.note.counts[class as usize];
        count.left = count.left.saturating_sub(pieces);
        if plant("ahead-measures-nothing") {
            return;
        }
        count.took(pieces, ms);
        if CLASSES[class as usize].2 == WorkStage::Reading {
            self.note.read += ms;
        }
        self.last = Some(class);
    }

    pub fn set(&mut self, class: Class, left: u64) {
        self.note.counts[class as usize].left = left;
        self.met(class, left);
    }

    pub fn more(&mut self, class: Class, pieces: u64) {
        let count = &mut self.note.counts[class as usize];
        count.left = count.left.saturating_add(pieces);
        self.met(class, pieces);
    }

    /// The first of a kind may be met long after the counting began.
    fn met(&mut self, class: Class, pieces: u64) {
        if pieces > 0 && !plant("ahead-forgets-a-finished-kind") {
            self.has(CLASSES[class as usize].2, true);
        }
    }

    /// One place as it stands when the counting begins.
    pub fn count(&mut self, key: &[u8], place: &Place) {
        for ((class, ..), left) in CLASSES.into_iter().zip(waits(key, place)) {
            self.more(class, left);
        }
    }

    /// Whether the person has any of this kind.
    pub fn has(&mut self, kind: WorkStage, has: bool) {
        if let Some(at) = kind_at(kind) {
            self.note.kinds[at].has = has;
        }
    }

    pub fn able(&mut self, kind: WorkStage, able: bool) {
        if let Some(at) = kind_at(kind) {
            self.note.kinds[at].lacks = !able;
        }
    }

    /// A place changed. What got less of the work that goes on was done, all else is only counted.
    pub fn changed(&mut self, key: &[u8], old: Option<&Place>, new: Option<&Place>) {
        if !self.counted {
            return;
        }
        let of = |place: Option<&Place>| place.map_or([0; N], |place| waits(key, place));
        if old.is_none()
            && let Some(place) = new
        {
            return self.count(key, place);
        }
        let (old, new) = (of(old), of(new));
        for (i, (class, _, kind, _)) in CLASSES.into_iter().enumerate() {
            if new[i] > old[i] {
                self.more(class, new[i] - old[i]);
            } else if new[i] < old[i] && kind == self.note.stage {
                self.done(class, old[i] - new[i]);
            } else if new[i] < old[i] {
                let count = &mut self.note.counts[i];
                count.left = count.left.saturating_sub(old[i] - new[i]);
            }
        }
    }
}

/// One kind of what is left.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub stage: WorkStage,
    /// Something of it is left.
    pub waits: bool,
    pub standing: Standing,
    /// Nothing where that can't be told yet.
    pub ready: Option<Duration>,
}

/// The time the window leaves the computer alone between two runs.
const BETWEEN: f64 = 60_000.0;
/// A guess of so little may be several times too low and still be a few minutes.
const SHORT: f64 = 45_000.0;
/// Days of runs: longer is told as more than a day, whatever it is.
const MOST_SLICES: usize = 400;

/// What the note says about each kind the person has. `going`: the run that wrote it still works.
pub fn ahead(note: &Note, going: bool) -> Vec<Kind> {
    let mut work = Work::of(note);
    let reading = work.of_kind(WorkStage::Reading);
    // Which files are scans and how much text they hold is known only once they were read. What
    // the last tenth of them brings changes little.
    let found_while_reading = reading > note.read / 9.0 && !plant("ahead-forgets-what-is-not-read");
    work.play(note, going);
    let ready = |at: usize| {
        let (ms, unsure) = work.ready[at]?;
        // A part whose pace is a guess may be a few times longer than it seems. A short one stays short.
        (unsure <= (ms / 3.0).max(SHORT) || plant("ahead-tells-a-guess")).then(|| rough(ms))
    };
    let mut kinds = Vec::new();
    for (at, stage) in KINDS.into_iter().enumerate() {
        let (waits, standing) = (note.left(stage) > 0, note.kinds[at]);
        let known = stage == WorkStage::Reading || !found_while_reading;
        if waits || standing.has {
            kinds.push(Kind {
                stage,
                waits,
                standing,
                ready: ready(at).filter(|_| waits && known && standing.can()),
            });
        }
    }
    kinds
}

fn rough(ms: f64) -> Duration {
    Duration::from_millis(ms.clamp(0.0, 1e12) as u64)
}

fn millis(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// What is left in milliseconds, and what of it rests on a guessed pace.
struct Work {
    left: [f64; N],
    unsure: [bool; N],
    clock: f64,
    guessed: f64,
    /// By kind: when it is ready, and how much of the time until then is guessed.
    ready: [Option<(f64, f64)>; KINDS.len()],
}

impl Work {
    fn of(note: &Note) -> Self {
        let speed = |kind: Option<WorkStage>| {
            let mut known: Vec<f64> = CLASSES
                .iter()
                .zip(&note.counts)
                .filter(|((_, _, of, _), _)| kind.is_none_or(|kind| kind == *of))
                .filter_map(|((.., usual), count)| Some(count.each()? / usual))
                .collect();
            known.sort_by(f64::total_cmp);
            known.get(known.len() / 2).copied()
        };
        let mut left = [0.0; N];
        let mut unsure = [false; N];
        for (i, ((_, _, kind, usual), count)) in CLASSES.iter().zip(&note.counts).enumerate() {
            let able = kind_at(*kind).is_some_and(|at| note.kinds[at].can());
            if count.left == 0 || !able {
                continue;
            }
            let each = count.each();
            // Passages take the same time whether their text is long or short.
            let as_well = |other: &(&(Class, &str, WorkStage, f64), &Count)| {
                let ((_, _, of, long), count) = other;
                of == kind && long == usual && count.each().is_some()
            };
            unsure[i] = each.is_none() && !CLASSES.iter().zip(&note.counts).any(|c| as_well(&c));
            let each = each.unwrap_or_else(|| {
                usual * speed(Some(*kind)).or_else(|| speed(None)).unwrap_or(1.0)
            });
            left[i] = count.left as f64 * each;
        }
        Self {
            left,
            unsure,
            clock: 0.0,
            guessed: 0.0,
            ready: [None; KINDS.len()],
        }
    }

    fn of_kind(&self, kind: WorkStage) -> f64 {
        CLASSES
            .iter()
            .zip(self.left)
            .filter(|((_, _, of, _), _)| *of == kind)
            .map(|(_, left)| left)
            .sum()
    }

    /// Work on these classes, one after the other, for at most `most`; what of it was used.
    fn spend(&mut self, classes: &[Class], most: f64) -> f64 {
        let mut used = 0.0;
        for class in classes {
            let i = *class as usize;
            let part = self.left[i].min(most - used).max(0.0);
            if part <= 0.0 {
                continue;
            }
            self.left[i] -= part;
            used += part;
            self.clock += part;
            if self.unsure[i] {
                self.guessed += part;
            }
            if self.left[i] < 1.0 {
                self.left[i] = 0.0;
                let kind = CLASSES[i].2;
                if let Some(at) = kind_at(kind).filter(|_| self.of_kind(kind) <= 0.0) {
                    self.ready[at].get_or_insert((self.clock, self.guessed));
                }
            }
        }
        used
    }

    /// The runs one after the other, each as `shares` divides it.
    fn play(&mut self, note: &Note, going: bool) {
        let (whole, walk) = (millis(note.slice), millis(note.walk));
        if whole <= 0.0 {
            return;
        }
        let mut from = WorkStage::Walking;
        let mut left = whole;
        if going {
            (from, left) = (note.stage, millis(note.slice_left));
        }
        for turn in 0..MOST_SLICES {
            let before: f64 = self.left.iter().sum();
            if before <= 0.0 {
                return;
            }
            if turn > 0 {
                self.clock += BETWEEN;
                (from, left) = (WorkStage::Walking, whole);
            }
            if from == WorkStage::Walking {
                self.clock += walk;
                left = (left - walk).max(0.0);
            }
            let number = note.run + turn as u64 + u64::from(!going);
            self.slice(note.slice, left, from, run::long_first(number));
            if turn > 0 && self.left.iter().sum::<f64>() >= before {
                return;
            }
        }
    }

    /// The turns of one run, from the work on that it does now.
    fn slice(&mut self, whole: Duration, mut left: f64, from: WorkStage, long_first: bool) {
        const FILES: [Class; 3] = [Papers, LargeFiles, OtherFiles];
        const SCANS: [Class; 2] = [ScanPages, PicturePages];
        let third = millis(shares::last(whole));
        let (mut early, mut again) = (false, false);
        for turn in shares::ORDER {
            let waits = |kind| self.of_kind(kind) > 0.0;
            let [files, scans, texts] = [
                WorkStage::Reading,
                WorkStage::Recognition,
                WorkStage::Vectors,
            ]
            .map(waits);
            // The files, the scans and the texts go to and fro, so their stage alone doesn't say
            // which turn it is: the first that may still come.
            let gone = match turn {
                Turn::Files => from > WorkStage::Reading,
                Turn::EarlyTexts => from == WorkStage::Recognition || from > WorkStage::Vectors,
                Turn::LongTexts | Turn::Photos | Turn::Scenes => false,
                _ => from > turn.stage().max(WorkStage::Vectors),
            };
            if gone {
                continue;
            }
            let part = |of: u32| left / f64::from(of);
            let (classes, most): (&[Class], f64) = match turn {
                Turn::Files => (&FILES, part(shares::files(scans, texts))),
                Turn::EarlyTexts => {
                    early = scans && texts && !long_first && left >= millis(shares::EARLY);
                    if !early {
                        continue;
                    }
                    (&[ShortTexts], part(shares::EARLY_TEXTS))
                }
                Turn::Scans => (&SCANS, part(shares::scans(texts, early))),
                Turn::FilesAgain => {
                    again = files || scans;
                    (&FILES, left)
                }
                Turn::ScansAgain => (&SCANS, part(shares::scans(texts, false))),
                Turn::Texts | Turn::TextsAgain => {
                    if turn == Turn::Texts || again {
                        self.texts(whole, &mut left, long_first);
                    }
                    continue;
                }
                Turn::Pictures => (&[Pictures, Films], third),
                Turn::Sounds => (&[Sounds], third),
                Turn::LongTexts => (&[LongTexts, ShortTexts], left),
                Turn::Photos if !KINDS[..5].iter().any(|kind| waits(*kind)) => (&[Photos], third),
                Turn::Scenes if !KINDS[..6].iter().any(|kind| waits(*kind)) => (&[Scenes], third),
                Turn::Photos | Turn::Scenes | Turn::Checks | Turn::PhotoTexts => continue,
            };
            left -= self.spend(classes, most.min(left));
        }
    }

    /// The meaning of texts, long ones first or last.
    fn texts(&mut self, whole: Duration, left: &mut f64, long_first: bool) {
        let last = [WorkStage::Looks, WorkStage::Listening].map(|kind| self.of_kind(kind) > 0.0);
        let last = last.into_iter().map(u32::from).sum();
        for long in [long_first, !long_first] {
            *left -= if long {
                let most = shares::long_texts(whole, rough(*left), last);
                self.spend(&[LongTexts], millis(most))
            } else {
                self.spend(&[ShortTexts], *left)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: f64 = 60_000.0;

    /// Work of so many minutes by class, at a pace that is known.
    fn left(work: &[(Class, f64)]) -> Note {
        let mut note = Note {
            run: 1,
            slice: Duration::from_secs(900),
            ..Note::default()
        };
        for (class, minutes) in work {
            note.counts[*class as usize] = Count {
                left: (minutes * 60.0) as u64,
                done: 60.0,
                ms: 60_000.0,
            };
        }
        note
    }

    fn minutes(note: &Note, going: bool, kind: WorkStage) -> Option<f64> {
        let kinds = ahead(note, going);
        let ready = kinds.iter().find(|one| one.stage == kind)?.ready?;
        Some(ready.as_secs_f64() / 60.0)
    }

    /// Until all is ready that this computer can do, as the window adds it up.
    fn all(note: &Note) -> Option<f64> {
        let kinds = ahead(note, false).into_iter();
        let ready: Option<Vec<_>> = kinds
            .filter(|kind| kind.waits && kind.standing.can())
            .map(|kind| kind.ready)
            .collect();
        Some(ready?.into_iter().max()?.as_secs_f64() / 60.0)
    }

    #[track_caller]
    fn about(told: Option<f64>, expected: f64) {
        assert!(
            told.is_some_and(|told| (told - expected).abs() <= expected * 0.1),
            "{told:?} instead of {expected}"
        );
    }

    #[test]
    fn scans_alone_have_whole_runs_and_the_quiet_minutes_between_them() {
        about(
            minutes(&left(&[(ScanPages, 10.0)]), false, WorkStage::Recognition),
            10.0,
        );
        about(
            minutes(&left(&[(ScanPages, 40.0)]), false, WorkStage::Recognition),
            42.0,
        );
    }

    #[test]
    fn pictures_have_a_third_of_a_run_and_wait_for_the_scans() {
        // Ten minutes of scans leave five of the first run, the next two have five and two.
        let note = left(&[(ScanPages, 10.0), (Pictures, 12.0)]);
        about(minutes(&note, false, WorkStage::Recognition), 10.0);
        about(minutes(&note, false, WorkStage::Looks), 24.0);
        // What the scans take the whole of, nobody else gets.
        let note = left(&[(ScanPages, 30.0), (Sounds, 2.0)]);
        about(minutes(&note, false, WorkStage::Listening), 34.0);
    }

    #[test]
    fn further_places_in_long_videos_come_last_and_hold_up_nothing() {
        let alone = left(&[(ScanPages, 10.0), (Films, 4.0), (Photos, 2.0)]);
        let more = left(&[
            (ScanPages, 10.0),
            (Films, 4.0),
            (Photos, 2.0),
            (Scenes, 9.0),
        ]);
        for kind in [WorkStage::Recognition, WorkStage::Looks, WorkStage::Photos] {
            assert_eq!(minutes(&more, false, kind), minutes(&alone, false, kind));
        }
        let last = minutes(&more, false, WorkStage::Scenes);
        assert!(last > minutes(&more, false, WorkStage::Photos), "{last:?}");
    }

    /// A run may leave turns out. One in another order is a fault here, before a wrong time is told.
    #[test]
    fn the_forecast_and_the_run_know_one_order() {
        let stages = shares::ORDER.map(Turn::stage);
        let run = |stages: &[WorkStage]| {
            let slice = crate::slice::tests::fresh().unwrap();
            slice.in_order();
            for stage in stages {
                slice.work(*stage, 1);
            }
        };
        run(&stages);
        run(&[WorkStage::Reading, WorkStage::Vectors, WorkStage::Removing]);
        let wrong = || run(&[WorkStage::Looks, WorkStage::Recognition]);
        assert!(std::panic::catch_unwind(wrong).is_err());
    }

    #[test]
    fn huge_texts_leave_the_last_stages_their_thirds() {
        let note = left(&[(LongTexts, 60.0), (Pictures, 4.0)]);
        about(minutes(&note, false, WorkStage::Looks), 14.0);
        assert!(minutes(&note, false, WorkStage::Vectors) > Some(60.0));
    }

    #[test]
    fn a_run_that_goes_on_is_taken_from_where_it_is() {
        let mut note = left(&[(ScanPages, 4.0), (Pictures, 4.0)]);
        note.stage = WorkStage::Recognition;
        note.slice_left = Duration::from_secs(6 * 60);
        about(minutes(&note, true, WorkStage::Recognition), 4.0);
        // Two minutes of this run, then after the quiet one the other two.
        about(minutes(&note, true, WorkStage::Looks), 6.0 + 1.0 + 2.0);
        note.walk = Duration::from_secs(120);
        about(
            minutes(&note, true, WorkStage::Looks),
            6.0 + 1.0 + 2.0 + 2.0,
        );
    }

    #[test]
    fn nothing_is_told_that_isnt_known() {
        // Never done here: how long a scan takes says nothing about a recording.
        let mut note = left(&[(ScanPages, 10.0), (Sounds, 60.0)]);
        note.counts[Sounds as usize].ms = 0.0;
        note.counts[Sounds as usize].done = 0.0;
        assert!(minutes(&note, false, WorkStage::Recognition).is_some());
        assert_eq!(minutes(&note, false, WorkStage::Listening), None);
        assert_eq!(all(&note), None);
        // One that was soon over says nothing about the others.
        (
            note.counts[Sounds as usize].ms,
            note.counts[Sounds as usize].done,
        ) = (400.0, 1.0);
        assert_eq!(minutes(&note, false, WorkStage::Listening), None);
        // A small part of the whole may be guessed.
        note.counts[Sounds as usize].left = 60;
        assert!(all(&note).is_some());

        // So little of it is soon done, however wrong the guess is.
        let mut note = left(&[(LargeFiles, 1.0)]);
        note.counts[LargeFiles as usize] = Count {
            left: 60,
            done: 17.0,
            ms: 4_800.0,
        };
        assert!(minutes(&note, false, WorkStage::Reading) < Some(1.0));
        assert!(minutes(&note, false, WorkStage::Reading).is_some());

        // A long text is as many passages as short ones, and those were measured.
        let mut note = left(&[(ShortTexts, 1.0), (LongTexts, 40.0)]);
        note.counts[LongTexts as usize].ms = 0.0;
        note.counts[LongTexts as usize].done = 0.0;
        assert!(minutes(&note, false, WorkStage::Vectors) > Some(40.0));

        // Files not read yet can turn out to be scans.
        let note = left(&[(Papers, 5.0), (ScanPages, 10.0)]);
        about(minutes(&note, false, WorkStage::Reading), 5.0);
        assert_eq!(minutes(&note, false, WorkStage::Recognition), None);
        assert_eq!(all(&note), None);
        // Also where reading them is little beside the work that is known by now.
        let mut note = left(&[(Papers, 1.0), (ScanPages, 300.0)]);
        note.read = MINUTE;
        assert_eq!(all(&note), None);
        // Nearly all of them were read.
        note.read = 20.0 * MINUTE;
        assert!(all(&note).is_some());
    }

    #[test]
    fn what_this_computer_cannot_do_keeps_nothing_waiting() {
        let mut note = left(&[(ScanPages, 10.0), (Sounds, 5.0)]);
        note.stopped(WorkStage::Recognition);
        about(minutes(&note, false, WorkStage::Listening), 5.0);
        assert_eq!(minutes(&note, false, WorkStage::Recognition), None);
        about(all(&note), 5.0);
        // It ended with a fault, which is no lack of a program.
        assert!(ahead(&note, false).iter().any(|kind| {
            kind.stage == WorkStage::Recognition
                && kind.waits
                && !kind.standing.lacks
                && kind.standing.stopped
        }));

        let mut note = left(&[(ScanPages, 10.0), (Sounds, 5.0)]);
        note.kinds[4].lacks = true;
        assert_eq!(minutes(&note, false, WorkStage::Listening), None);
        about(minutes(&note, false, WorkStage::Recognition), 10.0);
        about(all(&note), 10.0);
    }

    #[test]
    fn time_goes_to_the_work_it_was_spent_on() {
        let pause = || std::thread::sleep(Duration::from_millis(30));
        let mut meter = Meter::new(Note::default(), Instant::now());
        meter.begin(false);
        meter.set(ScanPages, 9);
        meter.stage(WorkStage::Walking);
        pause();
        meter.stage(WorkStage::Reading);
        assert!(meter.note.walk >= Duration::from_millis(30));
        let from = Instant::now();
        meter.stage(WorkStage::Recognition);
        for _ in 0..3 {
            pause();
            meter.done(ScanPages, 1);
        }
        // What saving them took is theirs, what came after it isn't.
        pause();
        meter.stage(WorkStage::Vectors);
        let most = from.elapsed().as_secs_f64() * 1000.0;
        pause();
        meter.stage(WorkStage::Looks);
        let scans = meter.note.counts[ScanPages as usize];
        assert_eq!((scans.left, scans.done), (6, 3.0));
        assert!((120.0..=most).contains(&scans.ms), "{scans:?} of {most}");
        assert_eq!(meter.note.counts[ShortTexts as usize].ms, 0.0);
        // Nobody has recordings; the scans, met only while reading, stay in sight once they are read.
        meter.done(ScanPages, 6);
        let kinds = ahead(&meter.note, true);
        let kinds: Vec<_> = kinds.iter().map(|k| (k.stage, k.waits)).collect();
        assert_eq!(kinds, [(WorkStage::Recognition, false)]);
    }

    #[test]
    fn the_newest_work_soon_counts_most() {
        let mut count = Count::default();
        for _ in 0..60 {
            count.took(10, MINUTE);
        }
        assert_eq!(count.each(), Some(6_000.0));
        // Another program takes the computer: everything takes four times as long.
        for _ in 0..15 {
            count.took(10, 4.0 * MINUTE);
        }
        assert!(count.each() > Some(18_000.0), "{count:?}");
    }
}
