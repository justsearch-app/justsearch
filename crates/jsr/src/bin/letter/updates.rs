//! Whether there is a newer version. Looked for only after the person's Yes, at most once a week
//! and by an open window, or when they press the button for it. The system's curl fetches one
//! small file that lies beside every release, and its signature; nothing goes along but the name
//! JustSearch. An installed program then fetches the package too and keeps it until it is
//! installed. Any other one, and a build that knows no key, only tells: its button opens the page
//! named here.
use crate::{desk::post, errand::Errand, support::build};
use jsr_api::personal::{
    newest::{Asking, SYSTEM, address, keys, source, trial},
    update::{self, Stop, Why},
};
use jsr_settings::updates::{self, News, Updates};
use jsr_sys::{Places, window::Port};
use jsr_update::Version;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const PAGE: &str = "https://github.com/justsearch-app/justsearch/releases/latest";
/// How often an open window asks whether a week is over.
const PAUSE: Duration = Duration::from_secs(3600);
const STILL_BUSY: &str = "JustSearch is already looking. Try again shortly.";
const HELD: &str = "Another program is using that file. Try again shortly.";
const NO_ROOM: &str =
    "Not updated: there is not enough free space on the disk. Free some space, then try again.";
const NO_BROWSER: &str =
    "Couldn’t open your browser. The page is github.com/justsearch-app/justsearch/releases";

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub enum Act {
    Yes,
    No,
    Look,
    /// The page said how the last update ended.
    Told,
    /// Put the line about this version away.
    Hide {
        version: String,
    },
    Page,
    /// The window closes, the newer version is put in place, and it opens again. `again`: also if
    /// all files are read again.
    Restart {
        #[serde(default)]
        again: bool,
    },
    /// The same for an update that was cut short.
    Finish,
}

impl Act {
    /// What must not be lost when the window closes right after the press.
    pub fn answers(&self) -> bool {
        matches!(self, Self::Yes | Self::No | Self::Hide { .. })
            && !jsr_engine::plant("updates-last-answer-lost")
    }
}

fn number(text: &str) -> Option<Version> {
    Version::read(text)
}

/// Only what our own packages put there can be replaced by one of them, and only with a key to
/// know them by.
fn installs() -> bool {
    let ours = jsr_sys::installed::active() && jsr_sys::installed::beside_list();
    (ours || trial("JUSTSEARCH_UPDATES_INSTALLED").is_some()) && !keys().is_empty()
}

/// The release this program is, `0.9.1` of `0.9.1 1a2b3c4d`. None for a build for trying things out.
fn own(build: &str) -> Option<&str> {
    let first = build.split(' ').next()?;
    number(first).map(|_| first)
}

fn newer(version: &str, own: &str) -> bool {
    if jsr_engine::plant("updates-compared-as-words") {
        return version > own;
    }
    number(version) > number(own)
}

/// What the page shows of a version, if it is newer than this program.
fn shown(news: Option<&News>, own: &str, hidden: Option<&str>) -> Option<Value> {
    let news = news.filter(|news| newer(&news.version, own))?;
    let again = news.again_before.as_deref().is_some_and(|v| newer(v, own));
    Some(json!({
        "version":news.version,"changes":news.changes,"again":again,
        "hidden":hidden == Some(news.version.as_str())
    }))
}

fn state(own: &str, now: &Updates, package: &Loading) -> Value {
    json!({
        "installs":package.installs,"ended":now.ended.filter(|how| *how != updates::Ended::Done),"half":package.half.load(Ordering::Acquire),"loading":package.going(),
        "ready":package.ready(own).map(|ready| ready.to_string()),
        "own":own,"on":now.on,"news":shown(now.news.as_ref(), own, now.hidden.as_deref()),
        "unanswered":now.on == Some(true) && now.looked.is_some() && !now.answered,
    })
}

/// What holds now. `refused`: a No that couldn't be saved.
fn saved(places: io::Result<Places>, refused: bool) -> Updates {
    if refused {
        return Updates {
            on: Some(false),
            ..Updates::default()
        };
    }
    places
        .and_then(|places| updates::read(&places))
        .unwrap_or_default()
}

/// What a look gave. One nobody pressed for fails without a word; the settings say it.
fn came(
    asked: Result<News, &'static str>,
    places: &Places,
    (own, package): (&str, &Loading),
    (pressed, refused): (bool, bool),
) -> crate::identity::Result<Value> {
    let news = match asked {
        Err(why) if pressed || jsr_engine::plant("updates-weekly-failure-told") => {
            return Err(why.into());
        }
        asked => asked.ok(),
    };
    // Not kept it is looked for again in a week, which harms nothing.
    let _ = news.as_ref().map(|news| updates::heard(places, news));
    let now = saved(Ok(places.clone()), refused);
    Ok(json!({"now":state(own, &now, package),"found":shown(news.as_ref(), own, None)}))
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

/// Tells the page when it is there. One that was cut is gone on with at the next look or start.
fn fetch(package: &Loading, signed: (Vec<u8>, Vec<u8>), (own, port): (String, Port)) {
    let told = package.clone();
    package.begin(signed, move |_| {
        let now = saved(Places::find(), false);
        post(
            &port,
            json!({"kind":"updates","id":0,"now":state(&own, &now, &told),"error":null}),
        );
    });
}

/// The package that is fetched beside everything else.
#[derive(Clone, Default)]
struct Loading {
    installs: bool,
    /// The system's package manager was cut while it changed this program.
    half: Arc<AtomicBool>,
    /// How to end the one that is going on.
    going: Arc<Mutex<Option<Stop>>>,
}

impl Loading {
    fn held(&self) -> MutexGuard<'_, Option<Stop>> {
        self.going.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn going(&self) -> bool {
        self.held().is_some()
    }

    fn ready(&self, own: &str) -> Option<Version> {
        let own = number(own).filter(|_| self.installs)?;
        let ready = update::ready(&Places::find().ok()?, &keys(), SYSTEM, own)?;
        Some(ready.release.version)
    }

    /// Goes on by itself; `then` hears how it ended. One at a time.
    fn begin(
        &self,
        (list, signature): (Vec<u8>, Vec<u8>),
        then: impl FnOnce(Result<(), Why>) + Send + 'static,
    ) {
        if !self.installs {
            return;
        }
        let mut held = self.held();
        if held.is_some() {
            return;
        }
        let stop = Stop::default();
        *held = Some(stop.clone());
        let own = self.clone();
        let begun = thread::Builder::new().spawn(move || {
            let got = match Places::find() {
                Ok(places) => update::fetch(
                    &places,
                    (&list, &signature),
                    &keys(),
                    (SYSTEM, &source()),
                    &stop,
                ),
                Err(e) => Err(e.into()),
            };
            *own.held() = None;
            then(got);
        });
        if begun.is_err() {
            *held = None;
        }
    }

    fn end(&self) {
        if let Some(stop) = self.held().as_ref() {
            stop.now();
        }
    }
}

pub struct Watch {
    own: Option<String>,
    package: Loading,
    errand: Errand,
    page: Errand,
    asking: Asking,
    next: Option<Instant>,
    /// A No that couldn't be saved holds at least here.
    refused: Arc<AtomicBool>,
    /// They pressed Restart, and whether files may be read again.
    restart: Option<bool>,
    /// They pressed Finish.
    finish: bool,
}

impl Watch {
    pub fn new() -> Self {
        let build = trial("JUSTSEARCH_UPDATES_BUILD").unwrap_or_else(|| build().into());
        Self {
            own: own(&build).map(str::to_owned),
            package: Loading {
                installs: installs(),
                ..Loading::default()
            },
            errand: Errand::default(),
            page: Errand::default(),
            asking: Asking::default(),
            next: None,
            refused: Arc::default(),
            restart: None,
            finish: false,
        }
    }

    /// For a page that has just begun, also one that can show nothing else.
    pub fn tell(&self, port: &Port) {
        self.post(port, 0, None);
    }

    fn post(&self, port: &Port, id: u32, error: Option<String>) {
        let Some(own) = &self.own else { return };
        let now = saved(Places::find(), self.refused.load(Ordering::Acquire));
        post(
            port,
            json!({"kind":"updates","id":id,"now":state(own, &now, &self.package),"error":error}),
        );
    }

    /// The window is open and time passes.
    pub fn tick(&mut self, port: &Port) {
        if self.next.is_some_and(|next| Instant::now() < next) {
            return;
        }
        if self.next.is_none()
            && let Ok(places) = Places::find()
        {
            update::tidy(&places);
        }
        self.next = Some(Instant::now() + PAUSE);
        if self.package.installs {
            let half = update::half_done();
            if self.package.half.swap(half, Ordering::AcqRel) != half {
                self.tell(port);
            }
        }
        self.resume(port);
        self.look(port, 0);
    }

    /// A download that was cut goes on, also between two looks. Without a Yes nothing stays.
    fn resume(&self, port: &Port) {
        let (Some(own), true, Ok(places)) = (&self.own, self.package.installs, Places::find())
        else {
            return;
        };
        if saved(Ok(places.clone()), self.refused.load(Ordering::Acquire)).on != Some(true) {
            let _ = update::discard(&places);
        } else if let Some(signed) = update::begun(&places) {
            fetch(&self.package, signed, (own.clone(), port.clone()));
        }
    }

    /// By itself: only with a Yes, and once a week.
    fn look(&self, port: &Port, id: u32) {
        let (Some(own), false) = (&self.own, self.refused.load(Ordering::Acquire)) else {
            return;
        };
        let may = Places::find().and_then(|p| updates::may_look(&p, now()));
        if may.unwrap_or(false) {
            self.go(port, id, own.clone(), false);
        }
    }

    fn go(&self, port: &Port, id: u32, own: String, pressed: bool) {
        let (asking, refused) = (self.asking.clone(), self.refused.clone());
        let (package, later) = (self.package.clone(), port.clone());
        self.errand.run(port, ("updates", id), STILL_BUSY, move || {
            let asked = asking.ask(address(), &keys());
            let places = Places::find().map_err(|e| e.to_string())?;
            let refused = || refused.load(Ordering::Acquire);
            let (asked, signed) = match asked {
                Ok(heard) => (Ok(heard.news), heard.signed),
                Err(why) => (Err(why), None),
            };
            // Fetched only for whoever wants to be kept up to date, not for a press after a No.
            let wanted = saved(Ok(places.clone()), refused()).on == Some(true);
            if let (Ok(news), Some(signed)) = (&asked, signed)
                && wanted
                && (newer(&news.version, &own)
                    // Exchanged halfway this program is the newest already, and its package is needed.
                    || news.version == own && package.half.load(Ordering::Acquire))
            {
                fetch(&package, signed, (own.clone(), later));
            }
            came(asked, &places, (&own, &package), (pressed, refused()))
        });
    }

    /// What has to be on the disk before anything else happens. Gives why it isn't.
    pub fn save(&mut self, act: &Act) -> Option<String> {
        let places = Places::find();
        let saved = places.and_then(|p| match act {
            Act::Yes | Act::No => updates::answer(&p, matches!(act, Act::Yes)),
            Act::Hide { version } => updates::hide(&p, version),
            Act::Told => updates::told(&p),
            Act::Look | Act::Page | Act::Restart { .. } | Act::Finish => Ok(()),
        });
        match act {
            Act::Yes if saved.is_ok() => self.refused.store(false, Ordering::Release),
            Act::No => {
                self.refused.store(saved.is_err(), Ordering::Release);
                self.package.end();
                if let Ok(places) = Places::find() {
                    // What can't go now is never installed without a Yes, and goes with the next No.
                    let _ = update::discard(&places);
                }
            }
            _ => {}
        }
        let why = match saved.err()? {
            e if e.kind() == io::ErrorKind::WouldBlock => HELD.into(),
            e => e.to_string(),
        };
        Some(format!("Couldn’t remember this answer. {why}"))
    }

    pub fn act(&mut self, port: &Port, id: u32, act: Act) {
        let Some(own) = self.own.clone() else { return };
        let error = self.save(&act);
        match act {
            Act::Look => {
                // A press is answered also where it can't be written down.
                let _ = Places::find().and_then(|p| updates::pressed(&p, now()));
                self.go(port, id, own, true);
            }
            Act::Page => self.page.run(port, ("updates", id), STILL_BUSY, || {
                jsr_sys::window::show_page(PAGE).map_err(|_| NO_BROWSER)?;
                Ok(json!({}))
            }),
            Act::Told => {}
            Act::Restart { .. } if !self.room() => self.post(port, id, Some(NO_ROOM.into())),
            Act::Restart { again } => {
                self.restart = Some(again);
                port.leave();
            }
            Act::Finish => {
                (self.restart, self.finish) = (Some(false), true);
                port.leave();
            }
            Act::Yes | Act::No | Act::Hide { .. } => {
                let may = matches!(act, Act::Yes) && error.is_none();
                self.post(port, id, error);
                if may {
                    self.look(port, id);
                }
            }
        }
    }

    /// For what lies ready. Asked before the window closes for it, while it can still say so.
    fn room(&self) -> bool {
        let own = self.own.as_deref().and_then(number);
        let ready = Places::find()
            .ok()
            .zip(own)
            .and_then(|(places, own)| update::ready(&places, &keys(), SYSTEM, own));
        ready.is_none_or(|ready| ready.has_room())
    }

    /// The person closed the window and everything in it is saved: what lies ready is put in place
    /// once this process is gone. Nothing is ordered after a No, and never by a window that ended
    /// in another way.
    pub fn leave(&self, programs: &Path) {
        let Some(own) = &self.own else { return };
        let Ok(places) = Places::find() else { return };
        if self.finish {
            return wait(&places, programs, &["--finish", "--reopen"]);
        }
        if self.refused.load(Ordering::Acquire) {
            return;
        }
        let Some(version) = number(own).filter(|_| self.package.installs) else {
            return;
        };
        let Some(ready) = update::ready(&places, &keys(), SYSTEM, version) else {
            return;
        };
        let on = updates::read(&places).is_ok_and(|now| now.on == Some(true));
        let again = ready.release.again(version);
        if !on || again && self.restart != Some(true) {
            return;
        }
        if self.restart.is_none() {
            let version = ready.release.version.to_string();
            let may = updates::may_try(&places, &version).unwrap_or(false);
            // Without room it waits for a later close, and Restart says why.
            if !may || !ready.has_room() {
                return;
            }
        }
        let flags = [("--again", again), ("--reopen", self.restart.is_some())];
        let flags: Vec<_> = flags
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(flag, _)| flag)
            .collect();
        wait(&places, programs, &flags);
    }

    pub fn end(&self) {
        self.asking.end();
        self.package.end();
    }
}

/// Starts what goes on once this process is gone. Where that can't be, the next window says so,
/// and after Restart it comes all the same.
fn wait(places: &Places, programs: &Path, flags: &[&str]) {
    let renew = |waiter: PathBuf, flags: &[&str]| {
        let mut waiter = Command::new(waiter);
        let child = jsr_sys::no_window(&mut waiter)
            .args(["programs", "renew"])
            .arg(programs)
            .args(flags)
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // It hears the end of this process, and nothing before that.
        std::mem::forget(child.stdin);
        io::Result::Ok(())
    };
    let started = update::waiter(places, programs).and_then(|waiter| renew(waiter, flags));
    if started.is_ok() {
        return;
    }
    // First what there is of the copy: a full disk has no room for the word either.
    if !jsr_engine::plant("updates-copy-stays-in-the-way") {
        update::tidy(places);
    }
    if !jsr_engine::plant("updates-unstarted-unsaid") {
        let _ = updates::ended(places, updates::Ended::Failed);
    }
    if flags.contains(&"--reopen") && !jsr_engine::plant("updates-unstarted-stays-closed") {
        // Nothing is put in place, so the one in the folder stands in nobody's way.
        let own = programs.join(format!("jsr{}", std::env::consts::EXE_SUFFIX));
        let _ = renew(own, &["--unchanged", "--reopen"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsr_api::personal::newest::{NO_ANSWER, understood};

    #[test]
    fn a_version_is_newer_by_its_numbers_and_a_trial_build_has_none() {
        assert_eq!(own("0.9.1 1a2b3c4d"), Some("0.9.1"));
        for build in [
            "test 2026-12-27 1a2b3c4d",
            "not a packaged build",
            "",
            "1.0",
            "1.0.0.0 a",
            "1.0.x a",
        ] {
            assert_eq!(own(build), None, "{build}");
        }
        assert!(newer("0.9.10", "0.9.9") && newer("1.0.0", "0.10.12"));
        for (version, own) in [
            ("0.9.1", "0.9.1"),
            ("0.9.0", "0.9.1"),
            ("+9.0.0", "0.9.1"),
            ("9", "0.9.1"),
        ] {
            assert!(!newer(version, own), "{version}");
        }
    }

    #[test]
    fn whether_files_are_read_again_depends_on_the_version_one_has() {
        let news =
            understood(br#"{"version":"0.9.3","again_before":"0.9.2","later":[1]}"#).unwrap();
        let again = |own| shown(Some(&news), own, None).map(|n| n["again"] == true);
        assert_eq!(again("0.9.0"), Some(true), "a version was skipped");
        assert_eq!(again("0.9.2"), Some(false));
        assert_eq!(again("0.9.3"), None);
        assert_eq!(
            shown(Some(&news), "0.9.0", Some("0.9.3")).unwrap()["hidden"],
            true
        );
        assert_eq!(
            shown(Some(&news), "0.9.0", Some("0.9.2")).unwrap()["hidden"],
            false
        );
    }

    #[test]
    fn an_update_that_could_not_begin_is_said_by_the_next_window() {
        let root = std::env::temp_dir().join(format!("letter-unstarted-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let place = |name: &str| root.join(name);
        let places = Places {
            settings: place("settings"),
            data: place("data"),
            models: place("models"),
            run: place("run"),
        };
        updates::answer(&places, true).unwrap();
        // No program there that could be copied, as on a full disk.
        wait(&places, &place("programs"), &["--reopen"]);
        let ended = updates::read(&places).unwrap().ended;
        assert_eq!(ended, Some(updates::Ended::Failed));

        // A copy that can't be started goes again.
        updates::told(&places).unwrap();
        let programs = place("programs");
        let name = format!("jsr{}", std::env::consts::EXE_SUFFIX);
        std::fs::create_dir(&programs).unwrap();
        std::fs::write(programs.join(&name), "no program").unwrap();
        wait(&places, &programs, &[]);
        let ended = updates::read(&places).unwrap().ended;
        assert_eq!(ended, Some(updates::Ended::Failed));
        assert!(!places.run.join(update::WORK).exists(), "it takes no room");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Where no copy can be made, the program in the folder opens the window again.
    #[cfg(unix)]
    #[test]
    fn after_restart_the_window_comes_back_also_where_nothing_could_begin() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("letter-comes-back-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let place = |name: &str| root.join(name);
        let places = Places {
            settings: place("settings"),
            data: place("data"),
            models: place("models"),
            run: place("run"),
        };
        updates::answer(&places, true).unwrap();
        jsr_sys::owned::ensure(&places.run, jsr_sys::PlaceKind::Run).unwrap();
        std::fs::write(places.run.join(update::WORK), "in the way").unwrap();
        let (programs, noted) = (place("programs"), place("noted"));
        std::fs::create_dir(&programs).unwrap();
        let program = programs.join("jsr");
        let script = format!("#!/bin/sh\nshift 3; echo \"$@\" >'{}'\n", noted.display());
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let said = || {
            (0..100).find_map(|_| {
                thread::sleep(Duration::from_millis(20));
                let noted = std::fs::read_to_string(&noted).unwrap_or_default();
                (!noted.is_empty()).then_some(noted)
            })
        };
        wait(&places, &programs, &["--again", "--reopen"]);
        assert_eq!(said().as_deref(), Some("--unchanged --reopen\n"));
        let ended = updates::read(&places).unwrap().ended;
        assert_eq!(ended, Some(updates::Ended::Failed));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_weekly_look_fails_without_a_word_and_a_pressed_one_says_so() {
        let root = std::env::temp_dir().join(format!("letter-updates-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let place = |name: &str| root.join(name);
        let places = Places {
            settings: place("settings"),
            data: place("data"),
            models: place("models"),
            run: place("run"),
        };
        updates::answer(&places, true).unwrap();
        assert!(updates::may_look(&places, now()).unwrap());
        let came = |asked, how| super::came(asked, &places, ("0.9.1", &Loading::default()), how);
        let quiet = came(Err(NO_ANSWER), (false, false)).unwrap();
        assert!(quiet.get("error").is_none());
        assert_eq!(quiet["now"]["unanswered"], true);
        assert_eq!(quiet["found"], Value::Null);
        let told = came(Err(NO_ANSWER), (true, false));
        assert_eq!(told.unwrap_err().to_string(), NO_ANSWER);
        let news = || Ok(understood(br#"{"version":"0.9.2"}"#).unwrap());
        let heard = came(news(), (false, false)).unwrap();
        assert_eq!(heard["now"]["news"]["version"], "0.9.2");
        assert_eq!(heard["now"]["unanswered"], false);
        let off = came(news(), (false, true)).unwrap();
        assert_eq!(off["now"]["on"], false, "a No that couldn't be saved");
        assert_eq!(off["now"]["news"], Value::Null);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
