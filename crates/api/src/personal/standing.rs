//! What a program that goes on (the window) keeps between two looks at how things stand, so
//! that a look where nothing changed costs a few questions to the system and no reading.
//!
//! There is no record of changes that somebody could forget to write: the file system keeps
//! one. What a status rests on is replaced by a rename, which moves the time of its folder, or
//! appended to, which moves its own. Each part is kept with the stamps it was read under and
//! read again when one of them is another one. Only what was read from files is kept. What
//! follows from it (what runs, who died, what waits) is worked out at every look.
//!
//! - Stamps are compared for equality, never for "newer": a clock may be set back.
//! - A stamp is taken before what it stands for is read.
//! - Stamps have a grain, up to two seconds. A part is read once more when its stamp is older
//!   than that by the steady clock, so a second change within the grain does not stay unseen.
//! - What was read while any file could not be read is asked again soon, whatever came of it.
//!   Nobody has to say so: `jsr_sys::met` counts the errors where files are opened.
//! - Once a minute all of it is forgotten and read anew. Whatever nobody has thought of here
//!   stands no longer than that.
//! - What only a hand changes without its folder noticing is asked in turn, a few at each look.
use super::{
    journal::{self, History, Journal},
    registry::{SlotForm, refuse_newer_index_by, slot_form},
    state::{Inputs, Recorded},
    *,
};
use jsr_engine::plant;
use jsr_settings::window;
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
    time::Instant,
};

/// Longer than the coarsest grain of a file's times (two seconds, on FAT).
const GRAIN: Duration = Duration::from_millis(2_500);
/// How long an answer that says something is wrong stands without a stamp moving.
const FAILURE: Duration = Duration::from_secs(5);
/// So many of the things asked in turn are asked at one look.
const TURN: usize = 8;
/// How long the way to a chosen folder is taken to be the same while the same folder is there.
const FOLLOWED: Duration = Duration::from_secs(30);
/// How long anything may stand before all is read anew.
const ANEW: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Way {
    /// The entry itself, also where it is a link.
    Entry,
    /// What a link leads to.
    Behind,
    /// Where a chosen folder really is, and whether it is there.
    Folder,
}

type Key = (Way, PathBuf);
/// The number of a stamp, and since when it is known if its grain matters.
type Told = (u64, Option<Instant>);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Stamp {
    There(bool, u64, Vec<u8>),
    /// Where a chosen folder led to, whether it was there, and which folder it is.
    Folder(PathBuf, bool, Option<Vec<u8>>),
    Not(io::ErrorKind),
}

impl Stamp {
    fn take((kind, path): &Key) -> Self {
        #[cfg(test)]
        if let Some(stamp) = standing_tests::frozen(path) {
            return stamp;
        }
        let metadata = match kind {
            Way::Entry => fs::symlink_metadata(path),
            Way::Behind => fs::metadata(path),
            Way::Folder => {
                let which = which_folder(path);
                let (path, there) = jsr_settings::follow_path(path);
                return Self::Folder(path, there, which);
            }
        };
        match metadata {
            Ok(m) => Self::There(m.is_file(), m.len(), jsr_sys::file_stamp(&m)),
            Err(e) => Self::Not(e.kind()),
        }
    }
}

/// Which folder stands at this path, through any links, whatever is written in it.
fn which_folder(path: &Path) -> Option<Vec<u8>> {
    let metadata = fs::metadata(path).ok().filter(fs::Metadata::is_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let numbers = [metadata.dev(), metadata.ino()];
        Some(numbers.iter().flat_map(|n| n.to_le_bytes()).collect())
    }
    #[cfg(not(unix))]
    {
        let made = metadata.created().ok()?;
        Some(jsr_sys::nanos(made).to_le_bytes().into())
    }
}

struct Seen {
    stamp: Stamp,
    /// When this stamp was first met, by the steady clock.
    since: Instant,
    /// When a chosen folder was last followed through every link.
    followed: Instant,
    /// Another one for every other stamp.
    number: u64,
    asked: u64,
    used: u64,
    /// The last look that wanted it as it is then. The others wait for their turn.
    wanted: u64,
}

/// Something a part rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum On {
    /// Asked at every look.
    Now(PathBuf),
    /// The same, through a link.
    Behind(PathBuf),
    /// Asked in turn.
    Turn(PathBuf),
    /// A folder that holds an index: which commit it has. The one in use at every look.
    Slot(PathBuf, bool),
}

/// How long a part that was read may stand while no stamp moves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Trust {
    Kept,
    /// Something is wrong: asked again a little later in any case.
    Briefly,
    /// It could not be read, or something is under way that no stamp tells.
    No,
}

struct Part<T> {
    value: Arc<T>,
    at: Instant,
    on: Vec<On>,
    numbers: Vec<u64>,
    trust: Trust,
    /// What it turned out to rest on was met only after it was read: read again then.
    again: Option<Instant>,
}

/// A folder with an index as its names tell it. The name of a commit is not enough: another
/// index can have come to its place, and a file the commit needs can be gone.
struct Slot {
    /// The numbers of the folder, the marker and the commit file it was listed under.
    of: [u64; 3],
    listed: Instant,
    marker: Stamp,
    commit: Option<(PathBuf, Stamp)>,
    names: BTreeSet<std::ffi::OsString>,
    number: u64,
}

#[derive(Default)]
struct Stamps {
    /// Reads once and forgets: nothing is asked for stamps.
    once: bool,
    look: u64,
    /// The time this look was given, and when that was.
    now: Option<(Instant, Instant)>,
    seen: HashMap<Key, Seen>,
    slots: HashMap<PathBuf, Slot>,
    numbers: u64,
    /// Files and folders asked for at this look.
    asked: u64,
    /// Every stamp stays as it was first met: for tests.
    held: bool,
}

impl Stamps {
    fn now(&self) -> Instant {
        let real = Instant::now();
        self.now
            .map_or(real, |(given, at)| given + real.duration_since(at))
    }

    fn begin(&mut self, now: Instant) {
        self.look += 1;
        self.now = Some((now, Instant::now()));
        self.asked = 0;
        let last = self.look - 1;
        self.seen.retain(|_, seen| seen.used >= last);
        self.slots
            .retain(|path, _| self.seen.contains_key(&(Way::Entry, path.clone())));
        let mut turn: Vec<_> = self
            .seen
            .iter()
            .filter(|(_, seen)| seen.wanted != last)
            .map(|(key, seen)| (seen.asked, key.clone()))
            .collect();
        turn.sort();
        if plant("standing-asks-nothing-in-turn") {
            turn.clear();
        }
        for (_, key) in turn.into_iter().take(TURN) {
            self.ask(key, false);
        }
    }

    fn next(&mut self) -> u64 {
        self.numbers += 1;
        self.numbers
    }

    /// Ask the system for this stamp, whatever is known.
    fn ask(&mut self, key: Key, now: bool) -> Told {
        self.asked += 1;
        let time = self.now();
        // Where a folder leads to takes a question for every folder above it. While the same one
        // stands at its path that is asked again only now and then.
        let same = self.seen.get(&key).and_then(|seen| match &seen.stamp {
            Stamp::Folder(_, _, which)
                if time < seen.followed + FOLLOWED && *which == which_folder(&key.1) =>
            {
                Some(seen.stamp.clone())
            }
            _ => None,
        });
        let followed = same.is_none();
        let held = self.seen.get(&key).filter(|_| self.held);
        let stamp = held
            .map(|seen| seen.stamp.clone())
            .or(same)
            .unwrap_or_else(|| Stamp::take(&key));
        let look = self.look;
        let fresh = self.next();
        let seen = self.seen.entry(key).or_insert_with(|| Seen {
            stamp: stamp.clone(),
            since: time,
            followed: time,
            number: fresh,
            asked: look,
            used: look,
            wanted: 0,
        });
        if seen.stamp != stamp {
            (seen.stamp, seen.since, seen.number) = (stamp, time, fresh);
        }
        if followed {
            seen.followed = time;
        }
        (seen.asked, seen.used) = (look, look);
        if now {
            seen.wanted = look;
        }
        (seen.number, Some(seen.since))
    }

    /// The number of this stamp; `now`: as it is at this look.
    fn stamp(&mut self, key: Key, now: bool) -> Told {
        match self.seen.get_mut(&key) {
            Some(seen) if !now || seen.asked == self.look => {
                seen.used = self.look;
                if now {
                    seen.wanted = self.look;
                }
                (seen.number, Some(seen.since))
            }
            _ => self.ask(key, now),
        }
    }

    fn entry(path: &Path) -> Key {
        (Way::Entry, path.to_owned())
    }

    fn of(&mut self, on: &On) -> Told {
        match on {
            On::Now(path) => self.stamp(Self::entry(path), true),
            On::Behind(path) => self.stamp((Way::Behind, path.clone()), true),
            On::Turn(path) => self.stamp(Self::entry(path), false),
            On::Slot(path, now) => self.slot(path, *now),
        }
    }

    fn folder(&mut self, path: &Path) -> (PathBuf, bool) {
        let key = (Way::Folder, path.to_owned());
        self.stamp(key.clone(), false);
        match self.seen.get(&key).map(|seen| &seen.stamp) {
            Some(Stamp::Folder(path, there, _)) => (path.clone(), *there),
            _ => jsr_settings::follow_path(path),
        }
    }

    fn slot(&mut self, path: &Path, now: bool) -> Told {
        let folder = Self::entry(path);
        let marker = Self::entry(&path.join(jsr_store::MARKER_NAME));
        let of = |stamps: &mut Self, commit: Option<&PathBuf>| {
            let mut number = |key, now| stamps.stamp(key, now).0;
            [
                number(folder.clone(), now),
                number(marker.clone(), false),
                commit.map_or(0, |path| number(Self::entry(path), false)),
            ]
        };
        let since = self.stamp(folder.clone(), now).1.unwrap_or(self.now());
        let time = self.now();
        let commit = |stamps: &Self| {
            let slot = stamps.slots.get(path)?;
            Some(slot.commit.as_ref()?.0.clone())
        };
        let before = commit(self);
        let numbers = of(self, before.as_ref());
        if let Some(slot) = self.slots.get(path)
            && slot.of == numbers
            && (slot.listed >= since + GRAIN || time < since + GRAIN)
        {
            return (slot.number, None);
        }
        // Names only: asking for the size of each would cost as much as opening the index.
        self.asked += 1;
        let errors = met::so_far();
        let names: BTreeSet<_> = met::entries(path)
            .map(|entry| entry.file_name())
            .filter(|name| !name.as_encoded_bytes().starts_with(b"pin-"))
            .collect();
        let newest = names
            .iter()
            .rfind(|name| name.as_encoded_bytes().starts_with(b"commit-"))
            .map(|name| path.join(name));
        let of = of(self, newest.as_ref());
        let mut met = |key: &Key| {
            self.stamp(key.clone(), false);
            let gone = Stamp::Not(io::ErrorKind::NotFound);
            self.seen.get(key).map_or(gone, |seen| seen.stamp.clone())
        };
        let marker = met(&marker);
        let commit = newest.map(|path| {
            let stamp = met(&Self::entry(&path));
            (path, stamp)
        });
        let same = self.slots.remove(path).filter(|slot| {
            if plant("standing-commit-by-its-name") {
                let name = |commit: &Option<(PathBuf, Stamp)>| commit.as_ref().map(|c| c.0.clone());
                return name(&slot.commit) == name(&commit);
            }
            slot.marker == marker && slot.commit == commit && slot.names.is_subset(&names)
        });
        let (number, names) = match same {
            // Files a run is still writing belong to no commit yet.
            Some(slot) => (slot.number, slot.names),
            None => (self.next(), names),
        };
        let slot = Slot {
            of,
            listed: time,
            marker,
            commit,
            names,
            number,
        };
        // A folder that could not be listed is listed again at the next look.
        if met::so_far() == errors {
            self.slots.insert(path.to_owned(), slot);
        }
        (number, None)
    }

    /// The part in `kept` if nothing it rests on moved, else as `read` gives it now, with what
    /// else it turned out to rest on.
    fn part<T>(
        &mut self,
        kept: &mut Option<Part<T>>,
        on: Vec<On>,
        read: impl FnOnce() -> (T, Trust, Vec<On>),
    ) -> Arc<T> {
        if self.once {
            return Arc::new(read().0);
        }
        let now = self.now();
        let mut before = Vec::new();
        if let Some(part) = kept
            && part.on.starts_with(&on)
        {
            let of: Vec<_> = part.on.iter().map(|on| self.of(on)).collect();
            let settled = |since: Option<Instant>| {
                since.is_none_or(|since| part.at >= since + GRAIN || now < since + GRAIN)
                    || plant("standing-believes-a-young-stamp")
            };
            let stands = match part.trust {
                Trust::Kept => true,
                Trust::Briefly => {
                    now < part.at + FAILURE || plant("standing-keeps-a-failure-for-good")
                }
                Trust::No => false,
            };
            if stands
                && part.again.is_none_or(|again| now < again)
                && of.iter().map(|(number, _)| number).eq(&part.numbers)
                && of.iter().all(|(_, since)| settled(*since))
            {
                return part.value.clone();
            }
            before = of.iter().map(|(number, _)| *number).collect();
        }
        let mut numbers: Vec<_> = on.iter().map(|on| self.of(on).0).collect();
        let errors = met::so_far();
        let (value, mut trust, more) = read();
        // Whoever read it may not know that something in it could not be read.
        if trust == Trust::Kept && met::so_far() != errors && !plant("standing-keeps-what-failed") {
            trust = Trust::Briefly;
        }
        let more: Vec<_> = more.into_iter().map(|on| (self.of(&on), on)).collect();
        let known = more.iter().all(|((number, _), _)| before.contains(number));
        numbers.extend(more.iter().map(|(told, _)| told.0));
        let value = Arc::new(value);
        *kept = Some(Part {
            value: value.clone(),
            at: now,
            on: on
                .into_iter()
                .chain(more.into_iter().map(|(_, on)| on))
                .collect(),
            numbers,
            trust,
            again: (!known).then_some(now + GRAIN),
        });
        value
    }
}

type Refusal = Option<(jsr_engine::Kind, String)>;

/// Which index is in use, and the folders of others.
pub(super) struct Indexes {
    pub registry: Option<Registry>,
    pub unused: Vec<PathBuf>,
}

/// See the top of this file. Kept in memory only, by the program that asks.
#[derive(Default)]
pub struct Standing {
    stamps: Stamps,
    places: Option<Places>,
    /// Added to the steady clock by tests.
    faster: Duration,
    /// Since when parts are kept.
    since: Option<Instant>,
    settings: Option<Part<[Result<Arc<Settings>>; 2]>>,
    refusal: Option<Part<Refusal>>,
    run: Option<Part<bool>>,
    looks: Option<Part<Value>>,
    progress: Option<Part<Value>>,
    ahead: Option<Part<Option<jsr_engine::ahead::Note>>>,
    next: Option<Part<next::Standing>>,
    window: Option<Part<WindowKept>>,
    journal: Option<Part<Option<journal::History>>>,
    indexes: Option<Part<Indexes>>,
    index: Option<Part<Recorded>>,
    changes: Option<Part<Option<Vec<Value>>>>,
    models: Option<Part<Vec<models::StateEntry>>>,
    schedule: Option<Part<Value>>,
    rebuild: Option<Part<std::result::Result<rebuild::Reservation, String>>>,
}

/// What the window keeps for itself beside the settings.
pub struct WindowKept {
    /// The revision of the display choices and the choices, or why they can't be read.
    pub look: std::result::Result<(String, window::Look), String>,
    pub place: Option<window::Place>,
    pub not_now: Vec<String>,
}

/// How things stand, for a program that goes on.
pub struct Stands {
    pub mine: Mine,
    /// As `Mine::settings` gives them.
    pub settings: Arc<Settings>,
    /// As `Mine::state` gives it, without the sizes of the folders (`places`).
    pub view: StateView,
    /// As `rebuild::status` gives it.
    pub rebuild: std::result::Result<rebuild::Reservation, String>,
    /// The files the person wants read first.
    pub next: Arc<next::Standing>,
    pub window: Arc<WindowKept>,
}

impl Standing {
    /// For one answer: everything is read, nothing kept.
    pub(super) fn once() -> Self {
        Self {
            stamps: Stamps {
                once: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// How many files and folders the last look asked for.
    pub fn asked(&self) -> u64 {
        self.stamps.asked
    }

    /// Lets the steady clock of this value run ahead: for tests.
    #[doc(hidden)]
    pub fn later(&mut self, by: Duration) {
        self.faster += by;
    }

    /// Every stamp stays what it is now, whatever happens to the files: for tests.
    #[doc(hidden)]
    pub fn hold(&mut self) {
        self.stamps.held = true;
    }

    /// The next look reads everything: before something is decided for good.
    pub fn forget(&mut self) {
        *self = Self {
            faster: self.faster,
            ..Self::default()
        };
    }

    pub fn look(&mut self, programs: impl Into<PathBuf>) -> Result<Stands> {
        let places = Places::find()?;
        let now = Instant::now() + self.faster;
        let old = self.since.is_none_or(|since| now >= since + ANEW)
            && !(self.since.is_some() && plant("standing-never-starts-anew"));
        if old || self.places.as_ref() != Some(&places) {
            self.forget();
            (self.since, self.places) = (Some(now), Some(places.clone()));
        }
        self.stamps.begin(now);
        if let Some((kind, message)) = &*self.refusal(&places) {
            return Err(Error::new(*kind, message.clone()));
        }
        let settings = match &self.settings(&places)[0] {
            Ok(settings) => settings.clone(),
            Err(error) => return Err(Error::new(error.kind, &error.message)),
        };
        let mine = Mine {
            programs: programs.into(),
            places,
        };
        let view = self.view(&mine, false);
        let rebuild = match &*self.reservation(&mine.places) {
            Ok(found) => Ok(found.clone()),
            Err(why) => Err(why.clone()),
        };
        let (next, window) = (self.next(&mine.places), self.window(&mine.places));
        Ok(Stands {
            mine,
            settings,
            view,
            rebuild,
            next,
            window,
        })
    }

    /// The settings as saved or their defaults, and as a run reads them.
    fn settings(&mut self, places: &Places) -> Arc<[Result<Arc<Settings>>; 2]> {
        let folder = &places.settings;
        let on = vec![
            On::Now(folder.clone()),
            On::Now(folder.join("settings.json")),
            On::Turn(folder.join(jsr_sys::PLACE_MARKER)),
        ];
        self.stamps.part(&mut self.settings, on, || {
            let run = Settings::read_for_run(places).map(Arc::new);
            let own = match &run {
                Ok(run) if run.change.is_some() => Ok(run.clone()),
                _ => Settings::read(places).map(Arc::new),
            };
            let trust = if own.is_ok() && run.is_ok() {
                Trust::Kept
            } else {
                Trust::Briefly
            };
            ([own, run], trust, Vec::new())
        })
    }

    /// Why this program must not use this profile, if a newer one wrote it. Its first commit in
    /// a folder of its own tells it, long before the registry names that folder.
    fn refusal(&mut self, places: &Places) -> Arc<Refusal> {
        let settings = self.settings(places);
        let current = self.index.as_ref().and_then(|part| part.value.path.clone());
        let on = vec![
            On::Now(places.settings.clone()),
            On::Now(places.settings.join("settings.json")),
            On::Now(places.data.clone()),
            On::Turn(places.data.join("indexes.json")),
            On::Turn(places.data.join(jsr_sys::PLACE_MARKER)),
        ];
        self.stamps.part(&mut self.refusal, on, || {
            if let Err(error) = &settings[1]
                && error.kind == Kind::AnotherForm
            {
                let refused = Some((error.kind, error.message.clone()));
                return (refused, Trust::Briefly, Vec::new());
            }
            let mut slots = Vec::new();
            let mut sure = true;
            let refused = refuse_newer_index_by(places, |path| {
                if !plant("standing-other-indexes-ignored") {
                    slots.push(On::Slot(path.to_owned(), current.as_deref() == Some(path)));
                }
                let form = slot_form(path);
                sure &= !matches!(form, SlotForm::Unreadable);
                form
            })
            .err()
            .map(|error| (error.kind, error.message));
            let trust = if sure && refused.is_none() {
                Trust::Kept
            } else {
                Trust::Briefly
            };
            (refused, trust, slots)
        })
    }

    fn indexes(&mut self, places: &Places) -> Arc<Indexes> {
        let on = vec![
            On::Now(places.data.clone()),
            On::Turn(places.data.join("indexes.json")),
            On::Turn(places.data.join(jsr_sys::PLACE_MARKER)),
        ];
        self.stamps.part(&mut self.indexes, on, || {
            let registry = owned::check(&places.data, PlaceKind::Data)
                .map_err(Error::from)
                .and_then(|()| Registry::read(places));
            let trust = if registry.is_ok() {
                Trust::Kept
            } else {
                Trust::Briefly
            };
            let registry = registry.ok().flatten();
            let current = registry.as_ref().and_then(|r| r.entry().ok()?.path().ok());
            // A new index says why it was made. The folder of the one before stays until it is
            // deleted.
            let unused = current
                .as_ref()
                .map_or_else(Vec::new, |current| unused_indexes(places, current));
            // Whether a folder of another name holds an index, its marker tells.
            let marked = |path: PathBuf| On::Turn(path.join(jsr_store::MARKER_NAME));
            let more = if current.is_some() {
                registry::unnumbered(places)
                    .into_iter()
                    .map(marked)
                    .collect()
            } else {
                Vec::new()
            };
            (Indexes { registry, unused }, trust, more)
        })
    }

    fn index(&mut self, places: &Places) -> Arc<Recorded> {
        let indexes = self.indexes(places);
        let current = indexes.registry.as_ref();
        let current = current.and_then(|r| r.entry().ok()?.path().ok());
        let mut on = vec![
            On::Now(places.data.clone()),
            On::Turn(places.data.join("indexes.json")),
        ];
        // Known before it is opened: what is read is never older than its stamp.
        on.extend(current.map(|path| On::Slot(path, true)));
        self.stamps.part(&mut self.index, on, || {
            let (recorded, trust) = Recorded::read(places);
            (recorded, trust, Vec::new())
        })
    }

    /// The journal as it is now, also when it was asked for a moment ago.
    fn journal(&mut self, places: &Places, again: bool) -> Arc<Option<History>> {
        let journal = Journal::new(&places.run);
        let path = journal.path().to_owned();
        if again && !self.stamps.once && !plant("standing-calls-a-finished-run-dead") {
            self.stamps.ask(Stamps::entry(&path), true);
        }
        self.stamps
            .part(&mut self.journal, vec![On::Now(path)], || {
                let history = journal.read().ok();
                let trust = if history.is_some() {
                    Trust::Kept
                } else {
                    Trust::No
                };
                (history, trust, Vec::new())
            })
    }

    pub(super) fn view(&mut self, mine: &Mine, sizes: bool) -> StateView {
        let places = &mine.places;
        let settings = self.settings(places);
        let on = vec![
            On::Now(places.run.clone()),
            On::Turn(places.run.join(jsr_sys::PLACE_MARKER)),
        ];
        let read_notes = self.stamps.part(&mut self.run, on, || {
            let ours = owned::check(&places.run, PlaceKind::Run).is_ok();
            (
                ours,
                if ours { Trust::Kept } else { Trust::Briefly },
                Vec::new(),
            )
        });
        let (mut note, mut progress) = (Arc::new(Value::Null), Arc::new(Value::Null));
        let mut ahead = Arc::new(None);
        let (mut history, mut lock) = (Arc::new(None), None);
        if *read_notes {
            (history, lock) = state::journal_and_lock(places, |again| self.journal(places, again));
            self.stamps.asked += 1;
            note = self.note(places, "looks.json");
            progress = self.note(places, "progress.json");
            ahead = self.ahead(places);
        }
        let indexes = self.indexes(places);
        let index = self.index(places);
        let changes = places.settings.join("changes.log");
        let changes = self
            .stamps
            .part(&mut self.changes, vec![On::Now(changes)], || {
                let changes = state::last_changes(places);
                let trust = if changes.is_some() {
                    Trust::Kept
                } else {
                    Trust::No
                };
                (changes, trust, Vec::new())
            });
        let schedule = self.schedule(mine);
        let models = self.models(places);
        let chosen = settings[1].as_ref().ok().filter(|s| s.change.is_some());
        let working = chosen.map_or_else(Vec::new, |settings| {
            if self.stamps.once {
                working_set(settings)
            } else {
                let mut there = HashMap::new();
                for folder in &settings.folders {
                    let path = &folder.path;
                    there.insert(path.clone(), self.stamps.folder(path));
                }
                jsr_settings::working_set_known(settings, |path| {
                    let known = there.get(path).cloned();
                    known.unwrap_or_else(|| jsr_settings::follow_path(path))
                })
            }
        });
        state::derive(Inputs {
            places,
            settings: &settings[1],
            note: &note,
            progress: &progress,
            ahead: Option::as_ref(&ahead),
            history: Option::as_ref(&history),
            lock,
            working,
            indexes: &indexes,
            index: &index,
            changes: Option::as_ref(&changes),
            schedule: &schedule,
            models: &models,
            sizes,
        })
    }

    fn note(&mut self, places: &Places, name: &str) -> Arc<Value> {
        let path = places.run.join(name);
        let on = vec![On::Now(places.run.clone()), On::Turn(path.clone())];
        let kept = if name == "looks.json" {
            &mut self.looks
        } else {
            &mut self.progress
        };
        self.stamps.part(kept, on, || {
            let note = state::read_note(&path);
            let trust = if note.is_null() {
                Trust::Briefly
            } else {
                Trust::Kept
            };
            (note, trust, Vec::new())
        })
    }

    fn ahead(&mut self, places: &Places) -> Arc<Option<jsr_engine::ahead::Note>> {
        let on = vec![
            On::Now(places.run.clone()),
            On::Turn(places.run.join(ahead::FILE)),
        ];
        self.stamps.part(&mut self.ahead, on, || {
            let note = ahead::note(places);
            let trust = if note.is_some() {
                Trust::Kept
            } else {
                Trust::Briefly
            };
            (note, trust, Vec::new())
        })
    }

    fn next(&mut self, places: &Places) -> Arc<next::Standing> {
        let on = vec![
            On::Now(places.run.clone()),
            On::Turn(places.run.join(next::ASKED)),
            On::Turn(places.run.join(next::ANSWER)),
        ];
        self.stamps.part(&mut self.next, on, || {
            let found = next::standing(places);
            let trust = if found.answered {
                Trust::Briefly
            } else {
                Trust::Kept
            };
            (found, trust, Vec::new())
        })
    }

    fn window(&mut self, places: &Places) -> Arc<WindowKept> {
        let on = vec![
            On::Now(places.settings.clone()),
            On::Turn(places.settings.join(window::NAME)),
            On::Turn(places.settings.join(jsr_sys::PLACE_MARKER)),
        ];
        self.stamps.part(&mut self.window, on, || {
            let kept = WindowKept {
                look: window::read(places).map_err(|error| error.to_string()),
                place: window::place(places).unwrap_or_default(),
                not_now: window::not_now(places).unwrap_or_default(),
            };
            let trust = if kept.look.is_ok() {
                Trust::Kept
            } else {
                Trust::Briefly
            };
            (kept, trust, Vec::new())
        })
    }

    fn schedule(&mut self, mine: &Mine) -> Arc<Value> {
        let (folder, files) = schedule::kept_at(&mine.places);
        let mut on = vec![On::Behind(folder)];
        on.extend(files.into_iter().map(On::Turn));
        self.stamps.part(&mut self.schedule, on, || {
            (schedule::kept(mine), Trust::Kept, Vec::new())
        })
    }

    fn models(&mut self, places: &Places) -> Arc<Vec<models::StateEntry>> {
        let on = vec![
            On::Now(places.models.clone()),
            On::Turn(places.data.join(jsr_sys::PLACE_MARKER)),
            On::Turn(places.models.join(jsr_sys::PLACE_MARKER)),
            On::Turn(places.models.join("agreed.json")),
        ];
        self.stamps.part(&mut self.models, on, || {
            let (states, files) = models::observed(places);
            // Who fetches holds a lock. One that was killed changes no file: the lock tells.
            let going = states.iter().any(models::StateEntry::going);
            let trust = if going && !plant("standing-trusts-a-download-under-way") {
                Trust::No
            } else {
                Trust::Kept
            };
            (states, trust, files.into_iter().map(On::Turn).collect())
        })
    }

    fn reservation(
        &mut self,
        places: &Places,
    ) -> Arc<std::result::Result<rebuild::Reservation, String>> {
        let current = self.index.as_ref().and_then(|part| part.value.path.clone());
        let mut on = vec![
            On::Now(places.run.clone()),
            On::Now(places.data.clone()),
            On::Now(places.settings.join("settings.json")),
            On::Turn(places.data.join("indexes.json")),
        ];
        on.extend(current.map(|path| On::Slot(path, true)));
        self.stamps.part(&mut self.rebuild, on, || {
            let status = rebuild::status(places).map_err(|error| error.message);
            let trust = if status.is_ok() {
                Trust::Kept
            } else {
                Trust::Briefly
            };
            let more = if plant("standing-reservation-unasked") {
                Vec::new()
            } else {
                rebuild::rests_on(places)
            };
            (status, trust, more.into_iter().map(On::Turn).collect())
        })
    }
}

#[path = "standing_tests.rs"]
#[cfg(test)]
mod standing_tests;
