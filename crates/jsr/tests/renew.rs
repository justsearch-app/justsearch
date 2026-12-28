//! What goes on after the window closed: `jsr programs renew` from a copy that lies apart from the
//! programs. A small script stands in for the question for the password, and one for the window.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, copy_program, runnable};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

/// Signed by a key that is made for these tests alone.
const KEY: &str = "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=";
const FILES: &str = r#""files":{"windows-x64":{"name":"a.exe","size":9,"sha256":"c0cd5ccfdb563a59366e33e73001b78fdb8cca5a6c48e2f90fffcde44b81f1f6"},"ubuntu-amd64":{"name":"a.deb","size":9,"sha256":"c0cd5ccfdb563a59366e33e73001b78fdb8cca5a6c48e2f90fffcde44b81f1f6"}}"#;
const NEWER: &str =
    "3LN9bwLl2kfr+U90F/rL222B4h4/pt561c4oTJLyrtzA9qeWV9kRQuJHakoxrPYFgXRLrisdaBKgi3THFRfxCQ==";
const AGAIN: &str =
    "PKkv5mdkBn59P0B3hPpPCKo22IjJbA3Fl7UQhFJXtbHjdKRwyyRdd3d+pURtcn+xcu3rXzEi9uP0XKKr30HfBw==";
const OLDER: &str =
    "tBvzwpv6lIX8fDM6VBjcVvZ8Gzfd+zvzjMUlcxrBYx8lx+aL1vNi59gbVhWcTVQhuWwpAGqXwcYX3aFIzhVJBg==";

type Signed = (String, &'static str);
fn newer() -> Signed {
    (format!(r#"{{"version":"0.9.9",{FILES}}}"#), NEWER)
}
fn again() -> Signed {
    let list = format!(r#"{{"version":"0.9.9","again_before":"0.9.9",{FILES}}}"#);
    (list, AGAIN)
}
fn older() -> Signed {
    (format!(r#"{{"version":"0.9.7",{FILES}}}"#), OLDER)
}

struct Desk {
    home: Home,
    programs: PathBuf,
    settings: PathBuf,
    run: PathBuf,
    address: String,
    released: Arc<Mutex<Option<Signed>>>,
}

impl Desk {
    /// An installed 0.9.8 with this release waiting, which is also the newest one.
    fn new(ready: &Signed) -> Self {
        let home = Home::new();
        let own = |kind: &str| home.home().join(kind).join("justsearch-desktop");
        let (settings, run) = (own("config"), own("state"));
        let programs = home.root.join("programs");
        fs::create_dir(&programs).unwrap();
        fs::write(programs.join("programs.txt"), "").unwrap();
        let window = programs.join("letter");
        let noted = home.root.join("opened");
        script(&window, &format!("echo \"$@\" >>'{}'", noted.display()));
        let released = Arc::new(Mutex::new(Some(ready.clone())));
        let desk = Self {
            address: serve(released.clone()),
            home,
            programs,
            settings,
            run,
            released,
        };
        for (place, kind) in [(&desk.settings, "settings"), (&desk.run, "run")] {
            fs::create_dir_all(place).unwrap();
            fs::write(
                place.join("justsearch-place"),
                format!("justsearch {kind} 1\n"),
            )
            .unwrap();
        }
        fs::create_dir(desk.run.join("update-work")).unwrap();
        copy_program(env!("CARGO_BIN_EXE_jsr"), desk.copy());
        desk.waits(ready);
        desk.answer("true");
        desk
    }

    /// Where the window puts it.
    fn copy(&self) -> PathBuf {
        self.run.join("update-work/jsr")
    }

    fn waits(&self, (list, signature): &Signed) {
        let folder = self.run.join("update");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("version.json"), list).unwrap();
        fs::write(folder.join("version.json.sig"), signature).unwrap();
        fs::write(folder.join("package-a.deb"), "a package").unwrap();
    }

    fn answer(&self, on: &str) {
        let record = format!(r#"{{"form":1,"on":{on},"looked":1}}"#);
        fs::write(self.settings.join("updates.json"), record).unwrap();
    }

    fn forgot(&self, what: &str) -> bool {
        let record = fs::read_to_string(self.settings.join("updates.json")).unwrap();
        let record: serde_json::Value = serde_json::from_str(&record).unwrap();
        record[what].is_null()
    }

    /// Whether the next window looks for another version at once, not only after a week.
    fn looks_soon(&self) -> bool {
        self.forgot("looked")
    }

    /// Whether the next plain close tries this version again.
    fn tries_again(&self) -> bool {
        self.forgot("asked")
    }

    /// Found before those of the system.
    fn tools(&self) -> PathBuf {
        self.home.root.join("tools")
    }

    /// Root's side ends with this number. Gives what it was asked, and why nothing changed.
    fn renew(&self, flags: &[&str], ends: u8) -> (String, String) {
        self.renew_as("0.9.8 test", flags, ends)
    }

    fn renew_as(&self, own: &str, flags: &[&str], ends: u8) -> (String, String) {
        let asker = self.home.root.join("asker");
        let asked = self.home.root.join("asked");
        let _ = fs::remove_file(&asked);
        script(
            &asker,
            &format!(
                "echo \"$@\" >'{0}'; cat >'{0}.sent'; exit {ends}",
                asked.display()
            ),
        );
        let mut command = Command::new(self.copy());
        for (key, value) in self.home.command(&[]).get_envs() {
            command.env(key, value.unwrap());
        }
        let status = command
            .args(["programs", "renew"])
            .arg(&self.programs)
            .args(flags)
            .env("JUSTSEARCH_UPDATES_KEY", KEY)
            .env("JUSTSEARCH_UPDATES_BUILD", own)
            .env("JUSTSEARCH_UPDATES_ADDRESS", &self.address)
            .env("JUSTSEARCH_UPDATES_ASKER", &asker)
            .env("PATH", format!("{}:/usr/bin:/bin", self.tools().display()))
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(status.code().is_some());
        let record = fs::read_to_string(self.settings.join("updates.json")).unwrap();
        let record: serde_json::Value = serde_json::from_str(&record).unwrap();
        (
            fs::read_to_string(asked).unwrap_or_default(),
            record["ended"].as_str().unwrap_or_default().to_owned(),
        )
    }

    /// Whether the window was opened this often, as from the menu.
    fn opened(&self, times: usize) -> bool {
        (0..100).any(|_| {
            thread::sleep(Duration::from_millis(20));
            let noted = fs::read_to_string(self.home.root.join("opened")).unwrap_or_default();
            noted == "--installed\n".repeat(times)
        })
    }

    fn waiting(&self) -> bool {
        self.run.join("update/package-a.deb").exists()
    }
}

fn script(at: &Path, body: &str) {
    fs::write(at, format!("#!/bin/sh\n{body}\n")).unwrap();
    runnable::make_runnable(at, 0o755);
}

/// What the newest release says, or nothing at all.
fn serve(released: Arc<Mutex<Option<Signed>>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/version.json", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") && stream.read_line(&mut head).unwrap() > 0 {}
            let told = released.lock().unwrap().clone();
            let Some((list, signature)) = told else {
                let _ = stream
                    .get_mut()
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                continue;
            };
            let body = if head.starts_with("GET /version.json.sig ") {
                signature.to_owned()
            } else {
                list
            };
            let length = body.len();
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
            let _ = stream.get_mut().write_all(answer.as_bytes());
        }
    });
    address
}

const INSTALL: &str = "--disable-internal-agent /usr/libexec/justsearch-renew install\n";
const FINISH: &str = "--disable-internal-agent /usr/libexec/justsearch-renew finish\n";

#[test]
fn the_waiting_version_is_handed_to_root_whole_and_then_gone() {
    let desk = Desk::new(&newer());
    assert_eq!(desk.renew(&[], 0), (INSTALL.into(), "done".into()));
    let (list, signature) = newer();
    let part = |bytes: &[u8]| [&(bytes.len() as u64).to_le_bytes()[..], bytes].concat();
    let sent = [list.as_bytes(), signature.as_bytes(), b"a package"].map(part);
    let got = fs::read(desk.home.root.join("asked.sent")).unwrap();
    assert_eq!(got, sent.concat());
    assert!(!desk.waiting());
    thread::sleep(Duration::from_millis(300));
    assert!(desk.opened(0), "closed is closed");
}

#[test]
fn what_was_not_done_is_said_by_the_next_window() {
    let desk = Desk::new(&newer());
    for (before, (ends, why)) in [
        (127, "no-password"),
        (10, "window"),
        (23, "working"),
        (24, "half-done"),
        (22, "failed"),
        // Every byte was right here, so root's no has another reason than the download.
        (20, "failed"),
    ]
    .into_iter()
    .enumerate()
    {
        let ended = desk.renew(&["--reopen"], ends);
        assert_eq!(ended, (INSTALL.into(), why.into()));
        assert!(desk.waiting(), "{why}");
        assert!(desk.opened(before + 1), "{why}");
    }
    desk.answer("true");
    // Closed for good it asks for the password once, and says what came of it.
    for (ends, why) in [(10, "window"), (23, "working"), (127, "no-password")] {
        desk.answer("true");
        assert_eq!(desk.renew(&[], ends), (INSTALL.into(), why.into()));
        assert!(!desk.tries_again(), "{why}");
    }
    desk.answer("true");
    *desk.released.lock().unwrap() = None;
    assert_eq!(desk.renew(&[], 0), Default::default(), "without a word");
    assert!(desk.tries_again(), "closed without a line to the outside");
    let ended = desk.renew(&["--reopen"], 0);
    assert_eq!(ended, (String::new(), "no-answer".into()));
    assert!(desk.waiting() && !desk.looks_soon());
    *desk.released.lock().unwrap() = Some(older());
    let ended = desk.renew(&["--reopen"], 0);
    assert_eq!(ended, (String::new(), "withdrawn".into()));
    assert!(!desk.waiting(), "a version that was withdrawn goes");
    assert!(desk.looks_soon(), "and the one in its place is looked for");
}

#[test]
fn the_only_try_is_used_up_by_the_question_alone() {
    let desk = Desk::new(&newer());
    desk.answer("true");
    // Closed, and signed out at once.
    fs::create_dir(desk.tools()).unwrap();
    let system = desk.tools().join("systemctl");
    script(&system, "echo stopping");
    assert_eq!(desk.renew(&[], 0), Default::default());
    assert!(desk.waiting() && desk.tries_again(), "nobody was asked");
    script(&system, "echo running");
    let no = (INSTALL.into(), "no-password".into());
    assert_eq!(desk.renew(&[], 127), no);
    assert!(!desk.tries_again(), "nobody is asked twice");
    // Closed, opened and closed again before the first had its answer from outside.
    assert_eq!(desk.renew(&[], 127).0, "");

    // One that couldn't be written down would come at every close.
    desk.answer("true");
    let sealed = |mode| {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&desk.settings, fs::Permissions::from_mode(mode)).unwrap();
    };
    sealed(0o500);
    let (asked, _) = desk.renew(&[], 127);
    sealed(0o700);
    assert_eq!(asked, "", "not asked at all");
}

/// For a restart that could not begin: the window comes back, and nothing else happens.
#[test]
fn a_window_that_only_comes_back_changes_nothing() {
    let desk = Desk::new(&newer());
    let ended = desk.renew(&["--unchanged", "--reopen"], 0);
    assert_eq!(ended, Default::default());
    assert!(desk.waiting() && desk.opened(1));
}

#[test]
fn nothing_is_installed_that_nobody_agreed_to() {
    let desk = Desk::new(&newer());
    for no in ["false", "null"] {
        desk.answer(no);
        assert_eq!(desk.renew(&["--reopen"], 0), Default::default(), "{no}");
    }
    desk.answer("true");
    fs::write(desk.run.join("update/package-a.deb"), "a packagf").unwrap();
    assert_eq!(desk.renew(&[], 0), (String::new(), "damaged".into()));
    assert!(!desk.waiting());
    assert!(desk.looks_soon(), "it is loaded again, as the window says");

    let desk = Desk::new(&again());
    assert_eq!(desk.renew(&[], 0), Default::default(), "it reads all again");
    assert!(desk.waiting());
    let ended = desk.renew(&["--again"], 0);
    assert_eq!(ended, (INSTALL.into(), "done".into()));
}

#[test]
fn what_was_cut_short_is_finished_whatever_else_holds() {
    let desk = Desk::new(&newer());
    let flags = ["--finish", "--reopen"];
    assert_eq!(desk.renew(&flags, 0), (INSTALL.into(), "done".into()));
    // Nothing waits any more, and nobody can be asked for the newest.
    desk.answer("false");
    *desk.released.lock().unwrap() = None;
    assert_eq!(desk.renew(&flags, 0), (FINISH.into(), "done".into()));
    let ended = desk.renew(&flags, 24);
    assert_eq!(ended, (FINISH.into(), "half-done".into()));
}

#[test]
fn a_cut_update_is_finished_with_the_package_that_waits() {
    // Cut before any program was exchanged, nobody answers, and it reads all files again.
    for early in [newer(), again()] {
        let desk = Desk::new(&early);
        *desk.released.lock().unwrap() = None;
        let ended = desk.renew(&["--finish", "--reopen"], 0);
        assert_eq!(ended, (INSTALL.into(), "done".into()));
    }
    // Withdrawn it goes, and the system does what it can.
    let desk = Desk::new(&newer());
    *desk.released.lock().unwrap() = Some(older());
    let ended = desk.renew(&["--finish", "--reopen"], 24);
    assert_eq!(ended, (FINISH.into(), "half-done".into()));
    assert!(!desk.waiting() && desk.looks_soon());

    // Exchanged before the cut: the program counts itself as the newer version.
    let desk = Desk::new(&newer());
    *desk.released.lock().unwrap() = None;
    let same = |flags: &[&str], ends| desk.renew_as("0.9.9 test", flags, ends);
    assert_eq!(same(&["--reopen"], 0), Default::default(), "nothing newer");
    let flags = ["--finish", "--reopen"];
    assert_eq!(same(&flags, 127), (INSTALL.into(), "no-password".into()));
    assert!(desk.waiting());
    fs::write(desk.run.join("update/package-a.deb"), "a packagf").unwrap();
    assert_eq!(same(&flags, 24), (FINISH.into(), "half-done".into()));
    assert!(!desk.waiting() && desk.looks_soon(), "a damaged one goes");
    desk.waits(&newer());
    assert_eq!(same(&flags, 0), (INSTALL.into(), "done".into()));
    assert!(!desk.waiting());
}
