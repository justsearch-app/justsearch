//! Playing a video or a recording in the window. Each open file that can be played has one worker
//! here; only one of them plays at a time. The window asks by handle and number, never by a place,
//! and gets finished pictures and bare sound (`jsr_scans::playing`), a part each time it asks.
use crate::{
    desk::post,
    identity::Item,
    original::{Listed, to_play},
    search::Rack,
    support::{MISSING, program},
    views::within,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use jsr_scans::{
    film,
    playing::{self, About, Failed, Playing, Source},
};
use jsr_sys::window::{Original, Port};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::Duration,
};

/// Files with a worker at once: those that are open in the window, and some on their way.
const PLAYERS: usize = 12;
/// Parts the window can ask for before it got one.
const ASKED: u32 = 8;
/// A drive that is gone may never answer.
const LOOK: Duration = Duration::from_secs(8);
/// What plays the file is started for the first time, maybe on a computer that has much to do.
const BEGIN: Duration = Duration::from_secs(30);
const AWAY: &str = "This file can’t be reached. Check its drive.";
const CHANGED: &str = "This file has changed. Search again to play it.";
const NOT_HERE: &str = "This can’t be played here";
const SHUT_IN: &str = "This computer does not let its reader be shut in.";
const BUSY: &str = "Too many files are open. Close one first.";

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Ask {
    Open {
        player: u32,
        handle: String,
    },
    /// The picture at a second, while nothing plays.
    Still {
        player: u32,
        at: f64,
    },
    /// Plays from a second on. What was asked of an earlier run is forgotten.
    Start {
        player: u32,
        run: u32,
        at: f64,
        /// How many dots of the screen its picture is wide there.
        wide: u32,
    },
    More {
        player: u32,
        run: u32,
    },
    Stop {
        player: u32,
    },
    Close {
        player: u32,
    },
}

#[derive(Default)]
struct Wishes {
    still: Option<f64>,
    start: Option<(u32, f64, u32)>,
    /// The run that parts are asked of, and how many.
    more: (u32, u32),
    stop: bool,
    closed: bool,
}

enum Wish {
    Still(f64),
    Start(u32, f64, u32),
    More(u32),
    Stop,
}

impl Wishes {
    fn next(&mut self) -> Option<Wish> {
        if std::mem::take(&mut self.stop) {
            return Some(Wish::Stop);
        }
        if let Some((run, at, wide)) = self.start.take() {
            return Some(Wish::Start(run, at, wide));
        }
        if self.more.1 > 0 {
            self.more.1 -= 1;
            return Some(Wish::More(self.more.0));
        }
        self.still.take().map(Wish::Still)
    }
    fn halt(&mut self) {
        self.start = None;
        self.more.1 = 0;
        self.stop = true;
    }
}

#[derive(Default)]
struct Desk {
    wishes: Mutex<Wishes>,
    changed: Condvar,
}
impl Desk {
    fn lock(&self) -> MutexGuard<'_, Wishes> {
        self.wishes.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn wish(&self, change: impl FnOnce(&mut Wishes)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }
    fn next(&self) -> Option<Wish> {
        let mut wishes = self.lock();
        loop {
            if wishes.closed {
                return None;
            }
            if let Some(wish) = wishes.next() {
                return Some(wish);
            }
            let changed = self.changed.wait(wishes);
            wishes = changed.unwrap_or_else(|e| e.into_inner());
        }
    }
    /// Something else is wanted by now than the part or picture being made.
    fn overtaken(&self) -> bool {
        let wishes = self.lock();
        wishes.closed || wishes.stop || wishes.start.is_some()
    }
}

type Open = Arc<Mutex<HashMap<u32, Arc<Desk>>>>;

#[derive(Clone)]
pub struct Players {
    open: Open,
    port: Port,
    programs: PathBuf,
}

impl Players {
    pub fn new(port: Port, programs: PathBuf) -> Self {
        Self {
            open: Arc::default(),
            port,
            programs,
        }
    }

    pub fn ask(&self, ask: Ask, rack: &Rack) {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        match ask {
            Ask::Open { player, handle } => {
                if open.contains_key(&player) {
                    return;
                }
                let desk = Arc::new(Desk::default());
                let work = Work {
                    player,
                    port: self.port.clone(),
                    programs: self.programs.clone(),
                    desk: desk.clone(),
                };
                let item = if open.len() < PLAYERS {
                    rack.find(&handle)
                } else {
                    Err(BUSY.into())
                };
                let list = self.open.clone();
                let begun = item.and_then(|item| {
                    thread::Builder::new()
                        .name("letter-play".into())
                        .spawn(move || {
                            let own = work.desk.clone();
                            if let Err(message) = work.run(item) {
                                work.tell("failed", json!({"message":message}));
                            }
                            let mut open = list.lock().unwrap_or_else(|e| e.into_inner());
                            if open.get(&player).is_some_and(|d| Arc::ptr_eq(d, &own)) {
                                open.remove(&player);
                            }
                        })
                        .map_err(|_| NOT_HERE.to_owned())
                });
                match begun {
                    Ok(_) => {
                        open.insert(player, desk);
                    }
                    Err(message) => post(
                        &self.port,
                        json!({"kind":"play","op":"failed","player":player,"message":message}),
                    ),
                }
            }
            Ask::Still { player, at } => {
                if let Some(desk) = open.get(&player) {
                    desk.wish(|w| w.still = Some(at));
                }
            }
            Ask::Start {
                player,
                run,
                at,
                wide,
            } => {
                start(&open, player, (run, at, wide));
            }
            Ask::More { player, run } => {
                if let Some(desk) = open.get(&player) {
                    desk.wish(|w| {
                        if w.more.0 == run {
                            w.more.1 = (w.more.1 + 1).min(ASKED);
                        }
                    });
                }
            }
            Ask::Stop { player } => {
                if let Some(desk) = open.get(&player) {
                    desk.wish(Wishes::halt);
                }
            }
            Ask::Close { player } => {
                if let Some(desk) = open.remove(&player) {
                    desk.wish(|w| w.closed = true);
                }
            }
        }
    }

    /// The page is gone, or the window closes: nothing goes on playing.
    pub fn clear(&self) {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        for (_, desk) in open.drain() {
            desk.wish(|w| w.closed = true);
        }
    }
}

/// One thing plays at a time, whatever the window asks for.
fn start(open: &HashMap<u32, Arc<Desk>>, player: u32, how: (u32, f64, u32)) {
    for (_, desk) in open.iter().filter(|(n, _)| **n != player) {
        if !jsr_engine::plant("desktop-two-play-at-once") {
            desk.wish(Wishes::halt);
        }
    }
    if let Some(desk) = open.get(&player) {
        desk.wish(|w| {
            w.start = Some(how);
            w.more = (how.0, 0);
            w.still = None;
            w.stop = false;
        });
    }
}

/// Whether the window may offer to play it: where the system has no programs for it, or no way to
/// seal them off, asking says so.
pub fn offered(path: &std::path::Path) -> bool {
    crate::original::plays(path)
}

/// The file that is played, held open.
struct Played {
    original: Original,
    mine: jsr_api::Mine,
    kind: String,
}

struct Work {
    player: u32,
    port: Port,
    programs: PathBuf,
    desk: Arc<Desk>,
}

type Outcome<T> = std::result::Result<T, String>;

fn said(why: Failed) -> String {
    match why {
        // Its words are those of a program that was near the file: only that it did not start is said.
        Failed::Lacks(why) if why.starts_with("bwrap: ") => format!("{NOT_HERE}. {SHUT_IN}"),
        // What is missing on this computer, for whoever asks.
        Failed::Lacks(why) => format!("{NOT_HERE}. {why}"),
        Failed::Open => format!("{NOT_HERE}. {SHUT_IN}"),
        Failed::Refused => NOT_HERE.into(),
    }
}

impl Played {
    /// Its file once more, for the programs of one run.
    fn source(&self) -> Outcome<Source> {
        source(&self.original, &self.mine)
    }
}

fn source(original: &Original, mine: &jsr_api::Mine) -> Outcome<Source> {
    Ok(Source {
        file: original.reader().map_err(|_| AWAY)?,
        helper: program(mine.programs()).ok_or(MISSING)?,
    })
}

impl Work {
    fn tell(&self, op: &str, mut data: Value) {
        if self.desk.lock().closed {
            return;
        }
        data["kind"] = json!("play");
        data["op"] = json!(op);
        data["player"] = json!(self.player);
        post(&self.port, data);
    }

    fn run(&self, item: Item) -> Outcome<()> {
        let item = Arc::new(item);
        let (programs, own) = (self.programs.clone(), item.clone());
        let looked = within(LOOK, move || {
            let listed = to_play(&programs, &own)?;
            let words = spoken(&listed);
            let source = source(&listed.original, &listed.mine)?;
            let played = Played {
                original: listed.original,
                mine: listed.mine,
                kind: listed.kind,
            };
            Ok::<_, String>((played, source, words))
        });
        let (listed, source, words) = looked.unwrap_or_else(|| Err(AWAY.into()))?;
        let about = within(BEGIN, move || playing::about(&source).map_err(said));
        let about = about.unwrap_or_else(|| Err(AWAY.into()))?;
        let listed = Arc::new(listed);
        // The moment of a video that looks like the question.
        let seconds = about.seconds.unwrap_or(film::UNKNOWN_SECONDS);
        let frame = item.frame.filter(|_| listed.kind == jsr_engine::FILM);
        let found = frame.map(|frame| film::moment(seconds, frame));
        self.tell(
            "opened",
            json!({"seconds":about.seconds,"pictures":about.pictures,"sound":about.sound,
                "found":found,"said":words}),
        );
        self.serve(&item, &listed, about)
    }

    fn serve(&self, item: &Arc<Item>, listed: &Arc<Played>, about: About) -> Outcome<()> {
        let mut size = None;
        let mut now: Option<(u32, Playing)> = None;
        while let Some(wish) = self.desk.next() {
            match wish {
                Wish::Stop => now = None,
                Wish::Start(run, at, wide) => {
                    drop(now.take());
                    self.confirm(item, listed)?;
                    let source = listed.source()?;
                    if about.pictures && size.is_none() {
                        // Its size is that of any picture in it, and the first one is had at once.
                        let stop = || self.desk.lock().closed;
                        let still = |at| playing::still(&source, at, &stop);
                        let (w, h, _) = still(0.0).or_else(|_| still(at)).map_err(said)?;
                        size = Some((w, h));
                    }
                    let small = size.map(|size| playing::seen(size, wide));
                    let begun = Playing::start(&source, at, small, about.sound);
                    now = Some((run, begun.map_err(|_| NOT_HERE)?));
                }
                Wish::More(run) => {
                    let Some((_, playing)) = now.as_ref().filter(|(own, _)| *own == run) else {
                        continue;
                    };
                    let part = playing.next(&|| self.desk.overtaken());
                    let Some(part) = part else {
                        if !self.desk.overtaken() {
                            now = None;
                            self.tell("part", json!({"run":run,"pictures":[],"sound":""}));
                        }
                        continue;
                    };
                    let pictures: Vec<_> =
                        part.pictures.iter().map(|p| STANDARD.encode(p)).collect();
                    self.tell(
                        "part",
                        json!({"run":run,"pictures":pictures,"sound":STANDARD.encode(&part.sound),
                            "most":size.map(|(wide, _)| wide)}),
                    );
                }
                // While it plays, the pictures of it are the ones to be seen.
                Wish::Still(_) if now.is_some() || !about.pictures => {}
                Wish::Still(at) => {
                    self.confirm(item, listed)?;
                    let source = listed.source()?;
                    match playing::still(&source, at, &|| self.desk.overtaken()) {
                        Ok((w, h, rgb)) => {
                            size = Some((w, h));
                            let png = crate::preview::encode(&rgb, w as usize, h as usize, true);
                            let png = png.map_err(|_| NOT_HERE)?;
                            self.tell("still", json!({"at":at,"png":png}));
                        }
                        Err(_) if self.desk.overtaken() => {}
                        // Without any picture it can't be shown; a single one that is missing says nothing.
                        Err(why) if size.is_none() => return Err(said(why)),
                        Err(_) => {}
                    }
                }
            }
        }
        Ok(())
    }

    /// It is still the same file, and the folders chosen now include it.
    fn confirm(&self, item: &Arc<Item>, listed: &Arc<Played>) -> Outcome<()> {
        let (item, listed) = (item.clone(), listed.clone());
        let looked = within(LOOK, move || {
            item.check(&listed.mine)?;
            listed.original.confirm().map_err(|_| CHANGED.to_owned())
        });
        looked.unwrap_or_else(|| Err(AWAY.into()))
    }
}

/// When the words of a heard recording begin.
fn spoken(listed: &Listed) -> Option<Vec<(u32, Vec<u32>)>> {
    let print = listed.fingerprint.as_ref()?;
    if listed.kind != jsr_engine::SOUND || print.len() != 64 || !print.is_ascii() {
        return None;
    }
    let mut content = [0; 32];
    for (byte, pair) in content.iter_mut().zip(print.as_bytes().as_chunks::<2>().0) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    jsr_engine::heard_times(&listed.index.index().reader, content).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(wishes: &mut Wishes) -> Vec<&'static str> {
        let mut all = Vec::new();
        while let Some(wish) = wishes.next() {
            all.push(match wish {
                Wish::Still(_) => "still",
                Wish::Start(..) => "start",
                Wish::More(_) => "more",
                Wish::Stop => "stop",
            });
        }
        all
    }

    #[test]
    fn what_was_asked_of_a_run_that_is_over_is_forgotten() {
        let mut wishes = Wishes {
            still: Some(1.0),
            start: Some((2, 5.0, 300)),
            more: (2, 2),
            ..Wishes::default()
        };
        assert_eq!(order(&mut wishes), ["start", "more", "more", "still"]);
        wishes.start = Some((3, 5.0, 300));
        wishes.more = (3, 2);
        wishes.halt();
        assert_eq!(order(&mut wishes), ["stop"]);
    }

    #[test]
    fn what_begins_to_play_ends_what_played() {
        let open = HashMap::from([(1, Arc::<Desk>::default()), (2, Arc::<Desk>::default())]);
        start(&open, 1, (7, 0.0, 300));
        assert_eq!(order(&mut open[&1].lock()), ["start"]);
        order(&mut open[&2].lock());
        start(&open, 2, (8, 4.0, 300));
        assert_eq!(order(&mut open[&1].lock()), ["stop"]);
        assert_eq!(order(&mut open[&2].lock()), ["start"]);
    }

    #[test]
    fn nothing_a_reader_wrote_is_told() {
        let told = said(Failed::Lacks("bwrap: <b>words of a file</b>".into()));
        assert!(told.starts_with(NOT_HERE) && !told.contains("words of a file"));
        assert!(said(Failed::Lacks("ffmpeg is missing".into())).contains("ffmpeg"));
    }

    #[test]
    fn the_window_asks_by_number_and_handle_only() {
        let ask = |text: &str| serde_json::from_str::<Ask>(text).is_ok();
        assert!(ask(r#"{"op":"open","player":1,"handle":"1:0:0"}"#));
        assert!(ask(
            r#"{"op":"start","player":1,"run":2,"at":3.5,"wide":600}"#
        ));
        assert!(!ask(
            r#"{"op":"open","player":1,"handle":"a","path":"/etc/passwd"}"#
        ));
        assert!(!ask(
            r#"{"op":"start","player":1,"run":2,"at":null,"wide":600}"#
        ));
    }
}
