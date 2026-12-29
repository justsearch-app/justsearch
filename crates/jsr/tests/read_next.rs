//! "Read it next": the files a person asked for come before the others, and nothing else changes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use jsr_api::personal::{ahead, next};
use personal_support::{Home, name};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};
#[cfg(feature = "planted")]
use std::{
    process::{Child, Stdio},
    time::{Duration, Instant},
};

fn chosen(files: usize) -> (Home, PathBuf) {
    let home = Home::new();
    let folder = home.folder("letters");
    fs::create_dir(folder.join("old")).unwrap();
    for n in 0..files {
        fs::write(
            folder.join(format!("{n}.txt")),
            format!("letter number{n}\n"),
        )
        .unwrap();
    }
    fs::write(
        folder.join("old/asked.txt"),
        "The sentinelwillow by the river.\n",
    )
    .unwrap();
    // Only the window asks, and it makes the place before it opens. On Windows the request lies in it.
    jsr_sys::owned::ensure(&home.places.data, jsr_sys::PlaceKind::Data).unwrap();
    home.ok(&["folders", "add", name(&folder)]);
    (home, folder)
}

fn ask(home: &Home, folder: &Path, path: &str) {
    let root = jsr_sys::choice_bytes(folder).to_vec();
    next::ask(&home.places, (root, path.as_bytes().to_vec())).unwrap();
}

fn waiting(home: &Home) -> u64 {
    home.json(&["state", "--json"])["files"]["waiting"]["reading"]
        .as_u64()
        .unwrap()
}

fn found(home: &Home, word: &str) -> bool {
    home.ok(&["search", "mine", word, "--words"])
        .contains(".txt")
}

#[cfg(feature = "planted")]
fn journal(home: &Home) -> Vec<String> {
    let log = fs::read_to_string(home.places.run.join("journal.log")).unwrap();
    log.lines().map(str::to_owned).collect()
}

/// A run that lists the files slowly, so that something can happen meanwhile.
#[cfg(feature = "planted")]
fn slow(home: &Home) -> Child {
    let starts = |home: &Home| {
        journal(home)
            .iter()
            .filter(|l| l.starts_with("start"))
            .count()
    };
    let before = home
        .places
        .run
        .join("journal.log")
        .exists()
        .then(|| starts(home));
    let child = home
        .command(&["run"])
        .env("JSR_TEST_WALK_ENTRY_MS", "300")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let begun = Instant::now();
    while !home.places.run.join("journal.log").exists() || starts(home) == before.unwrap_or(0) {
        assert!(begun.elapsed() < Duration::from_secs(60), "no run began");
        std::thread::sleep(Duration::from_millis(20));
    }
    child
}

#[test]
fn only_what_was_asked_for_is_read_on_battery() {
    let (home, folder) = chosen(30);
    ask(&home, &folder, "old/asked.txt");
    assert_eq!(next::files(&home.places).len(), 1);
    home.ok(&["run", "--asked-files"]);
    assert!(found(&home, "sentinelwillow"));
    assert_eq!(waiting(&home), 30, "nothing else was read");
    assert!(next::files(&home.places).is_empty(), "it was answered");
    next::tidy(&home.places);
    assert!(
        !home.places.run.join("read-next.json").exists(),
        "the names in it don't stay"
    );
    // The rest goes on as ever.
    home.ok(&["run"]);
    assert_eq!(waiting(&home), 0);
    assert!(found(&home, "number29"));
    home.ok(&["check", "mine"]);
}

/// A name in the request is looked up among the files of the chosen folders and nowhere else.
#[test]
fn a_request_opens_nothing_outside_the_chosen_folders() {
    let (home, folder) = chosen(3);
    let outside = home.folder("private");
    fs::write(outside.join("diary.txt"), "The sentineldiary of a day.\n").unwrap();
    fs::write(folder.join(".git"), "x").unwrap();
    ask(&home, &outside, "diary.txt");
    ask(&home, &folder, "../private/diary.txt");
    ask(&home, &folder, "gone.txt");
    home.ok(&["run"]);
    assert!(!found(&home, "sentineldiary"));
    assert_eq!(waiting(&home), 0);
    assert!(next::files(&home.places).is_empty());
}

#[cfg(feature = "planted")]
#[test]
fn a_run_makes_room_once_for_each_request() {
    let (home, folder) = chosen(40);
    let mut reading = slow(&home);
    ask(&home, &folder, "old/asked.txt");
    let asked = Instant::now();
    assert!(reading.wait().unwrap().success());
    assert!(
        asked.elapsed() < Duration::from_secs(8),
        "{:?}",
        asked.elapsed()
    );
    assert!(
        !next::files(&home.places).is_empty(),
        "the next run reads it"
    );
    // That one takes the request and isn't ended by it.
    assert!(slow(&home).wait().unwrap().success());
    let log = journal(&home);
    assert!(log.last().unwrap().contains("reason=done"), "{log:?}");
    assert!(found(&home, "sentinelwillow") && waiting(&home) == 0);
}

/// A file whose reading ends the run every time must not keep all others waiting for good.
#[cfg(feature = "planted")]
#[test]
fn a_request_that_gets_nowhere_is_given_up() {
    let (home, folder) = chosen(2);
    ask(&home, &folder, "old/asked.txt");
    for run in 0..4 {
        let mut dying = home.command(&["run"]);
        dying.env("JSR_STOP_RUN", "index-opened");
        assert!(!dying.output().unwrap().status.success());
        assert_eq!(
            next::files(&home.places).len(),
            usize::from(run < 3),
            "{run}"
        );
    }
    home.ok(&["run"]);
    assert!(next::files(&home.places).is_empty());
    assert_eq!(waiting(&home), 0, "its ordinary turn still reads it");
}

#[test]
fn a_run_makes_room_for_a_second_request_however_soon_it_comes() {
    let (home, folder) = chosen(1);
    for at in 0..100 {
        ask(&home, &folder, "old/asked.txt");
        let run = next::Taken::take(&home.places);
        ask(&home, &folder, "old/other.txt");
        assert!(run.overtaken(&home.places), "{at}");
    }
}

/// Also where the run itself ends well: a scan whose reader dies each time.
#[test]
fn three_runs_that_read_nothing_of_it_are_enough() {
    let (home, folder) = chosen(1);
    ask(&home, &folder, "old/asked.txt");
    let run = |before, left| {
        let taken = next::Taken::take(&home.places);
        let had = taken.files.len();
        taken.answer(&home.places, before, left).unwrap();
        had
    };
    assert_eq!([run(4, 4), run(4, 4)], [1, 1]);
    assert_eq!(run(4, 3), 1, "one of its pages was read: it goes on");
    assert_eq!([run(3, 3), run(3, 3), run(3, 3), run(3, 3)], [1, 1, 1, 0]);
    ask(&home, &folder, "old/asked.txt");
    assert_eq!([run(2, 2), run(2, 2), run(2, 2), run(2, 2)], [1, 1, 1, 0]);
}

#[test]
fn the_state_says_what_is_ahead_and_a_note_that_cannot_be_written_stops_nothing() {
    let (home, folder) = chosen(5);
    home.ok(&["run"]);
    let kinds = |state: &Value| state["ahead"]["kinds"].as_array().unwrap().clone();
    let state = home.json(&["state", "--json"]);
    assert_eq!(kinds(&state)[0]["kind"], "reading", "{state}");
    assert_eq!(kinds(&state)[0]["waits"], false);
    assert_eq!(kinds(&state)[0]["stopped"], false);
    // That a kind ended with a fault is still known when no run works.
    let mut kept = ahead::learned(&home.places, &Value::Null).unwrap();
    kept.kinds[0].stopped = true;
    ahead::save(&home.places, &kept, &Value::Null).unwrap();
    let state = home.json(&["state", "--json"]);
    assert_eq!(kinds(&state)[0]["stopped"], true, "{state}");
    assert_eq!(kinds(&state)[0]["able"], true);
    fs::write(folder.join("new.txt"), "The sentinelbridge.\n").unwrap();
    let note = home.places.run.join("ahead.json");
    fs::remove_file(&note).unwrap();
    fs::create_dir(&note).unwrap();
    fs::write(note.join("in the way"), "").unwrap();
    home.ok(&["run"]);
    assert!(found(&home, "sentinelbridge"));
    assert_eq!(home.json(&["state", "--json"])["ahead"], Value::Null);
}

/// How long the work took at one speed says nothing about another.
#[test]
fn another_speed_is_measured_anew() {
    let (home, _) = chosen(5);
    home.ok(&["run"]);
    let note = home.places.run.join("ahead.json");
    let mut kept: Value = serde_json::from_slice(&fs::read(&note).unwrap()).unwrap();
    let measured = |pace: &Value| {
        let note = ahead::learned(&home.places, pace).unwrap();
        note.counts.iter().map(|count| count.ms).sum::<f64>()
    };
    kept["note"]["counts"][0]["ms"] = 9_000.into();
    fs::write(&note, serde_json::to_vec(&kept).unwrap()).unwrap();
    assert!(measured(&kept["pace"]) >= 9_000.0);
    assert_eq!(measured(&"another".into()), 0.0);
    // Written by a program that tells other classes apart: nothing of it fits.
    kept["classes"] = "papers scans".into();
    fs::write(&note, serde_json::to_vec(&kept).unwrap()).unwrap();
    assert!(ahead::learned(&home.places, &kept["pace"]).is_none());
}

/// "Forget now" needs room to write the index anew, and can wait for it for weeks.
#[cfg(feature = "planted")]
#[test]
fn a_forgetting_that_waits_for_room_holds_no_file_up() {
    let (home, folder) = chosen(30);
    ask(&home, &folder, "0.txt");
    home.ok(&["run", "--asked-files"]);
    fs::remove_file(folder.join("0.txt")).unwrap();
    let full = |args: &[&str]| {
        let mut command = home.command(args);
        command.env("JSR_TEST_FREE_BYTES", "1");
        command.output().unwrap().status.code()
    };
    // Files no run has opened yet don't make it an answer: nothing is gone.
    assert_eq!(full(&["forget", "mine"]), Some(6));
    assert!(home.places.run.join("forget-now").exists());
    ask(&home, &folder, "old/asked.txt");
    let before = waiting(&home);
    assert_eq!(full(&["run", "--asked-files"]), Some(0));
    assert!(found(&home, "sentinelwillow"));
    assert!(next::files(&home.places).is_empty(), "it was answered");
    assert_eq!(waiting(&home), before - 1, "on battery nothing else");
    // Nor does each check go through everything for it: that writes three commits, a check one and
    // now and then another.
    assert_eq!(full(&["run"]), Some(0));
    let commit = || home.json(&["state", "--json"])["index"]["commit"].as_u64();
    let before = commit().unwrap();
    for _ in 0..4 {
        assert_eq!(full(&["run"]), Some(0));
    }
    let written = commit().unwrap() - before;
    assert!(written < 8, "{written}");
    // With the room it goes, and nobody asks twice.
    assert!(home.places.run.join("forget-now").exists());
    home.ok(&["run"]);
    assert!(!home.places.run.join("forget-now").exists());
}

/// Nothing is gone, but a changed file still has its earlier text: that is what was asked for.
#[cfg(feature = "planted")]
#[test]
fn a_request_without_room_is_not_answered_by_a_run_that_did_not_look() {
    let (home, folder) = chosen(3);
    home.ok(&["run"]);
    let index = home.index();
    let holds = |word: &str| {
        fs::read_dir(&index).unwrap().flatten().any(|file| {
            let bytes = fs::read(file.path()).unwrap();
            bytes
                .windows(word.len())
                .any(|part| part == word.as_bytes())
        })
    };
    fs::write(folder.join("old/asked.txt"), "The sentinelpoplar.\n").unwrap();
    let note = home.places.run.join("forget-now");
    fs::write(&note, "").unwrap();
    ask(&home, &folder, "1.txt");
    let mut command = home.command(&["run", "--asked-files"]);
    command.env("JSR_TEST_FREE_BYTES", "1");
    assert!(command.status().unwrap().success());
    assert!(note.exists() && holds("sentinelwillow"));
    home.ok(&["run"]);
    home.ok(&["run"]);
    assert!(!note.exists() && !holds("sentinelwillow"));
    assert!(found(&home, "sentinelpoplar"));
}
