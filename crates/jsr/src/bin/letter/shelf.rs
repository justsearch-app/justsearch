//! The files on the right side of the window. Each has a handle of its own, `s:<n>`, that
//! outlives the search it came from and is answered like any ticket. One check decides for
//! all of them whether a file is still the one that was put there.
mod about;
mod collect;
mod copy;
mod drawn;
mod folder;
mod lay;
mod mail;
mod mend;
mod moved;
mod past;
mod round;
mod ties;
mod topics;
#[cfg(all(test, unix))]
mod two;

pub use copy::Clip;
pub use folder::{Ask, Saver};

use crate::identity::{Item, Result, scope};
use jsr_api::{
    Mine, SearchIndex,
    personal::{guide::Guide, refuse_newer},
};
use jsr_settings::answer_set;
use jsr_settings::spaces::{
    self, Bytes, Drawn, Face, Found, Group, Kept, Link, Made, Passage, Refused, Spaces, Spot, View,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, mpsc},
    thread,
    time::{Duration, Instant},
};

const PREFIX: &str = "s:";
/// Files looked at and left again: a step back may still name them.
const PASSING: usize = 160;
/// What a person did on purpose is on the disk this soon: the desktop can end the window at once.
/// Long enough that what belongs together, as all cards of one order, is written together.
const SOON: Duration = Duration::from_millis(150);
/// How often is looked whether another window saved something.
const NEWS: Duration = Duration::from_secs(3);
/// Reading on writes at most this often.
const REST: Duration = Duration::from_secs(2);
/// A drive that says nothing for so long is away; other files don't wait for it.
const PATIENCE: Duration = Duration::from_secs(3);
/// Closing waits so long for the Space to be saved. The window itself waits eight seconds.
const LAST: Duration = Duration::from_secs(5);
/// Between two tries while closing.
const PAUSE: Duration = Duration::from_millis(200);
const GONE: &str = "This file is no longer in the Space.";
const CLOSED: &str = "This file can’t be shown now.";
const NOT_TOGETHER: &str = "That can’t be done together.";

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    /// Everything kept, after the window has opened or its view was lost.
    List,
    Show {
        id: u32,
        ticket: String,
        /// Of a mailbox only this mail.
        #[serde(default)]
        mail: Option<mail::Wish>,
    },
    Keep {
        handle: String,
        space: u32,
        spot: Spot,
    },
    /// The day a file has of its own, for its card in a Space whose cards show their days.
    Day {
        handle: String,
        day: String,
    },
    TakeOut {
        handle: String,
    },
    /// No step names this passing file any more.
    Drop {
        handle: String,
    },
    View {
        handle: String,
        view: View,
    },
    Spot {
        handle: String,
        spot: Spot,
    },
    /// What the card of this file shows of it, seen in this reading of it.
    Face {
        handle: String,
        read: String,
        face: Face,
    },
    /// The person has used the changed contents: they are what was kept from now on.
    Seen {
        handle: String,
    },
    Check {
        handle: String,
    },
    Add {
        name: String,
    },
    Rename {
        space: u32,
        name: String,
    },
    Remove {
        space: u32,
    },
    Choose {
        space: u32,
    },
    /// A passage of a file that is open here, as a card of its own.
    Excerpt {
        id: u32,
        handle: String,
        space: u32,
        spot: Spot,
        passage: Passage,
        /// The group its file is in.
        #[serde(default)]
        group: Option<String>,
    },
    /// Cards into a new group, out of the one they were in.
    Group {
        cards: Vec<String>,
        name: String,
    },
    /// Cards into this group.
    Join {
        group: String,
        cards: Vec<String>,
    },
    /// Cards out of their group.
    Leave {
        cards: Vec<String>,
    },
    /// The cards stay, the group goes.
    Ungroup {
        group: String,
    },
    NameGroup {
        group: String,
        name: String,
    },
    /// A line from a card or group to another.
    Link {
        from: String,
        to: String,
        word: String,
    },
    WordLink {
        link: String,
        word: String,
    },
    Unlink {
        link: String,
    },
    /// On the pages of this card, or on the ground of the Space: these go, those are there from now
    /// on, over what has their number.
    Draw {
        #[serde(default)]
        card: Option<String>,
        space: u32,
        /// The page counts what it drew, to know what it is told.
        turn: u32,
        /// It goes on with the last one: too much for one message, and still one step back.
        #[serde(default)]
        more: bool,
        #[serde(default)]
        gone: Vec<u64>,
        #[serde(default)]
        put: Vec<Drawn>,
    },
    /// The person looks at what an assistant put together: it is laid out as it is seen for the
    /// first time. No step to take back, and no change of theirs.
    Met {
        space: u32,
        spots: Vec<(String, Spot)>,
    },
    /// The person answered to what an assistant added to a Space of theirs.
    Heard {
        id: u64,
    },
    /// These cards go on with their files where those were found again.
    Follow {
        cards: Vec<String>,
    },
    /// The files of these cards to the clipboard, and their words. Changes nothing.
    Copy {
        cards: Vec<String>,
    },
    /// Which loose cards of this Space are about the same thing. Changes nothing.
    Topics {
        space: u32,
    },
    /// Several done as one: all of them or none.
    Many {
        actions: Vec<Action>,
    },
    /// Among several: what makes room for a new card and puts it in its group. Not done when the
    /// file is on a card already that had lost it: that one stays where it lay.
    Fit {
        actions: Vec<Action>,
    },
    /// A name that is still being written, as what it would change; null once that is over.
    Typing {
        action: Option<Box<Action>>,
    },
    Undo,
    Redo,
    /// Only the native side knows the files of an offer.
    #[serde(skip)]
    Collect {
        space: Box<spaces::Space>,
        another: bool,
    },
    /// The Space "How it works" as it is at the beginning, and the person goes there. Asked for
    /// by the native side alone, once its files in this folder can be read.
    #[serde(skip)]
    Guide {
        folder: Bytes,
        /// Nobody asked for it: there is no step to take back.
        first: bool,
        /// Also where one is there already.
        anew: bool,
    },
}

/// What one look at a file found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Checking,
    Same,
    Changed,
    /// Other contents than the index holds, or none there yet.
    Waiting,
    Gone,
    Away,
    LeftOut,
}

impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Same => "same",
            Self::Changed => "changed",
            Self::Waiting => "waiting",
            Self::Gone => "gone",
            Self::Away => "away",
            Self::LeftOut => "left-out",
        }
    }
    fn open(self) -> bool {
        matches!(self, Self::Same | Self::Changed)
    }
}

/// What the index holds of a file now.
#[derive(Clone, Debug)]
struct Now {
    fingerprint: Option<String>,
    size: u64,
    mtime: i64,
    kind: String,
    /// Another word for every reading of it, so that an open view can be brought up to it.
    read: String,
    about: about::About,
    /// For sorting by topic. Never told and never saved.
    words: Arc<topics::Words>,
    /// Its pages are pictures: what was read off them says less than they show.
    scanned: bool,
    /// The one mail that was asked for of a mailbox: all of the above but the first three is
    /// its own.
    mail: Option<mail::Stand>,
}

#[derive(Clone)]
struct Looked {
    state: State,
    item: Option<Item>,
    now: Option<Now>,
    /// What the index still says of it when these are not its contents any more.
    old: Option<(about::About, moved::Stood)>,
}

impl From<State> for Looked {
    fn from(state: State) -> Self {
        Self {
            state,
            item: None,
            now: None,
            old: None,
        }
    }
}

#[derive(Clone)]
struct File {
    kept: Kept,
    space: Option<u32>,
    state: State,
    /// The place to show, also while the file itself can't be. Never set when left out.
    item: Option<Item>,
    now: Option<Now>,
    /// What it said last, while it is changed or gone. Lives with the window: never saved,
    /// and nothing of what is left out.
    last: Option<about::About>,
    /// What it held then. Unknown, the card itself says it.
    stood: Option<moved::Stood>,
    /// Gone from its place, it was found again there.
    found: Option<moved::Found>,
    /// The mail that was asked for of this mailbox, until it is found.
    wish: Option<mail::Wish>,
    /// The request that put it here, answered once.
    asked: Option<u32>,
    /// A person waits for this look.
    wanted: bool,
    /// "Forget now" was pressed, and the file was not there at any look since: only what the
    /// index still holds of it is told.
    forgotten: bool,
    /// Only the last look asked for counts.
    turn: u64,
}

#[derive(Default)]
struct Board {
    next: u64,
    files: BTreeMap<u64, File>,
    spaces: Vec<(u32, String)>,
    /// Those an assistant put together.
    made: BTreeMap<u32, Made>,
    /// Personal Spaces whose cards the page has yet to measure.
    unlaid: HashSet<u32>,
    /// Each with the Space it is in.
    groups: Vec<(u32, Group)>,
    links: Vec<(u32, Link)>,
    /// What is drawn beside the cards, by Space.
    ground: BTreeMap<u32, Vec<Arc<Drawn>>>,
    /// The last thing drawn that came here.
    drew: u32,
    past: past::Past,
    /// What assistants added to the person's Spaces and the person was not told yet, and how its
    /// file last lay there.
    added: Vec<spaces::News>,
    added_mark: Option<(u64, std::time::SystemTime)>,
    /// The cards of all that was ever told so here, also once the person answered.
    brought: HashSet<u64>,
    /// What the person answered to, until that is on the disk.
    heard: Vec<u64>,
    current: u32,
    looks: VecDeque<(u64, u64)>,
    /// The cards the person has just copied; the last choice counts.
    copied: Option<Vec<u64>>,
    /// Lost cards that are to go on with the files found for them.
    follow: Vec<u64>,
    /// It is to be looked where the files of lost cards are now.
    seek: bool,
    /// A card lost its file since the last check began.
    missed: bool,
    /// The window has said that no check goes on.
    settled: bool,
    /// How often all files were to be looked at anew.
    round: u64,
    loaded: bool,
    list: bool,
    /// The change of the saved file this window knows; None after a damaged one.
    seen: Option<u64>,
    /// The saved file as it last lay there, whoever wrote it.
    mark: Option<(u64, std::time::SystemTime)>,
    /// The folders were chosen anew: first of all what other windows saved is taken in.
    news: bool,
    /// Something is not on the disk yet: when it is to be written.
    dirty: Option<Instant>,
    /// A save is under way: one at a time, and what it writes is not on the disk yet.
    saving: bool,
    /// The last save ended without writing.
    failed: bool,
    trouble: Option<&'static str>,
    /// What the saved file held when this window last read or wrote it.
    base: Spaces,
    /// What was drawn on each card when it last lay on the disk, also of one that is left out now.
    inked: HashMap<u64, Vec<Arc<Drawn>>>,
    /// The folders of the guide's own files, one for each language. No choice of the person's
    /// leaves them out.
    guides: Vec<Bytes>,
    /// Another version's file: nothing of this window goes there.
    closed: bool,
    stop: bool,
    /// Every action given before the window closed has been taken.
    drained: bool,
    /// What closing had to save is saved, or was said to be lost.
    left: bool,
    /// The name somebody is writing now. It counts if the window closes meanwhile.
    typing: Option<Action>,
    /// What the page is told of the action just done.
    said: Option<Value>,
    /// Files that a card took over in it: the file, the card.
    mended: Vec<(u64, u64)>,
}

pub type Out = Arc<dyn Fn(Value) + Send + Sync>;

#[derive(Clone, Default)]
pub struct Shelf(Arc<Inner>);

#[derive(Default)]
struct Inner {
    board: Mutex<Board>,
    changed: Condvar,
    /// Folders whose drive has not answered yet.
    silent: Arc<Mutex<HashSet<Vec<u8>>>>,
}

fn handle(n: u64) -> String {
    format!("{PREFIX}{n}")
}

fn number(handle: &str) -> Option<u64> {
    handle.strip_prefix(PREFIX)?.parse().ok()
}

pub fn is_handle(key: &str) -> bool {
    key.starts_with(PREFIX)
}

impl Action {
    /// Whether it does something, or only asks.
    pub fn changes(&self) -> bool {
        !matches!(
            self,
            Self::List
                | Self::Show { .. }
                | Self::Copy { .. }
                | Self::Topics { .. }
                | Self::Check { .. }
                | Self::Drop { .. }
                | Self::Heard { .. }
        )
    }
}

impl Shelf {
    fn board(&self) -> MutexGuard<'_, Board> {
        // A panic while holding it left whole values: every change is made in one step.
        self.0.board.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn start(&self, programs: PathBuf, clip: Clip, out: Out) -> std::io::Result<()> {
        let shelf = self.clone();
        thread::Builder::new()
            .name("letter-shelf".into())
            .spawn(move || shelf.work(&programs, &clip, &out))
            .map(drop)
    }

    /// The file behind a handle, only while it may be shown.
    pub fn find(&self, handle: &str) -> Result<Item> {
        let board = self.board();
        let file = number(handle)
            .and_then(|n| board.files.get(&n))
            .ok_or(GONE)?;
        match &file.item {
            Some(item) if file.state.open() || jsr_engine::plant("shelf-hands-out-closed") => {
                Ok(item.clone())
            }
            _ => Err(CLOSED.into()),
        }
    }

    /// The files that lie in this Space, for a search among them: a passage stands for its file, of
    /// a mailbox it can be one mail. Of what is left out nothing is told.
    pub fn lying(&self, space: u32) -> Vec<jsr_engine::ChosenFile> {
        let board = self.board();
        let here = board.files.values().filter(|file| {
            file.space == Some(space) || jsr_engine::plant("space-search-among-all-cards")
        });
        here.filter_map(|file| {
            // Not looked at yet, it is where it was; the list shows nothing of a folder left out.
            let (folder, path) = match &file.item {
                Some(item) => (&item.root, &item.path),
                None if file.state == State::Checking => (&file.kept.folder.0, &file.kept.path.0),
                None => return None,
            };
            Some(jsr_engine::ChosenFile {
                folder: folder.clone(),
                path: path.clone(),
                mail: file.kept.mail.as_ref().map(|mail| mail.print.clone()),
            })
        })
        .collect()
    }

    /// A file that is gone or out of reach, at its place in the folders chosen now.
    pub fn lost(&self, handle: &str) -> Result<Item> {
        let board = self.board();
        let file = number(handle)
            .and_then(|n| board.files.get(&n))
            .ok_or(GONE)?;
        let lost = matches!(file.state, State::Gone | State::Away);
        (file.item.clone())
            .filter(|_| lost || jsr_engine::plant("shelf-lost-is-any-file"))
            .ok_or_else(|| CLOSED.into())
    }

    /// The language of the guide that lies there.
    pub fn guide(&self) -> Option<Guide> {
        self.board().guide()
    }

    /// The person goes to the Space "How it works", which is laid out where there is none.
    pub fn lay_guide(&self, folder: Bytes, first: bool, anew: bool, out: &Out) {
        let until = Instant::now() + LAST;
        while !self.board().loaded && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
        self.act(
            Action::Guide {
                folder,
                first,
                anew,
            },
            None,
            |_| Err(GONE.into()),
            out,
        );
    }

    /// Changed folders or a new index: every file is looked at again.
    pub fn recheck(&self) {
        let mut board = self.board();
        board.news = true;
        board.round += 1;
        board.unfind();
        let all: Vec<_> = board.files.keys().copied().collect();
        for n in all {
            board.look(n);
        }
        self.0.changed.notify_all();
    }

    /// "Forget now" ended: the words of files that are gone go from the open window too, with
    /// what a later check still has to do once that is done.
    pub fn forgot(&self) {
        self.board().forgot();
        self.0.changed.notify_all();
    }

    pub fn action(&self, action: Action, find: impl Fn(&str) -> Result<Item>, out: &Out) {
        // Cards that come back may lie in a folder that was left out since.
        let choice = matches!(action, Action::Undo | Action::Redo)
            .then(|| jsr_sys::Places::find().ok())
            .flatten()
            .and_then(|places| chosen(&places));
        self.act(action, choice, find, out);
    }

    fn act(
        &self,
        action: Action,
        choice: Option<jsr_api::Settings>,
        find: impl Fn(&str) -> Result<Item>,
        out: &Out,
    ) {
        let mut board = self.board();
        board.said = None;
        board.mended.clear();
        let collected = matches!(action, Action::Collect { .. });
        let refused = match action {
            Action::List => {
                board.list = true;
                Ok(())
            }
            Action::Show { id, ticket, mail } => {
                drop(board);
                // The ticket can be a handle of this shelf.
                let item = find(&ticket);
                board = self.board();
                match item {
                    Ok(item) => {
                        // A mail that is here already stays that mail.
                        let same = number(&ticket).filter(|_| mail.is_none());
                        let same = same.and_then(|n| board.files.get(&n));
                        let same = same.and_then(|file| file.kept.mail.clone());
                        board.show(id, item);
                        if let Some(file) = board.files.values_mut().next_back() {
                            (file.kept.mail, file.wish) = (same, mail);
                        }
                        Ok(())
                    }
                    Err(why) => {
                        out(json!({"kind":"space","id":id,"error":why}));
                        Ok(())
                    }
                }
            }
            Action::Heard { id } => {
                board.added.retain(|one| one.id != id);
                board.heard.push(id);
                Ok(())
            }
            Action::Copy { cards } => {
                board.copied = Some(cards.iter().filter_map(|card| number(card)).collect());
                Ok(())
            }
            Action::Follow { cards } => {
                (board.follow).extend(cards.iter().filter_map(|card| number(card)));
                Ok(())
            }
            Action::Typing { action } => {
                board.typing = action.map(|action| *action);
                Ok(())
            }
            Action::Topics { space } => {
                let sorting = board.sorting(space);
                drop(board);
                out(sorting.told());
                board = self.board();
                Ok(())
            }
            Action::Check { handle } => {
                if let Some(n) = number(&handle) {
                    if let Some(file) = board.files.get_mut(&n) {
                        file.wanted = true;
                    }
                    board.look(n);
                }
                Ok(())
            }
            other => board.change(other),
        };
        if let Some(settings) = choice
            && !jsr_engine::plant("shelf-undo-tells-before-looking")
        {
            board.leave_out(&settings);
        }
        if let Err(why) = refused {
            out(json!({"kind":"space","refused":why}));
        } else if collected {
            let mut told = board.listing();
            told["collected"] = json!(true);
            board.list = false;
            out(told);
        } else if let Some(said) = board.said.take() {
            out(said);
        }
        if !board.mended.is_empty() {
            // At once: the page shows the file as a card of its own until it hears of it.
            let one = |(n, card)| json!({"from":handle(n),"to":handle(card)});
            let all: Vec<_> = std::mem::take(&mut board.mended)
                .into_iter()
                .map(one)
                .collect();
            let mut told = board.listing();
            told["mended"] = json!(all);
            board.list = false;
            out(told);
        }
        self.0.changed.notify_all();
    }

    /// The window closes. What is not on the disk yet is saved now, beside whatever else the
    /// window still ends; `lost` is called when that fails, before `left` returns.
    pub fn leave(&self, lost: impl FnOnce() + Send + 'static) {
        if std::mem::replace(&mut self.board().stop, true) {
            return;
        }
        self.0.changed.notify_all();
        let shelf = self.clone();
        let end = move || {
            let kept = match jsr_sys::Places::find() {
                Ok(places) => shelf.finish(&places, LAST),
                Err(_) => !shelf.board().unsaved(),
            };
            shelf.end(kept, lost);
        };
        if thread::Builder::new()
            .name("letter-shelf-end".into())
            .spawn(end)
            .is_err()
        {
            self.board().left = true;
        }
    }

    fn end(&self, kept: bool, lost: impl FnOnce()) {
        if !kept && !jsr_engine::plant("shelf-loss-unsaid") {
            lost();
        }
        self.board().left = true;
        self.0.changed.notify_all();
    }

    /// No action follows any more. Waits until `leave` has done its part.
    pub fn left(&self) {
        let limit = LAST + PAUSE;
        {
            let mut board = self.board();
            board.drained = true;
            if let Some(name) = board.typing.take()
                && !jsr_engine::plant("shelf-half-typed-lost")
            {
                // What it names can be gone by now; then there is nothing to keep.
                let _ = board.change(name);
            }
        }
        self.0.changed.notify_all();
        drop(
            self.0
                .changed
                .wait_timeout_while(self.board(), limit, |board| !board.left),
        );
    }

    /// Whether everything kept is on the disk, tried again until `limit` has passed.
    fn finish(&self, places: &jsr_sys::Places, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        let mut board = self.board();
        if board.closed {
            // The window has said that nothing is saved.
            return true;
        }
        if board.saving && jsr_engine::plant("shelf-closes-while-saving") {
            return true;
        }
        let mut tried = false;
        loop {
            if board.drained && !board.unsaved() {
                return true;
            }
            let rest = until.saturating_duration_since(Instant::now());
            if rest.is_zero() || board.closed {
                return !board.unsaved();
            }
            if board.unsaved() && !board.saving {
                if std::mem::replace(&mut tried, true) && board.failed {
                    drop(board);
                    thread::sleep(PAUSE.min(rest));
                    board = self.board();
                }
                board.saving = true;
                // On a thread of its own: it can wait for ever for what another program holds.
                let (shelf, places) = (self.clone(), places.clone());
                let save = move || shelf.save(&places);
                if thread::Builder::new().spawn(save).is_err() {
                    return false;
                }
            }
            let rest = until.saturating_duration_since(Instant::now());
            board = self
                .0
                .changed
                .wait_timeout_while(board, rest, |board| {
                    if board.unsaved() {
                        board.saving
                    } else {
                        !board.drained
                    }
                })
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn work(&self, programs: &Path, clip: &Clip, out: &Out) {
        if let Ok(places) = jsr_sys::Places::find() {
            self.load(&places);
        } else {
            let mut board = self.board();
            board.take(Found::Damaged);
            board.closed = true;
        }
        let (mut opened, mut search) = (round::Opened::default(), moved::Search::default());
        loop {
            let mut board = self.board();
            let job = loop {
                let heard = std::mem::take(&mut board.heard);
                if !heard.is_empty() {
                    drop(board);
                    // Not written down it is asked once more by the next window.
                    if let Ok(places) = jsr_sys::Places::find() {
                        let _ = spaces::heard(&places, &heard);
                    }
                    board = self.board();
                    continue;
                }
                if board.stop {
                    return;
                }
                if std::mem::take(&mut board.news) {
                    drop(board);
                    if let Ok(places) = jsr_sys::Places::find() {
                        self.news(&places);
                    }
                    board = self.board();
                    continue;
                }
                if let Some(cards) = board.copied.take() {
                    drop(board);
                    self.copy(programs, &cards, clip, out);
                    board = self.board();
                    continue;
                }
                if !board.follow.is_empty() {
                    let cards = std::mem::take(&mut board.follow);
                    drop(board);
                    self.take_up(programs, &cards, &mut opened, &mut search, out);
                    board = self.board();
                    continue;
                }
                if board.list {
                    board.list = false;
                    out(board.listing());
                }
                match board.job() {
                    Some(Job::Save) => {
                        board.saving = true;
                        break None;
                    }
                    Some(Job::Look(n, turn)) => break Some((n, turn)),
                    None if board.seeks(&mut search) => {
                        drop(board);
                        self.seek(programs, &mut opened, &mut search);
                        board = self.board();
                        continue;
                    }
                    // Nothing holds on to an old index once all were looked at.
                    None => opened.end(),
                }
                match board.dirty {
                    Some(due) => {
                        board = self
                            .0
                            .changed
                            .wait_timeout(board, due.saturating_duration_since(Instant::now()))
                            .unwrap_or_else(|e| e.into_inner())
                            .0;
                    }
                    None => {
                        let waited = self.0.changed.wait_timeout(board, NEWS);
                        let (after, quiet) = waited.unwrap_or_else(|e| e.into_inner());
                        board = after;
                        board.news = quiet.timed_out();
                    }
                }
            };
            let Some((n, turn)) = job else {
                drop(board);
                let before = self.board().trouble;
                if let Ok(places) = jsr_sys::Places::find() {
                    self.save(&places);
                } else {
                    self.board().dirty = None;
                    self.saved(false);
                }
                let trouble = self.board().trouble;
                if trouble != before {
                    out(json!({"kind":"spaceTrouble","trouble":trouble}));
                }
                continue;
            };
            let Some(file) = board.files.get(&n).filter(|file| file.turn == turn) else {
                continue;
            };
            let file = file.clone();
            // What a person waits for may be of a newer index than this round began with.
            let round = (file.asked.is_none() && !file.wanted).then_some(board.round);
            drop(board);
            let looked = look(programs, &file, &self.0.silent, &mut opened, round);
            let told = self.board().looked(n, turn, looked);
            if let Some(told) = told {
                out(told);
            }
        }
    }

    fn load(&self, places: &jsr_sys::Places) {
        let found = spaces::read(places);
        let choice = chosen(places);
        let mut board = self.board();
        board.guides = Guide::ALL
            .map(|own| crate::guide::folder(places, own))
            .into();
        match found {
            Ok(found) => {
                board.take(found);
                // Known before the first look, so that not even a line's word is told.
                if let Some(settings) = choice
                    && board.leave_out(&settings)
                    && !jsr_engine::plant("shelf-left-out-stays-saved")
                {
                    // Their names go from the disk too.
                    board.write_within(REST);
                }
            }
            // Not readable now is not damaged: nothing is set aside or written.
            Err(_) => {
                board.take(Found::Newer);
                board.trouble = Some("unreachable");
            }
        }
        drop(board);
        self.added(places);
    }

    /// What assistants added to the person's Spaces, as it stands beside them.
    fn added(&self, places: &jsr_sys::Places) {
        let mark = spaces::added(places);
        if self.board().added_mark == mark || jsr_engine::plant("shelf-added-unsaid") {
            return;
        }
        let mut news = spaces::news(places);
        let mut board = self.board();
        news.retain(|one| !board.heard.contains(&one.id));
        board.added_mark = mark;
        board.list |= board.loaded && board.added != news;
        (board.brought).extend(news.iter().flat_map(|one| one.cards.iter().copied()));
        board.added = news;
    }

    /// What another window saved comes in without waiting for a save here: two windows show the
    /// same, and what was last done to a card is known everywhere before its folder is left out.
    fn news(&self, places: &jsr_sys::Places) {
        if self.board().hides()
            && !jsr_engine::plant("shelf-chosen-again-waits-for-the-window")
            && let Some(settings) = chosen(places)
        {
            self.board().choose_again(&settings);
        }
        self.added(places);
        let mark = spaces::mark(places);
        let seen = {
            let mut board = self.board();
            let quiet = board.closed || !board.loaded || board.saving || board.seen.is_none();
            if quiet || mark.is_none() || board.mark == mark {
                return;
            }
            board.mark = mark;
            board.seen
        };
        let choice = chosen(places);
        let Ok(Found::Saved { change, spaces }) = spaces::read(places) else {
            return;
        };
        self.added(places);
        let mut board = self.board();
        if Some(change) == seen || board.seen != seen || board.saving {
            return;
        }
        if let Some(settings) = &choice {
            board.leave_out(settings);
        }
        board.adopt(change, spaces);
        if let Some(settings) = &choice {
            board.leave_out(settings);
        }
        if board.names_left() && !jsr_engine::plant("shelf-left-out-name-taken-in") {
            board.write_within(REST);
        }
    }

    fn save(&self, places: &jsr_sys::Places) {
        self.board().saving = true;
        let done = self.write(places);
        self.saved(done);
    }

    fn saved(&self, done: bool) {
        let mut board = self.board();
        board.saving = false;
        board.failed = !done;
        if !done && !board.closed && board.trouble != Some("too-much") {
            board.trouble = Some("not-saved");
        }
        drop(board);
        self.0.changed.notify_all();
    }

    fn write(&self, places: &jsr_sys::Places) -> bool {
        // Two windows can save in turn; each time what the other one kept is taken in first.
        for _ in 0..4 {
            let choice = chosen(places);
            let (seen, spaces) = {
                let mut board = self.board();
                board.dirty = None;
                // Without what the folders chosen by now leave out, whether it was looked at
                // since or not. A choice that can't be read leaves nothing out.
                if let Some(settings) = &choice
                    && !jsr_engine::plant("shelf-saves-before-looking")
                {
                    board.list |= board.leave_out(settings);
                }
                if board.closed {
                    return false;
                }
                (board.seen, board.spaces())
            };
            let saved = spaces::save(places, seen, &spaces);
            let theirs = match &saved {
                Err(Refused::Elsewhere) => spaces::read(places),
                _ => Ok(Found::Damaged),
            };
            // Which of the cards that came an assistant put there stands beside them.
            self.added(places);
            let mut board = self.board();
            match (saved, theirs) {
                (Ok(saved), _) => {
                    board.seen = Some(saved.change);
                    board.based(spaces);
                    board.trouble = saved.aside.map(|_| "set-aside");
                    return true;
                }
                (Err(Refused::Newer), _) => {
                    board.closed = true;
                    board.trouble = Some("newer");
                    return false;
                }
                (Err(Refused::Elsewhere), Ok(Found::Saved { change, spaces }))
                    if !jsr_engine::plant("shelf-gives-up-to-the-other-window") =>
                {
                    board.adopt(change, spaces);
                    if let Some(settings) = &choice {
                        board.leave_out(settings);
                    }
                }
                (Err(Refused::TooMuch), _) => {
                    board.trouble = Some("too-much");
                    return false;
                }
                // The next change tries again.
                _ => break,
            }
        }
        false
    }
}

/// What the shelf does next beside the window.
#[derive(Debug, PartialEq)]
enum Job {
    Save,
    Look(u64, u64),
}

impl Board {
    /// A change is written within this time; one that waits already is never put off.
    fn write_within(&mut self, time: Duration) {
        let due = Instant::now() + time;
        self.dirty = Some(self.dirty.map_or(due, |earlier| earlier.min(due)));
    }

    /// Saving goes first: looking at a file can take as long as a drive likes.
    fn job(&mut self) -> Option<Job> {
        let due = self.dirty.is_some_and(|due| due <= Instant::now());
        if due && (self.looks.is_empty() || !jsr_engine::plant("shelf-looks-before-it-saves")) {
            return Some(Job::Save);
        }
        let next = match jsr_engine::plant("shelf-opened-file-waits") {
            true => 0,
            false => (0..self.looks.len()).min_by_key(|at| self.rank(*at))?,
        };
        let (n, turn) = self.looks.remove(next)?;
        Some(Job::Look(n, turn))
    }

    /// What a person waits for is looked at first, then what lies before them, then the rest;
    /// all kept files are looked at again whenever the index is a new one.
    fn rank(&self, at: usize) -> u8 {
        let file = self.looks.get(at).and_then(|(n, _)| self.files.get(n));
        match file {
            Some(file) if file.asked.is_some() || file.wanted => 0,
            Some(file) if file.space.is_none_or(|space| space == self.current) => 1,
            _ => 2,
        }
    }

    fn unsaved(&self) -> bool {
        self.loaded
            && (self.dirty.is_some()
                || self.saving
                || self.failed && !jsr_engine::plant("shelf-failed-save-forgotten"))
    }

    fn take(&mut self, found: Found) {
        let (seen, saved) = match found {
            Found::Saved { change, spaces } => (Some(change), spaces),
            Found::Damaged => {
                self.trouble = Some("damaged");
                (None, Spaces::default())
            }
            Found::Newer => {
                self.trouble = Some("newer");
                self.closed = true;
                (None, Spaces::default())
            }
        };
        self.seen = seen;
        self.based(saved.clone());
        self.current = saved.current;
        self.stand(saved);
        self.loaded = true;
    }

    /// Whether something was not left out before. Chosen again, it is looked at again.
    fn leave_out(&mut self, settings: &jsr_api::Settings) -> bool {
        if jsr_engine::plant("shelf-tells-before-looking") {
            return false;
        }
        let mut more = false;
        for file in self.files.values_mut() {
            let own = self.guides.contains(&file.kept.folder)
                && !jsr_engine::plant("shelf-guide-left-out");
            if file.state != State::LeftOut && !own && admitted(&file.kept, settings).is_none() {
                file.forget(State::LeftOut);
                more |= file.space.is_some();
            }
        }
        more
    }

    fn hides(&self) -> bool {
        let hidden = |file: &File| file.space.is_some() && file.state == State::LeftOut;
        self.files.values().any(hidden)
    }

    /// Chosen again, a card is looked at again, also in a window nobody goes back to for long:
    /// what the other one then does to it is known for what it is.
    fn choose_again(&mut self, settings: &jsr_api::Settings) {
        let back = |file: &File| {
            file.space.is_some()
                && file.state == State::LeftOut
                && admitted(&file.kept, settings).is_some()
        };
        let all = self.files.iter().filter(|(_, file)| back(file));
        let all: Vec<u64> = all.map(|(n, _)| *n).collect();
        for n in all {
            self.look(n);
        }
    }

    /// Whether the disk still names something that is left out.
    fn names_left(&self) -> bool {
        let saved = self.base.spaces.iter().flat_map(|space| &space.files);
        let saved: HashSet<u64> = saved.map(|file| file.id).collect();
        let left = |file: &File| file.state == State::LeftOut && saved.contains(&file.kept.id);
        self.files.values().any(left)
    }

    /// A card without a number gets its own.
    fn add(&mut self, mut kept: Kept, space: Option<u32>) -> u64 {
        if kept.id == 0 {
            kept.id = self.fresh();
        }
        self.next += 1;
        self.files.insert(
            self.next,
            File {
                kept,
                space,
                state: State::Checking,
                item: None,
                now: None,
                last: None,
                stood: None,
                found: None,
                wish: None,
                asked: None,
                wanted: false,
                forgotten: false,
                turn: 0,
            },
        );
        self.next
    }

    /// Another window saved in between: what it kept comes in, what was changed here stays.
    fn adopt(&mut self, change: u64, theirs: Spaces) {
        let saved = self.redrawn(&theirs);
        // What is left out here since the last save is still in what both began with: another
        // window's change to it counts like any other.
        let known: HashSet<u64> = self
            .base
            .spaces
            .iter()
            .flat_map(|space| space.files.iter().map(|file| file.id))
            .collect();
        let stale = jsr_engine::plant("shelf-hidden-as-taken-out");
        let mine = self
            .shape(|file| file.state != State::LeftOut || !stale && known.contains(&file.kept.id));
        let added = |card| {
            self.brought.contains(&card)
                && !jsr_engine::plant("shelf-added-is-one-with-the-persons")
        };
        let merged = spaces::meet(&self.base, &mine, &saved, added, || self.fresh());
        self.seen = Some(change);
        self.based(theirs);
        for (from, to) in &merged.renumbered {
            self.renumber(*from, *to);
        }
        self.past.renumber(&merged.renumbered, &merged.twins);
        self.current = merged.spaces.current;
        // What is left out is in no saved Space, and still stands here for an undone choice.
        let mut now = merged.spaces;
        self.hidden_into(&mut now);
        self.stand(now);
        self.list = true;
    }

    fn renumber(&mut self, from: u32, to: u32) {
        let files = self
            .files
            .values_mut()
            .filter_map(|file| file.space.as_mut());
        let groups = self.groups.iter_mut().map(|(space, _)| space);
        let links = self.links.iter_mut().map(|(space, _)| space);
        if let Some(made) = self.made.remove(&from) {
            self.made.insert(to, made);
        }
        if let Some(drawn) = self.ground.remove(&from) {
            self.ground.insert(to, drawn);
        }
        for space in files
            .chain(groups)
            .chain(links)
            .filter(|space| **space == from)
        {
            *space = to;
        }
    }

    /// The Spaces become these. A card that is here already keeps its handle, its state and
    /// what stands open of it; one that is in none of them any more is a passing file.
    fn stand(&mut self, now: Spaces) {
        let mut here: BTreeMap<u64, u64> = BTreeMap::new();
        for (n, file) in &self.files {
            here.insert(file.kept.id, *n);
        }
        let mut stays = HashSet::new();
        let coming: HashSet<u64> = now
            .spaces
            .iter()
            .flat_map(|space| space.files.iter().map(|file| file.id))
            .collect();
        self.spaces.clear();
        self.made.clear();
        self.groups.clear();
        self.links.clear();
        self.grounds(&now.spaces);
        for space in now.spaces {
            let id = space.id;
            self.spaces.push((id, space.name));
            if let Some(made) = space.made {
                self.made.insert(id, made);
            }
            self.groups
                .extend(space.groups.into_iter().map(|group| (id, group)));
            self.links
                .extend(space.links.into_iter().map(|link| (id, link)));
            for kept in space.files {
                // The same file, kept here and in the other window: the card has their number.
                let twin = || {
                    self.files.iter().find(|(n, file)| {
                        file.space == Some(id)
                            && !stays.contains(*n)
                            // One that is still to come is no twin.
                            && (!coming.contains(&file.kept.id)
                                || jsr_engine::plant("shelf-twin-takes-a-card"))
                            && file.kept.same(&kept)
                    })
                };
                let known = here.get(&kept.id).copied();
                let n = match known.or_else(|| twin().map(|(n, _)| *n)) {
                    Some(n) => {
                        let mut moved = false;
                        if let Some(file) = self.files.get_mut(&n) {
                            // Its file is another one now: nothing of the old one is handed out.
                            moved = !mend::one_place(&file.kept, &kept)
                                && !jsr_engine::plant("shelf-old-file-under-a-mended-card");
                            if moved {
                                file.forget(State::Checking);
                            }
                            file.kept = kept;
                            file.space = Some(id);
                        }
                        if moved {
                            self.look(n);
                        }
                        n
                    }
                    None => {
                        let n = self.add(kept, Some(id));
                        self.look(n);
                        n
                    }
                };
                stays.insert(n);
            }
        }
        for (n, file) in &mut self.files {
            if !stays.contains(n) {
                file.pass();
            }
        }
        if !self.spaces.iter().any(|(id, _)| *id == self.current) {
            self.current = self.spaces.first().map_or(1, |(id, _)| *id);
        }
    }

    fn look(&mut self, n: u64) {
        self.next += 1;
        let turn = self.next;
        if let Some(file) = self.files.get_mut(&n) {
            file.turn = turn;
            self.looks.push_back((n, turn));
        }
    }

    fn show(&mut self, id: u32, item: Item) {
        let passing: Vec<_> = self
            .files
            .iter()
            .filter(|(_, file)| file.space.is_none())
            .map(|(n, _)| *n)
            .collect();
        if passing.len() >= PASSING
            && let Some(oldest) = passing.first()
        {
            self.files.remove(oldest);
        }
        let n = self.add(
            Kept {
                id: 0,
                passage: None,
                said: None,
                mail: None,
                drawn: Vec::new(),
                face: None,
                folder: Bytes(item.root.clone()),
                path: Bytes(item.path.clone()),
                fingerprint: item.fingerprint.clone(),
                size: item.listed.as_ref().map_or(0, |(size, _)| *size),
                mtime: 0,
                view: None,
                spot: Spot {
                    x: 0,
                    y: 0,
                    w: 1,
                    h: 1,
                    own: false,
                },
            },
            None,
        );
        if let Some(file) = self.files.get_mut(&n) {
            file.asked = Some(id);
            file.item = Some(item);
        }
        self.look(n);
    }

    fn looked(&mut self, n: u64, turn: u64, looked: Looked) -> Option<Value> {
        let file = self.files.get_mut(&n).filter(|file| file.turn == turn)?;
        // What the list knew of a file is less than the index does: take the rest from it.
        if file.kept.mtime == 0
            && let Some(now) = &looked.now
            && (file.kept.fingerprint.is_none() || file.kept.fingerprint == now.fingerprint)
        {
            file.kept.size = now.size;
            file.kept.mtime = now.mtime;
            file.kept.fingerprint.clone_from(&now.fingerprint);
        }
        // A mail that was found is known from now on as it was found: what it says, how this
        // reader words it, and of which contents of its mailbox. Saved with the next change.
        let first = file.wish.is_some() || !jsr_engine::plant("shelf-mail-known-as-of-old");
        if let Some(now) = &looked.now
            && let Some(stand) = &now.mail
            && first
        {
            file.wish = None;
            file.kept.mail = Some(stand.mail.clone());
            (file.kept.size, file.kept.mtime) = (now.size, now.mtime);
            file.kept.fingerprint.clone_from(&now.fingerprint);
        }
        // The folder was chosen anew, wider or at its new place: the file is known there now.
        let moved = looked
            .item
            .as_ref()
            .is_some_and(|item| file.kept.folder.0 != item.root || file.kept.path.0 != item.path);
        if let Some(item) = looked.item.as_ref().filter(|_| moved) {
            file.kept.folder = Bytes(item.root.clone());
            file.kept.path = Bytes(item.path.clone());
        }
        // Left out, its name goes from the disk; chosen again while this window is open, it
        // comes back.
        let left = (file.state == State::LeftOut) != (looked.state == State::LeftOut);
        let kept = file.space.is_some();
        let new = file.state != State::Gone && !self.guides.contains(&file.kept.folder);
        file.state = looked.state;
        file.item = looked.item;
        let forgotten = file.forgotten && file.state == State::Gone;
        file.forgotten = forgotten && !jsr_engine::plant("shelf-forgotten-until-the-next-look");
        let last = file.now.take().map(|now| now.about).or(file.last.take());
        let last = last.filter(|_| !forgotten);
        file.now = looked.now;
        file.stood = match (&file.now, file.state, &looked.old) {
            (Some(now), ..) => Some(moved::Stood::of(now)),
            (None, State::Waiting, Some(_)) => Some(moved::Stood::unread()),
            (None, State::Gone, Some((_, stood))) if file.stood.is_none() => Some(stood.clone()),
            _ => file.stood.take(),
        };
        if file.state != State::Gone {
            file.found = None;
        }
        self.seek |= kept && file.state == State::Gone;
        self.missed |= new && kept && file.state == State::Gone;
        let may = file.state != State::LeftOut || jsr_engine::plant("shelf-left-out-words-kept");
        let lost = file.now.is_none() && !jsr_engine::plant("shelf-last-words-lost");
        file.last = looked
            .old
            .map(|(about, _)| about)
            .or(last)
            .filter(|_| may && lost);
        file.wanted = false;
        let asked = file.asked.take();
        let mut told = json!({"kind":"space","file":told(n, file)});
        if let Some(id) = asked {
            told["id"] = json!(id);
        }
        told["drew"] = json!(self.drew);
        if (moved || left) && kept {
            self.write_within(REST);
        }
        self.saw(n);
        // Its lines and its place in a group go and come with it.
        self.list |= left && kept;
        Some(told)
    }

    /// A drive that isn't connected is no deleted file: its words stay, as in the index.
    /// A file may have gone since it was last looked at, so each is looked at again.
    fn forgot(&mut self) {
        let all: Vec<_> = self.files.keys().copied().collect();
        for n in all {
            if !jsr_engine::plant("shelf-gone-unseen-keeps-its-words")
                && let Some(file) = self.files.get_mut(&n)
            {
                file.forgotten = true;
            }
            self.look(n);
        }
        let gone = |file: &&mut File| {
            file.state == State::Gone || jsr_engine::plant("shelf-forgets-what-is-away")
        };
        for file in self.files.values_mut().filter(gone) {
            let had = file
                .last
                .take_if(|_| !jsr_engine::plant("shelf-forgotten-words-stay"));
            self.list |= had.is_some() && file.space.is_some();
        }
    }

    fn listing(&self) -> Value {
        let files: Vec<_> = self
            .files
            .iter()
            .filter(|(_, file)| file.space.is_some())
            .map(|(n, file)| told(*n, file))
            .collect();
        let mut told = json!({"kind":"spaces","current":self.current,"trouble":self.trouble,"files":files,
            "spaces":self.spaces.iter().map(|(id,name)|{
                let made = self.made.get(id);
                json!({"id":id,"name":name,"by":made.map(|made| &made.by),"new":self.unlaid.contains(id)||made.is_some_and(|made| made.new)})
            }).collect::<Vec<_>>()});
        if self.guide() == Some(Guide::German) {
            told["guide"] = json!("de");
        }
        self.tell_ties(&mut told);
        self.tell_drawn(&mut told);
        self.tell_added(&mut told);
        told
    }

    /// By the cards that lie there: a step back can bring those of the other language again.
    fn guide(&self) -> Option<Guide> {
        let mut own = (self.files.values()).filter(|file| file.space == Some(crate::guide::SPACE));
        own.next()
            .map(|file| crate::guide::language(&file.kept.folder))
    }

    /// Of what an assistant added only what still lies in that Space.
    fn tell_added(&self, told: &mut Value) {
        let cards = |news: &spaces::News| -> Vec<String> {
            let there = self.files.iter().filter(|(_, file)| {
                file.space == Some(news.space) && news.cards.contains(&file.kept.id)
                    || jsr_engine::plant("shelf-added-is-every-card")
            });
            there.map(|(n, _)| handle(*n)).collect()
        };
        let all = self.added.iter().map(|news| (news, cards(news)));
        let all: Vec<_> = all
            .filter(|(_, cards)| !cards.is_empty())
            .map(
                |(news, cards)| json!({"id":news.id,"by":news.by,"space":news.space,"cards":cards}),
            )
            .collect();
        if !all.is_empty() {
            told["added"] = json!(all);
        }
    }

    /// One change by the person, with everything that follows from it, and a step to go back.
    fn change(&mut self, action: Action) -> std::result::Result<(), &'static str> {
        if !self.loaded {
            return Err("The Space is still opening. Try again shortly.");
        }
        match action {
            Action::Undo => return self.back(true),
            Action::Redo => return self.back(false),
            Action::View { .. }
            | Action::Face { .. }
            | Action::Seen { .. }
            | Action::Choose { .. }
            | Action::Met { .. } => {
                return self.one(action);
            }
            Action::Guide { first: true, .. } if !jsr_engine::plant("guide-first-start-undone") => {
                return self.one(action);
            }
            _ => {}
        }
        let drawing = matches!(action, Action::Draw { .. });
        let more = matches!(action, Action::Draw { more: true, .. });
        // Several at once can fail after some of them are done.
        let old = matches!(action, Action::Many { .. }).then(|| {
            let ties = (self.groups.clone(), self.links.clone());
            let ground = self.ground.clone();
            (
                self.files.clone(),
                self.spaces.clone(),
                ties,
                ground,
                self.current,
            )
        });
        let before = self.whole();
        let done = self.one(action);
        if done.is_ok() {
            self.follow();
        }
        if done.is_ok() {
            self.theirs(&before);
        }
        let after = self.whole();
        if done.is_err() && before != after {
            if jsr_engine::plant("shelf-half-done") {
            } else if let Some((files, spaces, ties, ground, current)) = old {
                (self.files, self.spaces, self.current) = (files, spaces, current);
                (self.groups, self.links) = ties;
                self.ground = ground;
            } else {
                self.stand(before);
            }
            self.mended.clear();
            self.list = true;
        } else if before != after && more {
            self.past.more(before, after);
        } else if before != after && drawing {
            self.past.drew(before, after);
        } else if before != after {
            self.past.did(before, after);
        }
        done
    }

    /// What the person changed is theirs from now on, also if an assistant had put it together.
    fn theirs(&mut self, before: &Spaces) {
        if self.made.is_empty() || jsr_engine::plant("shelf-changed-stays-the-assistants") {
            return;
        }
        let now = self.whole();
        for space in &now.spaces {
            let was = before.spaces.iter().find(|one| one.id == space.id);
            if was.is_some_and(|was| was != space)
                && let Some(made) = self.made.get_mut(&space.id)
            {
                made.theirs = true;
                made.new = false;
            }
        }
    }

    fn one(&mut self, action: Action) -> std::result::Result<(), &'static str> {
        // Reading on goes on all the time; everything else a person did on purpose.
        let reading = matches!(
            action,
            Action::View { .. } | Action::Face { .. } | Action::Seen { .. }
        );
        match action {
            Action::Keep {
                handle,
                space,
                spot,
            } => {
                self.known(space)?;
                if !spot.valid() {
                    return Err("That place is outside the Space.");
                }
                let n = number(&handle).ok_or(GONE)?;
                self.room(space, n)?;
                self.belongs(space, n)?;
                let file = self.files.get_mut(&n).ok_or(GONE)?;
                // Never looked at, nothing is known that could find it again.
                if file.space.is_none() && !file.state.open() {
                    return Err(CLOSED);
                }
                if self.mend_by_content(space, n) {
                    self.write_within(SOON);
                    return Ok(());
                }
                let file = self.files.get_mut(&n).ok_or(GONE)?;
                let before = (file.space.replace(space), file.kept.spot, file.kept.view);
                file.kept.spot = spot;
                file.kept.view = file.kept.view.or_else(|| moment(file.item.as_ref()?));
                if before.0 != Some(space) && !spaces::fits(&self.whole()) {
                    if let Some(file) = self.files.get_mut(&n) {
                        (file.space, file.kept.spot, file.kept.view) = before;
                    }
                    return Err(ties::NO_ROOM);
                }
            }
            Action::Day { handle, day } => {
                let file = self.file(&handle)?;
                // What an assistant said of it, or the card already shows, is not said over.
                let shown = file
                    .kept
                    .said
                    .as_ref()
                    .is_some_and(|said| said.day.is_some());
                if shown && !jsr_engine::plant("shelf-day-said-over") || !spaces::is_day(&day) {
                    return Ok(());
                }
                file.kept.said.get_or_insert_default().day = Some(day);
                if file.space.is_none() {
                    return Ok(());
                }
            }
            Action::TakeOut { handle } => self.file(&handle)?.pass(),
            Action::Drop { handle } => {
                let n = number(&handle).ok_or(GONE)?;
                if self.files.get(&n).is_some_and(|file| file.space.is_none()) {
                    self.files.remove(&n);
                }
                return Ok(());
            }
            Action::View { handle, view } => {
                if !view.valid() {
                    return Err("That is no place in a file.");
                }
                let file = self.file(&handle)?;
                if file.kept.view.replace(view) == Some(view) || file.space.is_none() {
                    return Ok(());
                }
            }
            Action::Face { handle, read, face } => {
                let file = self.file(&handle)?;
                let now = file.now.as_ref().filter(|now| now.read == read);
                // Drawn from other contents than these, or from some that nobody could tell again.
                let print = now.and_then(|now| now.fingerprint.clone());
                let Some(print) = print.filter(|_| face.valid()) else {
                    return Ok(());
                };
                let face = Some(Face { print, ..face });
                if std::mem::replace(&mut file.kept.face, face.clone()) == face
                    || file.space.is_none()
                {
                    return Ok(());
                }
            }
            Action::Spot { handle, spot } => {
                if !spot.valid() {
                    return Err("That place is outside the Space.");
                }
                let file = self.file(&handle)?;
                if std::mem::replace(&mut file.kept.spot, spot) == spot || file.space.is_none() {
                    return Ok(());
                }
            }
            Action::Seen { handle } => {
                let file = self.file(&handle)?;
                let Some(now) = file.now.as_ref().filter(|_| file.state == State::Changed) else {
                    return Ok(());
                };
                file.kept.fingerprint.clone_from(&now.fingerprint);
                file.kept.size = now.size;
                file.kept.mtime = now.mtime;
                if file.space.is_none() {
                    return Ok(());
                }
            }
            Action::Add { name } => {
                let name = named(&name)?;
                if self.spaces.len() >= spaces::SPACES {
                    return Err("There are 32 Spaces already. Remove one first.");
                }
                let id = self.fresh_space();
                self.spaces.push((id, name));
                self.current = id;
                self.list = true;
            }
            Action::Rename { space, name } => {
                self.known(space)?;
                let name = named(&name)?;
                for entry in self.spaces.iter_mut().filter(|(id, _)| *id == space) {
                    entry.1.clone_from(&name);
                }
                self.list = true;
            }
            Action::Remove { space } => {
                self.known(space)?;
                if self.spaces.len() == 1 {
                    return Err("The last Space stays.");
                }
                self.spaces.retain(|(id, _)| *id != space);
                self.files.retain(|_, file| file.space != Some(space));
                self.ground.remove(&space);
                if self.current == space {
                    self.current = self.spaces.first().map_or(1, |(id, _)| *id);
                }
                self.list = true;
            }
            Action::Choose { space } => {
                self.known(space)?;
                self.current = space;
            }
            Action::Met { space, spots } => {
                self.known(space)?;
                let new = self.unlaid.contains(&space)
                    && !jsr_engine::plant("collect-stays-in-rows")
                    || self.made.get(&space).is_some_and(|made| made.new);
                // Laid out once. A place given twice would undo what the person did meanwhile.
                if !new {
                    return Ok(());
                }
                if spots.iter().any(|(_, spot)| !spot.valid()) {
                    return Err("That place is outside the Space.");
                }
                for (handle, spot) in spots {
                    let file = number(&handle).and_then(|n| self.files.get_mut(&n));
                    if let Some(file) = file.filter(|file| file.space == Some(space)) {
                        file.kept.spot = spot;
                    }
                }
                if self.unlaid.remove(&space) {
                    let places = self
                        .files
                        .values()
                        .filter(|f| f.space == Some(space))
                        .map(|f| (f.kept.id, f.kept.spot))
                        .collect();
                    if !jsr_engine::plant("collect-undo-layout") {
                        self.past.laid(space, &places);
                    }
                }
                if let Some(made) = self.made.get_mut(&space) {
                    made.new = false;
                }
                self.list = true;
            }
            Action::Collect { space, another } => self.collect(*space, another)?,
            Action::Guide { folder, anew, .. } => self.lay(&folder, anew)?,
            Action::Many { actions } => {
                let mended = self.mended.len();
                for action in actions {
                    match action {
                        Action::Many { .. } | Action::Undo | Action::Redo | Action::Drop { .. } => {
                            return Err(NOT_TOGETHER);
                        }
                        Action::Fit { actions } => {
                            let again = self.mended.len() > mended;
                            for one in actions {
                                if !matches!(one, Action::Join { .. } | Action::Spot { .. }) {
                                    return Err(NOT_TOGETHER);
                                }
                                if !again || jsr_engine::plant("shelf-makes-room-for-no-card") {
                                    self.one(one)?;
                                }
                            }
                        }
                        one => self.one(one)?,
                    }
                }
            }
            Action::Fit { .. } => return Err(NOT_TOGETHER),
            Action::List
            | Action::Show { .. }
            | Action::Check { .. }
            | Action::Copy { .. }
            | Action::Follow { .. }
            | Action::Topics { .. }
            | Action::Typing { .. } => {
                return Ok(());
            }
            Action::Undo | Action::Redo => return Ok(()),
            Action::Draw { .. } => self.draw(action)?,
            tie => self.tie(tie)?,
        }
        let slow = reading || jsr_engine::plant("shelf-keeps-later");
        self.write_within(if slow { REST } else { SOON });
        Ok(())
    }

    fn known(&self, space: u32) -> std::result::Result<(), &'static str> {
        self.spaces
            .iter()
            .any(|(id, _)| *id == space)
            .then_some(())
            .ok_or("This Space is no longer there.")
    }

    fn file(&mut self, handle: &str) -> std::result::Result<&mut File, &'static str> {
        number(handle)
            .and_then(|n| self.files.get_mut(&n))
            .ok_or(GONE)
    }

    /// What goes to the disk, and what of it the page may know.
    fn spaces(&self) -> Spaces {
        // Somebody who leaves a folder out leaves nothing of it here.
        self.shape(|file| file.state != State::LeftOut || jsr_engine::plant("shelf-saves-left-out"))
    }
}

/// The folders chosen now; None when no choice was read.
fn chosen(places: &jsr_sys::Places) -> Option<jsr_api::Settings> {
    let settings = jsr_api::Settings::read(places).ok()?;
    (settings.change.is_some() && settings.has_own("folders")).then_some(settings)
}

fn named(name: &str) -> std::result::Result<String, &'static str> {
    let name = name.trim();
    if name.is_empty() || !spaces::title(name) {
        return Err("Give a name of up to 80 characters.");
    }
    Ok(name.to_owned())
}

/// What the card showed, while the file is the one it was seen in.
fn face(file: &File) -> Option<Face> {
    let now = file.now.as_ref()?.fingerprint.as_ref()?;
    let of_now = |face: &&Face| face.print == *now || jsr_engine::plant("shelf-place-of-old-words");
    let face = file.kept.face.as_ref().filter(of_now)?;
    Some(Face {
        print: String::new(),
        ..face.clone()
    })
}

/// Where a video that the window plays was found, as its place: so its card still begins there after
/// JustSearch was closed.
fn moment(item: &Item) -> Option<View> {
    let frame = item.frame.filter(|_| {
        !jsr_engine::plant("shelf-found-moment-forgotten")
            && item.path().is_ok_and(|path| crate::play::offered(&path))
    })?;
    Some(View {
        v: 1,
        form: spaces::Form::Pages,
        page: Some(1),
        line: None,
        column: None,
        top: jsr_scans::film::share(frame),
        zoom: 0.,
    })
}

/// What the page is told of one file. A left-out file has no name there.
fn told(n: u64, file: &File) -> Value {
    let mut told = json!({"handle":format!("{PREFIX}{n}"),"state":file.state.label(),
        "space":file.space,"excerpt":file.kept.passage.is_some(),"spot":file.space.map(|_| file.kept.spot),"view":file.kept.view,"said":file.kept.said,"elsewhere":moved::told(file)});
    if file.space.is_some() {
        told["spot"]["own"] = json!(file.kept.spot.own);
        // Also of a file that was left out: its drawings go from the disk with it.
        told["marked"] = json!(!file.kept.drawn.is_empty());
    }
    let shown = file.item.as_ref().filter(|_| file.state != State::Checking);
    if let Some(item) = shown
        && let Ok(place) = item.describe()
    {
        for field in ["identity", "name", "parent", "full"] {
            told[field] = place[field].clone();
        }
        told["canOpen"] =
            json!(file.state.open() && item.path().is_ok_and(|path| crate::original::opens(&path)));
        told["plays"] =
            json!(file.state.open() && item.path().is_ok_and(|path| crate::play::offered(&path)));
        told["type"] = json!(file.now.as_ref().map(|now| &now.kind));
        told["read"] = json!(file.now.as_ref().map(|now| &now.read));
        told["face"] = json!(face(file));
        told["passage"] = json!(file.kept.passage);
        told["strokes"] = json!(file.kept.drawn);
        if file.kept.passage.is_none() {
            told["about"] = json!(
                file.now
                    .as_ref()
                    .map(|now| &now.about)
                    .or(file.last.as_ref())
            );
            told["scanned"] = json!(file.now.as_ref().is_some_and(|now| now.scanned));
        }
        if let Some(wish) = &file.wish
            && !jsr_engine::plant("shelf-lost-mail-is-its-mailbox")
        {
            mail::tell_wish(&mut told, wish);
        } else if let Some(mail) = &file.kept.mail {
            let stand = file.now.as_ref().and_then(|now| now.mail.as_ref());
            mail::tell(&mut told, mail, stand);
        }
    }
    told
}

/// One look at a file: may it be shown, is it there, does the index hold these contents, and
/// are they the ones that were kept. It asks for size and time only, never for its bytes.
fn look(
    programs: &Path,
    file: &File,
    silent: &Arc<Mutex<HashSet<Vec<u8>>>>,
    opened: &mut round::Opened<SearchIndex>,
    round: Option<u64>,
) -> Looked {
    let Some((mine, settings)) = opened.places(round, None, || Mine::new(programs).ok()) else {
        return State::Waiting.into();
    };
    let own = |own: &Guide| crate::guide::folder(mine.places(), *own) == file.kept.folder;
    let guide = Guide::ALL.into_iter().find(own);
    let (mine, settings) = match guide {
        None => (mine, settings),
        Some(_) => {
            let ask = || {
                let mine = mine.guide(guide?);
                refuse_newer(mine.places()).ok().map(|()| mine)
            };
            let Some(own) = opened.places(round, guide, ask) else {
                return State::Waiting.into();
            };
            own
        }
    };
    // No choice was read: that leaves nothing out.
    if settings.change.is_none() || !settings.has_own("folders") {
        return State::Waiting.into();
    }
    let Some((place, path)) = admitted(&file.kept, &settings) else {
        return State::LeftOut.into();
    };
    let probe = (place.clone(), path);
    let disk = patiently(silent, &place.root, PATIENCE, move || {
        on_disk(&probe.0, &probe.1)
    });
    // Of what is gone only its last words are asked for, once.
    let words = file.now.is_none() && file.last.is_none() && file.wish.is_none();
    let index = (disk.is_ok() || words)
        .then(|| {
            opened.get(round, (guide, settings.change), || {
                mine.open_recorded().ok().map(SearchIndex::for_one_round)
            })
        })
        .flatten();
    let held = index.and_then(|index| {
        let held = file
            .still(index, &place)
            .or_else(|| held(index, &place, file));
        Some((held?, index.at()))
    });
    let mut looked = judge(&file.kept, place, disk, held, file.item.as_ref());
    // Its files change only with the program: nobody has to be told.
    if guide.is_some() && looked.state == State::Changed {
        looked.state = State::Same;
    }
    let found = looked.now.as_ref().is_some_and(|now| now.mail.is_some());
    if file.wish.is_some() && looked.state.open() && !found {
        // Never the whole mailbox, or another mail, in place of the one that was asked for.
        return Looked {
            state: State::Gone,
            now: None,
            ..looked
        };
    }
    looked
}

impl File {
    /// It is no card any more. What was drawn on it went with the card; a step back brings both.
    fn pass(&mut self) {
        (self.space, self.found) = (None, None);
        if !jsr_engine::plant("shelf-drawing-on-no-card") {
            self.kept.drawn.clear();
        }
    }

    /// Nothing of its file is known any more, and nothing is handed out.
    fn forget(&mut self, state: State) {
        self.state = state;
        (self.item, self.now, self.last) = (None, None, None);
        self.found = None;
        if !jsr_engine::plant("shelf-found-old-contents-kept") {
            self.stood = None;
        }
    }

    /// What the last look found, while the index is the same: a mailbox is long to read.
    fn still(&self, index: &SearchIndex, place: &Item) -> Option<(Now, Option<String>)> {
        let item = self.item.as_ref().filter(|item| {
            self.wish.is_none()
                && item.at == index.at()
                && (&item.root, &item.path) == (&place.root, &place.path)
        })?;
        Some((self.now.clone()?, item.version.clone()))
    }
}

/// Ask a drive that may never answer. While one question to it is open, no other is asked.
fn patiently(
    silent: &Arc<Mutex<HashSet<Vec<u8>>>>,
    root: &[u8],
    wait: Duration,
    ask: impl FnOnce() -> std::result::Result<(u64, i128), State> + Send + 'static,
) -> std::result::Result<(u64, i128), State> {
    let known = || silent.lock().unwrap_or_else(|e| e.into_inner());
    if !known().insert(root.to_vec()) && !jsr_engine::plant("shelf-asks-a-dead-drive-again") {
        return Err(State::Away);
    }
    let (send, answer) = mpsc::sync_channel(1);
    let (asked, open) = (silent.clone(), root.to_vec());
    let started = thread::Builder::new()
        .name("letter-shelf-disk".into())
        .spawn(move || {
            let found = ask();
            asked
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&open);
            let _ = send.send(found);
        });
    if started.is_err() {
        known().remove(root);
        return Err(State::Away);
    }
    answer.recv_timeout(wait).unwrap_or(Err(State::Away))
}

/// Where the folders chosen now hold this file; None only when they leave it out. A wider
/// choice, and a folder that was moved and chosen at its new place, still hold it. Nothing on
/// the disk is looked at, so a folder that is merely missing leaves nothing out.
fn admitted(kept: &Kept, settings: &jsr_api::Settings) -> Option<(Item, PathBuf)> {
    let mut place = Item {
        root: kept.folder.0.clone(),
        path: kept.path.0.clone(),
        scope: scope(settings),
        ..Item::default()
    };
    let full = place.path().ok()?;
    if jsr_engine::plant("shelf-shows-left-out") {
        return Some((place, full));
    }
    let working = answer_set(settings);
    let below = |folder: &Path| {
        jsr_sys::path_within(&full, folder).then(|| {
            full.components()
                .skip(folder.components().count())
                .map(|part| part.as_os_str().as_encoded_bytes())
                .collect::<Vec<_>>()
                .join(&b'/')
        })
    };
    let (chosen, path) = working
        .iter()
        .find_map(|chosen| {
            if jsr_sys::choice_bytes(chosen.path) == place.root {
                return Some((chosen, place.path.clone()));
            }
            Some((chosen, below(chosen.path)?))
        })
        .or_else(|| {
            working.iter().find_map(|chosen| {
                if jsr_engine::plant("shelf-forgets-a-moved-folder") {
                    return None;
                }
                let was = chosen.earlier_places().iter().find_map(|was| below(was))?;
                Some((chosen, was))
            })
        })?;
    if path.is_empty()
        || chosen.leaves_out_at_answer(b"", &path, || {
            jsr_settings::is_keynote(&full) != Some(false)
        })
    {
        return None;
    }
    place.root = jsr_sys::choice_bytes(chosen.path).to_vec();
    place.path = path;
    let full = place.path().ok()?;
    Some((place, full))
}

type Held<'a> = ((Now, Option<String>), &'a str);

fn judge(
    kept: &Kept,
    place: Item,
    disk: std::result::Result<(u64, i128), State>,
    held: Option<Held<'_>>,
    before: Option<&Item>,
) -> Looked {
    let there = |state, place, old: Option<Now>| Looked {
        state,
        item: Some(place),
        now: None,
        // Of a mail only its own words, never those of its mailbox.
        old: old
            .filter(|old| kept.mail.is_some() == old.mail.is_some())
            .map(|old| (old.about.clone(), moved::Stood::of(&old))),
    };
    let disk = match disk {
        Ok(disk) => disk,
        Err(state) => return there(state, place, held.map(|((now, _), _)| now)),
    };
    let Some(((now, version), at)) = held else {
        return there(State::Waiting, place, None);
    };
    // Mails come into a mailbox all the time; one that is in it is the same as before.
    let read = disk == (now.size, i128::from(now.mtime))
        || now.mail.is_some() && !jsr_engine::plant("shelf-mail-waits-for-its-mailbox")
        || jsr_engine::plant("shelf-ignores-the-disk");
    if !read {
        return there(State::Waiting, place, Some(now));
    }
    if kept.mail.is_some() && now.mail.is_none() && !jsr_engine::plant("shelf-mail-is-its-mailbox")
    {
        return there(State::Gone, place, None);
    }
    // The file as the index and the disk both have it: a video, never read whole, is known by it.
    let listed = (!jsr_engine::plant("shelf-video-of-no-time"))
        .then(|| (now.size, jsr_api::listed_time(now.mtime)));
    let frame = before
        .filter(|item| match item.version {
            Some(_) => item.version == version,
            // A picture found by its look names no version, only the size and time in the index.
            None => item.listed == listed && !jsr_engine::plant("shelf-video-of-no-moment"),
        })
        .and_then(|item| item.frame);
    Looked {
        state: compare(kept, &now),
        item: Some(Item {
            version,
            fingerprint: now.fingerprint.clone(),
            at: at.to_owned(),
            frame,
            listed,
            ..place
        }),
        now: Some(now),
        old: None,
    }
}

/// By the file's own bytes where they are known, else by its size and time. How JustSearch
/// read it plays no part: a better reader changes no file.
fn compare(kept: &Kept, now: &Now) -> State {
    let same = match (&kept.fingerprint, &now.fingerprint) {
        _ if now.mail.is_some() => true,
        (Some(kept), Some(now)) => kept == now,
        // Only just put here from a row that knew neither.
        _ if kept.mtime == 0 => kept.size == 0 || kept.size == now.size,
        _ => (kept.size, kept.mtime) == (now.size, now.mtime),
    };
    if same || jsr_engine::plant("shelf-change-unsaid") {
        State::Same
    } else {
        State::Changed
    }
}

fn on_disk(place: &Item, path: &Path) -> std::result::Result<(u64, i128), State> {
    let missing = |e: &std::io::Error| {
        matches!(
            e.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
        )
    };
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if missing(&e) => {
            let root = jsr_sys::os_string(&place.root).map(PathBuf::from);
            let away = root.is_ok_and(|root| root.symlink_metadata().is_err());
            return Err(if away && !jsr_engine::plant("shelf-away-is-gone") {
                State::Away
            } else {
                State::Gone
            });
        }
        Err(_) => return Err(State::Away),
    };
    if !meta.is_file() || jsr_sys::leads_elsewhere(&meta) {
        return Err(State::Gone);
    }
    // Nor is a folder that became a link: what lies behind it is another file.
    let folders = place.path.iter().filter(|b| **b == b'/').count();
    if !jsr_engine::plant("shelf-follows-a-linked-folder")
        && !jsr_engine::plant("folder-follows-links")
    {
        for folder in path.ancestors().skip(1).take(folders) {
            match folder.symlink_metadata() {
                Ok(meta) if !jsr_sys::leads_elsewhere(&meta) => {}
                Ok(_) => return Err(State::Gone),
                Err(_) => return Err(State::Away),
            }
        }
    }
    let time = meta.modified().map_err(|_| State::Away)?;
    Ok((meta.len(), jsr_sys::nanos(time)))
}

/// A name for one reading of a file: the text the index holds of it, what came of reading it,
/// and how many of its scanned pages are read. Until it was read there is a name for that, too.
fn read_as(version: Option<&str>, outcome: &str, recognition: &Value) -> String {
    if jsr_engine::plant("shelf-readings-look-alike") {
        return String::new();
    }
    let pages = ["recognized", "waiting", "failed"].map(|name| recognition[name].as_u64());
    let mut hash = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&(version, outcome, pages), &mut hash);
    format!("{:016x}", std::hash::Hasher::finish(&hash))
}

/// The current record of this place, and the version its text is served under.
fn held(index: &SearchIndex, place: &Item, file: &File) -> Option<(Now, Option<String>)> {
    let mut request = place.request();
    request.window = Some(jsr_api::Window::Lines(1, 1));
    let reading = jsr_api::read_for_display(index, &request, None).ok()?;
    let row: Value = serde_json::from_str(&reading.row).ok()?;
    (reading.folder == place.root && reading.path == place.path).then_some(())?;
    let kind = row["kind"].as_str().unwrap_or_default();
    let text = reading.text.as_deref().unwrap_or_default();
    let read = read_as(
        reading.version.as_deref(),
        &reading.outcome,
        &row["recognition"],
    );
    let one = file.kept.mail.is_some() || file.wish.is_some();
    let mail = one
        .then(|| mail::find(index, place, &reading, file))
        .flatten();
    let (name, text) = match &mail {
        Some(stand) => (stand.mail.subject.as_bytes(), stand.own(text)),
        None if one => (&b""[..], ""),
        None => (&*place.path, text),
    };
    Some((
        Now {
            fingerprint: reading.fingerprint,
            size: row["size"].as_u64()?,
            mtime: row["mtime"].as_i64()?,
            kind: kind.to_owned(),
            about: about::about(name, kind, text),
            words: Arc::new(topics::words(name, text)),
            scanned: ["recognized", "waiting", "failed"]
                .iter()
                .any(|name| row["recognition"][name].as_u64().is_some_and(|n| n > 0)),
            read,
            mail,
        },
        reading.version,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::tests::choose;
    use crate::tests::profile;

    pub(super) fn item(path: &str) -> Item {
        Item {
            root: b"/home/a/Documents".to_vec(),
            path: path.as_bytes().to_vec(),
            version: Some("v1".into()),
            fingerprint: Some("a1".repeat(32)),
            scope: "s".into(),
            at: "view-1".into(),
            frame: None,
            listed: Some((2048, "2026-03-01T10:00:00.000000000Z".into())),
        }
    }

    pub(super) fn now(print: Option<&str>, size: u64, mtime: i64) -> Now {
        Now {
            fingerprint: print.map(|p| p.repeat(32)),
            size,
            mtime,
            kind: "pdf".into(),
            read: "r1".into(),
            about: about::About::default(),
            words: Arc::default(),
            scanned: false,
            mail: None,
        }
    }

    fn found(state: State, path: &str, now: Now) -> Looked {
        Looked {
            state,
            item: Some(item(path)),
            now: Some(now),
            old: None,
        }
    }

    pub(super) const SPOT: Spot = Spot {
        x: 10,
        y: 20,
        w: 700,
        h: 900,
        own: false,
    };

    pub(super) fn same(path: &str) -> Looked {
        found(State::Same, path, now(Some("a1"), 2048, 5))
    }

    /// The number of the Space that was added.
    pub(super) fn second(board: &Board) -> u32 {
        board.spaces.get(1).map_or(0, |(id, _)| *id)
    }

    pub(super) fn open() -> Board {
        let mut board = Board::default();
        board.take(Found::Saved {
            change: 0,
            spaces: Spaces::default(),
        });
        board
    }

    /// Put a file on the shelf and give it what a look found.
    pub(super) fn shown(board: &mut Board, path: &str, state: State) -> u64 {
        board.show(7, item(path));
        let (n, turn) = board.looks.pop_back().unwrap_or_default();
        let looked = if state.open() {
            found(state, path, now(Some("a1"), 2048, 5))
        } else {
            state.into()
        };
        assert!(board.looked(n, turn, looked).is_some());
        n
    }

    pub(super) fn handle(n: u64) -> String {
        format!("s:{n}")
    }

    pub(super) fn keep(
        board: &mut Board,
        n: u64,
        space: u32,
    ) -> std::result::Result<(), &'static str> {
        board.change(Action::Keep {
            handle: handle(n),
            space,
            spot: SPOT,
        })
    }

    #[test]
    fn a_kept_card_has_the_day_of_its_file_unless_one_was_said() {
        let mut board = open();
        let n = shown(&mut board, "a.pdf", State::Same);
        let day = |day: &str| Action::Day {
            handle: handle(n),
            day: day.into(),
        };
        let has = |board: &Board| board.spaces().spaces[0].files.first().cloned();
        let put = Action::Keep {
            handle: handle(n),
            space: 1,
            spot: SPOT,
        };
        let empty = board.whole();
        let actions = vec![day("9 March"), day("2024-03-09"), put, day("2024-05-01")];
        assert!(board.change(Action::Many { actions }).is_ok());
        let said = has(&board).and_then(|file| file.said).unwrap_or_default();
        assert_eq!(said.day.as_deref(), Some("2024-03-09"));
        assert_eq!(said.note, "");
        // One step takes the card back, with its day, and brings both again.
        assert!(board.change(Action::Undo).is_ok());
        assert_eq!(board.whole(), empty);
        assert!(board.change(Action::Redo).is_ok());
        assert_eq!(has(&board).and_then(|file| file.said), Some(said));
    }

    #[test]
    fn a_handle_answers_only_while_its_file_may_be_shown() {
        let shelf = Shelf::default();
        *shelf.board() = open();
        for (state, open) in [
            (State::Same, true),
            (State::Changed, true),
            (State::Waiting, false),
            (State::Gone, false),
            (State::Away, false),
            (State::LeftOut, false),
        ] {
            let n = shown(&mut shelf.board(), "a.pdf", State::Same);
            assert!(shelf.find(&handle(n)).is_ok());
            shelf.recheck();
            let turn = shelf.board().files.get(&n).map_or(0, |file| file.turn);
            let looked = found(state, "a.pdf", now(Some("a1"), 2048, 5));
            assert!(shelf.board().looked(n, turn, looked).is_some());
            assert_eq!(shelf.find(&handle(n)).is_ok(), open, "{state:?}");
            // The saved words of a file are for one that is not there, and for no other.
            let lost = [State::Gone, State::Away].contains(&state);
            assert_eq!(shelf.lost(&handle(n)).is_ok(), lost, "{state:?}");
        }
        for wrong in ["s:999", "s:", "s:-1", "s:1x", "7:0:0", ""] {
            assert!(shelf.find(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_search_in_a_space_is_told_its_files_and_mails_and_nothing_of_what_is_left_out() {
        let shelf = Shelf::default();
        {
            let mut board = shelf.board();
            *board = open();
            let second = second(&board);
            let mut put = |path: &str, state, space| {
                let n = shown(&mut board, path, state);
                board.files.get_mut(&n).unwrap().space = space;
                n
            };
            put("a.pdf", State::Same, Some(1));
            let gone = put("gone.pdf", State::Gone, Some(1));
            put("other.pdf", State::Same, Some(second));
            put("only open.pdf", State::Same, None);
            let hidden = put("secret.pdf", State::LeftOut, Some(1));
            let early = put("early.pdf", State::Checking, Some(1));
            let mail = put("In.mbox", State::Same, Some(1));
            board.files.get_mut(&gone).unwrap().item = Some(item("gone.pdf"));
            board.files.get_mut(&hidden).unwrap().item = None;
            board.files.get_mut(&early).unwrap().item = None;
            let stand = mail::tests::stand(3, "Swifts", "a");
            board.files.get_mut(&mail).unwrap().kept.mail = Some(stand.mail);
        }
        let told = shelf.lying(1).into_iter();
        let told = told.map(|one| (String::from_utf8(one.path).unwrap(), one.mail));
        let mut told: Vec<_> = told.collect();
        told.sort();
        let of = |path: &str| (path.to_owned(), None);
        let mail = ("In.mbox".to_owned(), Some("a".repeat(32)));
        assert_eq!(told, [mail, of("a.pdf"), of("early.pdf"), of("gone.pdf")]);
        assert_eq!(shelf.lying(9), []);
    }

    #[test]
    fn what_a_person_opens_is_looked_at_before_all_the_kept_files() {
        let shelf = Shelf::default();
        *shelf.board() = open();
        let (before, far) = {
            let mut board = shelf.board();
            board.spaces.push((2, "Else".into()));
            let far: Vec<_> = (0..40)
                .map(|n| shown(&mut board, &format!("else/{n}"), State::Same))
                .collect();
            let near: Vec<_> = (0..3)
                .map(|n| shown(&mut board, &format!("here/{n}"), State::Same))
                .collect();
            for (all, space) in [(&far, 2), (&near, 1)] {
                for n in all {
                    assert!(keep(&mut board, *n, space).is_ok());
                }
            }
            board.dirty = None;
            assert_eq!(board.current, 1);
            (near, far)
        };
        shelf.recheck();
        let mut board = shelf.board();
        // As the thread does it: what was asked for anew since is passed over.
        let next = |board: &mut Board| {
            while let Some(Job::Look(n, turn)) = board.job() {
                if board.looked(n, turn, State::Gone.into()).is_some() {
                    return n;
                }
            }
            0
        };
        assert_eq!(next(&mut board), before[0], "what lies before the person");
        board.show(9, item("opened.jpg"));
        let opened = board.next - 1;
        assert_eq!(next(&mut board), opened);
        drop(board);
        // A card pressed that is not looked at yet.
        let handle = handle(far[30]);
        let find = |_: &str| -> Result<Item> { Err(CLOSED.into()) };
        shelf.act(
            Action::Check { handle },
            None,
            find,
            &(Arc::new(|_| {}) as Out),
        );
        let mut board = shelf.board();
        assert_eq!(next(&mut board), far[30]);
        let rest: Vec<_> =
            std::iter::from_fn(|| Some(next(&mut board)).filter(|n| *n > 0)).collect();
        let others = far.iter().filter(|n| **n != far[30]);
        let all: Vec<_> = before[1..].iter().chain(others).copied().collect();
        assert_eq!(rest, all, "and none is left out");
    }

    fn face(n: u64, read: &str, page: u32) -> Action {
        Action::Face {
            handle: handle(n),
            read: read.into(),
            face: Face {
                page,
                ratio: 1.4,
                cut: [0.1, 0.2, 0.9, 1.],
                beside: None,
                marks: vec![[0.2, 0.3, 0.4, 0.32, 0.]],
                print: String::new(),
            },
        }
    }

    #[test]
    fn a_card_shows_its_place_again_only_in_the_contents_it_was_seen_in() {
        let mut board = open();
        let n = shown(&mut board, "a.pdf", State::Same);
        assert!(keep(&mut board, n, 1).is_ok());
        let told = |board: &Board| told(n, &board.files[&n])["face"].clone();
        // Drawn from another reading, or no place at all.
        for wrong in [face(n, "r0", 7), face(n, "r1", 0)] {
            assert!(board.change(wrong).is_ok());
            assert_eq!(told(&board), Value::Null);
        }
        board.dirty = None;
        assert!(board.change(face(n, "r1", 7)).is_ok());
        assert_eq!(told(&board)["page"], 7);
        assert_eq!(told(&board).get("print"), None);
        assert!(board.dirty.take().is_some(), "and that is saved");
        assert!(board.change(face(n, "r1", 7)).is_ok());
        assert!(board.dirty.is_none(), "once");
        assert_eq!(
            board.past.open(),
            (true, false),
            "to draw a card is no step"
        );
        // The file says something else now: these marks would lie on other words.
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let other = found(State::Changed, "a.pdf", now(Some("b2"), 2048, 6));
        let page = board.looked(n, turn, other).unwrap_or_default();
        assert_eq!(page["file"]["face"], Value::Null);
    }

    #[test]
    fn a_card_put_back_by_a_step_has_its_place_and_its_height() {
        let mut board = open();
        let n = shown(&mut board, "a.pdf", State::Same);
        assert!(keep(&mut board, n, 1).is_ok());
        let (own, spot) = (handle(n), Spot { own: true, ..SPOT });
        assert!(board.change(Action::Spot { handle: own, spot }).is_ok());
        assert!(board.change(face(n, "r1", 7)).is_ok());
        assert!(board.change(Action::TakeOut { handle: handle(n) }).is_ok());
        assert!(board.spaces().spaces[0].files.is_empty());
        // Forgotten meanwhile, as a file only looked at is after a while.
        board.files.remove(&n);
        assert!(board.change(Action::Undo).is_ok());
        let files = board.spaces().spaces[0].files.clone();
        let page = files[0].face.as_ref().map(|face| face.page);
        assert_eq!((page, files[0].spot), (Some(7), spot));
        assert_eq!(board.listing()["files"][0]["spot"]["own"], true);
        // One step more, and it is as high as it comes.
        assert!(board.change(Action::Undo).is_ok());
        assert_eq!(board.spaces().spaces[0].files[0].spot, SPOT);
    }

    #[test]
    fn a_left_out_file_tells_the_page_nothing_about_itself() {
        let mut board = open();
        let n = shown(&mut board, "Secret/Anna.pdf", State::Same);
        assert!(keep(&mut board, n, 1).is_ok());
        board.look(n);
        let (n, turn) = board.looks.pop_back().unwrap_or_default();
        let page = board
            .looked(n, turn, State::LeftOut.into())
            .unwrap_or_default();
        assert_eq!(page["file"]["state"], "left-out");
        for told in [page, board.listing()] {
            let told = told.to_string();
            assert!(!told.contains("Anna") && !told.contains("Secret"), "{told}");
        }
        // Its name goes from the disk, and is there again when the choice is undone.
        assert!(board.dirty.take().is_some());
        assert!(board.spaces().spaces[0].files.is_empty());
        board.look(n);
        let (n, turn) = board.looks.pop_back().unwrap_or_default();
        let back = found(State::Same, "Secret/Anna.pdf", now(Some("a1"), 2048, 5));
        assert!(board.looked(n, turn, back).is_some());
        assert!(board.dirty.is_some());
        assert_eq!(board.spaces().spaces[0].files.len(), 1);
    }

    #[cfg(unix)]
    pub(super) fn kept_at(folder: &str, path: &str) -> Kept {
        Kept {
            folder: Bytes(folder.as_bytes().to_vec()),
            path: Bytes(path.as_bytes().to_vec()),
            ..open_kept()
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_kept_file_follows_its_folder_through_every_change_but_leaving_it_out()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use jsr_settings::Edit;
        let settings = jsr_api::Settings::default();
        // Nothing is chosen, or the saved entry was changed by hand.
        for (folder, path) in [
            ("/home/a/Documents", "Secret/Anna.pdf"),
            ("/home/a/Documents", "../../b/Anna.pdf"),
            ("Documents", "Anna.pdf"),
            ("/", "etc/passwd"),
        ] {
            assert!(
                admitted(&kept_at(folder, path), &settings).is_none(),
                "{folder} {path}"
            );
        }
        let folders = ["home/Docs/Private", "home/Other", "new/Docs"];
        let (root, places) = profile("follow", &folders)?;
        let docs = root.join("home/Docs");
        let kept = kept_at(&docs.to_string_lossy(), "Private/a.pdf");
        let at = |settings: &jsr_api::Settings| {
            admitted(&kept, settings).map(|(place, full)| {
                let folder = String::from_utf8_lossy(&place.root).into_owned();
                (
                    folder,
                    String::from_utf8_lossy(&place.path).into_owned(),
                    full,
                )
            })
        };
        let unmoved = |full: &Path| {
            let folder = docs.to_string_lossy().into_owned();
            Some((folder, "Private/a.pdf".to_owned(), full.to_owned()))
        };
        let full = docs.join("Private/a.pdf");
        let edit = |edit| choose(&places, edit);
        let chosen = edit(Edit::Add(docs.clone()))?;
        assert_eq!(at(&chosen), unmoved(&full));
        // An unrelated folder is added.
        let chosen = edit(Edit::Add(root.join("home/Other")))?;
        assert_eq!(at(&chosen), unmoved(&full));
        // Its own subfolder is left out, and included again.
        let leave = |on| {
            edit(Edit::Exclusion {
                folder: Some(docs.clone()),
                entry: "Private/".into(),
                leave_out: on,
            })
        };
        assert_eq!(at(&leave(true)?), None);
        assert_eq!(at(&leave(false)?), unmoved(&full));
        // The folder is gone from the disk, but still chosen.
        std::fs::rename(&docs, root.join("new/Docs2"))?;
        assert_eq!(at(&jsr_api::Settings::read(&places)?), unmoved(&full));
        // It was moved, and is chosen at its new place.
        let to = root.join("new/Docs");
        let chosen = edit(Edit::Relocate {
            from: docs.clone(),
            to: to.clone(),
        })?;
        let moved = (
            to.to_string_lossy().into_owned(),
            "Private/a.pdf".to_owned(),
            to.join("Private/a.pdf"),
        );
        assert_eq!(at(&chosen), Some(moved));
        // A wider choice takes the place of the folder itself.
        edit(Edit::Remove(to))?;
        let none = jsr_api::Settings::read(&places)?;
        assert_eq!(at(&none), None);
        let chosen = edit(Edit::Add(root.join("home")))?;
        let wider = root.join("home").to_string_lossy().into_owned();
        assert_eq!(
            at(&chosen),
            Some((wider, "Docs/Private/a.pdf".to_owned(), full))
        );
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn a_drive_that_never_answers_is_away_and_holds_up_no_other() {
        let silent = Arc::default();
        let (release, held) = mpsc::channel::<()>();
        let wait = Duration::from_millis(50);
        let dead = patiently(&silent, b"/share", wait, move || {
            let _ = held.recv();
            Ok((1, 1))
        });
        assert_eq!(dead, Err(State::Away));
        let started = Instant::now();
        let again = patiently(&silent, b"/share", Duration::from_secs(30), || Ok((1, 1)));
        assert_eq!(again, Err(State::Away));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "it is not asked twice"
        );
        let other = patiently(&silent, b"/home", Duration::from_secs(30), || Ok((2, 2)));
        assert_eq!(other, Ok((2, 2)));
        drop(release);
        let until = Instant::now() + Duration::from_secs(5);
        while silent.lock().is_ok_and(|open| !open.is_empty()) && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        let back = patiently(&silent, b"/share", Duration::from_secs(30), || Ok((1, 1)));
        assert_eq!(back, Ok((1, 1)));
    }

    #[test]
    fn a_second_window_adds_to_the_first_and_loses_nothing()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (root, places) = profile("second", &[])?;
        let windows = [Shelf::default(), Shelf::default()];
        for window in &windows {
            window.load(&places);
        }
        let paths = |shelf: &Shelf| {
            let saved = shelf.board().spaces();
            let mut paths: Vec<_> = saved.spaces[0]
                .files
                .iter()
                .map(|file| String::from_utf8_lossy(&file.path.0).into_owned())
                .collect();
            paths.sort();
            paths
        };
        for (window, name) in windows.iter().zip(["a.pdf", "b.pdf"]) {
            let mut board = window.board();
            let n = shown(&mut board, name, State::Same);
            keep(&mut board, n, 1)?;
        }
        windows[0].save(&places);
        windows[1].save(&places);
        assert_eq!(windows[1].board().trouble, None);
        assert_eq!(paths(&windows[1]), ["a.pdf", "b.pdf"], "and shows both");
        let handle = {
            let board = windows[0].board();
            let own = board.files.keys().next().copied().unwrap_or_default();
            handle(own)
        };
        windows[0].board().change(Action::TakeOut { handle })?;
        windows[0].save(&places);
        assert_eq!(paths(&windows[0]), ["b.pdf"]);
        let fresh = Shelf::default();
        fresh.load(&places);
        assert_eq!(paths(&fresh), ["b.pdf"]);
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_left_out_meanwhile_is_neither_saved_nor_told()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (root, places) = profile("out", &["Docs/Private", "Docs/Open"])?;
        let docs = root.join("Docs");
        let edit = |edit| choose(&places, edit);
        edit(jsr_settings::Edit::Add(docs.clone()))?;
        let shelf = Shelf::default();
        shelf.load(&places);
        {
            let mut board = shelf.board();
            let folder = docs.to_string_lossy().into_owned();
            let cards = [
                kept_at(&folder, "Private/a.pdf"),
                kept_at(&folder, "Open/b.pdf"),
            ];
            let cards = cards.map(|kept| {
                let n = board.add(Kept { id: 0, ..kept }, Some(1));
                handle(n)
            });
            board.change(Action::Link {
                from: cards[0].clone(),
                to: cards[1].clone(),
                word: "about Anna".into(),
            })?;
        }
        shelf.save(&places);
        assert_eq!(on_the_disk(&places), 2);
        // Left out while a window has not looked again, and then does something else.
        edit(jsr_settings::Edit::Exclusion {
            folder: Some(docs),
            entry: "Private/".into(),
            leave_out: true,
        })?;
        let fresh = Shelf::default();
        fresh.load(&places);
        let told = fresh.board().listing().to_string();
        assert!(!told.contains("Anna"), "before the first look: {told}");
        let space = shelf.board().current;
        let name = "Physics".to_owned();
        shelf.board().change(Action::Rename { space, name })?;
        shelf.save(&places);
        assert_eq!(on_the_disk(&places), 1);
        let file = std::fs::read_to_string(places.data.join("spaces.json"))?;
        assert!(file.contains("Physics") && !file.contains("Anna"));
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    /// A shelf with one file kept and not saved, on places of its own.
    fn closing(
        name: &str,
    ) -> std::result::Result<(PathBuf, jsr_sys::Places, Shelf), Box<dyn std::error::Error>> {
        let (root, places) = profile(name, &[])?;
        let shelf = Shelf::default();
        shelf.load(&places);
        {
            let mut board = shelf.board();
            let n = shown(&mut board, "a.pdf", State::Same);
            keep(&mut board, n, 1)?;
            board.stop = true;
            board.drained = true;
        }
        Ok((root, places, shelf))
    }

    fn on_the_disk(places: &jsr_sys::Places) -> usize {
        match spaces::read(places) {
            Ok(Found::Saved { spaces, .. }) => spaces.spaces.iter().map(|s| s.files.len()).sum(),
            _ => 0,
        }
    }

    fn soon(what: impl Fn() -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(10);
        while !what() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        what()
    }

    #[test]
    fn a_name_half_typed_counts_when_the_window_closes_and_only_then()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let name = |board: &Board| board.listing()["spaces"][0]["name"].clone();
        for (typed, over, kept) in [
            ("Tax", false, true),
            ("Tax", true, false),
            (" ", false, false),
        ] {
            let (root, places, shelf) = closing("half-typed")?;
            shelf.board().drained = false;
            let before = name(&shelf.board());
            let steps = shelf.board().past.open();
            let say = |action| {
                let out: Out = Arc::new(|_| {});
                shelf.act(action, None, |_| Err("no file".into()), &out);
            };
            for end in 1..=typed.len() {
                let rename = json!({"op":"rename","space":1,"name":typed[..end]});
                say(serde_json::from_value(
                    json!({"op":"typing","action":rename}),
                )?);
            }
            assert_eq!(name(&shelf.board()), before);
            assert_eq!(shelf.board().past.open(), steps, "no step for a letter");
            if over {
                say(serde_json::from_value(
                    json!({"op":"typing","action":null}),
                )?);
            }
            let ending = thread::spawn({
                let (shelf, places) = (shelf.clone(), places.clone());
                move || shelf.finish(&places, Duration::from_secs(10))
            });
            // `left` waits for the end that `leave` brings.
            shelf.board().left = true;
            shelf.left();
            assert!(ending.join().is_ok_and(|kept| kept));
            assert_eq!(name(&shelf.board()) == "Tax", kept);
            let file = std::fs::read_to_string(places.data.join("spaces.json"))?;
            assert_eq!(file.contains("\"Tax\""), kept);
            assert_eq!(on_the_disk(&places), 1);
            std::fs::remove_dir_all(&root)?;
        }
        Ok(())
    }

    #[test]
    fn closing_waits_for_the_save_that_is_under_way()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (root, places, shelf) = closing("slow")?;
        jsr_sys::owned::ensure(&places.data, jsr_sys::PlaceKind::Data)?;
        // The disk is slow: the save has begun and what it writes is not there yet.
        let slow = jsr_sys::owned::lock(&places.data.join("spaces-lock"), true)?;
        let worker = thread::spawn({
            let (shelf, places) = (shelf.clone(), places.clone());
            move || shelf.save(&places)
        });
        assert!(soon(|| {
            let board = shelf.board();
            board.saving && board.dirty.is_none()
        }));
        let faster = thread::spawn(move || {
            thread::sleep(Duration::from_millis(400));
            drop(slow);
        });
        assert!(shelf.finish(&places, Duration::from_secs(10)));
        assert_eq!(on_the_disk(&places), 1, "saved before the window ends");
        assert!(worker.join().is_ok() && faster.join().is_ok());
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn closing_tries_a_failed_save_again() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (root, places, shelf) = closing("failed")?;
        std::fs::write(&places.data, "no folder")?;
        shelf.save(&places);
        assert_eq!(shelf.board().trouble, Some("not-saved"));
        let mended = thread::spawn({
            let data = places.data.clone();
            move || {
                thread::sleep(Duration::from_millis(400));
                std::fs::remove_file(data)
            }
        });
        assert!(shelf.finish(&places, Duration::from_secs(10)));
        assert_eq!(on_the_disk(&places), 1);
        assert!(mended.join().is_ok_and(|done| done.is_ok()));
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn closing_takes_what_was_still_asked_for_and_says_what_it_could_not_save()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (root, places, shelf) = closing("held")?;
        shelf.board().drained = false;
        let said = Arc::new(Mutex::new(0));
        let lost = |said: &Arc<Mutex<i32>>| {
            let said = said.clone();
            move || *said.lock().unwrap_or_else(|e| e.into_inner()) += 1
        };
        let ending = thread::spawn({
            let (shelf, places) = (shelf.clone(), places.clone());
            move || shelf.finish(&places, Duration::from_secs(10))
        });
        assert!(soon(|| !shelf.board().unsaved()));
        {
            let mut board = shelf.board();
            let n = shown(&mut board, "b.pdf", State::Same);
            keep(&mut board, n, 1)?;
        }
        shelf.left();
        let kept = ending.join().is_ok_and(|kept| kept);
        assert!(kept, "nothing is said when all is saved");
        assert_eq!(on_the_disk(&places), 2);
        shelf.end(kept, lost(&said));
        assert!(shelf.board().left);
        // Another program never lets go: closing ends all the same, and says so.
        let held = jsr_sys::owned::lock(&places.data.join("spaces-lock"), true)?;
        {
            let mut board = shelf.board();
            let n = shown(&mut board, "c.pdf", State::Same);
            keep(&mut board, n, 1)?;
        }
        let started = Instant::now();
        let kept = shelf.finish(&places, Duration::from_millis(300));
        assert!(!kept && started.elapsed() < Duration::from_secs(5));
        assert_eq!(said.lock().map(|said| *said).ok(), Some(0));
        shelf.end(kept, lost(&said));
        assert_eq!(said.lock().map(|said| *said).ok(), Some(1), "never silent");
        drop(held);
        assert!(soon(|| !shelf.board().saving));
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn only_other_contents_are_a_change_never_another_reading_or_a_new_date() {
        let kept = |print: Option<&str>| Kept {
            id: 1,
            passage: None,
            said: None,
            mail: None,
            folder: Bytes(b"/a".to_vec()),
            path: Bytes(b"b".to_vec()),
            fingerprint: print.map(|p| p.repeat(32)),
            size: 2048,
            mtime: 5,
            view: None,
            face: None,
            drawn: Vec::new(),
            spot: SPOT,
        };
        // A newer reader gives the same bytes another version, which plays no part.
        let looked = judge(
            &kept(Some("a1")),
            item("b"),
            Ok((2048, 9)),
            Some(((now(Some("a1"), 2048, 9), Some("v2".into())), "view-2")),
            Some(&item("b")),
        );
        assert_eq!(looked.state, State::Same);
        let carried = looked.item.expect("shown");
        assert_eq!(carried.version.as_deref(), Some("v2"));
        assert_eq!(carried.at, "view-2");
        let time = "1970-01-01T00:00:00.000000009Z".to_owned();
        assert_eq!(carried.listed, Some((2048, time)), "a video opens by these");
        assert_eq!(
            compare(&kept(Some("a1")), &now(Some("b2"), 2048, 5)),
            State::Changed,
            "same size and date, other bytes"
        );
        assert_eq!(compare(&kept(None), &now(None, 2048, 5)), State::Same);
        assert_eq!(compare(&kept(None), &now(None, 2048, 6)), State::Changed);
        assert_eq!(compare(&kept(None), &now(None, 2049, 5)), State::Changed);
    }

    #[test]
    fn a_video_keeps_the_moment_it_was_found_by_until_it_is_another_file() {
        let time = |t: &str| Some((2048, format!("1970-01-01T00:00:00.00000000{t}Z")));
        for (listed, moment) in [(time("5"), 3), (time("6"), 1), (None, 1)] {
            let found = Item {
                version: None,
                fingerprint: None,
                frame: Some(3),
                listed,
                ..item("b")
            };
            let held = Some(((now(None, 2048, 5), Some("v1".into())), "view-1"));
            let looked = judge(&open_kept(), item("b"), Ok((2048, 5)), held, Some(&found));
            let shown = looked.item.expect("shown");
            assert_eq!([1, 2].map(|page| shown.film_page(page)), [moment, 2]);
        }
    }

    /// Nothing in the window plays it elsewhere, and there the place would push its still picture.
    #[test]
    fn a_kept_video_begins_at_its_found_moment_also_after_a_restart() {
        let found = |path, frame| {
            let mut board = open();
            let n = shown(&mut board, path, State::Same);
            // Only a whole path names a file, and a disk belongs to it on Windows.
            let root = if cfg!(windows) {
                r"C:\Users\a\Documents"
            } else {
                "/home/a/Documents"
            };
            board.files.get_mut(&n).expect("shown").item = Some(Item {
                root: root.into(),
                frame,
                ..item(path)
            });
            let keep = Action::Keep {
                handle: handle(n),
                space: 1,
                spot: SPOT,
            };
            board.change(keep).expect("room");
            board.files[&n].kept.view.map(|view| (view.page, view.top))
        };
        assert_eq!(found("a.mp4", Some(2)), Some((Some(1), 0.375)));
        assert_eq!(found("a.mp4", None), None);
        assert_eq!(found("a.png", Some(2)), None);
    }

    #[test]
    fn another_reading_of_the_same_file_has_another_name_and_the_page_is_told_it() {
        let pages = |read, waiting| json!({"recognized":read,"waiting":waiting,"failed":0});
        let names = [
            read_as(None, "waiting", &pages(0, 0)),
            read_as(None, "failed time bound", &pages(0, 0)),
            read_as(Some("v1"), "no-text", &pages(0, 3)),
            read_as(Some("v1"), "no-text", &pages(1, 2)),
            read_as(Some("v2"), "full", &pages(3, 0)),
        ];
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
        assert_eq!(names[2], read_as(Some("v1"), "no-text", &pages(0, 3)));
        let mut board = open();
        let n = shown(&mut board, "a.pdf", State::Same);
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let read = Now {
            read: names[4].clone(),
            ..now(Some("a1"), 2048, 7)
        };
        let told = board.looked(n, turn, found(State::Same, "a.pdf", read));
        assert_eq!(told.unwrap_or_default()["file"]["read"], names[4]);
    }

    #[test]
    fn contents_the_index_has_not_read_wait_and_are_never_the_old_ones() {
        let kept = open_kept();
        for (disk, held) in [
            (Ok((2049, 5)), Some(now(Some("a1"), 2048, 5))),
            (Ok((2048, 6)), Some(now(Some("a1"), 2048, 5))),
            (Ok((2048, 5)), None),
        ] {
            let held = held.map(|now| ((now, Some("v1".to_owned())), "view-1"));
            let looked = judge(&kept, item("b"), disk, held, None);
            assert_eq!(looked.state, State::Waiting);
            assert!(looked.now.is_none());
        }
    }

    #[test]
    fn a_changed_or_gone_file_keeps_its_last_words_and_a_left_out_one_has_none() {
        let says = |words: &str| about::About {
            says: words.into(),
            ..about::About::default()
        };
        let read = |words: &str| Now {
            about: says(words),
            ..now(Some("a1"), 2048, 5)
        };
        let mut board = open();
        let n = shown(&mut board, "Rent.pdf", State::Same);
        assert!(keep(&mut board, n, 1).is_ok());
        let mut come = |looked: Looked| {
            board.look(n);
            let turn = board.looks.pop_back().unwrap_or_default().1;
            let told = board.looked(n, turn, looked).unwrap_or_default();
            let saved = serde_json::to_string(&board.spaces()).unwrap_or_default();
            assert!(!saved.contains("due in"), "only while the window is open");
            (
                told["file"]["about"]["says"].clone(),
                board.listing().to_string().contains("due in"),
            )
        };
        let held = |words| Some(((read(words), Some("v1".to_owned())), "view-1"));
        let kept = open_kept();
        let judged = |disk, held| judge(&kept, item("Rent.pdf"), disk, held, None);
        let same = found(State::Same, "Rent.pdf", read("due in May"));
        assert_eq!(come(same.clone()), (json!("due in May"), true));
        for state in [State::Gone, State::Away] {
            assert_eq!(come(judged(Err(state), None)), (json!("due in May"), true));
        }
        // As at the start: only the index knows what it said.
        let waits = judged(Ok((2049, 6)), held("due in June"));
        assert_eq!((waits.state, waits.now.is_none()), (State::Waiting, true));
        assert_eq!(come(waits), (json!("due in June"), true));
        let anew = found(State::Changed, "Rent.pdf", read("paid"));
        assert_eq!(come(anew), (json!("paid"), false));
        assert_eq!(come(same), (json!("due in May"), true));
        assert_eq!(come(State::LeftOut.into()), (Value::Null, false));
        // Its folder is chosen again, and the file is gone by now: nothing was put by.
        assert_eq!(come(judged(Err(State::Gone), None)), (Value::Null, false));
        // Of a mail never the words of its mailbox.
        let mail = Kept {
            mail: Some(mail::tests::stand(3, "Swifts", "a").mail),
            ..open_kept()
        };
        let looked = judge(&mail, item("a"), Ok((1, 1)), held("due in June"), None);
        assert!(looked.old.is_none());
    }

    #[test]
    fn forget_now_takes_the_last_words_of_a_gone_file_and_of_no_other() {
        let mut board = open();
        let says = Now {
            about: about::About {
                says: "due in May".into(),
                ..about::About::default()
            },
            ..now(Some("a1"), 2048, 5)
        };
        for (state, after) in [
            (State::Gone, Value::Null),
            (State::Away, json!("due in May")),
        ] {
            let n = shown(&mut board, "Rent.pdf", State::Same);
            assert!(keep(&mut board, n, 1).is_ok());
            let mut come = |looked: Looked| {
                board.look(n);
                let turn = board.looks.pop_back().unwrap_or_default().1;
                board.looked(n, turn, looked).unwrap_or_default()["file"]["about"]["says"].clone()
            };
            come(found(State::Same, "Rent.pdf", says.clone()));
            let lost = || judge(&open_kept(), item("Rent.pdf"), Err(state), None, None);
            assert_eq!(come(lost()), json!("due in May"), "{state:?}");
            board.list = false;
            board.forgot();
            assert_eq!(board.list, after.is_null(), "the page hears of it");
            let told = told(n, &board.files[&n]);
            assert_eq!(told["about"]["says"], after, "{state:?}");
        }
        // Deleted, and forgotten before the window saw that it is gone. What the index still
        // holds of it, is still told.
        let gone = |held| judge(&open_kept(), item("Rent.pdf"), Err(State::Gone), held, None);
        let held = Some(((says.clone(), Some("v1".to_owned())), "view-1"));
        for (last, after) in [(gone(None), Value::Null), (gone(held), json!("due in May"))] {
            let n = shown(&mut board, "Rent.pdf", State::Same);
            assert!(keep(&mut board, n, 1).is_ok());
            let mut come = |looked: Looked| {
                let turn = board.files[&n].turn;
                board.looked(n, turn, looked).unwrap_or_default()["file"]["about"]["says"].clone()
            };
            come(found(State::Same, "Rent.pdf", says.clone()));
            board.forgot();
            let turn = board.files[&n].turn;
            assert!(board.looks.contains(&(n, turn)), "looked at again");
            let told = board.looked(n, turn, last).unwrap_or_default();
            assert_eq!(told["file"]["about"]["says"], after);
            // A later check did the rest.
            board.look(n);
            let turn = board.files[&n].turn;
            let told = board.looked(n, turn, gone(None)).unwrap_or_default();
            assert_eq!(told["file"]["about"]["says"], Value::Null);
        }
    }

    fn open_kept() -> Kept {
        Kept {
            id: 1,
            passage: None,
            said: None,
            mail: None,
            folder: Bytes(b"/a".to_vec()),
            path: Bytes(b"b".to_vec()),
            fingerprint: Some("a1".repeat(32)),
            size: 2048,
            mtime: 5,
            view: None,
            face: None,
            drawn: Vec::new(),
            spot: SPOT,
        }
    }

    #[test]
    fn a_missing_file_and_a_missing_drive_are_told_apart()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("letter-shelf-{}", std::process::id()));
        std::fs::create_dir(&root)?;
        let place = |root: &Path| Item {
            root: root.as_os_str().as_encoded_bytes().to_vec(),
            ..item("sub/a.txt")
        };
        let look = |root: &Path| on_disk(&place(root), &root.join("sub").join("a.txt"));
        let missing = look(&root);
        std::fs::create_dir(root.join("sub"))?;
        std::fs::write(root.join("sub").join("a.txt"), "hello")?;
        let there = look(&root);
        let away = look(&root.join("drive"));
        #[cfg(unix)]
        let linked = {
            std::fs::rename(root.join("sub/a.txt"), root.join("b.txt"))?;
            std::os::unix::fs::symlink(root.join("b.txt"), root.join("sub/a.txt"))?;
            look(&root)
        };
        #[cfg(unix)]
        let behind = {
            std::fs::create_dir(root.join("other"))?;
            std::fs::write(root.join("other/a.txt"), "other")?;
            std::fs::remove_dir_all(root.join("sub"))?;
            std::os::unix::fs::symlink(root.join("other"), root.join("sub"))?;
            look(&root)
        };
        std::fs::remove_dir_all(&root)?;
        assert_eq!(missing, Err(State::Gone));
        assert!(matches!(there, Ok((5, _))));
        assert_eq!(away, Err(State::Away));
        #[cfg(unix)]
        assert_eq!(linked, Err(State::Gone), "a link is not followed");
        #[cfg(unix)]
        assert_eq!(behind, Err(State::Gone), "nor a folder that became one");
        Ok(())
    }

    #[test]
    fn what_a_person_did_is_written_at_once_and_reading_on_with_a_rest() {
        let mut board = open();
        let (a, b) = (
            shown(&mut board, "a.pdf", State::Same),
            shown(&mut board, "b.pdf", State::Same),
        );
        let view = |page| Action::View {
            handle: handle(a),
            view: View {
                v: 1,
                form: spaces::Form::Pages,
                page: Some(page),
                line: None,
                column: None,
                top: 0.5,
                zoom: 0.,
            },
        };
        let spot = |x| Action::Spot {
            handle: handle(a),
            spot: Spot { x, ..SPOT },
        };
        let named = |name: &str| name.to_owned();
        let rest = |board: &Board| {
            let due = board.dirty.map(|due| due - Instant::now());
            due.unwrap_or(Duration::MAX)
        };
        let done = [
            Action::Keep {
                handle: handle(a),
                space: 1,
                spot: SPOT,
            },
            spot(77),
            Action::Add {
                name: named("School"),
            },
            Action::Choose { space: 1 },
            Action::TakeOut { handle: handle(a) },
        ];
        for action in done {
            board.dirty = None;
            assert!(board.change(action).is_ok());
            assert!(rest(&board) <= SOON, "{:?}", rest(&board));
        }
        let space = second(&board);
        let name = named("Office");
        for action in [Action::Rename { space, name }, Action::Remove { space }] {
            board.dirty = None;
            assert!(board.change(action).is_ok());
            assert!(rest(&board) <= SOON, "{:?}", rest(&board));
        }
        // Reading on waits. What was done meanwhile doesn't, and nothing puts it off again.
        assert!(keep(&mut board, a, 1).is_ok());
        board.dirty = None;
        assert!(board.change(view(3)).is_ok());
        assert!(rest(&board) > SOON && rest(&board) <= REST);
        assert!(board.change(spot(80)).is_ok());
        let due = board.dirty;
        assert!(rest(&board) <= SOON);
        assert!(board.change(view(4)).is_ok() && board.change(spot(81)).is_ok());
        assert_eq!(board.dirty, due, "written while it is moved on and on");
        // Files to look at, on a drive that may not answer, never come before it.
        board.look(b);
        assert!(matches!(board.job(), Some(Job::Look(..))), "not due yet");
        board.look(b);
        board.dirty = Some(Instant::now());
        assert_eq!(board.job(), Some(Job::Save));
    }

    #[test]
    fn what_is_kept_is_saved_and_what_was_only_looked_at_is_not() {
        let mut board = open();
        let looked_at = shown(&mut board, "looked.pdf", State::Same);
        let kept = shown(&mut board, "kept.pdf", State::Same);
        assert!(board.dirty.is_none());
        let view = View {
            v: 1,
            form: spaces::Form::Pages,
            page: Some(3),
            line: None,
            column: None,
            top: 0.5,
            zoom: 0.,
        };
        for n in [looked_at, kept] {
            let handle = handle(n);
            assert!(board.change(Action::View { handle, view }).is_ok());
        }
        assert!(board.dirty.is_none(), "a passing file is never written");
        assert!(keep(&mut board, kept, 1).is_ok());
        assert!(board.dirty.is_some());
        let saved = board.spaces();
        assert_eq!(saved.spaces[0].files.len(), 1);
        let file = &saved.spaces[0].files[0];
        assert_eq!(file.path.0, b"kept.pdf");
        assert_eq!((file.view, file.spot, file.mtime), (Some(view), SPOT, 5));
        let handle = handle(kept);
        assert!(board.change(Action::TakeOut { handle }).is_ok());
        assert!(board.spaces().spaces[0].files.is_empty());
        assert!(
            board.files.contains_key(&kept),
            "a step back still names it"
        );
    }

    #[test]
    fn spaces_are_added_named_chosen_and_removed_with_their_files_only() {
        let mut board = open();
        for name in ["", "  ", "a\nb", &"x".repeat(81)] {
            assert!(board.change(Action::Add { name: name.into() }).is_err());
        }
        let name = " School ".to_owned();
        assert!(board.change(Action::Add { name }).is_ok());
        let added = second(&board);
        assert_eq!(board.current, added);
        let home = shown(&mut board, "home.pdf", State::Same);
        let school = shown(&mut board, "school.pdf", State::Same);
        assert!(keep(&mut board, home, 1).is_ok());
        assert!(keep(&mut board, school, added).is_ok());
        assert!(keep(&mut board, school, 9).is_err());
        assert_eq!(board.spaces().spaces[1].name, "School");
        assert!(board.change(Action::Remove { space: added }).is_ok());
        assert_eq!(board.current, 1);
        assert!(board.files.contains_key(&home) && !board.files.contains_key(&school));
        assert!(board.change(Action::Remove { space: 1 }).is_err());
        for n in 0..=spaces::FILES {
            let n = shown(&mut board, &format!("{n}.pdf"), State::Same);
            let _ = keep(&mut board, n, 1);
        }
        assert_eq!(board.spaces().spaces[0].files.len(), spaces::FILES);
        let gone = shown(&mut board, "gone.pdf", State::Gone);
        assert!(keep(&mut board, gone, 1).is_err());
    }

    #[test]
    fn only_the_last_look_counts_and_changed_contents_are_taken_when_used() {
        let mut board = open();
        let n = shown(&mut board, "a.pdf", State::Same);
        assert!(keep(&mut board, n, 1).is_ok());
        board.look(n);
        let early = board.looks.pop_back().unwrap_or_default().1;
        board.look(n);
        let last = board.looks.pop_back().unwrap_or_default().1;
        assert!(board.looked(n, early, State::Gone.into()).is_none());
        let other = found(State::Changed, "a.pdf", now(Some("b2"), 9, 9));
        let told = board.looked(n, last, other).unwrap_or_default();
        assert_eq!(told["file"]["state"], "changed");
        assert_eq!(board.spaces().spaces[0].files[0].size, 2048);
        let handle = handle(n);
        assert!(board.change(Action::Seen { handle }).is_ok());
        let kept = &board.spaces().spaces[0].files[0];
        assert_eq!((kept.size, kept.mtime), (9, 9));
        assert_eq!(kept.fingerprint, Some("b2".repeat(32)));
    }

    #[test]
    fn a_space_of_another_version_or_window_is_left_alone() {
        for found in [Found::Newer, Found::Damaged] {
            let newer = matches!(found, Found::Newer);
            let mut board = Board::default();
            assert!(
                board.change(Action::Choose { space: 1 }).is_err(),
                "not read yet"
            );
            board.take(found);
            assert_eq!(board.closed, newer);
            assert_eq!(board.seen, None);
            assert_eq!(
                board.listing()["trouble"],
                if newer { "newer" } else { "damaged" }
            );
        }
    }
}
