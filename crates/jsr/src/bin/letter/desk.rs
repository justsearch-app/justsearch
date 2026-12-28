//! Single owner for settings and foreground indexing. The window thread only
//! enqueues requests. A shell message can refer to an existing choice or to an
//! uncommitted selection from the native dialog; it cannot prescribe a path.
use crate::{
    kept::{COUNTING, Kept},
    model_tools::{LOOK, MEANING, READER, usable},
    support::{Trouble, trouble},
};
use jsr_api::{Edit, Mine, Pace, Settings, Switch, Work};
use jsr_settings::window::{self, Look};
use jsr_sys::window::{Failure, Input, Port};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Request {
    Start,
    Remember {
        view: Option<crate::resume::Bookmark>,
    },
    /// Settings was opened or closed: only so much, never what is chosen there.
    Settings {
        open: bool,
    },
    /// Another language was chosen: the page is to come again in it.
    Anew,
    Search {
        job: crate::search::Query,
    },
    Gather {
        id: u32,
        at: String,
        #[serde(default)]
        revision: u32,
        #[serde(default)]
        names: Vec<String>,
    },
    Collect {
        choice: crate::collect::Choice,
    },
    #[serde(skip)]
    Collected(Box<crate::collect::Order>),
    Hold {
        ticket: Option<String>,
    },
    Open {
        job: crate::original::Open,
    },
    CancelOpen,
    Space {
        action: crate::shelf::Action,
    },
    /// The Space as a folder of copies, for somebody else.
    Folder {
        ask: crate::shelf::Ask,
    },
    Preview {
        id: u32,
        jobs: Vec<crate::preview::Job>,
    },
    View {
        ask: crate::views::Ask,
    },
    Play {
        ask: crate::play::Ask,
    },
    Read {
        job: crate::reading::Read,
    },
    Status {
        /// The person came back to the window.
        #[serde(default)]
        back: bool,
        /// The window stands open in view, and a minute went by.
        #[serde(default)]
        still: bool,
    },
    Places,
    /// A few questions this person's files answer well, for the start screen.
    Examples {
        scope: String,
    },
    Models,
    /// Where the person put the search bar and the open file.
    Place {
        place: window::Place,
    },
    /// "Not now" to an offer: a scan language, or searching by meaning.
    NotNow {
        code: String,
    },
    Assistants {
        id: u32,
        choice: Option<crate::assistants::Choice>,
    },
    Shortcut {
        id: u32,
        choice: Option<crate::assistants::ShortcutChoice>,
    },
    Schedule {
        id: u32,
        change: Option<crate::schedule::Change>,
    },
    FetchModel {
        name: String,
        digest: String,
    },
    Pick {
        id: u32,
    },
    /// How many files programs keep in a folder that was picked.
    Kept {
        choice: u32,
    },
    Apply {
        id: u32,
        seen: String,
        changes: Vec<Change>,
        display: Option<DisplayEdit>,
    },
    Refresh {
        scope: Option<String>,
    },
    Rebuild {
        seen: String,
    },
    /// The Space "How it works", made where there is none. `anew`: as it is at the beginning.
    Guide {
        #[serde(default)]
        anew: bool,
    },
    /// Ctrl+W and Ctrl+Q close the window, F11 gives it the whole screen.
    Leave,
    WholeScreen,
    KeptData,
    /// What was read from files that are gone goes now.
    Forget,
    DeleteData,
    /// Only after the person pressed Send.
    Feedback {
        id: u32,
        text: String,
        email: String,
    },
    /// Written and not sent: saved on this computer.
    FeedbackDraft {
        draft: jsr_settings::feedback::Draft,
    },
    /// The person saw that what they wrote about is done.
    FeedbackSeen {
        ids: Vec<String>,
    },
    /// The files that could not be read, by reason.
    Unread {
        id: u32,
    },
    /// Which files a search reaches were read only in part.
    Partly {
        ask: crate::partly::Ask,
    },
    /// This file is to be read before all others.
    ReadNext {
        ticket: String,
    },
    /// Reading goes on although no power is connected, until it was once again.
    Battery,
    StopModel,
    /// An earlier search that found nothing, asked once more beside the one in use.
    Again {
        id: u32,
        job: crate::search::Query,
    },
    /// News of later versions: the person's answer, or a press on a button for it.
    Updates {
        id: u32,
        act: crate::updates::Act,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DisplayEdit {
    seen: String,
    look: Look,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum Change {
    Add {
        choice: u32,
        replace: Option<usize>,
        /// Without what programs keep in it.
        #[serde(default)]
        without: bool,
    },
    Remove {
        folder: usize,
    },
    Exclude {
        folder: Option<usize>,
        entry: String,
        omit: bool,
        /// Typed just now: saved in the form that fits what is here.
        #[serde(default)]
        typed: bool,
    },
    Work {
        state: Work,
    },
    Pace {
        pace: Pace,
    },
    Pictures {
        pictures: Switch,
    },
    Recordings {
        recordings: Switch,
    },
    Languages {
        languages: Vec<String>,
    },
}

pub(super) fn post(port: &Port, data: Value) {
    crate::events::observed(&data);
    if let Ok(encoded) = serde_json::to_string(&data.to_string()) {
        port.deliver(encoded);
    }
}

fn problem(port: &Port, message: &str) {
    post(port, json!({"kind":"problem","message":message}));
}

pub(super) fn display(path: &Path) -> String {
    let mut name = path.display().to_string();
    if let Some(clean) = name.strip_prefix(r"\\?\") {
        name = clean.to_owned();
    }
    if path.to_str().is_none() {
        name.push_str(" (");
        name.push_str(&jsr_engine::hex(path.as_os_str().as_encoded_bytes()));
        name.push(')');
    }
    name
}

/// Never a folder inside the profile. An installed profile is left out of a
/// chosen parent, as on the command line; a portable one sits beside its
/// programs, so its parents are refused too.
fn choosable(folder: &Path, profile: &Path, installed: bool) -> bool {
    !jsr_sys::path_within(folder, profile) && (installed || !jsr_sys::path_within(profile, folder))
}

/// Where a person may save a folder: anywhere but among what JustSearch keeps for itself.
fn place_for_a_folder(path: &Path, profile: &Path) -> Option<PathBuf> {
    let place = jsr_sys::canonical_form(path.canonicalize().ok()?);
    let own = jsr_sys::installed::private_folders();
    let own = own.iter().map(PathBuf::as_path).chain([profile]);
    let free = !own.into_iter().any(|own| jsr_sys::path_within(&place, own))
        || jsr_engine::plant("desktop-folder-into-the-profile");
    (place.is_dir() && free).then_some(place)
}

fn allowed_directory(path: &Path, profile: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let canonical = jsr_sys::canonical_form(path.canonicalize().ok()?);
    (canonical.is_dir()
        && choosable(&canonical, profile, jsr_sys::installed::active())
        && !jsr_sys::installed::private_folders()
            .iter()
            .any(|private| jsr_sys::path_within(&canonical, private))
        && jsr_sys::installed::previous_folder_pointing_to(&canonical).is_none())
    .then_some(canonical)
}

fn chosen_folders(programs: &Path) -> Vec<PathBuf> {
    Mine::new(programs)
        .and_then(|mine| mine.settings())
        .map(|s| s.settings.folders.into_iter().map(|f| f.path).collect())
        .unwrap_or_default()
}

pub(super) fn revision(settings: &Settings) -> String {
    settings.change.map(|n| n.to_string()).unwrap_or_default()
}

/// What the page was told of the settings under one revision.
struct Shown {
    revision: String,
    folders: Vec<PathBuf>,
    languages: Vec<String>,
}

impl Shown {
    /// So many changes made elsewhere may lie between what a page shows and what it asks for.
    const KEPT: usize = 16;

    fn of(settings: &Settings) -> Self {
        Self {
            revision: revision(settings),
            folders: settings.folders.iter().map(|f| f.path.clone()).collect(),
            languages: settings.ocr_languages.clone(),
        }
    }

    fn keep(self, all: &mut VecDeque<Self>) {
        all.retain(|shown| shown.revision != self.revision);
        all.push_back(self);
        if all.len() > Self::KEPT {
            all.pop_front();
        }
    }

    /// The folder the page means by its number, whatever number it has now. Nothing is asked
    /// of a folder that is no longer chosen.
    fn folder(&self, number: usize, now: &Self) -> Result<PathBuf, &'static str> {
        let meant = if jsr_engine::plant("desktop-folder-by-its-number-now") {
            now.folders.get(number)
        } else {
            let meant = self.folders.get(number);
            meant.filter(|path| now.folders.contains(path))
        };
        meant.cloned().ok_or("That folder is no longer chosen.")
    }
}

/// How often the desk looks at how things stand, while something works and otherwise.
const WORKING: Duration = Duration::from_millis(330);
const QUIET: Duration = Duration::from_secs(1);
/// A look that takes longer than this is followed by a rest of four times as long, but no longer
/// than eight seconds: on a slow disk or a profile in the network it would never end otherwise.
const SLOW: Duration = Duration::from_millis(200);
const MOST_REST: Duration = Duration::from_secs(8);

/// From the beginning of one look to the next.
fn pause(interval: Duration, took: Duration) -> Duration {
    if took <= SLOW || jsr_engine::plant("desktop-looks-without-rest") {
        return interval;
    }
    interval.max(took + (took * 4).min(MOST_REST))
}

/// What the window's thread leaves to the desk.
enum Told {
    Asked(Box<Request>),
    Folders(u32, Vec<PathBuf>),
    Placed(u32, Option<PathBuf>),
    Dropped(Vec<PathBuf>),
    Closing,
}

/// Of what still waits when the window closes, what has to be saved.
fn to_save(waiting: impl Iterator<Item = Told>) -> impl Iterator<Item = Request> {
    waiting.filter_map(|told| match told {
        Told::Asked(request) => Some(*request).filter(|r| match r {
            Request::Apply { .. } | Request::FeedbackDraft { .. } => {
                !jsr_engine::plant("desktop-last-change-lost")
            }
            Request::Collected(_) => true,
            Request::Space { action } => {
                action.changes() && !jsr_engine::plant("desktop-last-stroke-lost")
            }
            Request::Updates { act, .. } => act.answers(),
            _ => false,
        }),
        _ => None,
    })
}

const BUSY: &str = "JustSearch is busy. Please try that again.";
const UNSAVED: &str =
    "The last changes in the Space couldn\u{2019}t be saved. What was saved before is still there.";

pub fn start(port: Port, programs: PathBuf, profile: PathBuf) -> Result<impl Fn(Input), Failure> {
    let (send, recv) = mpsc::sync_channel::<Told>(64);
    let closing = Arc::new(AtomicBool::new(false));
    // Whether an update may follow: a person closed the window, and nothing was lost by it.
    let (person, lost) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (by_person, was_lost) = (person.clone(), lost.clone());
    let stop = closing.clone();
    let out = port.clone();
    let rack = crate::search::Rack::default();
    let search = crate::search::Search::start(out.clone(), programs.clone(), rack.clone())?;
    let preview = crate::preview::Preview::start(out.clone(), programs.clone())?;
    let views = crate::views::Views::start(out.clone(), programs.clone());
    let shown = views.clone();
    let saver = crate::shelf::Saver::default();
    let saved = saver.clone();
    let players = crate::play::Players::new(out.clone(), programs.clone());
    let played = players.clone();
    let door = crate::original::Door::start(out.clone(), programs.clone())?;
    let targets = rack.clone();
    let reader = crate::reading::Reader::start(out.clone(), programs.clone())?;
    let examples = crate::examples::Examples::start(out.clone(), programs.clone(), search.typed())?;
    let models = search.clone();
    let told = out.clone();
    let shelf_out: crate::shelf::Out = Arc::new(move |data| post(&told, data));
    let collector = crate::collect::Collector::start(programs.clone(), shelf_out.clone())?;
    let window = out.clone();
    let clip: crate::shelf::Clip =
        Box::new(
            move |files, words, told| match jsr_sys::window::Copied::new(files, words) {
                Ok(copied) => window.copy(copied, told),
                Err(_) => told(false),
            },
        );
    rack.1.start(programs.clone(), clip, shelf_out.clone())?;
    let shelf = rack.1.clone();
    thread::Builder::new()
        .name("letter-work".into())
        .spawn(move || {
            let mut desk = Desk {
                port: out,
                search: models,
                rack,
                shelf_out,
                saver,
                shelf_index: (Value::Null, Value::Null),
                reader,
                preview,
                views,
                players,
                scope: String::new(),
                standing: jsr_api::personal::Standing::default(),
                told: Value::Null,
                looked: Duration::ZERO,
                rests: false,
                programs,
                profile,
                choices: HashMap::new(),
                shown: VecDeque::new(),
                sequence: 0,
                picking: None,
                run: None,
                forgetting: None,
                forgot: None,
                queued: false,
                observing: false,
                first: false,
                looked_back: None,
                notice: None,
                transfers: crate::model_tools::Transfers::default(),
                model_check_due: false,
                chain: crate::chain::Memory::default(),
                chain_ready: false,
                quiet_since: Instant::now(),
                mains: Lately::default(),
                battery: false,
                next: crate::waiting::Next::default(),
                again: crate::errand::Errand::default(),
                search_models: [false; 2],
                text_reader: Lately::default(),
                reader_nudged: false,
                scheduler: crate::schedule::Scheduler::default(),
                assistants: crate::assistants::Panel::default(),
                shortcut: crate::assistants::Panel::default(),
                letterbox: crate::feedback::Letterbox::open(),
                updates: crate::updates::Watch::new(),
                leaving: false,
            };
            let mut tick = Instant::now();
            let mut deleting = false;
            while !stop.load(Ordering::Acquire) {
                let active = desk.run.is_some() || desk.observing || desk.transfers.busy();
                let interval = pause(if active { WORKING } else { QUIET }, desk.looked);
                let mut remaining = interval.saturating_sub(tick.elapsed());
                if desk.run.is_some() {
                    remaining = remaining.min(WORKING);
                }
                match recv.recv_timeout(remaining) {
                    Ok(Told::Asked(request)) => match *request {
                        Request::DeleteData => match crate::delete_data::start(&desk.programs) {
                            Ok(()) => {
                                deleting = true;
                                break;
                            }
                            Err(why) => desk.problem(&why),
                        },
                        request => desk.request(request),
                    },
                    Ok(Told::Folders(id, folders)) => desk.picked(id, folders),
                    Ok(Told::Placed(space, into)) => desk.placed(space, into),
                    Ok(Told::Dropped(paths)) => desk.dropped(paths),
                    Ok(Told::Closing) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if desk.first && (tick.elapsed() >= interval || desk.run_is_over()) {
                    tick = Instant::now();
                    desk.tick();
                } else if !desk.first {
                    tick = Instant::now()
                }
            }
            if !deleting {
                desk.save_last(recv.try_iter());
            }
            let whole = desk.finish() && !was_lost.load(Ordering::Acquire);
            if by_person.load(Ordering::Acquire) && !deleting && whole {
                desk.updates.leave(&desk.programs);
            }
            desk.port.close();
        })?;
    let replay = std::cell::RefCell::new(crate::resume::Session::default());
    Ok(move |event| {
        let work = match event {
            Input::Message(text) => {
                let Ok(mut request) = serde_json::from_str::<Request>(&text) else {
                    return problem(&port, "That action wasn't recognised. Try again.");
                };
                let serial = match &request {
                    Request::Search { job } => job.id,
                    Request::Read { job } => job.id,
                    Request::Open { job } => job.id,
                    Request::Schedule { id, .. }
                    | Request::Assistants { id, .. }
                    | Request::Shortcut { id, .. }
                    | Request::Pick { id }
                    | Request::Apply { id, .. }
                    | Request::Preview { id, .. } => *id,
                    _ => 0,
                };
                replay.borrow_mut().observe(serial);
                // What lies in a Space is known here, for a search and for one asked once more.
                if let Request::Search { job } | Request::Again { job, .. } = &mut request
                    && let Some(space) = job.clues.space()
                {
                    job.clues.among(shelf.lying(space));
                }
                match request {
                    Request::Remember { view } => return replay.borrow_mut().remember(view),
                    Request::Settings { open } => return replay.borrow_mut().settings(open),
                    Request::Anew => {
                        replay.borrow_mut().anew();
                        shown.anew();
                        door.cancel();
                        search.cancel();
                        targets.forget();
                        return port.anew();
                    }
                    Request::Search { job } => {
                        if job.from == 0 {
                            collector.replace(Some(job.clone()));
                            door.cancel()
                        }
                        return search.ask(job);
                    }
                    Request::Gather {
                        id,
                        at,
                        revision,
                        names,
                    } => return collector.ask(id, at, revision, names),
                    Request::Examples { scope } => return examples.ask(scope),
                    Request::CancelOpen => return door.cancel(),
                    Request::Open { job } => {
                        // The hidden web view may still deliver a message during shutdown.
                        if !closing.load(Ordering::Acquire) {
                            door.open(job, &targets, &port);
                        }
                        return;
                    }
                    Request::Start => {
                        let welcome = replay.borrow_mut().ready();
                        post(&port, welcome);
                        port.ready();
                    }
                    Request::Apply { .. } | Request::Pick { .. } => door.cancel(),
                    _ => {}
                }
                let request = match request {
                    Request::Collect { choice } => match collector.order(choice) {
                        Ok(order) => Request::Collected(order),
                        Err(why) => return problem(&port, &why),
                    },
                    other => other,
                };
                Told::Asked(request.into())
            }
            Input::Folders(id, folders) => Told::Folders(id, folders),
            Input::Placed(space, into) => Told::Placed(space, into),
            Input::Dropped(paths) => Told::Dropped(paths),
            Input::ViewLost { ended } => {
                crate::events::record(crate::events::Event::Lost);
                replay.borrow_mut().lost(shown.lost(ended));
                played.clear();
                door.cancel();
                collector.replace(None);
                search.cancel();
                return targets.forget();
            }
            Input::Closing { person: closed } => {
                person.store(closed, Ordering::Release);
                collector.replace(None);
                search.stop();
                door.cancel();
                shown.clear();
                played.clear();
                saved.leave();
                closing.store(true, Ordering::Release);
                let last = port.clone();
                let lost = lost.clone();
                targets.1.leave(move || {
                    lost.store(true, Ordering::Release);
                    last.last_word(UNSAVED);
                });
                Told::Closing
            }
        };
        if let Err(full) = send.try_send(work) {
            let (mpsc::TrySendError::Full(told) | mpsc::TrySendError::Disconnected(told)) = full;
            // The page has shown it as done already.
            if matches!(told, Told::Asked(r) if matches!(&*r, Request::Space { action } if action.changes()))
            {
                return post(&port, json!({"kind":"space","refused":BUSY}));
            }
            problem(&port, BUSY);
        }
    })
}

// The engine exposes unavailable records separately from an empty first run.
// Never offer to start over, or launch a folder check as a side effect of a
// settings edit, when the existing search cannot be identified safely.
fn readable(state: &Value) -> Result<(), String> {
    if let Some(error) = state["error"]["message"].as_str() {
        return Err(error.to_owned());
    }
    let has_history = state["folders"]
        .as_array()
        .is_some_and(|folders| folders.iter().any(|f| !f["last_complete"].is_null()));
    match state["index"]["found"].as_str(){
        Some("damaged")=>Err("JustSearch can’t read what it saved about your files. Check that its folder can be read, then try again. Nothing was changed.".into()),
        Some("other-form")=>Err("Another version of JustSearch read these files. Open that version.".into()),
        Some("none") if has_history && state["run"]["lock_held"]==false=>
            Err("What JustSearch read before can’t be found. Connect its drive, then try again.".into()),
        Some("ok") if state["settings"]["found"]=="none"=>
            Err("The settings with your folder choices are missing. Restore them before searching again.".into()),
        _=>Ok(()),
    }
}

/// A check that ended this recently has seen what another one would find.
const RECENT: Duration = Duration::from_secs(60);

/// Files change while the window is closed. Without a recent check, from the schedule or
/// an earlier window, opening it looks once for new names and words.
fn stale(runs: &Value, placed: Option<std::time::SystemTime>, now: std::time::SystemTime) -> bool {
    let recent = jsr_settings::utc_time(placed.map_or(now - RECENT, |at| at.max(now - RECENT)));
    !jsr_engine::plant("desktop-opens-on-an-old-list")
        && runs
            .as_array()
            .and_then(|runs| runs.last())
            .is_none_or(|run| run["end"].as_str().is_none_or(|end| end < recent.as_str()))
}

const ELSEWHERE: &str = "Settings changed elsewhere. Check the saved choices and try again.";

/// Why a change of the settings is refused, for whoever made it.
fn refused(why: &str) -> &str {
    let moment = why.contains(jsr_settings::MEANWHILE);
    if moment && !jsr_engine::plant("desktop-refusal-in-program-words") {
        ELSEWHERE
    } else {
        why
    }
}

/// How long a check, or a look on coming back, keeps the open window current.
const BACK: Duration = Duration::from_secs(5 * 60);

/// What is looked at again beside the answer to a status.
struct Looks {
    kept: bool,
    folders: bool,
}

/// Who comes back may have moved or deleted a kept file meanwhile, and sees it at once. While
/// the window only stays open, the next check of the folders finds that: a new index has every
/// kept file looked at again, and each minute would be hundreds of looks for nothing.
fn looks(request: &Request) -> Looks {
    let (back, still) = match request {
        Request::Status { back, still } => (*back, *still),
        _ => (false, false),
    };
    Looks {
        kept: back || still && jsr_engine::plant("desktop-each-minute-looks-at-kept-files"),
        folders: back || still,
    }
}

fn back_due(runs: &Value, now: std::time::SystemTime, since_last_look: Option<Duration>) -> bool {
    let recent = jsr_settings::utc_time(now - BACK);
    let ended = runs
        .as_array()
        .and_then(|runs| runs.last())
        .and_then(|run| run["end"].as_str())
        .is_some_and(|end| end >= recent.as_str());
    (!ended && since_last_look.is_none_or(|d| d >= BACK))
        || jsr_engine::plant("desktop-looks-back-too-often")
}

/// What the system answers, asked at most every ten seconds.
#[derive(Default)]
struct Lately(Option<(Instant, bool)>);

impl Lately {
    fn or_ask(&mut self, ask: impl FnOnce() -> bool) -> bool {
        let known = self
            .0
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(10));
        self.0
            .insert(known.unwrap_or_else(|| (Instant::now(), ask())))
            .1
    }
}

/// How things stand: the choices, and what is kept about the files.
struct Stand {
    mine: Mine,
    settings: Arc<Settings>,
    view: jsr_api::personal::StateView,
    /// The languages scans wait for, and whether they wait for one and for a reader.
    missing: Vec<String>,
    waits: (bool, bool),
}

impl Stand {
    /// Everything read from the disk: for whatever is decided or begun by it.
    fn now(programs: &Path) -> Result<Self, String> {
        let mine = Mine::new(programs).map_err(|e| e.to_string())?;
        let settings = mine.settings().map_err(|e| e.to_string())?.settings;
        let view = mine.state();
        Ok(Self::of(mine, Arc::new(settings), view))
    }

    fn of(mine: Mine, settings: Arc<Settings>, view: jsr_api::personal::StateView) -> Self {
        let wait = view.waiting_for_languages.as_ref();
        let missing = missing_languages(wait, &view.json, &settings);
        Self {
            waits: (!missing.is_empty(), view.waiting_for_reader.is_some()),
            mine,
            settings,
            view,
            missing,
        }
    }
}

/// Reading comes to rest only by a look that reads everything, never by what was only kept.
/// `look` is told whether to read anew and gives what it found and whether reading rests by it.
fn settled<T>(rested: bool, mut look: impl FnMut(bool) -> (T, bool)) -> T {
    let (found, rests) = look(false);
    if rests && !rested && !jsr_engine::plant("desktop-rests-by-what-is-kept") {
        return look(true).0;
    }
    found
}

/// Whether the page is told `frame`. What it knows already is said again only where it asked:
/// it draws anew with every status.
fn news(told: &mut Value, frame: &Value, asked: bool) -> bool {
    if *told == *frame && !jsr_engine::plant("desktop-says-the-same-again") {
        return asked && !jsr_engine::plant("desktop-leaves-a-question-open");
    }
    told.clone_from(frame);
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Light,
    Full,
    /// A full one the chain began: it finishes its slice when the window closes.
    Chained,
    /// Only the files the person asked for, on battery. It too finishes.
    Asked,
    Rebuild(u64),
}

/// A folder the person may choose, and what programs keep in it.
struct Staged {
    path: PathBuf,
    kept: Arc<Kept>,
}

/// Stands among the names left out in a folder for all that programs store in it. No name of a
/// file or folder can be written like this.
const PROGRAMS: &str = "/programs";

fn omitted(folder: &jsr_settings::ChosenFolder) -> Vec<&str> {
    let programs = !folder.homes_without_programs().is_empty();
    let names = folder.left_out.iter().map(String::as_str);
    programs
        .then_some(PROGRAMS)
        .into_iter()
        .chain(names)
        .collect()
}

/// A folder newly chosen, without what programs store in it where the person left that out.
fn adding(path: &Path, without: bool) -> Edit {
    if without && !jsr_engine::plant("program-files-taken-in-unasked") {
        Edit::AddWithoutPrograms(path.to_owned())
    } else {
        Edit::Add(path.to_owned())
    }
}

struct Desk {
    port: Port,
    search: crate::search::Search,
    rack: crate::search::Rack,
    shelf_out: crate::shelf::Out,
    saver: crate::shelf::Saver,
    /// The index the files on the right side were last looked at in.
    shelf_index: (Value, Value),
    reader: crate::reading::Reader,
    preview: crate::preview::Preview,
    views: crate::views::Views,
    players: crate::play::Players,
    scope: String,
    /// What is known of how things stand from one look to the next, for what is shown only.
    standing: jsr_api::personal::Standing,
    /// The status the page was told last.
    told: Value,
    /// How long the last look took.
    looked: Duration,
    /// Reading has nothing to go on with, by the last look.
    rests: bool,
    programs: PathBuf,
    profile: PathBuf,
    choices: HashMap<u32, Staged>,
    /// What the page was told of the settings, the newest last.
    shown: VecDeque<Shown>,
    sequence: u32,
    picking: Option<u32>,
    run: Option<(Child, Pass)>,
    /// "Forget now": its program while it works, then how it ended.
    forgetting: Option<Child>,
    forgot: Option<&'static str>,
    queued: bool,
    observing: bool,
    first: bool,
    /// When coming back to the window last started a look at the folders.
    looked_back: Option<Instant>,
    notice: Option<Trouble>,
    transfers: crate::model_tools::Transfers,
    model_check_due: bool,
    /// Whether the last full run brought the waiting work down; see chain.rs.
    chain: crate::chain::Memory,
    /// The last report found that the next chained run may start now.
    chain_ready: bool,
    /// Since when no run of this window or the schedule has been going.
    quiet_since: Instant,
    /// Whether the computer is on mains power.
    mains: Lately,
    /// "Go on with the battery", until the computer is on mains again.
    battery: bool,
    next: crate::waiting::Next,
    again: crate::errand::Errand,
    /// Whether the meaning model and the picture model were usable at the last report: the
    /// removal of either stops the search's kept models at once.
    search_models: [bool; 2],
    /// Whether a text reader is on this computer, asked while scans wait for one; and whether
    /// its arrival already started a check.
    text_reader: Lately,
    reader_nudged: bool,
    scheduler: crate::schedule::Scheduler,
    assistants: crate::assistants::Panel,
    shortcut: crate::assistants::Panel,
    letterbox: crate::feedback::Letterbox,
    updates: crate::updates::Watch,
    /// The window is closing: nothing new begins.
    leaving: bool,
}

impl Desk {
    fn request(&mut self, request: Request) {
        match request {
            // Answered on the window's own thread, in the order the person did them.
            Request::Remember { .. }
            | Request::Settings { .. }
            | Request::Anew
            | Request::Search { .. }
            | Request::Collect { .. }
            | Request::Gather { .. }
            | Request::Examples { .. }
            | Request::Open { .. }
            | Request::CancelOpen
            | Request::DeleteData => {}
            Request::Collected(order) => match order.action(&self.programs) {
                Ok(action) => self.request(Request::Space { action }),
                Err(why) => self.problem(&why),
            },
            Request::View { ask } => self.views.ask(ask, &self.rack),
            Request::Play { ask } => self.players.ask(ask, &self.rack),
            Request::Preview { id, jobs } => self.preview.request(id, jobs, &self.rack),
            Request::Space { action } => {
                let rack = &self.rack;
                rack.1
                    .action(action, |ticket| rack.find(ticket), &self.shelf_out);
            }
            Request::Folder { ask } => match ask {
                crate::shelf::Ask::Save { space } if !self.saver.busy() => self.port.place(space),
                crate::shelf::Ask::Save { .. } => {}
                crate::shelf::Ask::Stop => self.saver.stop(),
                crate::shelf::Ask::Show => self.saver.show(&self.shelf_out),
            },
            Request::Read { job } => self.reader.send(job, &self.rack, &self.port),
            Request::Hold { ticket } => {
                let result = self.rack.hold(ticket.as_deref());
                post(
                    &self.port,
                    json!({"kind":"held","ticket":ticket,"error":result.err()}),
                );
            }
            Request::Guide { anew } => {
                crate::guide::lay(&self.port, &self.programs, &self.rack.1, anew)
            }
            Request::Start | Request::Status { .. } => {
                if let (Request::Start, Some(unsent)) = (&request, self.letterbox.unsent()) {
                    post(&self.port, unsent);
                }
                if matches!(request, Request::Start) {
                    self.updates.tell(&self.port);
                    crate::guide::start(&self.port, &self.programs, &self.rack.1);
                }
                let looks = looks(&request);
                if looks.kept {
                    self.rack.1.recheck();
                }
                let opened = !std::mem::replace(&mut self.first, true);
                self.report();
                let due = if opened {
                    self.due(|now, time| {
                        let placed = crate::chain::placed(&now.mine.program("jsr"), time);
                        stale(&now.view.json["runs"], placed, time)
                    })
                } else {
                    // A file that moved a minute ago is found again now, not at the next turn.
                    looks.folders
                        && self.run.is_none()
                        && (self.back_due() || self.rack.1.missed() && self.due(|_, _| true))
                };
                if due && !self.observing && self.start_run(Pass::Light).is_ok() {
                    self.report();
                }
            }
            Request::Places => self.places(),
            Request::Kept { choice } => self.count_kept(choice),
            Request::Pick { id } if self.picking.is_none() => {
                self.picking = Some(id);
                self.port.pick(id);
            }
            Request::Pick { .. } => self.problem("Choose folders in the open dialog first."),
            Request::Apply {
                id,
                seen,
                changes,
                display,
            } => {
                self.notice = None;
                let mut saved = 0;
                let mut nothing = false;
                let result = self.apply(seen, changes, display, &mut saved, &mut nothing);
                self.report();
                let mut told = json!({"kind":"applied","id":id,"saved":saved,"error":result.err()});
                if nothing {
                    told["nothing"] = json!(true);
                }
                post(&self.port, told);
            }
            Request::Schedule { id, change } => {
                self.scheduler.call(&self.port, &self.programs, id, change)
            }
            Request::Models => self.models(),
            // Nothing depends on it: what can't be saved is only at its old place next time.
            Request::Place { place } => {
                if let Ok(mine) = Mine::new(&self.programs) {
                    let _ = window::keep_place(mine.places(), place);
                }
            }
            Request::NotNow { code } => {
                let saved = Mine::new(&self.programs)
                    .map_err(|e| e.to_string())
                    .and_then(|mine| {
                        window::answer_not_now(mine.places(), &code).map_err(|e| e.to_string())
                    });
                if let Err(why) = saved {
                    self.problem(&format!("Couldn’t remember this answer. {why}"));
                }
                self.report();
            }
            Request::Shortcut { id, choice } => {
                self.shortcut
                    .shortcut(&self.port, &self.programs, id, choice)
            }
            Request::Assistants { id, choice } => {
                self.assistants.call(&self.port, &self.programs, id, choice)
            }
            Request::Leave => self.port.leave(),
            Request::WholeScreen => self.port.whole_screen(),
            Request::Forget => {
                if self.forgetting.is_none() {
                    self.forget();
                }
                self.report()
            }
            Request::KeptData => post(&self.port, crate::delete_data::kept()),
            Request::Feedback { id, text, email } => {
                self.letterbox.send(&self.port, id, &text, &email)
            }
            Request::FeedbackDraft { draft } => self.letterbox.keep(draft),
            Request::FeedbackSeen { ids } => self.letterbox.seen(&ids),
            Request::Updates { id, act } => self.updates.act(&self.port, id, act),
            Request::Unread { id } => {
                crate::unread::ask(id, &self.port, &self.programs, &self.rack)
            }
            Request::ReadNext { ticket } => {
                let asked = self.rack.find(&ticket);
                match asked.and_then(|item| self.next.ask(&self.programs, item)) {
                    Ok(()) => self.start_next(),
                    Err(why) => self.problem(&why),
                }
                self.report()
            }
            Request::Battery => {
                self.battery = true;
                // Pressed just now: no quiet minute before it.
                let ago = Instant::now().checked_sub(crate::chain::QUIET);
                self.quiet_since = ago.unwrap_or(self.quiet_since);
                self.report()
            }
            Request::StopModel => {
                self.transfers.stop();
                self.models()
            }
            Request::Again { id, job } => {
                let (search, programs) = (self.search.clone(), self.programs.clone());
                self.again.run(&self.port, ("again", id), "busy", move || {
                    search.once(&programs, job)
                });
            }
            Request::Partly { mut ask } => {
                if let Some(space) = ask.clues.space() {
                    ask.clues.among(self.rack.1.lying(space));
                }
                crate::partly::ask(ask, &self.port, &self.programs)
            }
            Request::FetchModel { name, digest } => {
                let result = Mine::new(&self.programs)
                    .map_err(|e| e.to_string())
                    .and_then(|mine| self.transfers.start(&mine, &name, &digest));
                if let Err(why) = result {
                    post(&self.port, json!({"kind":"modelError","message":why}));
                }
                self.models();
            }
            Request::Rebuild { seen } => {
                if self.run.is_none() && !self.observing {
                    self.notice = None;
                    let result = seen
                        .parse::<u64>()
                        .map_err(|_| Trouble::from("Reopen your saved folder choices.".to_owned()))
                        .and_then(|revision| self.start_run(Pass::Rebuild(revision)));
                    if let Err(why) = result {
                        self.notice = Some(why);
                    }
                }
                self.report()
            }
            Request::Refresh { scope } => {
                self.notice = None;
                if self.run.is_none()
                    && let Err(why) = self.start_run_in_scope(Pass::Full, scope.as_deref())
                {
                    self.notice = Some(why);
                }
                self.report();
            }
        }
    }

    fn models(&self) {
        match Mine::new(&self.programs)
            .map_err(|e| e.to_string())
            .and_then(|mine| self.transfers.list(&mine))
        {
            Ok(data) => post(&self.port, data),
            Err(message) => post(&self.port, json!({"kind":"modelError","message":message})),
        }
    }

    fn problem(&self, message: &str) {
        problem(&self.port, message)
    }

    // Only native dialog, native DnD and native known-folder results reach this
    // pool. Javascript can neither choose a path string nor commit a drop by itself.
    fn stage(&mut self, paths: Vec<PathBuf>) -> Vec<Value> {
        let mut folders = self.put_up(paths);
        let mut chosen = None;
        for folder in &mut folders {
            let id = folder["choice"]
                .as_u64()
                .and_then(|id| u32::try_from(id).ok());
            let kept = id.and_then(|id| Some(self.choices.get(&id)?.kept.clone()));
            let Some(kept) = kept.filter(|kept| !kept.mail.is_empty()) else {
                continue;
            };
            let chosen = chosen.get_or_insert_with(|| chosen_folders(&self.programs));
            let mail = kept.mail.iter().filter(|at| !chosen.contains(at)).cloned();
            folder["mail"] = json!(self.put_up(mail.collect()));
        }
        folders
    }

    /// Said when the person sees that these files stay out: how many that is.
    fn count_kept(&self, choice: u32) {
        let Some(kept) = self.choices.get(&choice).map(|s| s.kept.clone()) else {
            return;
        };
        let port = self.port.clone();
        let count = move || {
            let (files, all) = kept.count(COUNTING);
            post(
                &port,
                json!({"kind":"kept","choice":choice,"files":files,"all":all}),
            );
        };
        // Without a thread the screen says the names alone.
        let _ = thread::Builder::new()
            .name("letter-kept".into())
            .spawn(count);
    }

    fn put_up(&mut self, paths: Vec<PathBuf>) -> Vec<Value> {
        if paths.len() > 512 {
            self.problem("Choose fewer folders at once.");
            return vec![];
        }
        let mut selected = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for path in paths {
            let Some(path) = allowed_directory(&path, &self.profile) else {
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            let choice = if let Some((&id, _)) = self.choices.iter().find(|(_, s)| s.path == path) {
                id
            } else {
                if self.choices.len() >= 4096 {
                    self.problem("Too many folder choices at once. Try fewer.");
                    break;
                }
                let Some(id) = self.sequence.checked_add(1) else {
                    break;
                };
                self.sequence = id;
                let kept = Arc::new(Kept::look(&path));
                let path = path.clone();
                self.choices.insert(id, Staged { path, kept });
                id
            };
            let names = self.choices.get(&choice).map(|s| &s.kept.names);
            selected.push(json!({"choice":choice,"name":display(&path),"kept":names}));
        }
        selected
    }

    fn places(&mut self) {
        let mut folders = Vec::new();
        for (label, path) in jsr_sys::window::suggested_folders() {
            if let Some(mut choice) = self.stage(vec![path]).pop()
                && !folders
                    .iter()
                    .any(|f: &Value| f["choice"] == choice["choice"])
            {
                choice["label"] = json!(label);
                folders.push(choice);
            }
        }
        // Thunderbird folders no chosen folder holds; added only by a press. Its saved
        // passwords and keys are left out by default like a browser's.
        let settings = Mine::new(&self.programs).and_then(|mine| mine.settings());
        let chosen = settings.as_ref().ok().map(|s| &s.settings);
        let mut mail = Vec::new();
        for root in jsr_sys::window::thunderbird_folders(&[]) {
            if chosen.is_some_and(|s| !offered(s, &root)) {
                continue;
            }
            let staged = self.stage(vec![root.clone()]);
            if !staged.is_empty() {
                mail.push(json!({"name":display(&root),"folders":staged}));
            }
        }
        post(
            &self.port,
            json!({"kind":"places","folders":folders,"mail":mail}),
        );
    }

    fn dropped(&mut self, paths: Vec<PathBuf>) {
        if self.picking.is_some() {
            return;
        }
        let total = paths.len();
        let folders = self.stage(paths);
        if folders.is_empty() {
            self.problem("Drop a local folder outside JustSearch’s private folders, not a file.");
            return;
        }
        post(
            &self.port,
            json!({"kind":"dropped","skipped":total-folders.len(),"folders":folders}),
        );
    }

    fn picked(&mut self, id: u32, folders: Vec<PathBuf>) {
        if self.picking.take() != Some(id) {
            return;
        }
        let total = folders.len();
        let selected = self.stage(folders);
        if selected.len() < total {
            self.problem("Some locations were unavailable or private and were not added.")
        }
        post(
            &self.port,
            json!({"kind":"picked","id":id,"folders":selected}),
        );
    }

    /// The person said where the folder of this Space goes, or thought better of it.
    fn placed(&mut self, space: u32, into: Option<PathBuf>) {
        let Some(into) = into else { return };
        match place_for_a_folder(&into, &self.profile) {
            Some(into) => {
                let (shelf, out) = (&self.rack.1, &self.shelf_out);
                self.saver
                    .save(shelf, self.programs.clone(), space, into, out)
            }
            None => self.problem("Nothing can be saved there. Choose another place."),
        }
    }

    /// The window closes with these still waiting: what the person changed a moment before
    /// is saved, and no check begins for it any more.
    fn save_last(&mut self, waiting: impl Iterator<Item = Told>) {
        self.leaving = true;
        for request in to_save(waiting) {
            match request {
                Request::Apply {
                    seen,
                    changes,
                    display,
                    ..
                } => {
                    let _ = self.apply(seen, changes, display, &mut 0, &mut false);
                }
                Request::FeedbackDraft { draft } => self.letterbox.keep(draft),
                Request::Updates { act, .. } => drop(self.updates.save(&act)),
                // The shelf saves until it hears that nothing more comes.
                space @ (Request::Space { .. } | Request::Collected(_)) => self.request(space),
                _ => {}
            }
        }
    }

    fn apply(
        &mut self,
        seen: String,
        changes: Vec<Change>,
        display: Option<DisplayEdit>,
        saved: &mut usize,
        nothing: &mut bool,
    ) -> Result<(), String> {
        if (changes.is_empty() && display.is_none()) || changes.len() > 4096 {
            return Err("Nothing to save, or too many changes.".into());
        }
        let mine = Mine::new(&self.programs).map_err(|e| e.to_string())?;
        readable(&mine.state().json)?;
        if let Some(edit) = &display {
            let (seen, _) = window::read(mine.places()).map_err(|e| e.to_string())?;
            if seen != edit.seen {
                return Err("Display choices changed in another window. Check the saved choices and try again.".into());
            }
            // No folder-generation write, run cancellation or scheduling for a display-only edit.
            if changes.is_empty() {
                *saved = usize::from(
                    window::save(mine.places(), &seen, edit.look)
                        .map_err(|e| format!("Couldn’t save display choices. {e}"))?,
                );
                return Ok(());
            }
        }
        let initial = mine.settings().map_err(|e| e.to_string())?.settings;
        // Each change is done on what is saved now: what was changed elsewhere since stays.
        let shown = self.shown.iter().find(|shown| shown.revision == seen);
        let shown = shown.ok_or(ELSEWHERE)?;
        let now = Shown::of(&initial);
        let folder = |id: usize| shown.folder(id, &now);
        let mut change = initial.change;
        let mut again = false;
        let mut used = Vec::new();
        for action in changes {
            let mut more = None;
            let edit = match action {
                Change::Add {
                    choice,
                    replace,
                    without,
                } => {
                    used.push(choice);
                    let Staged { path, .. } = self
                        .choices
                        .get(&choice)
                        .ok_or("Choose the folder again.")?;
                    if allowed_directory(path, &self.profile).as_ref() != Some(path) {
                        return Err("This folder changed, is not reachable, or is private. Choose it again.".into());
                    }
                    match replace {
                        Some(i) => Edit::Relocate {
                            from: folder(i)?,
                            to: path.clone(),
                        },
                        None => adding(path, without),
                    }
                }
                Change::Remove { folder: id } => match folder(id) {
                    Ok(path) => Edit::Remove(path),
                    // Removed elsewhere already.
                    Err(_) => continue,
                },
                Change::Exclude {
                    folder: id,
                    entry,
                    omit,
                    typed,
                } => {
                    let folder = id.map(folder).transpose()?;
                    let mut entry = entry;
                    let programs = folder.as_ref().filter(|_| entry == PROGRAMS);
                    if omit && typed {
                        let (mut forms, none) =
                            crate::leave_out::forms(&mine, &initial, folder.as_deref(), &entry)?;
                        *nothing |= none;
                        if forms.len() > 1 {
                            more = forms.pop().map(|entry| Edit::Exclusion {
                                folder: folder.clone(),
                                entry,
                                leave_out: true,
                            });
                        }
                        entry = forms.pop().unwrap_or(entry);
                    }
                    match programs {
                        Some(folder) => Edit::Programs {
                            folder: folder.clone(),
                            leave_out: omit,
                        },
                        None => Edit::Exclusion {
                            folder,
                            entry,
                            leave_out: omit,
                        },
                    }
                }
                Change::Work { state } => Edit::Work(state),
                Change::Pace { pace } => Edit::Pace(pace),
                Change::Pictures { pictures } => Edit::Pictures(pictures),
                Change::Recordings { recordings } => Edit::Recordings(recordings),
                // Said as a whole list, which would undo another one.
                Change::Languages { .. } if shown.languages != now.languages => {
                    return Err(ELSEWHERE.into());
                }
                Change::Languages { languages } => Edit::Languages(languages),
            };
            for edit in [Some(edit), more].into_iter().flatten() {
                let next = mine
                    .change(change, edit)
                    .map_err(|e| refused(&e.to_string()).to_owned())?;
                if next.settings.change != change {
                    change = next.settings.change;
                    *saved += 1;
                    again = next.settings.work == Work::On && next.settings.has_own("folders");
                }
                if let Some(message) = next.warning {
                    self.notice = Some(message.to_owned().into())
                }
            }
        }
        // One offered or picked while this was saved still waits for its own turn.
        self.choices.retain(|choice, _| !used.contains(choice));
        if again {
            if self.run.is_some() {
                self.queued = true
            } else {
                self.launch()
            }
        } else if *saved > 0 {
            self.queued = false
        }
        if let Some(edit) = display {
            *saved += usize::from(
                window::save(mine.places(), &edit.seen, edit.look)
                    .map_err(|e| format!("Couldn’t save display choices. {e}"))?,
            );
        }
        Ok(())
    }

    /// Only for an index that already answers: starting or replacing one stays a decision.
    fn due(&self, due: impl FnOnce(&Stand, std::time::SystemTime) -> bool) -> bool {
        Stand::now(&self.programs).is_ok_and(|now| {
            now.view.json["index"]["found"] == "ok"
                && now.settings.work == Work::On
                && !now.settings.folders.is_empty()
                && due(&now, std::time::SystemTime::now())
        })
    }

    /// A window open all day looks again when the person comes back to it, at most every
    /// five minutes and not within five minutes of any check's end.
    fn back_due(&mut self) -> bool {
        let since = self.looked_back.map(|at| at.elapsed());
        let due = self.due(|now, time| back_due(&now.view.json["runs"], time, since));
        if due {
            self.looked_back = Some(Instant::now());
        }
        due
    }

    fn launch(&mut self) {
        if self.leaving {
            return;
        }
        if let Err(message) = self.start_run(Pass::Full) {
            self.notice = Some(message)
        }
    }

    /// A program of its own: it also works while reading is paused, and stops a run that reads.
    fn forget(&mut self) {
        let child = Mine::new(&self.programs)
            .ok()
            .and_then(|mine| crate::support::program(mine.programs()))
            .and_then(|exe| forget_command(&exe, &self.programs).spawn().ok());
        self.forgot = child.is_none().then_some("failed");
        self.forgetting = child;
    }

    fn start_run(&mut self, pass: Pass) -> Result<(), Trouble> {
        self.start_run_in_scope(pass, None)
    }

    fn start_run_in_scope(
        &mut self,
        pass: Pass,
        expected_scope: Option<&str>,
    ) -> Result<(), Trouble> {
        let rebuild = match pass {
            Pass::Rebuild(revision) => Some(revision),
            Pass::Light | Pass::Full | Pass::Chained | Pass::Asked => None,
        };
        let now = Stand::now(&self.programs)?;
        let (mine, settings, state) = (&now.mine, &now.settings, &now.view.json);
        if expected_scope.is_some_and(|expected| crate::identity::scope(settings) != expected) {
            return Err(trouble(
                "folders-changed",
                jsr_api::personal::CHECK_SCOPE_MESSAGE,
            ));
        }
        readable(state)?;
        if let Some(revision) = rebuild {
            if settings.change != Some(revision) {
                return Err(trouble(
                    "choices-changed",
                    "Your saved choices changed. Open Settings again.",
                ));
            }
            if state["index"]["found"] != "ok" || settings.folders.is_empty() {
                return Err(trouble("check-first", "Check your folders first."));
            }
        }
        if settings.work == Work::Paused {
            return Err(trouble("paused", "Resume reading first."));
        }
        if !settings.has_own("folders") {
            return Err(trouble("no-folder", "Choose a folder to search first."));
        }
        // Never Mine::look_now here: it can dispatch a live scheduled job.
        let Some(exe) = crate::support::program(mine.programs()) else {
            return Err(trouble(
                "no-program",
                "JustSearch needs the matching jsr program next to this window. Install JustSearch again.",
            ));
        };
        let mut command = folder_command(&exe, &self.programs, rebuild);
        if expected_scope.is_some() {
            let stamp = jsr_api::personal::scoped_check_stamp(mine.places(), settings);
            command.arg(format!("--window-scope={stamp}"));
        }
        if pass == Pass::Light {
            command.arg("--light");
        }
        if pass == Pass::Asked {
            command.arg("--asked-files");
        }
        let child = command
            .spawn()
            .map_err(|e| trouble("no-start", format!("Can't start the folder check: {e}")))?;
        if matches!(pass, Pass::Full | Pass::Chained) {
            let index = state["index"]["found"] == "ok";
            self.chain
                .started(index.then(|| crate::chain::stages(state, now.waits)));
        }
        self.run = Some((child, pass));
        Ok(())
    }

    /// The window's own run has ended; what that changes is not left for the next look.
    fn run_is_over(&mut self) -> bool {
        let run = self.run.as_mut();
        run.is_some_and(|(child, _)| matches!(child.try_wait(), Ok(Some(_))))
    }

    /// The file somebody asked for is read as soon as no other run is in the way: one that reads
    /// ends by itself for it. On battery that file alone.
    fn start_next(&mut self) {
        let busy = self.run.is_some() || self.observing || self.forgetting.is_some();
        if !self.next.due() || busy || self.leaving || self.model_check_due {
            return;
        }
        let Ok(mine) = Mine::new(&self.programs) else {
            return;
        };
        // While reading is paused the request waits; resuming begins a run, which takes it.
        let paused = |s: &Settings| s.work == Work::Paused;
        if mine.settings().map_or(true, |s| paused(&s.settings)) {
            return;
        }
        let asked = jsr_api::personal::next::files(mine.places()).len();
        if self.next.begins(asked) {
            let powered = self.battery || self.mains.or_ask(jsr_sys::power::on_mains);
            let pass = if powered { Pass::Chained } else { Pass::Asked };
            let _ = self.start_run(pass);
        }
    }

    fn tick(&mut self) {
        self.updates.tick(&self.port);
        if let Some(ok) = self.transfers.finished() {
            self.model_check_due |= ok;
            self.models();
        }
        if let Some((child, pass)) = self.run.as_mut() {
            match child.try_wait() {
                Ok(None) => {}
                Ok(Some(status)) => {
                    let pass = *pass;
                    self.run = None;
                    self.ended(pass, status.code());
                }
                Err(e) => {
                    self.notice = Some(trouble(
                        "result-unknown",
                        format!("Can't tell whether the check finished: {e}"),
                    ))
                }
            }
        }
        match self.forgetting.as_mut().map(Child::try_wait) {
            Some(Ok(Some(status))) => {
                self.forgetting = None;
                self.forgot = Some(forgot(status.code()));
                self.rack.1.forgot();
            }
            Some(_) => self.search.let_go(),
            None => {}
        }
        self.tell(false);
        if self.next.due() && self.run.is_none() {
            self.start_next();
            if self.run.is_some() {
                self.report();
            }
        }
        // While the window is open, reading goes on: see chain.rs.
        if self.chain_ready
            && self.forgetting.is_none()
            && self.run.is_none()
            && !self.observing
            && !self.model_check_due
        {
            self.chain_ready = false;
            if self.start_run(Pass::Chained).is_ok() {
                self.report();
            }
        }
        // An admitted reader/model can unblock waiting files. Never start a second
        // run while the scheduler holds the lock, or start work on a paused profile.
        if self.model_check_due && self.run.is_none() && !self.observing {
            self.model_check_due = false;
            if Mine::new(&self.programs)
                .ok()
                .and_then(|mine| mine.settings().ok())
                .is_some_and(|s| s.settings.work != Work::Paused && !s.settings.folders.is_empty())
            {
                self.launch();
            }
        }
    }

    /// The run of this window is over: the chain learns of it, what went wrong is said, and
    /// what waited for its end begins.
    fn ended(&mut self, pass: Pass, code: Option<i32>) {
        self.quiet_since = Instant::now();
        if matches!(pass, Pass::Full | Pass::Chained)
            && code != Some(3)
            && let Some((look, stages, signature)) = self.chain_view()
        {
            // Asked for while it ran: it ended to make room for that file.
            let asked = self.next.due();
            (self.chain).learn(asked, &look, stages, code == Some(0), signature);
        }
        self.next.ended(code);
        if let (Pass::Rebuild(revision), Some(4)) = (pass, code) {
            // Only the child knows whether durable coverage actually grew.
            // Validate the same choices again before another bounded pass.
            if let Err(why) = self.start_run(Pass::Rebuild(revision)) {
                self.notice = Some(why);
            }
        } else if let Some(why) = went_wrong(pass, code, || {
            Mine::new(&self.programs).ok()?.state().rebuild.note
        }) {
            self.notice = Some(why);
        }
        let over = matches!((pass, code), (_, Some(0)) | (Pass::Rebuild(_), Some(5)));
        if self.queued && self.run.is_none() && over {
            self.queued = false;
            self.launch()
        }
    }

    /// The answer to something the person or the page did.
    fn report(&mut self) {
        self.tell(true);
    }

    fn tell(&mut self, asked: bool) {
        let found = settled(self.rests, |anew| {
            if anew {
                self.standing.forget();
            }
            let found = self.snapshot();
            (found, self.rests)
        });
        let frame = found.unwrap_or_else(|message| json!({"kind":"blocked","message":message}));
        if news(&mut self.told, &frame, asked) {
            post(&self.port, frame);
        }
    }

    /// How the last full runs went, work a run can do now and what a stuck chain waits to see
    /// change.
    fn chain_view(&self) -> Option<(jsr_api::personal::FullLook, [u64; 5], String)> {
        let now = Stand::now(&self.programs).ok()?;
        let (state, waits) = (&now.view.json, now.waits);
        Some((
            now.view.full_look.clone(),
            crate::chain::stages(state, waits),
            crate::chain::signature(state, now.settings.change, waits),
        ))
    }

    fn snapshot(&mut self) -> Result<Value, String> {
        let began = Instant::now();
        let found = self.standing.look(&self.programs);
        self.looked = began.elapsed();
        let found = found.map_err(|e| e.to_string())?;
        let (rebuild, asked_for, kept) = (found.rebuild, found.next, found.window);
        let now = Stand::of(found.mine, found.settings, found.view);
        readable(&now.view.json)?;
        let Stand {
            mine,
            settings,
            view: snapshot,
            missing,
            waits,
        } = now;
        let state = snapshot.json;
        if state["settings"]["change"].as_u64() != settings.change {
            return Err("Settings are changing. Try again in a moment.".into());
        }
        self.observing = state["run"]["lock_held"] == true;
        let folders: Vec<_> = settings
            .folders
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let note = &state["folders"][i];
                json!({"folder":i,"name":display(&f.path),"omitted":omitted(f),
                "look":note["look"],"noLongerHere":snapshot.no_longer_here.contains(&f.path),"inside":!note["inside"].is_null(),
                "last":note["last_complete"],"excluded":note["left_out_as_a_whole_by"]})
            })
            .collect();
        let (display_revision, look, display_error) = match &kept.look {
            Ok((rev, look)) => (Some(rev.clone()), *look, None),
            Err(e) => (None, Look::default(), Some(e.clone())),
        };
        let speaks = look.speaks(jsr_sys::shown_languages);
        crate::view::speak(speaks);
        let own = self.run.as_ref().map(|(_, pass)| *pass);
        let working = own.is_some() || self.observing;
        if self.observing {
            self.quiet_since = Instant::now();
        }
        let language_wait = snapshot
            .waiting_for_languages
            .as_ref()
            .filter(|_| !missing.is_empty())
            .map(|wait| json!({"pages":wait.pages,"missing":missing}));
        // Scans that wait for a reader: what is missing and what would bring it, for this
        // system. A reader that arrived since starts one check, which reads them.
        let reader_wait = match &snapshot.waiting_for_reader {
            // Tesseract on PATH (never looked for on Windows) or the offline reader downloaded.
            Some(wait)
                if !usable(&state, READER)
                    && !self.text_reader.or_ask(jsr_scans::cheap::on_path) =>
            {
                reader_wait(wait.pages, os_release())
            }
            Some(_) => {
                self.model_check_due |= !std::mem::replace(&mut self.reader_nudged, true);
                Value::Null
            }
            None => Value::Null,
        };
        let pictures = settings.pictures != Switch::Off;
        let models = [usable(&state, MEANING), pictures && usable(&state, LOOK)];
        let before = std::mem::replace(&mut self.search_models, models);
        if before.iter().zip(models).any(|(was, is)| *was && !is) {
            self.search.forget_model();
        }
        let mains = self.mains.or_ask(jsr_sys::power::on_mains);
        self.battery = crate::waiting::on_battery(self.battery, mains);
        let download = crate::waiting::download(
            &mine,
            &state,
            self.transfers.busy(),
            &mut self.transfers.speed,
        );
        let chain = self.chain.decide(&crate::chain::Facts {
            work_on: settings.work == Work::On,
            index_ok: state["index"]["found"] == "ok",
            folders: settings.has_own("folders") && !settings.folders.is_empty(),
            mains: mains || self.battery,
            working: working || self.queued || snapshot.rebuild.in_progress,
            quiet_for: self.quiet_since.elapsed(),
            doable: crate::chain::doable(&state, waits),
            overdue: {
                let now = std::time::SystemTime::now();
                let placed = crate::chain::placed(&mine.program("jsr"), now);
                crate::chain::overdue(&snapshot.full_look, placed, now)
            },
            signature: crate::chain::signature(&state, settings.change, waits),
        });
        self.rests = chain == crate::chain::Chain::Idle;
        self.chain_ready = matches!(
            chain,
            crate::chain::Chain::Reading { ready: true } | crate::chain::Chain::Due { ready: true }
        );
        let interrupted = rebuild.as_ref().is_ok_and(|r| r.can_continue);
        let already_published = rebuild.as_ref().is_ok_and(|r| r.already_published);
        let rebuild_problem = rebuild.err();
        let mut index = state["index"].clone();
        index["number"] = json!(snapshot.rebuild.number);
        let mut last = crate::support::last_run(&state["runs"]);
        if let (Some(row), Some(tag)) = (last.as_mut(), snapshot.rebuild.result.as_deref()) {
            row["rebuild"] = json!(if tag == "preparing" && already_published {
                "published"
            } else {
                tag
            });
            row["note"] = json!(snapshot.rebuild.note);
        }
        let scope = crate::identity::scope(&settings);
        if self.scope != scope {
            self.rack.forget();
            self.shelf_index = (Value::Null, Value::Null);
            self.scope = scope;
        }
        let going = own.is_some() || self.queued;
        hear(&self.rack.1, &mut self.shelf_index, &index, &state, going);
        Shown::of(&settings).keep(&mut self.shown);
        let mut told = json!({
            "kind":"state","feedback":self.letterbox.state(),"installed":jsr_sys::installed::active(),"scope":self.scope,"revision":revision(&settings),"folders":folders,"chosen":settings.has_own("folders"),
            "look":look,"speaks":speaks,"displayRevision":display_revision,"displayError":display_error,
            "place":kept.place,
            "notNow":kept.not_now,
            "global":settings.left_out_everywhere,"leftOutByDefault":jsr_settings::left_out_by_default(),"work":settings.work,"pace":settings.pace,"pictures":settings.pictures,"recordings":settings.recordings,
            "languages":settings.ocr_languages,"busy":working,"run":state["run"],
            "rebuilding":matches!(own,Some(Pass::Rebuild(_))) || snapshot.rebuild.in_progress,
            "forgetting":if self.forgetting.is_some() { Some("going") } else { self.forgot },
            "canContinueRebuild":interrupted,"rebuildProblem":rebuild_problem,
            "files":crate::support::display_files(&state["files"]),"index":index,"last":last,
            "pending":state["settings"]["last_run_change"]!=state["settings"]["change"],
            "found":state["found_by_last_run"],"stopped":state["stopped"],"notice":self.notice.as_ref().map(|n|&n.words),"noticeCause":self.notice.as_ref().map(|n|n.cause),
            "chain":chain.label(),"closing":closing(own,self.observing),"schedule":state["schedule"]["on"],"languageWait":language_wait,"readerWait":reader_wait,
            // Known from the moment the download is ready, not only once a check has ended with it.
            "meaningReady":usable(&state, MEANING),
        });
        if working {
            told["run"]["kind"] = crate::support::going_kind(&state["runs"]);
        }
        told["ahead"] = crate::chain::ahead(&state, waits);
        told["next"] = crate::waiting::asked(&mine, &asked_for).into();
        told["download"] = download;
        Ok(told)
    }

    /// Whether everything that was begun is on the disk.
    fn finish(&mut self) -> bool {
        self.updates.end();
        // Closing has begun this already, with its own word for what is lost.
        self.rack.1.leave(|| ());
        // A chained run finishes its slice, as a scheduled one would.
        if let Some((mut child, pass)) = self.run.take()
            && !matches!(pass, Pass::Chained | Pass::Asked)
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.rack.1.left();
        let cut = self.saver.left();
        if let Some(cut) = cut {
            self.port.last_word(cut);
        }
        cut.is_none()
    }
}

/// The Spaces hear which index there is now, `seen` being the one before, and whether a check goes
/// on: one of this window, or of anybody else.
pub fn hear(
    shelf: &crate::shelf::Shelf,
    seen: &mut (Value, Value),
    index: &Value,
    state: &Value,
    own: bool,
) {
    let held = (index["number"].clone(), index["commit"].clone());
    if *seen != held {
        *seen = held;
        shelf.recheck();
    }
    let going = own || state["run"]["lock_held"] == true;
    shelf.checking(going != jsr_engine::plant("shelf-found-check-the-wrong-way-round"));
}

/// What closing the window does to the run going now (see `finish`): the window's own run
/// stops; a run the window chained finishes its slice, as a scheduled one would; a run of the
/// schedule or of another program goes on. Nothing when no run is going.
fn closing(own: Option<Pass>, observing: bool) -> Option<&'static str> {
    match own {
        Some(Pass::Chained | Pass::Asked) => Some("finishes"),
        Some(_) => Some("stops"),
        None => observing.then_some("goes on"),
    }
}

/// What the person reads when a run ended with `code`. Nothing when all went well, and nothing
/// when one the person did not ask for found that the schedule had begun the same a moment
/// earlier. `note` is what an unfinished reading of everything left behind.
fn went_wrong(
    pass: Pass,
    code: Option<i32>,
    note: impl FnOnce() -> Option<String>,
) -> Option<Trouble> {
    Some(match (pass, code) {
        (_, Some(0)) => return None,
        (Pass::Light | Pass::Chained | Pass::Asked, Some(3))
            if !jsr_engine::plant("desktop-schedule-first-told") =>
        {
            return None;
        }
        (_, Some(3)) => trouble(
            "other-check",
            "Another folder check is running. You can keep searching.",
        ),
        (Pass::Rebuild(_), Some(5)) => trouble(
            "rebuild-unfinished",
            note().unwrap_or_else(|| "Reading everything again did not finish. Searching goes on with what was read before.".into()),
        ),
        (Pass::Rebuild(_), _) => trouble(
            "rebuild-failed",
            "Reading everything again failed. What was read before is kept. Check your folders and the free space on the disk.",
        ),
        (_, Some(code)) if code == i32::from(jsr_api::personal::CHECK_SCOPE_CHANGED) => {
            trouble("folders-changed", jsr_api::personal::CHECK_SCOPE_MESSAGE)
        }
        (_, Some(2)) => trouble(
            "unusable",
            "JustSearch can't use the saved reading of your files. Your folder choices are kept.",
        ),
        _ => trouble(
            "stopped",
            "The folder check stopped early. Check your folders and try again.",
        ),
    })
}

/// Every run the window starts, the first one included, has the schedule's manners: on a small
/// machine a run at ordinary priority took half the time another program would have had.
fn folder_command(exe: &Path, programs: &Path, rebuild: Option<u64>) -> Command {
    let gentle = !jsr_engine::plant("desktop-first-run-at-full-priority");
    let mut cmd = gentle_command(exe, gentle);
    jsr_sys::no_window(&mut cmd);
    #[cfg(windows)]
    if gentle {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
        cmd.creation_flags(CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS);
    }
    cmd.args(jsr_sys::installed::arguments());
    if let Some(revision) = rebuild {
        cmd.args(["rebuild", "--keep-serving"])
            .arg(format!("--saved-choices={revision}"));
    } else {
        cmd.arg("run");
    }
    cmd.current_dir(programs)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

/// The person waits for it, so it gives way to nobody.
fn forget_command(exe: &Path, programs: &Path) -> Command {
    let mut cmd = gentle_command(exe, false);
    jsr_sys::no_window(&mut cmd);
    cmd.args(jsr_sys::installed::arguments())
        .args(["forget", "mine"])
        .current_dir(programs)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

/// How "Forget now" ended. What was asked for outlives it: a later check does the rest.
fn forgot(code: Option<i32>) -> &'static str {
    match code {
        Some(0) => "done",
        Some(3 | 4) => "later",
        Some(6) => "room",
        _ => "failed",
    }
}

/// Chosen scan languages the last full check had to wait for and that are still not here.
/// Once one arrives through a download, the pages waiting for it are work a run can do.
fn missing_languages(
    wait: Option<&jsr_api::personal::journal::LanguageWait>,
    state: &Value,
    settings: &Settings,
) -> Vec<String> {
    let here = |code: &str| {
        usable(state, code) && !jsr_engine::plant("desktop-arrived-language-still-missing")
    };
    wait.map(|wait| {
        wait.languages
            .iter()
            .filter(|code| settings.ocr_languages.contains(code) && !here(code))
            .cloned()
            .collect()
    })
    .unwrap_or_default()
}

/// What a person reads when scans wait for a text reader. Windows is never pointed to a
/// Tesseract, which JustSearch does not look for there; on Linux the package is named only
/// for a package manager whose package is known.
fn reader_wait(pages: u64, os_release: Option<String>) -> Value {
    let install = os_release
        .as_deref()
        .filter(|_| cfg!(target_os = "linux"))
        .and_then(tesseract_package)
        .map(|(package, command)| json!({"package":package,"command":command}));
    json!({"pages":pages,"windows":cfg!(windows),"install":install})
}

fn os_release() -> Option<String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
}

/// The Tesseract package and its install line, from the system's os-release text.
fn tesseract_package(os_release: &str) -> Option<(&'static str, &'static str)> {
    let field = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches(['"', '\'']).to_ascii_lowercase())
            .unwrap_or_default()
    };
    let (id, like) = (field("ID"), field("ID_LIKE"));
    let family = |name: &str| id == name || like.split_whitespace().any(|l| l == name);
    if family("debian") || family("ubuntu") {
        Some(("tesseract-ocr", "sudo apt install tesseract-ocr"))
    } else if id == "fedora" {
        Some(("tesseract", "sudo dnf install tesseract"))
    } else if family("arch") {
        Some(("tesseract", "sudo pacman -S tesseract"))
    } else {
        None
    }
}

/// The schedule's manners: the lowest CPU priority and idle disk access.
/// `nice` and `ionice` exec the program itself, so the child is still the run.
fn gentle_command(exe: &Path, gentle: bool) -> Command {
    #[cfg(target_os = "linux")]
    if gentle && !jsr_engine::plant("desktop-chain-at-full-priority") {
        let tool = |name: &str| {
            ["/usr/bin", "/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(name))
                .find(|path| path.is_file())
        };
        if let Some(nice) = tool("nice") {
            let mut cmd = Command::new(nice);
            cmd.args(["-n", "19"]);
            if let Some(ionice) = tool("ionice") {
                cmd.arg(ionice).args(["-c", "3"]);
            }
            cmd.arg(exe);
            return cmd;
        }
    }
    let _ = gentle;
    Command::new(exe)
}

#[cfg(all(test, target_os = "linux"))]
mod gentle_tests {
    #[test]
    fn a_chained_run_starts_at_the_lowest_priority_with_idle_disk_access() {
        let exe = std::path::Path::new("/opt/justsearch/jsr");
        let plain = super::gentle_command(exe, false);
        assert_eq!(plain.get_program(), exe.as_os_str());
        let chained = super::gentle_command(exe, true);
        let args: Vec<_> = chained
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(chained.get_program().to_string_lossy().ends_with("/nice"));
        assert_eq!(&args[..2], ["-n", "19"]);
        assert_eq!(args.last().map(String::as_str), Some("/opt/justsearch/jsr"));
        if std::path::Path::new("/usr/bin/ionice").is_file() {
            assert!(args.windows(2).any(|w| w == ["-c", "3"]), "{args:?}");
        }
    }
    #[test]
    fn the_first_run_from_the_window_starts_at_the_lowest_priority_too() {
        let exe = std::path::Path::new("/opt/justsearch/jsr");
        let first = super::folder_command(exe, std::path::Path::new("/opt/justsearch"), None);
        let args: Vec<_> = first
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            first.get_program().to_string_lossy().ends_with("/nice"),
            "{args:?}"
        );
        assert_eq!(&args[..2], ["-n", "19"]);
        let at = args
            .iter()
            .position(|a| a == "/opt/justsearch/jsr")
            .unwrap_or(0);
        assert_eq!(args.last().map(String::as_str), Some("run"), "{args:?}");
        assert!(at > 1, "{args:?}");
    }
}

/// Mail is offered where no chosen folder has it read already.
fn offered(settings: &jsr_settings::Settings, mail: &Path) -> bool {
    !jsr_settings::reads(settings, mail) || jsr_engine::plant("mail-offered-where-it-is-read")
}

#[cfg(test)]
mod tests {
    #[test]
    fn mail_is_offered_only_where_it_is_not_read_yet() {
        use super::{Edit, offered};
        let root = std::env::temp_dir().join(format!("jsr-offer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home/mara");
        let mail = home.join("AppData/Roaming/Thunderbird/Profiles");
        std::fs::create_dir_all(&mail).unwrap();
        let places = jsr_sys::Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("data/models"),
            run: root.join("run"),
        };
        let mut settings = jsr_settings::Settings::default();
        let mut step = |change, still_offered| {
            settings = jsr_settings::edit(&places, settings.change, change)
                .unwrap()
                .settings;
            assert_eq!(offered(&settings, &mail), still_offered);
        };
        step(Edit::AddWithoutPrograms(home.clone()), true);
        step(
            Edit::Programs {
                folder: home.clone(),
                leave_out: false,
            },
            false,
        );
        step(
            Edit::Programs {
                folder: home,
                leave_out: true,
            },
            true,
        );
        step(Edit::Add(mail.clone()), false);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_programs_store_is_left_out_unless_the_person_wants_it() {
        use super::{Edit, Path, adding};
        let folder = Path::new("/home/ada");
        assert!(matches!(adding(folder, true), Edit::AddWithoutPrograms(path) if path == folder));
        assert!(matches!(adding(folder, false), Edit::Add(path) if path == folder));
    }

    #[test]
    fn a_status_the_page_knows_is_told_again_only_where_it_asked() {
        use super::{Value, json, news};
        let (mut told, one, other) = (Value::Null, json!({"files": 1}), json!({"files": 2}));
        assert!(news(&mut told, &one, false));
        assert!(!news(&mut told, &one, false));
        assert!(news(&mut told, &one, true), "a question is answered");
        assert!(!news(&mut told, &one, false));
        assert!(news(&mut told, &other, false));
        assert!(news(&mut told, &one, false), "back to what was told before");
    }

    #[test]
    fn reading_rests_only_after_a_look_that_reads_everything() {
        use super::settled;
        let looks = |rested: bool, rests: bool| {
            let mut all = Vec::new();
            let found = settled(rested, |anew| {
                all.push(anew);
                // What is kept is wrong: by a fresh look there is work.
                (if anew { "work" } else { "kept" }, rests && !anew)
            });
            (found, all)
        };
        assert_eq!(looks(false, true), ("work", vec![false, true]));
        assert_eq!(looks(true, true), ("kept", vec![false]));
        assert_eq!(looks(false, false), ("kept", vec![false]));
    }

    #[test]
    fn a_slow_look_is_followed_by_a_rest() {
        use super::{Duration, QUIET, WORKING, pause};
        let ms = Duration::from_millis;
        // On an ordinary computer nothing changes.
        assert_eq!(pause(WORKING, ms(12)), WORKING);
        assert_eq!(pause(QUIET, ms(200)), QUIET);
        // Slower than that, looking takes a fifth of the time.
        assert_eq!(pause(WORKING, ms(201)), ms(1_005));
        assert_eq!(pause(QUIET, ms(1_500)), ms(7_500));
        // What is shown gets no older than the look itself and eight seconds.
        assert_eq!(pause(QUIET, ms(30_000)), ms(38_000));
    }

    #[test]
    fn what_was_changed_a_moment_before_the_window_closes_is_still_saved() {
        use super::{Request, Told, to_save};
        let asked = |text: &str| Told::Asked(Box::new(serde_json::from_str(text).unwrap()));
        let waiting = [
            asked(r#"{"kind":"status"}"#),
            asked(
                r#"{"kind":"apply","id":1,"seen":"1","display":null,"changes":[{"op":"exclude","folder":null,"entry":"Private/","omit":true,"typed":true}]}"#,
            ),
            asked(r#"{"kind":"feedbackDraft","draft":{"text":"I wish for tabs"}}"#),
            asked(r#"{"kind":"refresh"}"#),
            Told::Closing,
        ];
        let saved: Vec<_> = to_save(waiting.into_iter()).collect();
        assert!(matches!(
            &saved[..],
            [Request::Apply { .. }, Request::FeedbackDraft { .. }]
        ));
    }

    #[test]
    fn an_answer_about_new_versions_is_saved_when_the_window_closes_at_once() {
        use super::{Request, Told, to_save};
        use crate::updates::Act;
        let waiting = [
            r#"{"do":"no"}"#,
            r#"{"do":"look"}"#,
            r#"{"do":"hide","version":"0.9.2"}"#,
            r#"{"do":"page"}"#,
            r#"{"do":"yes"}"#,
        ]
        .map(|act| {
            let asked = format!(r#"{{"kind":"updates","id":7,"act":{act}}}"#);
            Told::Asked(Box::new(serde_json::from_str(&asked).unwrap()))
        });
        let saved: Vec<_> = to_save(waiting.into_iter()).collect();
        assert!(matches!(
            &saved[..],
            [
                Request::Updates { act: Act::No, .. },
                Request::Updates {
                    act: Act::Hide { .. },
                    ..
                },
                Request::Updates { act: Act::Yes, .. }
            ]
        ));
    }

    #[test]
    fn what_was_done_in_a_space_just_before_closing_is_not_dropped() {
        use super::{Request, Told, to_save};
        use crate::shelf::Action;
        let asked = |text: &str| Told::Asked(Box::new(serde_json::from_str(text).unwrap()));
        let draw = r#"{"op":"draw","space":1,"turn":2,"put":[{"id":4503599627370497,"kind":"line","at":[0,0,9,9],"ink":0,"wide":26}]}"#;
        let space = |action: &str| asked(&format!(r#"{{"kind":"space","action":{action}}}"#));
        let waiting = [
            space(r#"{"op":"list"}"#),
            space(draw),
            space(r#"{"op":"topics","space":1}"#),
            space(r#"{"op":"undo"}"#),
        ];
        let saved: Vec<_> = to_save(waiting.into_iter()).collect();
        assert!(matches!(
            &saved[..],
            [
                Request::Space {
                    action: Action::Draw { turn: 2, .. }
                },
                Request::Space {
                    action: Action::Undo
                }
            ]
        ));
    }

    #[test]
    fn folder_child_uses_the_actual_process_profile_selection()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::{env, fs, process::Command};
        const KEY: &str = "JSR_LETTER_ARGV_CONTROL";
        if let Ok(mode) = env::var(KEY) {
            let programs = env::current_dir()?;
            let exe = programs.join(format!("jsr{}", env::consts::EXE_SUFFIX));
            if mode == "installed" {
                jsr_sys::installed::enter()?;
            }
            // The run's own arguments follow the program behind nice and ionice.
            let own = |cmd: &Command| -> Vec<std::ffi::OsString> {
                let args: Vec<_> = cmd.get_args().map(ToOwned::to_owned).collect();
                match args.iter().position(|a| a.as_os_str() == exe.as_os_str()) {
                    Some(i) => args[i + 1..].to_vec(),
                    None => args,
                }
            };
            let again = super::folder_command(&exe, &programs, Some(12));
            let args = own(&again);
            if mode == "installed" {
                assert_eq!(
                    args,
                    [
                        "--installed",
                        "rebuild",
                        "--keep-serving",
                        "--saved-choices=12"
                    ]
                );
            } else {
                assert_eq!(args, ["rebuild", "--keep-serving", "--saved-choices=12"]);
            }
            let cmd = super::folder_command(&exe, &programs, None);
            let args = own(&cmd);
            if mode == "installed" {
                assert_eq!(args, ["--installed", "run"])
            } else {
                assert_eq!(mode, "portable");
                assert_eq!(args, ["run"])
            }
            return Ok(());
        }
        let base = env::temp_dir().join(format!("jsr-letter-argv-{}", std::process::id()));
        fs::create_dir(&base)?;
        let test = || -> Result<(), Box<dyn std::error::Error>> {
            for mode in ["portable", "installed"] {
                let mut c = Command::new(env::current_exe()?);
                c.args([
                    "--exact",
                    "desk::tests::folder_child_uses_the_actual_process_profile_selection",
                    "--nocapture",
                ])
                .current_dir(&base)
                .env(KEY, mode)
                .env("HOME", base.join("home"))
                .env("USERPROFILE", base.join("home"))
                .env("XDG_CONFIG_HOME", base.join("config"))
                .env("XDG_DATA_HOME", base.join("data"))
                .env("XDG_STATE_HOME", base.join("state"))
                .env("XDG_CACHE_HOME", base.join("cache"))
                .env("APPDATA", base.join("roaming"))
                .env("LOCALAPPDATA", base.join("local"));
                let result = c.output()?;
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
            Ok(())
        }();
        fs::remove_dir_all(base)?;
        test
    }

    use super::{ELSEWHERE, back_due, choosable, looks, refused, stale};
    use std::{
        path::Path,
        time::{Duration, UNIX_EPOCH},
    };

    #[test]
    fn opening_the_window_checks_again_unless_a_check_just_ended() {
        // 2026-03-02T10:00:00Z
        let now = UNIX_EPOCH + Duration::from_secs(1_772_445_600);
        let last = |end| serde_json::json!([{"end":"2026-03-02T10:00:00Z"},{"end":end}]);
        assert!(stale(&last("2026-03-01T22:15:00Z"), None, now));
        assert!(stale(&last("2026-03-02T09:58:59Z"), None, now));
        assert!(!stale(&last("2026-03-02T09:59:30Z"), None, now));
        assert!(stale(&serde_json::json!([]), None, now), "no check yet");
        let updated = Some(now - Duration::from_secs(20));
        assert!(
            stale(&last("2026-03-02T09:59:30Z"), updated, now),
            "that check was the earlier program's"
        );
        let cut = serde_json::json!([{"start":"2026-03-02T09:59:30Z"}]);
        assert!(stale(&cut, None, now), "a check without an end was cut off");
    }

    #[test]
    fn coming_back_looks_again_only_five_minutes_after_the_last_check_and_the_last_look() {
        // 2026-03-02T10:00:00Z
        let now = UNIX_EPOCH + Duration::from_secs(1_772_445_600);
        let ended = |end| serde_json::json!([{"end":end}]);
        let long = Some(Duration::from_secs(301));
        assert!(back_due(&ended("2026-03-02T09:54:00Z"), now, None));
        assert!(back_due(&ended("2026-03-02T09:54:00Z"), now, long));
        assert!(
            !back_due(&ended("2026-03-02T09:57:00Z"), now, None),
            "a check ended 3 minutes ago"
        );
        let soon = Some(Duration::from_secs(120));
        assert!(
            !back_due(&ended("2026-03-02T09:00:00Z"), now, soon),
            "looked 2 minutes ago"
        );
        assert!(back_due(&serde_json::json!([]), now, None), "no check yet");
    }

    #[test]
    fn a_change_that_met_another_one_says_what_to_do() {
        let met = format!("refused {}", jsr_settings::MEANWHILE);
        assert_eq!(refused(&met), ELSEWHERE);
        assert_eq!(refused("refused no such folder"), "refused no such folder");
    }

    #[test]
    fn a_window_that_only_stays_open_has_no_kept_file_looked_at_again() {
        let asked = |status| {
            let looks = looks(&serde_json::from_str(status).ok().unwrap());
            (looks.kept, looks.folders)
        };
        assert_eq!(asked(r#"{"kind":"status","back":true}"#), (true, true));
        assert_eq!(asked(r#"{"kind":"status","still":true}"#), (false, true));
        assert_eq!(asked(r#"{"kind":"status"}"#), (false, false));
        assert_eq!(asked(r#"{"kind":"start"}"#), (false, false));
    }

    #[test]
    fn a_folder_is_saved_anywhere_but_among_what_justsearch_keeps_for_itself()
    -> Result<(), Box<dyn std::error::Error>> {
        let (root, places) = crate::tests::profile("place", &["to", "profile/data"])?;
        let profile = root.join("profile");
        let free = |path: &std::path::Path| super::place_for_a_folder(path, &profile);
        let to = root.join("to");
        assert_eq!(free(&to), Some(jsr_sys::canonical_form(to.clone())));
        std::fs::write(root.join("a file"), "")?;
        for wrong in [
            &profile,
            &profile.join("data"),
            &root.join("a file"),
            &places.data,
        ] {
            assert_eq!(free(wrong), None, "{wrong:?}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&profile, root.join("link"))?;
            assert_eq!(free(&root.join("link/data")), None);
        }
        for ask in [
            r#"{"op":"save","space":1}"#,
            r#"{"op":"stop"}"#,
            r#"{"op":"show"}"#,
        ] {
            let asked = format!(r#"{{"kind":"folder","ask":{ask}}}"#);
            assert!(
                serde_json::from_str::<super::Request>(&asked).is_ok(),
                "{ask}"
            );
        }
        let place = r#"{"kind":"folder","ask":{"op":"save","space":1,"into":"/home"}}"#;
        assert!(
            serde_json::from_str::<super::Request>(place).is_err(),
            "the page names no place"
        );
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn only_an_installed_profile_may_sit_inside_a_chosen_folder() {
        let home = Path::new(if cfg!(windows) {
            r"C:\Users\a"
        } else {
            "/home/a"
        });
        let profile = home.join("data").join("justsearch-desktop");
        let docs = home.join("Documents");
        for installed in [false, true] {
            assert!(choosable(&docs, &profile, installed));
            assert!(!choosable(&profile, &profile, installed));
            assert!(!choosable(&profile.join("cache"), &profile, installed));
        }
        assert!(choosable(home, &profile, true));
        assert!(!choosable(home, &profile, false));
    }
}

#[cfg(test)]
mod reader_wait_tests {
    #[test]
    fn the_tesseract_package_is_named_only_for_a_known_package_manager() {
        let package = |text: &str| super::tesseract_package(text).map(|p| p.0);
        assert_eq!(
            package("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n"),
            Some("tesseract-ocr")
        );
        assert_eq!(
            package("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
            Some("tesseract-ocr")
        );
        assert_eq!(package("ID=debian\n"), Some("tesseract-ocr"));
        assert_eq!(package("ID=fedora\n"), Some("tesseract"));
        assert_eq!(package("ID=endeavouros\nID_LIKE=arch\n"), Some("tesseract"));
        // Not guessed: a relative of Fedora with other repositories, or an unknown system.
        assert_eq!(package("ID=\"rhel\"\nID_LIKE=\"fedora\"\n"), None);
        assert_eq!(
            package("ID=opensuse-tumbleweed\nID_LIKE=\"opensuse suse\"\n"),
            None
        );
        assert_eq!(package("ID_LIKE=debian\n"), Some("tesseract-ocr"));
        assert_eq!(package(""), None);
        // "ID=" is not read out of "VERSION_ID=".
        assert_eq!(package("VERSION_ID=debian\n"), None);
    }
}

#[cfg(test)]
mod language_wait_tests {
    use jsr_api::personal::journal::LanguageWait;
    use serde_json::json;

    #[test]
    fn pages_wait_only_for_chosen_languages_that_are_not_here_yet() {
        let wait = LanguageWait {
            pages: 2509,
            languages: vec!["deu".into(), "fra".into()],
        };
        let mut settings = jsr_api::Settings::default();
        settings.ocr_languages = vec!["eng".into(), "deu".into()];
        let models = |deu: &str| json!({"models":[{"name":"eng","state":"usable"},{"name":"deu","state":deu}]});
        let missing = |state| super::missing_languages(Some(&wait), &state, &settings);
        assert_eq!(missing(models("missing")), ["deu"], "French is not chosen");
        // Once German arrives, the waiting pages are work a run can do, so the chain goes on.
        assert!(missing(models("usable")).is_empty());
        assert!(super::missing_languages(None, &models("missing"), &settings).is_empty());
    }
}

#[cfg(test)]
mod shown_tests {
    use super::Shown;
    use std::collections::VecDeque;

    #[test]
    fn a_folder_is_the_one_the_page_showed_whatever_was_changed_since() {
        let shown = |revision: u32, folders: &[&str]| Shown {
            revision: revision.to_string(),
            folders: folders.iter().map(Into::into).collect(),
            languages: Vec::new(),
        };
        let mut all = VecDeque::new();
        let was = shown(1, &["/h/Docs", "/h/New", "/h/Old"]);
        // Docs was removed elsewhere.
        let now = shown(2, &["/h/New", "/h/Old"]);
        assert_eq!(was.folder(1, &now), Ok("/h/New".into()));
        assert!(was.folder(0, &now).is_err(), "and never the next one");
        assert_eq!(now.folder(0, &now), Ok("/h/New".into()));
        for change in 2..40 {
            shown(change, &["/h/Old"]).keep(&mut all);
            shown(change, &["/h/New"]).keep(&mut all);
        }
        assert_eq!(all.len(), Shown::KEPT);
        let last = all.back().map(|one| (&*one.revision, one.folders.clone()));
        assert_eq!(last, Some(("39", vec!["/h/New".into()])));
    }
}

#[cfg(test)]
mod closing_tests {
    #[test]
    fn closing_the_window_stops_its_own_run_and_lets_a_chained_or_outside_run_finish() {
        use super::{Pass, closing};
        assert_eq!(closing(Some(Pass::Full), true), Some("stops"));
        assert_eq!(closing(Some(Pass::Chained), true), Some("finishes"));
        assert_eq!(closing(None, true), Some("goes on"));
        assert_eq!(closing(None, false), None);
    }

    #[test]
    fn a_check_that_ends_says_what_went_wrong_and_nothing_where_the_schedule_was_first() {
        use super::{Pass, went_wrong};
        let cause = |pass, code| went_wrong(pass, code, || None).map(|said| said.cause);
        let again = Pass::Rebuild(7);
        for pass in [Pass::Light, Pass::Full, Pass::Chained, again] {
            assert_eq!(cause(pass, Some(0)), None);
        }
        for pass in [Pass::Light, Pass::Chained] {
            assert_eq!(cause(pass, Some(3)), None, "nobody asked for it");
        }
        for (pass, code, said) in [
            (Pass::Full, Some(3), "other-check"),
            (again, Some(3), "other-check"),
            (Pass::Full, Some(5), "folders-changed"),
            (again, Some(5), "rebuild-unfinished"),
            (Pass::Light, Some(2), "unusable"),
            (again, Some(2), "rebuild-failed"),
            (Pass::Full, None, "stopped"),
            (again, None, "rebuild-failed"),
        ] {
            assert_eq!(cause(pass, code), Some(said));
        }
        let note = went_wrong(again, Some(5), || Some("The disk is full.".into()));
        assert_eq!(
            note.map(|said| said.words),
            Some("The disk is full.".into())
        );
    }
}
