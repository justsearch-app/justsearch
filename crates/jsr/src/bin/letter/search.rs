//! One coalescing worker, one prepared view per pinned snapshot. No scoring,
//! extraction, case conversion or token interpretation belongs to the window.
use crate::{
    desk::post,
    identity::{Item, Result, allowed_path, settings_for},
};
use jsr_api::gather::days::day_of;
use jsr_api::{
    Discovery, DiscoveryHit, DiscoveryPage, Metadata, Mine, Mode, PreparedDiscovery, Request,
    SearchIndex, SearchSession,
    looks::{Asked, LookSession},
};
use jsr_engine::LookOptions;
use jsr_sys::window::Port;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const PAGE: usize = 32;
/// How long the meaning model stays after the last search, so that the next search gets
/// its meaning results at once. Then its memory is given back.
const KEEP_MODEL: Duration = Duration::from_secs(5 * 60);
/// How long a search's meaning results may follow it; after that the line says meaning
/// is unavailable, as for a model that fails.
const MEANING_WAIT: Duration = Duration::from_secs(5);
const LOOK_AGAIN: Duration = Duration::from_millis(400);
/// The same for the pictures that look like the question; the picture model takes a second or
/// two to load.
const LOOKS_WAIT: Duration = Duration::from_secs(20);
/// How soon to look again whether the picture model has answered.
const SOON: Duration = Duration::from_millis(80);
/// A picture model that runs answers in about a tenth of a second, the search by meaning keeps
/// the thread for seconds: it begins after the pictures, or when they took this long.
const LOOKS_FIRST: Duration = Duration::from_millis(500);
const AT_ONCE: Duration = Duration::from_millis(20);
/// Pictures offered because of what they show, at most.
const ALIKE: usize = 24;
/// The engine's reason while the model starts beside a search answered by words.
const STARTING: &str = "meaning is starting";
// Publish a few complete, usable answers before formatting the rest of the
// screen. Navigation and scroll can then consume the same pinned ranking.
fn portion(from: usize, restore_selection: bool) -> usize {
    match (from, restore_selection) {
        (0, false) => 4,
        (4, _) => 8,
        (12, _) => PAGE - 12,
        _ => PAGE,
    }
}

/// Whether the question names pictures as the kind looked for, or the chosen file type does.
fn asks_for_pictures(q: &Query) -> bool {
    q.clues.pictures()
        || q.question
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| jsr_engine::kind_words::kinds(word).is_some_and(|k| k == ["picture"]))
            && !jsr_engine::plant("desktop-picture-question-unnoticed")
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    #[default]
    Files,
    Locations,
    Names,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub id: u32,
    pub question: String,
    pub scope: String,
    pub stamp: String,
    #[serde(default)]
    pub clues: crate::clues::Clues,
    #[serde(default)]
    pub route: Route,
    #[serde(default)]
    pub from: usize,
    #[serde(default)]
    pub restore_selection: bool,
    pub at: Option<String>,
    pub mode: Option<Mode>,
}

impl Query {
    fn empty(id: u32) -> Self {
        Self {
            id,
            question: String::new(),
            scope: String::new(),
            stamp: String::new(),
            clues: Default::default(),
            route: Default::default(),
            from: 0,
            restore_selection: false,
            at: None,
            mode: None,
        }
    }

    /// Whether this is [`Search::let_go`] and not a field somebody emptied, which has a number
    /// of its own.
    fn lets_go_of(&self, asked: u32) -> bool {
        self.id == asked && self.question.is_empty()
    }
}

type Ticket = (String, Item);

#[derive(Default)]
struct Tickets {
    active: HashMap<String, Item>,
    /// The files that could not be read, while their list stands in the settings.
    unread: HashMap<String, Item>,
    held: Option<(String, Item)>,
}

#[derive(Clone, Default)]
pub struct Rack(Arc<Mutex<Tickets>>, pub crate::shelf::Shelf);
impl Rack {
    fn tickets(&self) -> Result<MutexGuard<'_, Tickets>> {
        self.0
            .lock()
            .map_err(|_| "Search selections are unavailable.".into())
    }

    fn publish(&self, id: u32, first: bool, rows: Vec<Ticket>, latest: &AtomicU32) -> Result<()> {
        let mut tickets = self.tickets()?;
        if latest.load(Ordering::Acquire) != id {
            return Ok(());
        }
        if first {
            tickets.active.clear()
        }
        tickets.active.extend(rows);
        Ok(())
    }

    pub fn find(&self, key: &str) -> Result<Item> {
        // A file on the right side outlives the search it came from.
        if crate::shelf::is_handle(key) {
            return self.1.find(key);
        }
        let tickets = self.tickets()?;
        if let Some((id, item)) = &tickets.held
            && id == key
        {
            return Ok(item.clone());
        }
        tickets
            .active
            .get(key)
            .or_else(|| tickets.unread.get(key))
            .cloned()
            .ok_or_else(|| "That result has changed. Select it again.".into())
    }

    /// Beside a search's results, which come and go without them.
    pub fn keep_unread(&self, files: HashMap<String, Item>) -> Result<()> {
        self.tickets()?.unread = files;
        Ok(())
    }

    /// A file that lies open but is gone, for what the index still holds of it.
    pub fn lost(&self, key: &str) -> Result<Item> {
        self.1.lost(key)
    }

    pub fn hold(&self, key: Option<&str>) -> Result<()> {
        let item = key
            .map(|key| self.find(key).map(|item| (key.to_owned(), item)))
            .transpose()?;
        self.tickets()?.held = item;
        Ok(())
    }

    pub fn forget(&self) {
        if let Ok(mut tickets) = self.0.lock() {
            *tickets = Tickets::default()
        }
    }
}

#[derive(Default)]
struct Pending {
    job: Mutex<Option<Query>>,
    changed: Condvar,
    latest: AtomicU32,
    stopped: AtomicBool,
    /// The meaning model was removed: stop the kept one now.
    forget: AtomicBool,
    /// The person searches: the examples of the start page wait.
    typed: Arc<AtomicBool>,
}

/// What ended a wait of the worker.
enum Wait {
    Job(Box<Query>),
    /// Nothing asked for the time given.
    Quiet,
    /// The meaning model was removed.
    Forget,
    Stopped,
}

#[derive(Clone)]
pub struct Search(Arc<Pending>, crate::days::OwnDays);

impl Search {
    pub fn start(port: Port, programs: PathBuf, rack: Rack) -> std::io::Result<Self> {
        let pending = Arc::new(Pending::default());
        let worker = pending.clone();
        let days = crate::days::OwnDays::start(programs.clone())?;
        let own_days = days.clone();
        // What the cameras noted is read once, before the first search needs it. A search
        // reads what this could not.
        let photos = programs.clone();
        thread::Builder::new()
            .name("letter-photos".into())
            .spawn(move || {
                if let Ok(mine) = Mine::new(&photos)
                    && let Ok(index) = mine.open_recorded()
                    && let Ok(names) = index.names()
                {
                    let _ = names.photos();
                    if mine.look_options().is_some() {
                        let _ = names.looks();
                    }
                }
            })?;
        thread::Builder::new()
            .name("letter-search".into())
            .spawn(move || {
                // One meaning session for the window, kept across searches, cleared fields
                // and new index commits; it follows the person's model choice by itself.
                // The picture model likewise.
                let mut models = Models::default();
                let mut next = worker.next(&mut models);
                while let Some(mut q) = next.take() {
                    if q.question.trim().is_empty() {
                        next = worker.next(&mut models);
                        continue;
                    }
                    let pinned = Mine::of_scope(&programs, &q.scope)
                        .map_err(|e| e.to_string())
                        .and_then(|mine| {
                            settings_for(&mine, &q.scope)?;
                            let index = mine.open_recorded().map_err(|e| e.to_string())?;
                            Ok((mine, index))
                        });
                    let (mine, index) = match pinned {
                        Ok(pin) => pin,
                        Err(message) => {
                            worker.result(&port, q.id, Err(message));
                            next = worker.next(&mut models);
                            continue;
                        }
                    };
                    let mixed = index.discovery();
                    let mut view = View::new(&index, &mine, &mixed, &own_days);
                    let mut following: Option<Following> = None;
                    loop {
                        if worker.is_current(q.id) {
                            models.still(&q.question, || mine.look_options());
                            let model = models.meaning.get_or_insert_with(|| search_session(&mine));
                            let mut outcome = view.page(
                                &q,
                                &rack,
                                &worker,
                                model,
                                (&models.looks, &mut models.dates),
                            );
                            // A keystroke is answered by words; the meaning results follow
                            // once typing pauses, so a living model never slows typing.
                            let typed = q.from == 0 && q.mode.is_none();
                            let starting = typed
                                && outcome.as_ref().is_ok_and(|a| {
                                    a["content"]["fallback"] == STARTING
                                        || a["content"]["fallback"].is_null()
                                            && model.meaning_options().model.is_some()
                                });
                            if starting && let Ok(answer) = outcome.as_mut() {
                                answer["meaningFollows"] = json!(true);
                            }
                            let looking = q.from == 0
                                && q.route != Route::Names
                                && outcome.as_ref().is_ok_and(|a| a["alike"].is_null());
                            if (starting || looking && mine.look_options().is_some())
                                && let Ok(answer) = outcome.as_mut()
                            {
                                answer["follows"] = json!(true);
                            }
                            worker.result(&port, q.id, outcome);
                            if q.from == 0 {
                                let now = Instant::now();
                                following = (starting || looking).then(|| Following {
                                    asked: q.clone(),
                                    meaning: starting.then(|| now + MEANING_WAIT),
                                    looks: looking.then(|| now + LOOKS_WAIT),
                                    pause: LOOK_AGAIN,
                                    alone: None,
                                });
                            }
                        }
                        let follow = loop {
                            let Some(late) = following.as_mut() else {
                                break worker.next(&mut models);
                            };
                            if !worker.is_current(late.asked.id) {
                                following = None;
                                continue;
                            }
                            // Pages of the same search are served meanwhile; the look again
                            // waits for a quiet moment, so typing never waits for it.
                            match worker.wait(late.pause) {
                                // To let go can wait until what follows was shown.
                                Wait::Job(job) if job.lets_go_of(late.asked.id) => continue,
                                Wait::Job(job) => break Some(*job),
                                Wait::Stopped => break None,
                                Wait::Forget => {
                                    models.close();
                                    if late.meaning.take().is_some() {
                                        late.say_meaning(&port, false);
                                    }
                                    late.looks = None;
                                    settle(&mut following, |m| post(&port, m));
                                    continue;
                                }
                                Wait::Quiet => {}
                            }
                            if late.looks.is_some() {
                                models.looks.follow(mine.look_options());
                            }
                            let running = models.looks.running();
                            let turn = late.turn(Instant::now(), running, |question| {
                                models.looks.ask(question)
                            });
                            if turn.looks
                                && let Ok(looks) =
                                    view.looks(&late.asked, &rack, &worker, &models.looks)
                                && worker.is_current(late.asked.id)
                            {
                                post(&port, looks);
                            }
                            if let Some(until) = late.meaning.filter(|_| turn.meaning) {
                                let model =
                                    models.meaning.get_or_insert_with(|| search_session(&mine));
                                let ready = match view.meaning_answers(&late.asked, &worker, model)
                                {
                                    Some(false) if Instant::now() < until => None,
                                    ready => Some(ready == Some(true)),
                                };
                                if let Some(ready) = ready {
                                    late.meaning = None;
                                    if worker.is_current(late.asked.id) {
                                        late.say_meaning(&port, ready);
                                    }
                                }
                            }
                            settle(&mut following, |m| post(&port, m));
                        };
                        let Some(follow) = follow else {
                            break;
                        };
                        if follow.scope != q.scope
                            || follow.stamp != q.stamp
                            || follow.question.trim().is_empty()
                        {
                            // Leave no line saying that meaning results or pictures follow.
                            if let Some(late) = following.as_mut()
                                && worker.is_current(late.asked.id)
                            {
                                if late.meaning.take().is_some() {
                                    late.say_meaning(&port, false);
                                }
                                late.looks = None;
                                settle(&mut following, |m| post(&port, m));
                            }
                            next = Some(follow);
                            break;
                        }
                        if follow.route != q.route {
                            view.staged = None;
                            if let Some(model) = models.meaning.as_mut() {
                                let _ = model.close();
                                *model = search_session(&mine);
                            }
                        }
                        q = follow;
                    }
                }
                models.close();
            })?;
        Ok(Self(pending, days))
    }

    pub fn ask(&self, job: Query) {
        if let Ok(mut pending) = self.0.job.lock()
            && !self.0.stopped.load(Ordering::Acquire)
        {
            self.0.latest.store(job.id, Ordering::Release);
            if !job.question.trim().is_empty()
                && !jsr_engine::plant("desktop-search-beside-examples")
            {
                self.0.typed.store(true, Ordering::Release);
            }
            *pending = Some(job);
            self.0.changed.notify_one()
        }
    }

    /// The same question once, by words, on a way of its own: the search in use, its tickets and
    /// its models are not touched. What it found, and whether that fits.
    pub fn once(&self, programs: &std::path::Path, mut q: Query) -> Result<Value> {
        (q.from, q.at, q.mode) = (0, None, None);
        q.restore_selection = false;
        let mine = Mine::of_scope(programs, &q.scope).map_err(|e| e.to_string())?;
        settings_for(&mine, &q.scope)?;
        let index = mine.open_recorded().map_err(|e| e.to_string())?;
        let pending = Pending::default();
        pending.latest.store(q.id, Ordering::Release);
        let mixed = index.discovery();
        let mut dates = crate::opening::Dates::default();
        let answer = View::new(&index, &mine, &mixed, &self.1).page(
            &q,
            &Rack::default(),
            &pending,
            &mut SearchSession::default(),
            (&LookSession::default(), &mut dates),
        )?;
        let first = &answer["hits"][0];
        Ok(
            json!({"found":crate::waiting::fits(first),"lost":answer["nowhere"].as_array().map_or(0, Vec::len),"name":first["file"]["name"],"at":index.at()}),
        )
    }

    /// Set with each question; the examples of the start page look at it and set it back.
    pub fn typed(&self) -> Arc<AtomicBool> {
        self.0.typed.clone()
    }

    /// The meaning model was removed: the kept session stops now, not after its minutes.
    pub fn forget_model(&self) {
        if let Ok(_pending) = self.0.job.lock() {
            self.0.forget.store(true, Ordering::Release);
            self.0.changed.notify_one()
        }
    }

    /// The index of the last search is kept open for its next results, and with it all that was
    /// in it. An empty question lets go; whatever is asked next opens the index as it is then.
    pub fn let_go(&self) {
        if let Ok(mut pending) = self.0.job.lock()
            && pending.is_none()
            && !jsr_engine::plant("desktop-search-holds-the-index")
        {
            *pending = Some(Query::empty(self.0.latest.load(Ordering::Acquire)));
            self.0.changed.notify_one()
        }
    }

    pub fn cancel(&self) {
        if let Ok(mut pending) = self.0.job.lock() {
            self.0.latest.store(0, Ordering::Release);
            *pending = None;
        }
    }

    pub fn stop(&self) {
        self.1.stop();
        // Change the wait predicate under the same lock, so closing cannot
        // race with going to sleep. The atomic also disallows a late post.
        let mut pending = self.0.job.lock().unwrap_or_else(|e| e.into_inner());
        self.0.stopped.store(true, Ordering::Release);
        *pending = None;
        self.0.changed.notify_all();
    }
}

impl Pending {
    /// Wait for a job at most `within`.
    fn wait(&self, within: Duration) -> Wait {
        let Ok(mut next) = self.job.lock() else {
            return Wait::Stopped;
        };
        let until = Instant::now() + within;
        let forget = || {
            self.forget.load(Ordering::Acquire)
                && !jsr_engine::plant("desktop-model-outlives-removal")
        };
        while next.is_none() && !self.stopped.load(Ordering::Acquire) && !forget() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            next = match self.changed.wait_timeout(next, left) {
                Ok((guard, _)) => guard,
                Err(_) => return Wait::Stopped,
            };
        }
        if self.stopped.load(Ordering::Acquire) {
            Wait::Stopped
        } else if let Some(q) = next.take() {
            Wait::Job(Box::new(q))
        } else if forget() {
            self.forget.store(false, Ordering::Release);
            Wait::Forget
        } else {
            Wait::Quiet
        }
    }

    /// The next job. A kept meaning model stops after `KEEP_MODEL` without a search, when
    /// it is removed, and when the window closes.
    fn next(&self, models: &mut Models) -> Option<Query> {
        self.next_within(models, KEEP_MODEL)
    }

    fn next_within(&self, models: &mut Models, keep: Duration) -> Option<Query> {
        loop {
            let keep = if jsr_engine::plant("desktop-model-kept-forever") {
                Duration::from_secs(24 * 60 * 60)
            } else {
                keep
            };
            let within = if models.meaning.is_some() || models.looks.running() {
                keep
            } else {
                Duration::from_secs(24 * 60 * 60)
            };
            match self.wait(within) {
                Wait::Job(q) => return Some(*q),
                Wait::Stopped => return None,
                Wait::Quiet | Wait::Forget => {
                    models.close();
                }
            }
        }
    }

    fn is_current(&self, id: u32) -> bool {
        self.latest.load(Ordering::Acquire) == id && !self.stopped.load(Ordering::Acquire)
    }

    fn result(&self, port: &Port, id: u32, response: Result<Value>) {
        if self.is_current(id) {
            post(
                port,
                match response {
                    Ok(answer) => json!({"kind":"answer","id":id,"data":answer}),
                    Err(error) => json!({"kind":"searchError","id":id,"message":error}),
                },
            )
        }
    }
}

/// The programs kept between searches.
#[derive(Default)]
struct Models {
    meaning: Option<SearchSession>,
    looks: LookSession,
    dates: crate::opening::Dates,
}

impl Models {
    fn close(&mut self) {
        if let Some(mut model) = self.meaning.take() {
            let _ = model.close();
        }
        self.looks.close();
    }

    /// A question answered before is answered by looks again only while the model may be used.
    fn still(&mut self, question: &str, now: impl FnOnce() -> Option<LookOptions>) {
        if self.looks.known(question).is_some() && !jsr_engine::plant("desktop-looks-outlive-off") {
            self.looks.follow(now());
        }
    }
}

/// A search already answered by words, and until when each of the slower answers may follow.
struct Following {
    asked: Query,
    meaning: Option<Instant>,
    looks: Option<Instant>,
    pause: Duration,
    /// Until when the pictures have the thread for themselves, once they were asked for.
    alone: Option<Instant>,
}

/// What a quiet moment brings: the pictures have come, the search by meaning may run.
#[derive(Debug, PartialEq, Eq)]
struct Turn {
    looks: bool,
    meaning: bool,
}

impl Following {
    /// `running`: the picture model has been started before. One that starts only now takes
    /// longer than anyone should wait for it.
    fn turn(&mut self, now: Instant, running: bool, ask: impl FnOnce(&str) -> Asked) -> Turn {
        self.pause = LOOK_AGAIN;
        let mut come = false;
        let mut alone = false;
        if let Some(until) = self.looks {
            match ask(&self.asked.question) {
                Asked::Waiting if now < until => {
                    let first = running && !jsr_engine::plant("desktop-meaning-before-pictures");
                    let end =
                        *self
                            .alone
                            .get_or_insert(if first { now + LOOKS_FIRST } else { now });
                    alone = now < end || jsr_engine::plant("desktop-meaning-waits-for-pictures");
                    self.pause = if alone { AT_ONCE } else { SOON };
                }
                answer => {
                    self.looks = None;
                    come = answer == Asked::Ready;
                }
            }
        }
        Turn {
            looks: come,
            meaning: self.meaning.is_some() && !alone,
        }
    }

    fn say_meaning(&self, port: &Port, ready: bool) {
        post(
            port,
            json!({"kind":"meaning","id":self.asked.id,"ready":ready}),
        );
    }
}

/// Once nothing slower can follow a search any more, the page is told that it is over.
fn settle(following: &mut Option<Following>, send: impl FnOnce(Value)) {
    if let Some(late) = following
        && late.meaning.is_none()
        && (late.looks.is_none() || jsr_engine::plant("desktop-over-before-pictures"))
    {
        send(json!({"kind":"settled","id":late.asked.id}));
        *following = None;
    }
}

struct View<'a> {
    index: &'a SearchIndex,
    mine: &'a Mine,
    mixed: &'a Discovery<'a>,
    days: &'a crate::days::OwnDays,
    /// Those the present question began with: a list goes on in the order it has.
    own: Option<(u32, Arc<jsr_engine::OwnTimes>, bool)>,
    staged: Option<Staged<'a>>,
}

/// Keep the unread part of the first 32 locations for this exact question.
/// Beyond those locations, use the usual search on the pinned index.
struct Staged<'a> {
    key: RankKey,
    discovery: PreparedDiscovery<'a>,
}
/// The continuation is usable only under the exact question, chosen roots
/// and filter state that produced it, even if a caller reuses the same id.
struct RankKey {
    id: u32,
    question: String,
    scope: String,
    route: Route,
    clues: crate::clues::Clues,
}
impl RankKey {
    fn new(q: &Query) -> Self {
        Self {
            id: q.id,
            question: q.question.clone(),
            scope: q.scope.clone(),
            route: q.route,
            clues: q.clues.clone(),
        }
    }
    fn matches(&self, q: &Query) -> bool {
        self.id == q.id
            && self.question == q.question
            && self.scope == q.scope
            && self.route == q.route
            && (jsr_engine::plant("desktop-rank-forgets-filter") || self.clues == q.clues)
    }
}
impl Staged<'_> {
    fn matches(&self, q: &Query) -> bool {
        self.key.matches(q) && self.discovery.next_from() == Some(q.from)
    }
}

/// Each mail a row was found by gets the name that never means another one, however old the
/// list becomes; its number in the mailbox soon does.
fn name_mails(row: &mut Value, lines: &[jsr_engine::CitedLine]) {
    let found = lines.iter().flat_map(|line| &line.sources);
    let told = row["sources"].as_array_mut().into_iter().flatten();
    for (told, source) in told.zip(found) {
        if let jsr_engine::Location::Mail { print, .. } = &source.location
            && let Some(mail) = told["mail"].as_object_mut()
        {
            mail.insert("print".into(), json!(print));
        }
    }
}

/// Keep the clipped fragment, the match and its exact native source
/// together. Two evidence spans can belong to the same long line.
fn evidence(row: &mut Value, h: &jsr_api::Hit, cell_value: Option<&str>, quoted_cells: bool) {
    let told = row["lines"].as_array_mut().into_iter().flatten();
    for (data, line) in told.zip(&h.file.lines) {
        let focus = line
            .focus
            .and_then(|n| n.checked_sub(line.start))
            .filter(|&n| n < line.text.len() && line.text.is_char_boundary(n));
        data["matchedByte"] = json!(focus);
        // The stored excerpt may contain cells or comments that are missing from the
        // normal document view. Carry the reader's positive evidence, not a guess.
        if let Some(hidden) = &line.unseen {
            data["sourceVisibility"] = json!(if hidden.whole { "hidden" } else { "mixed" });
        }
        let linked = line
            .focus
            .and_then(|byte| {
                line.sources
                    .iter()
                    .find(|source| source.range.contains(&byte))
            })
            .or_else(|| line.sources.first());
        if h.found_by == Mode::Words
            && let Some(value) = cell_value
            && let Some(source) = linked
            && crate::worksheet::matches(value, line, source)
        {
            data["exactCell"] = json!(true);
        }
        if quoted_cells
            && h.file.kind == "xlsx"
            && h.found_by == Mode::Words
            && let Some(cells) = crate::worksheet::short_row(line)
        {
            data["cellRowClue"] = json!(cells);
        }
        // This hint describes this excerpt, never the whole file. For a PPTX
        // the reader records notes and review comments under the same reason.
        if h.file.kind == "pptx"
            && linked.is_some_and(|s| matches!(s.location, jsr_engine::Location::Slide(_)))
            && let Some(hidden) = &line.unseen
            && hidden.whole
            && hidden.why.len() == 1
        {
            if hidden.why.contains("not-in-view") {
                data["slideExcerpt"] = json!("notes-or-comments");
            } else if hidden.why.contains("hidden-slide") {
                data["slideExcerpt"] = json!("skipped-slide");
            }
        }
        data["sourceJump"] = json!(linked.map(|source| source.jump(&h.version)));
    }
}

/// A mailbox found by its name begins with the mail that happens to be its first: under a filter by
/// days that one is of any day, and in a Space perhaps not kept, so it is not shown.
fn hold_first_mail(row: &mut Value, some_mails: bool) {
    if some_mails
        && matches!(row["kind"].as_str(), Some("mbox" | "pst"))
        && !jsr_engine::plant("desktop-first-mail-of-any-day")
        && let Some(opening) = row["opening"].as_object_mut()
    {
        opening.remove("text");
    }
}

/// A mailbox found by its name in a Space where only mails of it lie shows those, the newest first, as if
/// the words had found them. False: none of them is asked for.
fn show_kept_mails(
    row: &mut Value,
    index: &SearchIndex,
    (folder, path): (&[u8], &[u8]),
    clues: &crate::clues::Clues,
) -> Result<bool> {
    let mut told = row["sources"].as_array().into_iter().flatten();
    if !matches!(row["kind"].as_str(), Some("mbox" | "pst"))
        || told.any(|source| source["mail"].is_object())
    {
        return Ok(true);
    }
    let Some(kept) = clues.kept_mails(folder, path) else {
        return Ok(true);
    };
    let name = |bytes: &[u8]| jsr_api::Name::Bytes(bytes.to_vec());
    let request = jsr_api::ReadRequest::new(Some(name(folder)), name(path));
    let all = jsr_api::mails(index, &request, jsr_engine::MailsAsked::Every);
    let all = all.map_err(|e| e.to_string())?.unwrap_or_default().mails;
    row["sources"] = kept_among(all, &kept, clues);
    Ok(row["sources"] != json!([]))
}

fn kept_among(
    all: Vec<jsr_engine::MailEntry>,
    kept: &[&str],
    clues: &crate::clues::Clues,
) -> Value {
    let mut mails: Vec<_> = (all.into_iter())
        .filter(|mail| {
            (kept.contains(&&*mail.print) || jsr_engine::plant("space-mailbox-by-its-name"))
                && clues.on_day(mail.date.as_deref())
        })
        .collect();
    mails.sort_by(|a, b| b.date.cmp(&a.date));
    let mails = mails.iter().take(20).map(|mail| {
        json!({"line":mail.lines.0,"mail":{"number":mail.number,"subject":mail.subject,
            "from":mail.from,"date":mail.date,"print":mail.print}})
    });
    mails.collect()
}

/// The day the file in this row is of. In a list by days that is the day it stands by there: a row
/// without one stands by the day it was changed. A mailbox shown without a mail stands by its last.
fn say_day(
    row: &mut Value,
    dates: &mut crate::opening::Dates,
    index: &jsr_engine::Index,
    (folder, path): (&[u8], &[u8]),
    (known, by_days): (&jsr_engine::OwnTimes, bool),
) -> Result<()> {
    let end = path.iter().rposition(|b| matches!(b, b'/' | b'\\'));
    let name = String::from_utf8_lossy(&path[end.map_or(0, |at| at + 1)..]);
    let kind = row["kind"].as_str().unwrap_or("").to_owned();
    // The mail that such a row shows says its day itself, or that it has none.
    let mut sources = row["sources"].as_array().into_iter().flatten();
    if matches!(&*kind, "mbox" | "pst") && sources.any(|source| source["mail"].is_object()) {
        return Ok(());
    }
    let said = dates.of(index, (folder, path), (&name, &kind))?;
    let place = index.recorded_folder(folder);
    let own = place.and_then(|f| known.get(&jsr_engine::place_key(f.id, path)));
    let own = own.map(|own| (own.first == own.last, day_of(own.last)));
    let plain = |day: &str| {
        let mut said = json!({"days":[day]});
        if jsr_api::gather::days::in_name(&name, day) {
            said["named"] = json!(true);
        }
        said
    };
    let day = if by_days {
        own.map(|(_, day)| match said["days"] == json!([day]) {
            true => said,
            false => plain(&day),
        })
    } else if !said.is_null() {
        Some(said)
    } else {
        // Too long to be read for its day while somebody types, or of a kind that has it in a field.
        own.filter(|(one, _)| *one && row["taken"].is_null())
            .map(|(_, day)| plain(&day))
            .filter(|_| !jsr_engine::plant("desktop-long-file-undated"))
    };
    if let Some(day) = day {
        row["dated"] = day;
    }
    Ok(())
}

fn location<'a>(hit: &'a DiscoveryHit<'_>) -> (&'a [u8], &'a [u8]) {
    match hit {
        DiscoveryHit::Reading(h) => (&h.file.folder_bytes, &h.file.path_bytes),
        DiscoveryHit::Name(h) => (&h.folder.path, &h.path),
    }
}

/// Whether a picture is here only for the meaning of the few words recognised on it. Where
/// pictures are found by what they show, such a one says little about what is on it.
fn only_meant(kind: &str, found_by: Mode, named: bool, looks: impl FnOnce() -> bool) -> bool {
    kind == "picture"
        && found_by == Mode::Meaning
        && (!named || jsr_engine::plant("desktop-named-picture-only-meant"))
        && (looks() || jsr_engine::plant("desktop-meant-without-the-model"))
}

/// Typing asks by words: a keystroke never waits for the meaning model. The window asks
/// again with meaning once typing pauses, and pages keep the mode of their first page.
fn asked_mode(q: &Query) -> Option<Mode> {
    match q.mode {
        None if q.from == 0 && !jsr_engine::plant("desktop-typing-waits-for-meaning") => {
            Some(Mode::Words)
        }
        mode => mode,
    }
}

fn search_session(mine: &Mine) -> SearchSession {
    mine.session(SearchSession::with_starting_model(Default::default()))
}

impl<'a> View<'a> {
    fn new(
        index: &'a SearchIndex,
        mine: &'a Mine,
        mixed: &'a Discovery<'a>,
        days: &'a crate::days::OwnDays,
    ) -> Self {
        Self {
            index,
            mine,
            mixed,
            days,
            own: None,
            staged: None,
        }
    }

    /// Whether the meaning model now answers `q`: asked again without publishing anything.
    /// `None` when the search cannot be asked again.
    fn meaning_answers(
        &self,
        q: &Query,
        pending: &Pending,
        session: &mut SearchSession,
    ) -> Option<bool> {
        let settings = settings_for(self.mine, &q.scope).ok()?;
        let mut request = Request::new(&q.question);
        request.n = 1;
        q.clues.apply(&mut request, &settings).ok()?;
        request.own = self.own.as_ref().map(|(_, times, _)| times.clone());
        let current = || pending.is_current(q.id);
        let mut prepared = self
            .mixed
            .prepare_typing(&request, session, q.route != Route::Locations, 1, current)
            .ok()??;
        let page = prepared.next_page(1, current).ok()??;
        match page.content.fallback.as_deref() {
            None => Some(true),
            Some(STARTING) => Some(false),
            Some(_) => None,
        }
    }

    /// One row's file under a ticket of its own; false where the folders chosen do not hold it.
    #[allow(clippy::too_many_arguments)]
    fn register(
        &self,
        q: &Query,
        part: &str,
        roots: &[jsr_settings::WorkingFolder<'_>],
        tickets: &mut Vec<Ticket>,
        row: &mut Value,
        (folder, path, version): (&[u8], &[u8], Option<&str>),
        frame: Option<u32>,
    ) -> Result<bool> {
        let item = Item {
            root: folder.to_vec(),
            path: path.to_vec(),
            version: version.map(str::to_owned),
            fingerprint: row["fingerprint"].as_str().map(str::to_owned),
            scope: q.scope.clone(),
            at: self.index.at().to_owned(),
            frame,
            listed: row["size"]
                .as_u64()
                .zip(row["changed"].as_str().map(str::to_owned)),
        };
        if !item.allowed(roots) {
            return Ok(false);
        }
        let ticket = format!("{}:{part}:{}", q.id, tickets.len());
        row["file"] = item.describe()?;
        // Opening needs a read version to compare the original with, but for what is played.
        let path = item.path()?;
        let known = row["has_record"] != false
            || row["outcome"] == "unread-kind" && crate::original::plays(&path);
        row["file"]["opens"] = json!(known && crate::original::opens(&path));
        row["file"]["plays"] = json!(known && crate::play::offered(&path));
        row["ticket"] = json!(ticket);
        tickets.push((ticket, item));
        Ok(true)
    }

    /// Pictures and videos that look like the question, none where the model has not answered it yet.
    fn alike(
        &self,
        q: &Query,
        looks: &LookSession,
        roots: &[jsr_settings::WorkingFolder<'_>],
        tickets: &mut Vec<Ticket>,
    ) -> Result<Vec<Value>> {
        let Some(direction) = looks.known(&q.question) else {
            return Ok(Vec::new());
        };
        let settings = settings_for(self.mine, &q.scope)?;
        let mut request = Request::new(&q.question);
        q.clues.apply(&mut request, &settings)?;
        request.own = self.own.as_ref().map(|(_, times, _)| times.clone());
        let names = self.mixed.recorded_names().map_err(|e| e.to_string())?;
        names.photos().map_err(|e| e.to_string())?;
        let page = names
            .alike(&request, direction, ALIKE)
            .map_err(|e| e.to_string())?;
        let mut answer: Value =
            serde_json::from_str(&page.json(&q.question)).map_err(|e| e.to_string())?;
        let mut rows = Vec::new();
        for (i, hit) in page.hits.iter().enumerate() {
            let mut row = answer["hits"][i].take();
            row["found_by"] = json!("name");
            row["alike"] = json!(true);
            row["changed"] = json!(hit.changed_at());
            let place = (hit.folder.path.as_slice(), hit.path.as_slice(), None);
            if self.register(
                q,
                "look",
                roots,
                tickets,
                &mut row,
                place,
                page.moments.get(&i).map(|at| at.frame),
            )? {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    /// The same as a message of its own, once the model has answered.
    fn looks(
        &self,
        q: &Query,
        rack: &Rack,
        pending: &Pending,
        looks: &LookSession,
    ) -> Result<Value> {
        let settings = settings_for(self.mine, &q.scope)?;
        let mut tickets = Vec::new();
        let rows = self.alike(
            q,
            looks,
            &jsr_settings::working_set(&settings),
            &mut tickets,
        )?;
        rack.publish(q.id, false, tickets, &pending.latest)?;
        Ok(json!({"kind":"looks","id":q.id,"at":self.index.at(),"rows":rows}))
    }

    /// The part of the ranking `q` asks for, and the rest of it where there is more.
    fn ranked(
        &self,
        q: &Query,
        request: &Request,
        roots: &[jsr_settings::WorkingFolder<'_>],
        (session, previous): (&mut SearchSession, Option<Staged<'a>>),
        current: impl Fn() -> bool + Copy,
    ) -> Result<(DiscoveryPage<'a, Arc<Metadata>>, Option<Staged<'a>>)> {
        let first = q.from == 0;
        // Refresh/undo/bookmark restoration still looks in the same full
        // original first portion, even when the ordinary front is split.
        let n = portion(q.from, q.restore_selection);
        let mut discovery = match previous.filter(|stage| stage.matches(q)) {
            Some(stage) => stage.discovery,
            None => self
                .mixed
                .prepare_typing(
                    request,
                    session,
                    q.route != Route::Locations,
                    if first { PAGE } else { n },
                    current,
                )
                .map_err(|e| e.to_string())?
                .ok_or("Replaced request.")?,
        };
        let mut page = discovery
            .next_page(n, current)
            .map_err(|e| e.to_string())?
            .ok_or("Replaced request.")?;
        // A stale saved listing can put the old, just removed places
        // ahead of all permitted ones. Keep the original first 32 in
        // view instead of demanding another click to see any result.
        if first
            && discovery.next_from().is_some()
            && page.hits.iter().all(|hit| {
                let (folder, path) = location(hit);
                !allowed_path(folder, path, roots)
            })
        {
            let tail = discovery
                .next_page(PAGE - n, current)
                .map_err(|e| e.to_string())?
                .ok_or("Replaced request.")?;
            page.hits.extend(tail.hits);
            page.groups.extend(tail.groups);
        }
        let rest = discovery.next_from().is_some().then(|| Staged {
            key: RankKey::new(q),
            discovery,
        });
        Ok((page, rest))
    }

    fn page(
        &mut self,
        q: &Query,
        rack: &Rack,
        pending: &Pending,
        session: &mut SearchSession,
        (looks, dates): (&LookSession, &mut crate::opening::Dates),
    ) -> Result<Value> {
        let current = || pending.is_current(q.id);
        dates.page();
        let previous_stage = self.staged.take();
        let mut next_stage = None;
        let settings = settings_for(self.mine, &q.scope)?;
        let roots = jsr_settings::working_set(&settings);
        if q.from > 0 && q.at.as_deref() != Some(self.index.at()) {
            return Err("Your files were read again. Search again for the latest results.".into());
        }
        if !q.clues.by_days() {
            self.own = None;
        } else if self
            .own
            .as_ref()
            .is_none_or(|(id, ..)| q.from == 0 && *id != q.id)
        {
            let (times, whole) = self.days.of(self.index.at(), current);
            self.own = Some((q.id, times, whole));
        }
        let own = self.own.as_ref().map(|(_, times, _)| times.clone());
        // Any other list says the days that are known by now, and waits for none.
        let known = own.clone();
        let known = known.unwrap_or_else(|| self.days.of(self.index.at(), || false).0);
        let known = (&*known, own.is_some());
        let mut tickets = Vec::new();
        let part = q.from.to_string();
        let mut register = |row: &mut Value,
                            folder: &[u8],
                            path: &[u8],
                            version: Option<&str>,
                            frame: Option<u32>|
         -> Result<bool> {
            self.register(
                q,
                &part,
                &roots,
                &mut tickets,
                row,
                (folder, path, version),
                frame,
            )
        };
        let mut kept = Vec::new();
        let mut hidden = false;
        let mut opening_words = crate::opening::BUDGET;
        let mut answer: Value;
        let len;
        let mut request = Request::new(&q.question);
        request.n = PAGE;
        request.from = q.from;
        request.at = q.at.clone();
        request.mode = asked_mode(q);
        q.clues.apply(&mut request, &settings)?;
        request.own = own.clone();
        request.apart = true;
        if q.route == Route::Names {
            let names = self.mixed.recorded_names().map_err(|e| e.to_string())?;
            request.mode = Some(Mode::Words);
            let page = names.filtered(&request).map_err(|e| e.to_string())?;
            if !current() {
                return Err("Replaced request.".into());
            }
            names.photos().map_err(|e| e.to_string())?;
            answer = serde_json::from_str(&page.json(&q.question)).map_err(|e| e.to_string())?;
            len = page.hits.len();
            for (i, hit) in page.hits.iter().enumerate() {
                let mut row = answer["hits"][i].take();
                row["found_by"] = json!("name");
                if crate::opening::has(hit.has_record, &hit.path) && current() {
                    row["opening"] = crate::opening::of(
                        self.index.index(),
                        &hit.folder.path,
                        &hit.path,
                        &mut opening_words,
                    )?;
                    hold_first_mail(&mut row, q.clues.some_mails());
                }
                row["changed"] = json!(hit.changed_at());
                if current() {
                    let place = (hit.folder.path.as_slice(), hit.path.as_slice());
                    if !show_kept_mails(&mut row, self.index, place, &q.clues)? {
                        continue;
                    }
                    say_day(&mut row, dates, self.index.index(), place, known)?;
                }
                if register(&mut row, &hit.folder.path, &hit.path, None, None)? {
                    kept.push(row)
                } else {
                    hidden = true
                }
            }
        } else {
            let (page, rest) =
                self.ranked(q, &request, &roots, (session, previous_stage), current)?;
            next_stage = rest;
            if q.from > 0 && q.mode != Some(page.content.mode) {
                return Err("Search by meaning was switched. Search again.".into());
            }
            if !current() {
                return Err("Replaced request.".into());
            }
            answer = serde_json::from_str(&page.json(&q.question)).map_err(|e| e.to_string())?;
            answer["nowhere"] = json!(page.nowhere);
            answer["less"] = json!(page.less);
            answer["wordStarts"] = json!(page.word_starts);
            answer["wordForms"] = json!(page.word_forms);
            if !page.word_spellings.is_empty() {
                answer["wordSpellings"] = json!(page.word_spellings);
            }
            if !page.word_corrections.is_empty() {
                answer["wordCorrections"] = json!(page.word_corrections);
            }
            len = page.hits.len();
            let quoted_cells = jsr_engine::without_phrase_quotes(&q.question).is_some();
            let cell_value = crate::worksheet::literal(&q.question, quoted_cells);
            let by_looks = std::cell::OnceCell::new();
            for (i, (hit, group)) in page.hits.iter().zip(&page.groups).enumerate() {
                let mut row = answer["hits"][i].take();
                if let DiscoveryHit::Reading(h) = hit {
                    name_mails(&mut row, &h.file.lines);
                    evidence(&mut row, h, cell_value, quoted_cells);
                }
                let (folder, path) = location(hit);
                if let DiscoveryHit::Reading(h) = hit
                    && h.file.kind == "picture"
                    && let Some(photo) = self.mixed.photo_of(folder, path)
                {
                    row["taken"] = json!(photo.taken());
                    row["near"] = json!(photo.near());
                }
                if let DiscoveryHit::Reading(h) = hit
                    && only_meant(&h.file.kind, h.found_by, group.named, || {
                        *by_looks.get_or_init(|| self.mine.look_options().is_some())
                    })
                {
                    row["meant"] = json!(true);
                }
                if group.less {
                    row["less"] = json!(true);
                }
                let no_line = match hit {
                    DiscoveryHit::Reading(h) => h.file.lines.is_empty(),
                    DiscoveryHit::Name(h) => crate::opening::has(h.has_record, path),
                };
                if no_line && current() {
                    row["opening"] =
                        crate::opening::of(self.index.index(), folder, path, &mut opening_words)?;
                    hold_first_mail(&mut row, q.clues.some_mails());
                }
                if current() {
                    if !show_kept_mails(&mut row, self.index, (folder, path), &q.clues)? {
                        continue;
                    }
                    say_day(&mut row, dates, self.index.index(), (folder, path), known)?;
                }
                let version = match hit {
                    DiscoveryHit::Reading(h) => Some(h.version.as_str()),
                    DiscoveryHit::Name(h) => {
                        row["changed"] = json!(h.changed_at());
                        group.representative.as_ref().map(|r| r.version.as_str())
                    }
                };
                if !register(&mut row, folder, path, version, None)? {
                    hidden = true;
                    continue;
                }
                let mut copies = Vec::new();
                for (j, copy) in group.copies.iter().enumerate() {
                    let mut member = row["copies"][j].take();
                    if register(
                        &mut member,
                        &copy.folder,
                        &copy.path,
                        Some(&copy.version),
                        None,
                    )? {
                        copies.push(member);
                    } else {
                        hidden = true
                    }
                }
                row["copies"] = Value::Array(copies);
                kept.push(row);
            }
        }
        settings_for(self.mine, &q.scope)?;
        // A possible button for an already empty exact query. Preparing its
        // text does not issue another search or change either matcher.
        if q.route != Route::Names
            && q.from == 0
            && answer["total"] == 0
            && answer["names_searched"] == false
            && answer["content"]["question_cut"] == false
            && q.question.len() <= 2048
            && let Some(words) = jsr_engine::without_phrase_quotes(&q.question)
        {
            answer["withoutQuotes"] = json!(words);
        }
        // "fotos von august": the window gives such an answer to its pictures alone.
        if q.from == 0 && asks_for_pictures(q) {
            answer["pictures"] = json!(true);
        }
        if q.from == 0 {
            answer["little"] = json!(jsr_api::little_words(&q.question));
        }
        if own.is_some() {
            answer["daysFollow"] = json!(self.own.as_ref().is_some_and(|(.., whole)| !whole));
        }
        answer["hits"] = Value::Array(kept);
        answer["withheld"] = json!(hidden);
        answer["next"] = json!(q.from + len);
        answer["more"] =
            json!(len > 0 && answer["total"].as_u64().unwrap_or(0) > (q.from + len) as u64);
        // The picture model has answered this question before: its pictures come at once.
        if q.from == 0 && q.route != Route::Names && looks.known(&q.question).is_some() {
            answer["alike"] = Value::Array(self.alike(q, looks, &roots, &mut tickets)?);
        }
        if !current() {
            return Err("Replaced request.".into());
        }
        rack.publish(q.id, q.from == 0, tickets, &pending.latest)?;
        self.staged = next_stage;
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn changes_to_filters_or_current_folders_invalidate_a_prepared_ranking() -> Result<()> {
        let q = |clues: Value, scope: &str| {
            serde_json::from_value::<Query>(json!({
              "id":4,"from":8,"question":"tide","scope":scope,"stamp":"index-1","clues":clues,
            }))
            .map_err(|e| e.to_string())
        };
        let kept = q(json!({"kind":"slides","without":"draft"}), "root-1")?;
        let key = RankKey::new(&kept);
        assert!(key.matches(&kept));
        for other in [
            q(json!({"kind":"pdf","without":"draft"}), "root-1")?,
            q(json!({"kind":"slides"}), "root-1")?,
            q(json!({"kind":"slides","without":"draft"}), "root-2")?,
        ] {
            assert!(!key.matches(&other));
        }
        Ok(())
    }

    #[test]
    fn the_first_ranking_fills_without_gaps_and_restoration_sees_all_original_rows() {
        let front = portion(0, false);
        assert!((2..8).contains(&front));
        let visible = front + portion(front, false);
        assert!((10..PAGE).contains(&visible));
        assert_eq!(visible + portion(visible, false), PAGE);
        assert_eq!(portion(PAGE, false), PAGE);
        assert_eq!(portion(0, true), PAGE);
    }

    #[test]
    fn a_row_says_the_same_day_in_every_list_also_of_a_file_too_long_to_read()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use jsr_engine::{Engine, GeneratedSource, Index, Options, OwnTime, OwnTimes, place_key};
        use jsr_store::{Reader, memory::MemoryDisk};

        let disk = Arc::new(MemoryDisk::new());
        let source = GeneratedSource {
            files: 1,
            changed: 0,
        };
        Engine::on_disk(disk.clone(), Options::default())?.run(
            &["root".into()],
            &source,
            &mut std::io::sink(),
        )?;
        let index = Index::reader(Reader::open(disk, Options::default().store())?)?;
        let path = b"00000000/00000000.txt";
        let folder = index.recorded_folder(b"root").ok_or("no folder")?.id;
        let noon = |day: i128| day * 86_400_000_000_000 + 43_200_000_000_000;
        let of = |first, last| {
            let (first, last) = (noon(first), noon(last));
            let own = OwnTime {
                first,
                last,
                alone: false,
            };
            OwnTimes::from([(place_key(folder, path), own)])
        };
        // No words are left to be read for this page.
        let mut dates = crate::opening::Dates::default();
        let mut day = |row: Value, known: &OwnTimes, by_days| -> Result<Value> {
            let mut row = row;
            say_day(
                &mut row,
                &mut dates,
                &index,
                (b"root", path),
                (known, by_days),
            )?;
            Ok(row["dated"].take())
        };
        let june = json!({"days":["2024-06-06"]});
        let one = of(19_880, 19_880);
        assert_eq!(day(json!({"kind":"text"}), &one, false)?, june);
        assert_eq!(day(json!({"kind":"text"}), &one, true)?, june);
        // Not known yet: such a row stands by the day it was changed.
        assert!(day(json!({"kind":"text"}), &OwnTimes::new(), true)?.is_null());
        // A photo says when it was taken in its own words.
        let photo = json!({"kind":"picture","taken":"2024-06-06"});
        assert!(day(photo.clone(), &one, false)?.is_null());
        assert_eq!(day(photo, &one, true)?, june);
        // A mailbox is of many days. Where it is shown without a mail it stands by its last.
        let many = of(18_000, 19_880);
        assert!(day(json!({"kind":"mbox"}), &many, false)?.is_null());
        assert_eq!(day(json!({"kind":"mbox"}), &many, true)?, june);
        let mail = json!({"kind":"mbox","sources":[{"mail":{"number":1}}]});
        assert!(day(mail, &many, true)?.is_null());
        let words = |kind, in_days| {
            let mut row = json!({"kind":kind,"opening":{"outcome":"full","text":"First mail"}});
            hold_first_mail(&mut row, in_days);
            (
                row["opening"]["text"].is_string(),
                row["opening"]["outcome"].is_string(),
            )
        };
        assert_eq!(words("mbox", true), (false, true));
        assert_eq!(
            (words("mbox", false), words("text", true)),
            ((true, true), (true, true))
        );
        Ok(())
    }

    #[test]
    fn each_mail_of_a_row_has_the_name_that_stays_its_own() {
        let mail = |number: usize, print: &str| jsr_engine::Location::Mail {
            number,
            subject: "Swifts".into(),
            from: String::new(),
            date: None,
            attachment: None,
            print: print.into(),
        };
        let line = |sources: Vec<jsr_engine::Location>| jsr_engine::CitedLine {
            sources: sources
                .into_iter()
                .map(|location| jsr_engine::SourceSpan {
                    range: 0..1,
                    location,
                })
                .collect(),
            start: 0,
            focus: None,
            line: 1,
            text: String::new(),
            offset: None,
            unseen: None,
        };
        let lines = [
            line(vec![mail(3, "a3"), jsr_engine::Location::Text]),
            line(vec![]),
            line(vec![mail(4, "b4")]),
        ];
        let mut row = json!({"sources":[{"mail":{"number":3}},{"line":2},{"mail":{"number":4}}]});
        name_mails(&mut row, &lines);
        assert_eq!(
            row["sources"],
            json!([{"mail":{"number":3,"print":"a3"}},{"line":2},{"mail":{"number":4,"print":"b4"}}])
        );
    }

    #[test]
    fn a_mailbox_found_by_its_name_in_a_space_shows_the_mails_kept_of_it() {
        let mail = |number: u64, date: Option<&str>| jsr_engine::MailEntry {
            number,
            subject: format!("Mail {number}"),
            from: String::new(),
            date: date.map(str::to_owned),
            lines: (number as usize, number as usize),
            words: 0,
            print: format!("p{number}"),
        };
        let shown = |clues: &str, kept: &[&str]| -> Vec<u64> {
            let clues = serde_json::from_str(clues).unwrap();
            let all = vec![
                mail(1, Some("2024-04-10")),
                mail(2, Some("2024-06-20")),
                mail(3, None),
                mail(4, Some("2024-06-12")),
            ];
            let told = kept_among(all, kept, &clues);
            let told = told.as_array().unwrap().iter();
            told.map(|one| one["mail"]["number"].as_u64().unwrap())
                .collect()
        };
        assert_eq!(shown(r#"{"space":3}"#, &["p4"]), [4]);
        assert_eq!(shown(r#"{"space":3}"#, &["p3", "p1", "p4"]), [4, 1, 3]);
        assert_eq!(shown(r#"{"space":3}"#, &["gone"]), [0; 0]);
        let june = r#"{"space":3,"start":"2024-06-01","end":"2024-06-12"}"#;
        assert_eq!(shown(june, &["p1", "p2", "p3", "p4"]), [4, 3]);
        // Only a mailbox of which single mails lie there is asked at all.
        let file = |mail: Option<&str>| jsr_engine::ChosenFile {
            folder: b"/a".to_vec(),
            path: b"Box.mbox".to_vec(),
            mail: mail.map(str::to_owned),
        };
        let mut clues: crate::clues::Clues = serde_json::from_str(r#"{"space":3}"#).unwrap();
        clues.among(vec![file(Some("p4")), file(Some("p1"))]);
        let of = |clues: &crate::clues::Clues, path: &[u8]| {
            let kept = clues.kept_mails(b"/a", path);
            kept.map(|kept| kept.iter().map(|one| one.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(
            of(&clues, b"Box.mbox"),
            Some(vec!["p4".into(), "p1".into()])
        );
        clues.among(vec![file(Some("p4")), file(None)]);
        assert_eq!(of(&clues, b"Box.mbox"), None);
    }

    fn job(id: u32) -> Query {
        serde_json::from_value(json!({"id": id, "question": "q", "scope": "s", "stamp": "one"}))
            .unwrap()
    }

    #[test]
    fn a_question_tells_the_examples_of_the_start_page_to_wait_and_an_emptied_field_does_not() {
        let search = Search(Arc::default(), Default::default());
        let typed = search.typed();
        search.ask(Query {
            question: " ".into(),
            ..job(1)
        });
        assert!(!typed.load(Ordering::Acquire));
        search.ask(job(2));
        assert!(typed.load(Ordering::Acquire));
    }

    /// Runs `next_within` beside `meanwhile`, and says whether the session was still kept
    /// when the next job came.
    fn kept_after(keep: Duration, meanwhile: impl FnOnce(&Search)) -> bool {
        let pending = Arc::new(Pending::default());
        let search = Search(pending.clone(), Default::default());
        let waiter = thread::spawn(move || {
            let mut models = Models {
                meaning: Some(SearchSession::default()),
                ..Models::default()
            };
            let q = pending.next_within(&mut models, keep);
            assert_eq!(q.map(|q| q.id), Some(7));
            models.meaning.is_some()
        });
        thread::sleep(Duration::from_millis(50));
        meanwhile(&search);
        thread::sleep(Duration::from_millis(250));
        search.ask(job(7));
        waiter.join().unwrap()
    }

    #[test]
    fn the_meaning_model_is_kept_between_searches_and_stops_after_its_quiet_minutes() {
        assert!(
            kept_after(Duration::from_secs(60), |_| {}),
            "kept while searches follow"
        );
        assert!(
            !kept_after(Duration::from_millis(100), |_| {}),
            "stopped after its time without a search"
        );
    }

    #[test]
    fn a_keystroke_is_asked_by_words_and_the_window_asks_meaning_itself() {
        let q = |more: Value| {
            let mut v = json!({"id": 1, "question": "q", "scope": "s", "stamp": "one"});
            v.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            serde_json::from_value::<Query>(v).unwrap()
        };
        assert_eq!(asked_mode(&q(json!({}))), Some(Mode::Words), "a keystroke");
        assert_eq!(
            asked_mode(&q(json!({"mode": "both"}))),
            Some(Mode::Both),
            "asked again when typing paused"
        );
        assert_eq!(
            asked_mode(&q(json!({"from": 4, "mode": "words"}))),
            Some(Mode::Words),
            "a later page keeps its first page's mode"
        );
        assert_eq!(
            asked_mode(&q(json!({"mode": "meaning"}))),
            Some(Mode::Meaning)
        );
    }

    #[test]
    fn a_question_or_a_chosen_type_can_ask_for_pictures() {
        let asks = |question: &str, kind: Value| {
            asks_for_pictures(
                &serde_json::from_value::<Query>(json!({
                    "id": 1, "question": question, "scope": "s", "stamp": "one", "clues": {"kind": kind}
                }))
                .unwrap(),
            )
        };
        for question in ["fotos von august", "photos from bristol", "Bilder 2024"] {
            assert!(asks(question, Value::Null), "{question}");
        }
        assert!(asks("bristol", json!("pictures")));
        for question in ["bristol", "rechnung", "fotograf vertrag"] {
            assert!(!asks(question, Value::Null), "{question}");
        }
    }

    #[test]
    fn a_picture_counts_as_only_meant_where_nothing_else_finds_it_and_looks_are_on() {
        assert!(only_meant("picture", Mode::Meaning, false, || true));
        assert!(!only_meant("picture", Mode::Meaning, false, || false));
        assert!(!only_meant("picture", Mode::Meaning, true, || true));
        assert!(!only_meant("picture", Mode::Both, false, || true));
        assert!(!only_meant("picture", Mode::Words, false, || true));
        assert!(!only_meant("pdf", Mode::Meaning, false, || true));
    }

    #[test]
    fn a_question_known_before_is_not_answered_by_looks_once_they_are_off() {
        let nowhere = PathBuf::from("/nowhere");
        let options = LookOptions {
            model: nowhere.clone(),
            runtime: nowhere.clone(),
            runner: nowhere,
            threads: 1,
        };
        let mut models = Models::default();
        models.looks.follow(Some(options.clone()));
        models
            .looks
            .remember("boot", [0.0; jsr_api::looks::DIMENSIONS]);
        models.still("boot", || Some(options.clone()));
        assert!(models.looks.known("boot").is_some());
        models.still("boot", || None);
        assert!(models.looks.known("boot").is_none());
    }

    #[test]
    fn pictures_that_come_in_time_are_shown_before_the_search_by_meaning_begins() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let late = || Following {
            asked: serde_json::from_value(
                json!({"id": 1, "question": "toy tram", "scope": "s", "stamp": "one"}),
            )
            .unwrap(),
            meaning: Some(at(5000)),
            looks: Some(at(20_000)),
            pause: LOOK_AGAIN,
            alone: None,
        };
        let turn = |looks, meaning| Turn { looks, meaning };
        // They come after a tenth of a second.
        let mut one = late();
        assert_eq!(
            one.turn(at(400), true, |_| Asked::Waiting),
            turn(false, false)
        );
        assert!(
            one.pause <= Duration::from_millis(20),
            "looked for again at once"
        );
        assert_eq!(one.turn(at(500), true, |_| Asked::Ready), turn(true, true));
        // They don't: half a second, and meaning begins while they are still looked for.
        let mut one = late();
        assert_eq!(
            one.turn(at(400), true, |_| Asked::Waiting),
            turn(false, false)
        );
        assert_eq!(
            one.turn(at(890), true, |_| Asked::Waiting),
            turn(false, false)
        );
        assert_eq!(
            one.turn(at(900), true, |_| Asked::Waiting),
            turn(false, true)
        );
        assert_eq!(one.turn(at(3000), true, |_| Asked::Ready), turn(true, true));
        assert_eq!(
            one.turn(at(3400), true, |_| Asked::Waiting),
            turn(false, true)
        );
        assert_eq!(one.pause, LOOK_AGAIN, "not asked for a second time");
        // Without a picture model, and with one that starts only now, meaning waits for nothing.
        let mut one = late();
        assert_eq!(
            one.turn(at(400), false, |_| Asked::Never),
            turn(false, true)
        );
        assert_eq!(one.pause, LOOK_AGAIN);
        let mut one = late();
        assert_eq!(
            one.turn(at(400), false, |_| Asked::Waiting),
            turn(false, true)
        );
        assert_eq!(
            one.turn(at(480), true, |_| Asked::Waiting),
            turn(false, true)
        );
        // A letter typed meanwhile ends the wait.
        let pending = Arc::new(Pending::default());
        Search(pending.clone(), Default::default()).ask(late().asked);
        assert!(matches!(
            pending.wait(Duration::from_secs(60)),
            Wait::Job(_)
        ));
    }

    #[test]
    fn a_search_is_over_only_when_neither_meaning_nor_pictures_can_follow() {
        let soon = Some(Instant::now() + Duration::from_secs(5));
        for (meaning, looks, over) in [
            (soon, soon, false),
            (soon, None, false),
            (None, soon, false),
            (None, None, true),
        ] {
            let mut following = Some(Following {
                asked: job(7),
                meaning,
                looks,
                pause: LOOK_AGAIN,
                alone: None,
            });
            let mut told = Vec::new();
            for _ in 0..2 {
                settle(&mut following, |m| told.push(m));
            }
            let said = if over {
                vec![json!({"kind":"settled","id":7})]
            } else {
                vec![]
            };
            assert_eq!(told, said);
            assert_eq!(following.is_none(), over);
        }
    }

    #[test]
    fn a_removed_meaning_model_stops_at_once() {
        assert!(!kept_after(Duration::from_secs(60), Search::forget_model));
    }

    /// Keystroke times by words alone, with the meaning model starting at the first
    /// keystroke (as after a quiet time), and with the model kept from an earlier search.
    /// `JSR_TYPING_INDEX=<index> JSR_TYPING_MODEL=<model folder> JSR_TYPING_PROGRAMS=<folder
    /// with jsr-embed and the runtime> cargo test --release ... measure_typing_with_a_kept_model
    /// -- --ignored --nocapture`
    #[test]
    #[ignore = "measures on a large index with the meaning model"]
    fn measure_typing_with_a_kept_model() {
        let (Ok(dir), Ok(model), Ok(programs)) = (
            std::env::var("JSR_TYPING_INDEX"),
            std::env::var("JSR_TYPING_MODEL"),
            std::env::var("JSR_TYPING_PROGRAMS"),
        ) else {
            return;
        };
        let index = SearchIndex::open(std::path::Path::new(&dir)).unwrap();
        let mixed = index.discovery();
        let programs = PathBuf::from(programs);
        let options = || jsr_engine::MeaningOptions {
            model: Some(model.clone().into()),
            runner: Some(programs.join("jsr-embed")),
            runtime: Some(programs.join("libonnxruntime.so.1.31.1")),
            threads: 1,
        };
        let questions = ["kontoauszug sparkasse", "rechnung telekom", "urlaub fotos"];
        let typing = |session: &mut SearchSession, mode: Option<Mode>| {
            let mut times = Vec::new();
            let mut first = Vec::new();
            for question in questions {
                for end in 1..=question.len() {
                    let mut request = Request::new(&question[..end]);
                    request.n = PAGE;
                    request.mode = mode;
                    let t = Instant::now();
                    let fallback = mixed
                        .prepare_typing(&request, session, true, 4, || true)
                        .unwrap()
                        .and_then(|mut d| d.next_page(4, || true).unwrap())
                        .map(|p| p.content.fallback.clone());
                    times.push(t.elapsed());
                    if end == 1 {
                        first.push((t.elapsed(), fallback));
                    }
                }
            }
            (times, first)
        };
        let summary = |mut t: Vec<Duration>| {
            t.sort();
            format!(
                "median {:?}, 90% {:?}, max {:?}",
                t[t.len() / 2],
                t[t.len() * 9 / 10],
                t[t.len() - 1]
            )
        };
        let _ = typing(&mut SearchSession::default(), None);
        let (words, first) = typing(&mut SearchSession::default(), Some(Mode::Words));
        eprintln!("words alone:            {}", summary(words));
        eprintln!("  first keystroke of each question: {first:?}");
        let mut starting = SearchSession::with_starting_model(options());
        let (times, first) = typing(&mut starting, None);
        eprintln!("model starting at once: {}", summary(times));
        eprintln!("  first keystroke of each question: {first:?}");
        thread::sleep(Duration::from_secs(5));
        let (kept, first) = typing(&mut starting, None);
        eprintln!("model kept:             {}", summary(kept));
        eprintln!("  first keystroke of each question: {first:?}");
        let _ = starting.close();
    }

    #[test]
    fn what_a_search_holds_is_let_go_and_no_question_is_lost_by_it() -> Result<()> {
        let pending = Arc::new(Pending::default());
        let search = Search(pending.clone(), Default::default());
        let asked = |id: u32| {
            serde_json::from_value::<Query>(json!({
                "id": id, "question": "tide", "scope": "mine", "stamp": "one"
            }))
            .map_err(|e| e.to_string())
        };
        let next = || match pending.wait(Duration::ZERO) {
            Wait::Job(q) => Some(*q),
            _ => None,
        };
        search.ask(asked(7)?);
        search.let_go();
        assert_eq!(next().map(|q| q.question).as_deref(), Some("tide"));
        // Its answer is out and its index still open: an empty question ends that, under the
        // same number, so that nothing on the page counts as outdated.
        search.let_go();
        let end = next().ok_or("the index is still held")?;
        assert!(end.question.is_empty() && end.lets_go_of(7) && pending.is_current(7));
        assert!(!asked(7)?.lets_go_of(7) && !Query::empty(8).lets_go_of(7));
        Ok(())
    }

    #[test]
    fn stopped_worker_wakes_and_does_not_accept_another_query() -> Result<()> {
        let pending = Arc::new(Pending::default());
        let search = Search(pending.clone(), Default::default());
        let (ready, starting) = mpsc::channel();
        let (done, stopped) = mpsc::channel();
        let waiter = {
            let pending = pending.clone();
            thread::spawn(move || {
                ready.send(()).unwrap();
                done.send(pending.next(&mut Models::default()).is_none())
                    .unwrap();
            })
        };
        starting.recv_timeout(Duration::from_secs(5)).unwrap();
        search.stop();
        assert!(stopped.recv_timeout(Duration::from_secs(5)).unwrap());
        waiter.join().unwrap();

        let late = serde_json::from_value(json!({
            "id": 1, "question": "late", "scope": "unchanged", "stamp": "one"
        }))
        .map_err(|e| e.to_string())?;
        search.ask(late);
        assert!(pending.job.lock().unwrap().is_none());
        assert!(!pending.is_current(1));
        Ok(())
    }
}
