#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! What a window keeps of how things stand (`jsr_api::personal::Standing`) must never say
//! anything else than a look that reads everything. Both are asked in a process of their own,
//! after each kind of change a run, another program or a hand can make.
mod personal_support;

use personal_support::{Home, name};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::Duration,
};

const ASKED: &str = "JSR_STANDING";
/// One look of a window while a run goes.
const LOOK: u64 = 330;
/// So long after a change every stamp is believed.
const SETTLED: u64 = 3_000;

/// Not a test of its own: the window's side of the others. Each line names how far the steady
/// clock runs ahead first.
#[test]
fn looks_on_request() {
    if std::env::var_os(ASKED).is_none() {
        return;
    }
    let programs = Path::new(env!("CARGO_BIN_EXE_jsr")).parent().unwrap();
    let mut standing = jsr_api::personal::Standing::default();
    let mut line = String::new();
    loop {
        line.clear();
        if std::io::stdin().read_line(&mut line).unwrap() == 0 {
            return;
        }
        if line.trim() == "hold" {
            standing.hold();
            continue;
        }
        let ahead = line.trim().parse().unwrap();
        standing.later(Duration::from_millis(ahead));
        let kept = match standing.look(programs) {
            Ok(found) => {
                let mut gone: Vec<_> = found.view.no_longer_here.iter().collect();
                gone.sort();
                json!({
                    "state": found.view.json, "change": found.settings.change,
                    "gone": gone, "rebuild": found.rebuild.map(|r| [r.can_continue, r.already_published]).ok(),
                    "next": found.next.files, "answered": found.next.answered,
                    "look": found.window.look, "not_now": found.window.not_now,
                    "full": format!("{:?}", found.view.full_look), "mains": found.view.mains_only,
                })
            }
            Err(error) => json!({"error": error.message}),
        };
        println!(
            "\nlook {}",
            json!({"asked": standing.asked(), "kept": kept})
        );
    }
}

struct Window {
    child: Child,
    ask: Option<ChildStdin>,
    told: BufReader<ChildStdout>,
    asked: u64,
}

impl Window {
    fn new(home: &Home) -> Self {
        Self::with(home, |_| ())
    }

    fn with(home: &Home, more: impl FnOnce(&mut Command)) -> Self {
        let real = home.command(&[]);
        let mut command = Command::new(std::env::current_exe().unwrap());
        for (name, value) in real.get_envs() {
            command.env(name, value.unwrap());
        }
        command
            .args(["--exact", "looks_on_request", "--nocapture"])
            .env(ASKED, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        more(&mut command);
        let mut child = command.spawn().unwrap();
        Self {
            ask: child.stdin.take(),
            told: BufReader::new(child.stdout.take().unwrap()),
            child,
            asked: 0,
        }
    }

    fn ask(&mut self, after: u64) {
        let ask = self.ask.as_mut().unwrap();
        writeln!(ask, "{after}").unwrap();
        ask.flush().unwrap();
    }

    /// From now on no stamp moves, whatever happens to the files.
    fn hold(&mut self) {
        writeln!(self.ask.as_mut().unwrap(), "hold").unwrap();
    }

    fn line(&mut self, start: &str) -> String {
        loop {
            let mut line = String::new();
            assert_ne!(self.told.read_line(&mut line).unwrap(), 0, "it ended");
            if let Some(at) = line.find(start) {
                return line[at + start.len()..].trim().to_owned();
            }
        }
    }

    fn look(&mut self, after: u64) -> Value {
        self.ask(after);
        let told: Value = serde_json::from_str(&self.line("look ")).unwrap();
        self.asked = told["asked"].as_u64().unwrap();
        told["kept"].clone()
    }

    /// The next look says what `jsr state` says, which reads everything.
    fn agrees(&mut self, home: &Home, what: &str) -> Value {
        let kept = self.look(LOOK);
        let fresh = home.json(&["state", "--json"]);
        assert_eq!(bare(&kept["state"]), bare(&fresh), "{what}");
        assert_eq!(kept["change"], fresh["settings"]["change"], "{what}");
        assert_eq!(beside(&kept), beside(&Self::new(home).look(0)), "{what}");
        kept
    }

    /// Asked in turn, so within so many looks.
    fn agrees_soon(&mut self, home: &Home, what: &str) {
        let fresh = bare(&home.json(&["state", "--json"]));
        let given = beside(&Self::new(home).look(0));
        for _ in 0..8 {
            let kept = self.look(LOOK);
            if bare(&kept["state"]) == fresh && beside(&kept) == given {
                return;
            }
        }
        self.agrees(home, what);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        drop(self.ask.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Without the time of the look and the sizes, which the window does not ask for.
fn bare(state: &Value) -> Value {
    let mut state = state.clone();
    if let Some(all) = state.as_object_mut() {
        all.remove("at");
        all.remove("places");
    }
    state
}

/// What a window is given beside the state, which `jsr state` does not print: the chosen
/// folders that are gone, among others.
fn beside(kept: &Value) -> Value {
    let mut kept = kept.clone();
    if let Some(all) = kept.as_object_mut() {
        all.remove("state");
    }
    kept
}

fn chosen(files: usize) -> (Home, std::path::PathBuf) {
    let home = Home::new();
    let folder = home.folder("notes");
    for n in 0..files {
        fs::write(folder.join(format!("{n}.txt")), format!("forest {n}")).unwrap();
    }
    home.ok(&["folders", "add", name(&folder)]);
    (home, folder)
}

#[test]
fn a_look_with_nothing_changed_asks_for_fewer_than_twenty_files() {
    let (home, _) = chosen(60);
    for n in 0..9 {
        home.ok(&["folders", "add", name(&home.folder(&format!("more-{n}")))]);
    }
    home.ok(&["run"]);
    let mut window = Window::new(&home);
    window.agrees(&home, "first");
    window.look(SETTLED);
    for _ in 0..30 {
        window.look(LOOK);
        assert!(window.asked < 20, "{} asked", window.asked);
    }
    window.agrees(&home, "after a while");
}

#[test]
fn every_change_of_the_program_is_in_the_next_look() {
    let home = Home::new();
    let mut window = Window::new(&home);
    window.agrees(&home, "nothing yet");
    let folder = home.folder("notes");
    fs::write(folder.join("a.txt"), "forest").unwrap();
    let other = home.folder("other");
    // Each at once after the one before and again with old stamps.
    for wait in [LOOK, SETTLED] {
        let mut step = |what: &str, args: &[&str]| {
            // A rebuild that brought another index into use says so with 5.
            let code = home.jsr(args).status.code();
            assert!(matches!(code, Some(0 | 5)), "{what}: {code:?}");
            window.agrees(&home, what);
            window.look(wait);
        };
        step("a folder", &["folders", "add", name(&folder)]);
        step("a light run", &["run", "--light"]);
        step("a full run", &["run"]);
        fs::write(folder.join(format!("{wait}.txt")), "lake").unwrap();
        step("a run that found something", &["run"]);
        step("another folder", &["folders", "add", name(&other)]);
        step("paused", &["settings", "work", "paused"]);
        step("a run that did nothing", &["run"]);
        step("on again", &["settings", "work", "on"]);
        step("read again", &["rebuild", "--keep-serving"]);
        step("a folder less", &["folders", "remove", name(&other)]);
        step("the last folder", &["folders", "remove", name(&folder)]);
        step("and its files", &["run"]);
    }
}

#[test]
fn what_the_window_keeps_for_itself_is_in_the_next_look() {
    use jsr_api::personal::next;
    let (home, folder) = chosen(2);
    home.ok(&["run"]);
    let mut window = Window::new(&home);
    window.agrees(&home, "first");
    window.look(SETTLED);
    let places = &home.places;
    jsr_settings::window::answer_not_now(places, "deu").unwrap();
    let kept = window.agrees(&home, "an offer answered");
    assert_eq!(kept["not_now"], json!(["deu"]));
    let bytes = |path: &Path| path.as_os_str().as_encoded_bytes().to_vec();
    let file = (bytes(&folder), b"1.txt".to_vec());
    next::ask(places, file.clone()).unwrap();
    let kept = window.agrees(&home, "a file asked for");
    assert_eq!(kept["next"], json!([file]));
    home.ok(&["run"]);
    let kept = window.agrees(&home, "and read");
    assert_eq!(kept["next"], json!([]));
    assert_eq!(kept["answered"], true, "{kept}");
    next::tidy(places);
    let kept = window.agrees(&home, "tidied");
    assert_eq!(kept["answered"], false);
    fs::write(places.settings.join("window.json"), "{").unwrap();
    window.agrees_soon(&home, "the choices of the window damaged");
}

#[test]
fn what_a_hand_changes_is_seen_within_a_few_seconds() {
    let (home, folder) = chosen(3);
    home.ok(&["run"]);
    let mut window = Window::new(&home);
    window.agrees(&home, "first");
    window.look(SETTLED);
    let places = &home.places;
    // Written in place: no folder moves.
    let settings = places.settings.join("settings.json");
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, text.replace("\"gentle\"", "\"full\"")).unwrap();
    window.agrees_soon(&home, "settings written in place");
    let looks = places.run.join("looks.json");
    let mut note: Value = serde_json::from_slice(&fs::read(&looks).unwrap()).unwrap();
    note["found"]["recogniser"] = json!("tesseract 9");
    fs::write(&looks, note.to_string()).unwrap();
    window.agrees_soon(&home, "a note written in place");
    fs::rename(&folder, home.root.join("elsewhere")).unwrap();
    window.agrees_soon(&home, "a chosen folder moved away");
    home.ok(&["run"]);
    window.agrees_soon(&home, "and a run that missed it");
    assert_eq!(window.look(LOOK)["gone"], json!([folder]));
    fs::rename(home.root.join("elsewhere"), &folder).unwrap();
    window.agrees_soon(&home, "back again");
    fs::remove_file(&looks).unwrap();
    window.agrees(&home, "no note");
    fs::write(places.run.join("progress.json"), "{\"run\":").unwrap();
    window.agrees_soon(&home, "half a note");
    let journal = places.run.join("journal.log");
    let mut lines = fs::read(&journal).unwrap();
    lines.extend(b"start 2026-12-27T10:00:00Z ru");
    fs::write(&journal, lines).unwrap();
    window.agrees(&home, "half a line in the journal");
    fs::remove_dir_all(&places.data).unwrap();
    window.agrees_soon(&home, "no data");
}

#[test]
fn another_index_under_the_same_commit_number_is_another_one() {
    let (home, folder) = chosen(3);
    home.ok(&["run"]);
    let mut window = Window::new(&home);
    window.agrees(&home, "first");
    window.look(SETTLED);
    window.look(LOOK);
    let index = home.index();
    let was = home.root.join("was");
    fs::rename(&index, &was).unwrap();
    // The same folder, the same number, other files.
    let (other, _) = chosen(7);
    other.ok(&["run"]);
    fs::rename(other.index(), &index).unwrap();
    let kept = window.agrees(&home, "another index");
    assert_eq!(kept["state"]["files"]["listed"], 7, "{kept}");
    window.look(SETTLED);
    // A file its commit needs is gone.
    for entry in fs::read_dir(&index).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with("run-") {
            fs::remove_file(entry.path()).unwrap();
        }
    }
    let kept = window.agrees(&home, "damaged");
    assert_eq!(kept["state"]["index"]["found"], "damaged", "{kept}");
    let _ = folder;
}

#[test]
fn a_newer_program_beside_this_one_is_noticed_by_its_first_commit() {
    let (home, _) = chosen(3);
    home.ok(&["run"]);
    let slot = home.places.data.join("index-2");
    fs::create_dir(&slot).unwrap();
    let marker = |tail: &[u8]| {
        let mut bytes = fs::read(home.index().join("justsearch-index")).unwrap();
        bytes.extend(tail);
        fs::write(slot.join("new"), bytes).unwrap();
        fs::rename(slot.join("new"), slot.join("justsearch-index")).unwrap();
    };
    marker(b"");
    let mut window = Window::new(&home);
    window.look(LOOK);
    window.look(SETTLED);
    assert!(window.look(LOOK)["error"].is_null());
    marker(b"JSSEARCH\x63\0\0\0");
    let told = (0..8).map(|_| window.look(LOOK)["error"].clone());
    let told: Vec<_> = told.collect();
    let newer = jsr_store::NEWER_DATA;
    assert!(
        told[7].as_str().is_some_and(|t| t.contains(newer)),
        "{told:?}"
    );
}

/// A profile in which every part of a status has files of its own.
fn whole() -> (Home, std::path::PathBuf) {
    use jsr_api::personal::next;
    let (home, folder) = chosen(3);
    home.ok(&["run"]);
    let places = &home.places;
    // As a rebuild leaves it that was stopped before it had an index of its own.
    let stage = json!({"form": 1, "from": 1, "to": 2, "from_id": "0".repeat(64),
        "to_id": "1".repeat(64), "settings": "2".repeat(64)});
    fs::write(places.run.join("rebuild-stage.json"), stage.to_string()).unwrap();
    jsr_settings::window::answer_not_now(places, "deu").unwrap();
    let bytes = |path: &Path| path.as_os_str().as_encoded_bytes().to_vec();
    next::ask(places, (bytes(&folder), b"1.txt".to_vec())).unwrap();
    let listed = home.json(&["models", "--json"]);
    let rows = listed["models"].as_array().unwrap();
    let digest = |name: &str| rows.iter().find(|m| m["name"] == name).unwrap()["digest"].clone();
    let model = |name: &str, text: &str| {
        fs::create_dir_all(&places.models).unwrap();
        fs::write(places.models.join(name), text).unwrap();
    };
    model("justsearch-place", &jsr_sys::PlaceKind::Models.marker());
    let note = json!({"form": 1, "digest": digest("bekko-a8m"), "result": {"state": "failed", "why": "no space"}});
    model("bekko-a8m.json", &note.to_string());
    let agreed = json!({"form": 1, "agreed": {"ppocr6-small": digest("ppocr6-small")}});
    model("agreed.json", &agreed.to_string());
    #[cfg(target_os = "linux")]
    {
        let units = places.settings.with_file_name("systemd").join("user");
        fs::create_dir_all(&units).unwrap();
        for name in ["justsearch", "justsearch-light"] {
            for kind in ["service", "timer"] {
                fs::write(units.join(format!("{name}.{kind}")), "[Unit]\n").unwrap();
            }
        }
    }
    (home, folder)
}

#[cfg(unix)]
#[test]
fn what_could_not_be_read_for_a_moment_is_read_again_without_any_stamp_moving() {
    use std::os::unix::fs::PermissionsExt;
    let (home, _) = whole();
    let mut files = Vec::new();
    let places = &home.places;
    let units = places.settings.with_file_name("systemd").join("user");
    let mut rest = vec![
        places.settings.clone(),
        places.data.clone(),
        places.run.clone(),
        units,
    ];
    while let Some(path) = rest.pop() {
        if path.is_dir() {
            let inside = fs::read_dir(&path).unwrap();
            rest.extend(inside.map(|entry| entry.unwrap().path()));
        }
        files.push(path);
    }
    let of = |path: &std::path::PathBuf| path.strip_prefix(&home.root).unwrap().to_owned();
    for name in [
        "bekko-a8m.json",
        "rebuild-stage.json",
        "looks.json",
        "justsearch.service",
    ] {
        assert!(files.iter().any(|path| path.ends_with(name)), "{name}");
    }
    let fresh = Window::new(&home).look(0);
    let mut mattered = Vec::new();
    for path in &files {
        let folder = path.is_dir();
        let mode = fs::metadata(path).unwrap().permissions();
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        let refused = if folder {
            fs::read_dir(path).is_err()
        } else {
            fs::File::open(path).is_err()
        };
        let mut window = Window::new(&home);
        window.look(0);
        // Beyond the grain of the stamps, so that nothing is read again for being young.
        window.look(SETTLED);
        let during = window.look(SETTLED);
        // A folder that can't be entered hides the stamps of what is in it: these do move.
        if !folder {
            window.hold();
        }
        fs::set_permissions(path, mode).unwrap();
        assert!(refused, "this user reads everything: {}", path.display());
        window.look(6_000);
        let after = window.look(LOOK);
        let same =
            |a: &Value, b: &Value| bare(&a["state"]) == bare(&b["state"]) && beside(a) == beside(b);
        if !same(&during, &fresh) {
            mattered.push(of(path));
        }
        assert!(
            same(&after, &fresh),
            "{}\n{after}\n{fresh}",
            of(path).display()
        );
    }
    // Most of these files change what is said, or this test would show nothing.
    assert!(mattered.len() >= 12, "{mattered:?}");
}

#[test]
fn whatever_is_kept_by_mistake_stands_for_a_minute_at_most() {
    let (home, folder) = chosen(2);
    home.ok(&["run"]);
    let mut window = Window::new(&home);
    window.agrees(&home, "first");
    window.look(SETTLED);
    // As if a part rested on the wrong files: nothing it asks for moves.
    window.hold();
    fs::write(folder.join("more.txt"), "lake").unwrap();
    home.ok(&["run"]);
    let fresh = bare(&home.json(&["state", "--json"]));
    for _ in 0..5 {
        assert_ne!(bare(&window.look(10_000)["state"]), fresh);
    }
    window.look(10_000);
    window.agrees(&home, "a minute later");
}

#[test]
fn a_note_of_a_rebuild_cut_in_place_is_noticed() {
    let (home, _) = whole();
    let mut window = Window::new(&home);
    window.agrees(&home, "first");
    window.look(SETTLED);
    let note = home.places.run.join("rebuild-stage.json");
    let bytes = fs::read(&note).unwrap();
    // Written in place: no folder moves.
    fs::write(&note, &bytes[..20]).unwrap();
    window.agrees_soon(&home, "cut");
    assert_eq!(window.look(LOOK)["rebuild"], Value::Null);
    fs::write(&note, &bytes).unwrap();
    window.agrees_soon(&home, "whole again");
    assert!(window.look(LOOK)["rebuild"].is_array());
}

#[test]
fn a_download_whose_program_was_killed_does_not_go_on() {
    let (home, _) = chosen(1);
    home.ok(&["run"]);
    let models = &home.places.models;
    let listed = home.json(&["models", "--json"]);
    let rows = listed["models"].as_array().unwrap();
    let digest = &rows.iter().find(|m| m["name"] == "bekko-a8m").unwrap()["digest"];
    let state = |kept: &Value| {
        let all = kept["state"]["models"].as_array().unwrap();
        all.iter().find(|m| m["name"] == "bekko-a8m").unwrap()["state"].clone()
    };
    fs::create_dir_all(models).unwrap();
    fs::write(
        models.join("justsearch-place"),
        jsr_sys::PlaceKind::Models.marker(),
    )
    .unwrap();
    let held = jsr_sys::owned::lock(&models.join("bekko-a8m.lock"), false).unwrap();
    let note = json!({"form": 1, "digest": digest, "result": {"state": "fetching"}});
    fs::write(models.join("bekko-a8m.json"), note.to_string()).unwrap();
    let mut window = Window::new(&home);
    window.look(LOOK);
    window.look(SETTLED);
    assert_eq!(state(&window.look(LOOK)), "fetching");
    // Killed: its lock is free, and no file says so.
    // Not only closed: a program another test starts just now could still have it open.
    held.unlock().unwrap();
    assert_eq!(state(&window.agrees(&home, "killed")), "failed");
}

#[test]
fn a_run_that_works_is_followed_and_one_that_was_killed_does_not_go_on() {
    let (home, folder) = chosen(1);
    home.ok(&["run"]);
    let mut window = Window::new(&home);
    window.agrees(&home, "first");
    window.look(SETTLED);
    for n in 0..4_000 {
        fs::write(
            folder.join(format!("more-{n}.txt")),
            format!("lake {n} river"),
        )
        .unwrap();
    }
    let mut run = home
        .command(&["run"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    // It takes its lock before it says that it began: killed in between, no run died.
    let began = |state: &Value| {
        let last = state["runs"].as_array().and_then(|runs| runs.last());
        state["run"]["lock_held"] == true && last.is_some_and(|run| run["end"].is_null())
    };
    while !began(&window.look(20)["state"]) {
        assert!(run.try_wait().unwrap().is_none(), "the run ended too soon");
    }
    run.kill().unwrap();
    run.wait().unwrap();
    let kept = window.agrees(&home, "killed");
    let state = &kept["state"];
    assert_eq!(state["run"]["lock_held"], false);
    let last = state["runs"].as_array().unwrap().last().unwrap();
    assert_eq!(last["reason"], "died", "{last}");
}

#[cfg(feature = "planted")]
#[test]
fn a_run_that_ends_during_a_look_is_not_called_dead() {
    let (home, _) = chosen(1);
    home.ok(&["run", "--light"]);
    let journal = home.places.run.join("journal.log");
    let whole = fs::read_to_string(&journal).unwrap();
    let start = whole.lines().next().unwrap();
    fs::write(&journal, format!("{start}\n")).unwrap();
    let mut window = Window::with(&home, |command| {
        command.env("JSR_TEST_STATE_WAIT_AFTER_LOCK", "1");
    });
    window.ask(LOOK);
    window.line("run lock observed");
    fs::write(&journal, &whole).unwrap();
    // Its input ends: nothing waits any more, and this look is the last.
    drop(window.ask.take());
    let told: Value = serde_json::from_str(&window.line("look ")).unwrap();
    let last = &told["kept"]["state"]["runs"][0];
    assert!(last["end"].is_string(), "{last}");
    assert_ne!(last["reason"], "died");
}
