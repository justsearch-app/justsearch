//! One window for one profile. Whoever holds the lock in the profile's run folder is the window; a
//! second start asks it to come forward and ends. The lock goes with the process, however it ends.
//! A window that doesn't answer locks nobody out: after a while a second one opens after all, and
//! what both save is brought together as before.
use jsr_sys::{PlaceKind, Places, owned};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const LOCK: &str = "window-lock";
/// Linux: the wish of a second start, with what lets a window come forward there. The window takes
/// the file away once it has done so. Windows: which window it is, written by the window.
const CALL: &str = "window-call";
/// A closing window has eight seconds for its last words, so a start waits a little longer.
const PATIENCE: Duration = Duration::from_secs(10);

/// A window can answer and be closed in the same moment. So a start that was answered stays this
/// long, and takes its place if it ends.
const AFTER: Duration = Duration::from_secs(1);

/// The right to be the window of this profile, held to the end of the process.
pub struct Seat {
    run: PathBuf,
    lock: Option<File>,
}

pub enum Start {
    Open(Seat),
    /// The window that is open already came forward.
    Shown,
}

/// Brings the window of another process forward (Windows), if it can be seen and answers.
pub type Forward = fn(isize, u32) -> bool;

pub fn start(places: &Places, forward: Forward) -> Start {
    within(places, PATIENCE, forward)
}

fn within(places: &Places, patience: Duration, forward: Forward) -> Start {
    let run = &places.run;
    let open = |lock| {
        Start::Open(Seat {
            run: run.to_owned(),
            lock,
        })
    };
    // Windows nests the run place inside data, which must not look like somebody else's folder.
    let ready = if run.starts_with(&places.data) {
        owned::ensure(&places.data, PlaceKind::Data)
    } else {
        Ok(())
    };
    if ready
        .and_then(|()| owned::ensure(run, PlaceKind::Run))
        .is_err()
    {
        return open(None);
    }
    let mut until = Instant::now() + patience;
    let (mut made, mut shown) = (false, false);
    loop {
        match owned::lock(&run.join(LOCK), false) {
            // A wish that nobody took is this window's own by now, or was left by a killed start.
            Ok(lock) => {
                let _ = owned::remove_entry(&run.join(CALL));
                return open(Some(lock));
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => return open(None),
        }
        if plant("second-start-opens-a-window") {
            return open(None);
        }
        if !shown && heard(run, &mut made, forward) {
            if plant("closed-window-swallows-a-start") {
                return Start::Shown;
            }
            (shown, until) = (true, Instant::now() + AFTER);
        }
        if Instant::now() >= until {
            if shown || plant("silent-window-locks-out") {
                return Start::Shown;
            }
            return open(None);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn plant(name: &str) -> bool {
    cfg!(feature = "planted") && std::env::var("JSR_PLANT").as_deref() == Ok(name)
}

/// How a second start reaches the window. True once it has come forward.
fn heard(run: &Path, made: &mut bool, forward: Forward) -> bool {
    let call = run.join(CALL);
    if cfg!(windows) {
        let window = owned::read(&call).ok().and_then(|it| read(&it));
        return window.is_some_and(|(window, process)| forward(window, process));
    }
    if !*made {
        // The launcher's leave to take the front: without it Wayland only marks the window.
        let leave = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|leave| fit(leave))
            .unwrap_or_default();
        *made = owned::replace(&call, leave.as_bytes()).is_ok();
        return false;
    }
    matches!(std::fs::symlink_metadata(&call), Err(e) if e.kind() == io::ErrorKind::NotFound)
}

fn fit(leave: &str) -> bool {
    !leave.is_empty() && leave.len() <= 1024 && leave.bytes().all(|b| b.is_ascii_graphic())
}

fn read(bytes: &[u8]) -> Option<(isize, u32)> {
    let (window, process) = std::str::from_utf8(bytes).ok()?.split_once(' ')?;
    Some((window.parse().ok()?, process.parse().ok()?))
}

impl Seat {
    /// The window stands: from now on a second start can reach it. `window` is its number where
    /// the system lets the second start bring it forward itself (Windows). Elsewhere the answer
    /// is the file to watch: when it is there, `call` has something to say.
    pub fn stands(&self, window: Option<isize>) -> Option<PathBuf> {
        self.lock.as_ref()?;
        let call = self.run.join(CALL);
        let Some(window) = window else {
            return Some(call);
        };
        let words = format!("{window} {}", std::process::id());
        let _ = owned::replace(&call, words.as_bytes());
        None
    }

    /// The wish of a second start, answered by taking it away: the launcher's leave, if it gave one.
    pub fn call(&self) -> Option<String> {
        self.lock.as_ref()?;
        let call = self.run.join(CALL);
        // A leave is short; whatever else lies there is not read.
        let short = std::fs::symlink_metadata(&call).ok()?.len() <= 1024;
        let leave = short.then(|| owned::read(&call)).transpose().ok()?;
        let leave = leave.and_then(|leave| String::from_utf8(leave).ok());
        owned::remove_entry(&call).ok()?;
        Some(leave.filter(|leave| fit(leave)).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(name: &str) -> Places {
        let root = std::env::temp_dir().join(format!("jsr-one-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("data/models"),
            run: root.join("data/run"),
        }
    }

    fn seat(start: Start) -> Seat {
        match start {
            Start::Open(seat) => seat,
            Start::Shown => panic!("there was no window to show"),
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn a_second_start_calls_the_window_and_ends_and_other_profiles_stay_apart() {
        let (one, other) = (places("calls"), places("calls-other"));
        let first = seat(within(&one, Duration::ZERO, |_, _| false));
        assert!(first.lock.is_some());
        assert!(first.call().is_none(), "nobody has asked yet");
        let there = one.clone();
        let second =
            std::thread::spawn(move || within(&there, Duration::from_secs(20), |_, _| false));
        let until = Instant::now() + Duration::from_secs(20);
        while first.call().is_none() {
            assert!(Instant::now() < until, "the second start never asked");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(second.join().unwrap(), Start::Shown));
        assert!(
            seat(within(&other, Duration::ZERO, |_, _| false))
                .lock
                .is_some()
        );
    }

    #[test]
    fn a_window_that_ended_or_never_answers_locks_nobody_out() {
        let place = places("ends");
        let first = seat(within(&place, Duration::ZERO, |_, _| false));
        // It never answers: the person gets a window all the same, and it takes no calls.
        let late = seat(within(&place, Duration::from_millis(120), |_, _| false));
        assert!(late.lock.is_none());
        // It is closing: a start meanwhile waits and becomes the window.
        let there = place.clone();
        let next =
            std::thread::spawn(move || within(&there, Duration::from_secs(20), |_, _| false));
        std::thread::sleep(Duration::from_millis(200));
        // Not only dropped: a program another test starts right now holds it for a moment too.
        first.lock.as_ref().unwrap().unlock().unwrap();
        drop(first);
        assert!(seat(next.join().unwrap()).lock.is_some());
        assert!(owned::check(&place.data, PlaceKind::Data).is_ok());
        // What a killed start left behind calls nobody later.
        std::fs::write(place.run.join(CALL), b"left").unwrap();
        assert!(
            seat(within(&place, Duration::ZERO, |_, _| false))
                .lock
                .is_some()
        );
        assert!(!place.run.join(CALL).exists());
    }

    #[cfg(not(windows))]
    #[test]
    fn a_window_that_answers_and_is_closed_at_once_swallows_no_start() {
        let place = places("answers-and-ends");
        let first = seat(within(&place, Duration::ZERO, |_, _| false));
        let there = place.clone();
        let next =
            std::thread::spawn(move || within(&there, Duration::from_secs(20), |_, _| false));
        let until = Instant::now() + Duration::from_secs(20);
        while first.call().is_none() {
            assert!(Instant::now() < until, "the next start never asked");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(200));
        drop(first);
        assert!(seat(next.join().unwrap()).lock.is_some());
        // Something else and large in the place of a call is not read, and answered all the same.
        let last = seat(within(&place, Duration::ZERO, |_, _| false));
        std::fs::write(place.run.join(CALL), vec![b'a'; 2048]).unwrap();
        assert_eq!(last.call().as_deref(), Some(""));
    }

    #[test]
    fn only_a_window_and_its_process_are_read() {
        assert_eq!(read(b"-72 41"), Some((-72, 41)));
        for bad in [&b""[..], b"72", b"72 ", b"a 1", b"1 2 3", b"\xff 1"] {
            assert_eq!(read(bad), None, "{bad:?}");
        }
    }
}
