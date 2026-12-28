#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod personal_support;
#[cfg(feature = "planted")]
#[path = "personal_support/reader_rights.rs"]
mod reader_rights;

use personal_support::{Home, lines, name};
use serde_json::Value;
#[cfg(feature = "planted")]
use std::cell::Cell;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, FileTimes},
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime},
};

#[cfg(any(unix, feature = "planted"))]
use std::{
    process::{Child, Stdio},
    time::Instant,
};

fn journal(home: &Home) -> PathBuf {
    home.places.run.join("journal.log")
}

fn log(home: &Home) -> String {
    fs::read_to_string(journal(home)).unwrap_or_default()
}

fn end(home: &Home) -> String {
    log(home)
        .lines()
        .rev()
        .find(|line| line.starts_with("end "))
        .unwrap()
        .to_owned()
}

fn field<'a>(line: &'a str, key: &str) -> &'a str {
    line.split_whitespace()
        .find_map(|s| s.strip_prefix(&format!("{key}=")))
        .unwrap()
}

fn note(home: &Home, name: &str) -> Value {
    serde_json::from_slice(&fs::read(home.places.run.join(name)).unwrap()).unwrap()
}

fn files(home: &Home) -> BTreeSet<String> {
    lines(&home.ok(&["list", "mine"]))
        .into_iter()
        .filter_map(|row| row["path"].as_str().map(str::to_owned))
        .collect()
}

fn pin_mtime(path: &Path, time: u64) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(
            FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(time)),
        )
        .unwrap();
}

fn choose(home: &Home, folder: &Path) {
    home.ok(&["folders", "add", name(folder)]);
}

fn corpus(folder: &Path, count: usize) {
    for i in 0..count {
        fs::write(
            folder.join(format!("{i:05}.txt")),
            format!("sunflower forest {i}\n"),
        )
        .unwrap();
    }
}

fn same_index(first: &Home, second: &Home, options: &[&str]) {
    for home in [first, second] {
        home.ok(&["check", "mine"]);
    }
    assert_eq!(first.ok(&["list", "mine"]), second.ok(&["list", "mine"]));
    let text = |home: &Home| -> Vec<_> {
        lines(&home.ok(&["text", "mine"]))
            .into_iter()
            .map(|mut row| {
                row.as_object_mut().unwrap().remove("commit");
                row
            })
            .collect()
    };
    let a = text(first);
    let b = text(second);
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b.iter()) {
        assert_eq!(a, b);
    }
    let records = |home: &Home| -> BTreeSet<_> {
        lines(&home.ok(&["dump", "mine"]))
            .into_iter()
            .map(|row| {
                (
                    row["fingerprint"].to_string(),
                    row["parts"].to_string(),
                    row["meaning"].to_string(),
                )
            })
            .collect()
    };
    assert_eq!(records(first), records(second));
    for q in ["forest", "sunflower 42", "zebrafish", "absent"] {
        let args = ["search", "mine", q, "--words"];
        assert_eq!(first.ok(&args), second.ok(&args), "{q}");
        if !options.is_empty() {
            let args = ["search", "mine", q, "--meaning"]
                .into_iter()
                .chain(options.iter().copied())
                .collect::<Vec<_>>();
            assert_eq!(first.ok(&args), second.ok(&args), "{q}");
        }
    }
}

#[test]
fn settings_gate_the_run_lock_and_journal() {
    let home = Home::new();
    assert_eq!(home.jsr(&["folders", "add", ""]).status.code(), Some(64));
    home.ok(&["run"]);
    assert_eq!(log(&home).lines().count(), 1);
    assert_eq!(field(&log(&home), "reason"), "no-settings");
    home.ok(&["run"]);
    assert_eq!(log(&home).lines().count(), 1);
    assert!(!home.places.run.join("run-lock").exists());
    let folder = home.folder("notes");
    fs::write(folder.join("one.txt"), "forest").unwrap();
    choose(&home, &folder);
    assert_eq!(
        home.json(&["folders", "--json"])["folders"][0]["path"],
        name(&folder)
    );
    home.ok(&["run"]);
    let before = log(&home);
    let scratch = home.places.run.join("scratch");
    fs::write(scratch.join("owner"), b"keep it").unwrap();
    let hold = jsr_sys::owned::lock(&home.places.run.join("run-lock"), false).unwrap();
    let overlap = home.jsr(&["run"]);
    assert_eq!(overlap.status.code(), Some(3));
    assert_eq!(log(&home), before);
    assert_eq!(fs::read(scratch.join("owner")).unwrap(), b"keep it");
    home.ok(&["settings", "work", "paused"]);
    home.ok(&["run"]);
    home.ok(&["run"]);
    let paused = log(&home);
    assert_eq!(paused.lines().count(), before.lines().count() + 1);
    assert_eq!(field(paused.lines().last().unwrap(), "reason"), "paused");
    let settings = home.places.settings.join("settings.json");
    let good = fs::read(&settings).unwrap();
    fs::write(&settings, b"{").unwrap();
    assert_eq!(home.jsr(&["run"]).status.code(), Some(1));
    assert_eq!(
        field(log(&home).lines().last().unwrap(), "reason"),
        "settings-unreadable"
    );
    fs::write(settings, good).unwrap();
    hold.unlock().unwrap();
    home.ok(&["settings", "work", "on"]);
    home.ok(&["run"]);
    assert_eq!(field(&end(&home), "reason"), "nothing-to-do");
    assert!(!scratch.join("owner").exists());
}

#[test]
fn journal_recovers_torn_lines_and_cuts_down_at_start() {
    let home = Home::new();
    let folder = home.folder("notes");
    choose(&home, &folder);
    home.ok(&["run"]);
    fs::write(
        journal(&home),
        format!(
            "{}start 2026-12-09T21:00:03Z run=41 version=0.1.0 settings=1 kind=full\n\
         end 2026-12-09T21:00:04Z run=41 reason=failed why=\"unclosed\n\
         start 2026-12-09T21:00:05Z run=42 version=0.1.0 settings=1 kind=light\n\
         end 2026-12-09T21:00:06Z run=42 reason=do",
            "skip 2026-12-09T21:00:01Z reason=paused\n".repeat(6_001)
        ),
    )
    .unwrap();
    if cfg!(feature = "planted") {
        let before = log(&home);
        let stopped = home
            .command(&["run"])
            .env("JSR_STOP_RUN", "journal-cut-down")
            .output()
            .unwrap();
        assert_eq!(stopped.status.code(), Some(99), "{stopped:?}");
        assert_eq!(log(&home), before);
    }
    home.ok(&["run"]);
    let after = log(&home);
    assert_eq!(after.lines().count(), 5_004);
    let died: Vec<_> = after
        .lines()
        .filter(|l| l.starts_with("died "))
        .map(|l| field(l, "run"))
        .collect();
    assert_eq!(died, ["41", "42"]);
    assert_eq!(field(&end(&home), "run"), "43");
    assert!(
        !fs::read_dir(&home.places.run)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".new"))
    );
    home.ok(&["check", "mine"]);

    fs::write(
        journal(&home),
        "start 2026-12-09T21:00:03Z run=70 version=0.1.0 settings=1 kind=full\nend something torn",
    )
    .unwrap();
    home.ok(&["run"]);
    assert!(
        log(&home)
            .lines()
            .any(|line| line.starts_with("died ") && field(line, "run") == "70")
    );
}

#[test]
fn an_out_of_range_run_number_cannot_stop_later_runs() {
    let home = Home::new();
    let folder = home.folder("notes");
    corpus(&folder, 1);
    choose(&home, &folder);
    home.ok(&["run", "--light"]);
    let mut history = log(&home);
    history.push_str(
        "start 2026-12-11T03:00:00Z run=18446744073709551615 version=0.1.0 settings=1 kind=full\n",
    );
    fs::write(journal(&home), history).unwrap();
    fs::write(folder.join("00000.txt"), "another woodland").unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(field(&end(&home), "run"), "2");
    assert_eq!(home.ok(&["text", "mine", "00000.txt"]), "another woodland");
    home.ok(&["check", "mine"]);
}

#[test]
fn corrupt_documents_do_not_stop_the_reader() {
    let home = Home::new();
    let folder = home.folder("notes");
    corpus(&folder, 10);
    for i in 0..30u64 {
        let path = folder.join(format!("bad-{i:02}.docx"));
        fs::write(&path, format!("corrupt file #{i}")).unwrap();
        pin_mtime(&path, 42);
    }
    choose(&home, &folder);
    home.ok(&["run", "--light"]);
    let line = end(&home);
    assert_eq!(field(&line, "failed"), "30", "{line}");
    assert!(!line.contains("stopped="), "{line}");
    assert_eq!(
        home.ok(&["search", "mine", "forest", "--words", "-n", "20"])
            .lines()
            .count(),
        10
    );
    home.ok(&["check", "mine"]);
}

#[test]
fn refusals_are_ends_and_leave_the_index_alone() {
    let home = Home::new();
    let source = home.folder("notes");
    fs::write(source.join("one.txt"), "forest").unwrap();
    choose(&home, &source);
    home.ok(&["run"]);
    let index = home.index();
    let open = || {
        jsr_store::Writer::open(
            std::sync::Arc::new(jsr_store::disk::RealDisk::new(&index)),
            jsr_store::Options::default(),
        )
        .unwrap()
    };
    let hold = open();
    assert_eq!(home.jsr(&["run"]).status.code(), Some(1));
    assert_eq!(field(&end(&home), "reason"), "failed");
    assert!(end(&home).contains(" why=\""));
    drop(hold);

    let snapshot = || -> BTreeMap<_, _> {
        fs::read_dir(&index)
            .unwrap()
            .flatten()
            .map(|entry| (entry.file_name(), fs::read(entry.path()).unwrap()))
            .collect()
    };
    let commit = fs::read_dir(&index)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("commit-"))
        .max_by_key(|entry| entry.file_name())
        .unwrap()
        .path();
    fs::write(commit, b"damaged").unwrap();
    let before = snapshot();
    assert_eq!(home.jsr(&["run"]).status.code(), Some(2));
    assert!(end(&home).contains("run jsr rebuild"));
    assert_eq!(snapshot(), before);
}

#[test]
fn an_unwritable_progress_note_is_reported_without_failing_the_run() {
    let home = Home::new();
    let source = home.folder("notes");
    fs::write(source.join("one.txt"), "forest").unwrap();
    fs::write(source.join("two.txt"), "sunflower").unwrap();
    choose(&home, &source);
    home.ok(&["run"]);
    let run_number = field(&end(&home), "run").parse::<u64>().unwrap() + 1;
    let progress = home.places.run.join("progress.json");
    fs::remove_file(&progress).unwrap();
    fs::create_dir(&progress).unwrap();
    let foreign = progress.join("another file");
    fs::write(&foreign, "leave this alone").unwrap();
    fs::remove_file(source.join("one.txt")).unwrap();
    let run = home.jsr(&["run"]);
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    let line = end(&home);
    assert_eq!(
        field(&line, "run").parse::<u64>().unwrap(),
        run_number,
        "{line}"
    );
    assert_eq!(field(&line, "reason"), "done", "{line}");
    let report = String::from_utf8_lossy(&run.stderr);
    assert!(report.contains("progress.json"), "{report}");
    assert!(fs::symlink_metadata(&progress).unwrap().is_dir());
    assert!(fs::symlink_metadata(&foreign).unwrap().is_file());
    assert_eq!(fs::read(foreign).unwrap(), b"leave this alone");
    assert_eq!(fs::read_dir(progress).unwrap().count(), 1);
    assert_eq!(files(&home), BTreeSet::from(["two.txt".into()]));
    assert_eq!(home.ok(&["text", "mine", "two.txt"]), "sunflower");
    home.ok(&["check", "mine"]);
}

#[cfg(unix)]
#[test]
fn an_unseen_place_does_not_consume_a_reachable_fingerprint_turn() {
    use std::os::unix::fs::PermissionsExt;
    for nested in [false, true] {
        let home = Home::new();
        let docs = home.folder("documents");
        let archive = home.folder("documents/a-archive");
        let live = home.folder("documents/b-live");
        let anchor = archive.join("anchor.txt");
        let target = live.join("time.txt");
        // The newest change may be looked at outside the turns. This file takes that look,
        // so finding the target still needs the turn itself.
        let newest = live.join("z-newest.txt");
        for (path, text) in [(&anchor, "north"), (&target, "early"), (&newest, "first")] {
            fs::write(path, text).unwrap();
            pin_mtime(path, 42);
        }
        if nested {
            choose(&home, &docs);
        } else {
            choose(&home, &archive);
            choose(&home, &live);
        }
        home.ok(&["run", "--light"]);
        for (path, text) in [(&anchor, "south"), (&target, "later"), (&newest, "final")] {
            fs::write(path, text).unwrap();
            pin_mtime(path, 42);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Only one turn. The older file remains searchable, but cannot take it.
        let flags = [
            "--light",
            "--bound",
            "period-ms=3",
            "--bound",
            "interval-ms=1",
        ];
        let permissions = fs::metadata(&archive).unwrap().permissions();
        fs::set_permissions(&archive, fs::Permissions::from_mode(0o000)).unwrap();
        let denied = fs::read_dir(&archive).is_err();
        let report = home.report(&flags);
        fs::set_permissions(&archive, permissions).unwrap();
        assert!(denied);
        let hit = |term| !home.ok(&["search", "mine", term, "--words"]).is_empty();
        assert!(hit("later") && !hit("early"), "{report}");
        assert!(hit("north") && !hit("south"));
        let extra = u64::from(cfg!(target_os = "linux"));
        assert_eq!(hit("final"), extra == 1, "{report}");
        assert_eq!(report["rechecked"], 1 + extra);
        // Coming back still entitles the archive to its older turn.
        assert_eq!(home.report(&flags)["rechecked"], 1);
        assert!(hit("south") && !hit("north"));
        home.ok(&["check", "mine"]);
    }
}

#[test]
fn fingerprints_return_in_order_and_find_metadata_preserving_edits() {
    let home = Home::new();
    let source = home.folder("notes");
    for i in 0..6 {
        fs::write(source.join(format!("{i}.txt")), format!("sunny {i}")).unwrap();
        pin_mtime(&source.join(format!("{i}.txt")), 100);
    }
    choose(&home, &source);
    home.ok(&["run", "--light"]);
    fs::write(source.join("5.txt"), "rainy 5").unwrap();
    pin_mtime(&source.join("5.txt"), 100);
    let mut total = 0;
    for _ in 0..5 {
        let report = home.report(&[
            "--light",
            "--bound",
            "period-ms=3",
            "--bound",
            "interval-ms=1",
        ]);
        let checked = report["rechecked"].as_u64().unwrap();
        assert!(checked <= 4, "{report}");
        total += checked;
    }
    assert!(total >= 6);
    assert_eq!(home.ok(&["text", "mine", "5.txt"]), "rainy 5");
    assert!(
        note(&home, "looks.json")["oldest_check"]
            .as_str()
            .unwrap()
            .ends_with('Z')
    );
    home.ok(&["check", "mine"]);
}

#[cfg(unix)]
#[test]
fn ordinary_edits_moves_and_deletions_are_visible_and_unopened_edits_keep_text() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let folder = home.folder("notes");
    for (path, text) in [
        ("edit.txt", "oldforest"),
        ("delete.txt", "deleteword"),
        ("move.txt", "moveword"),
    ] {
        fs::write(folder.join(path), text).unwrap();
    }
    choose(&home, &folder);
    home.ok(&["run"]);
    fs::remove_file(folder.join("delete.txt")).unwrap();
    fs::rename(folder.join("move.txt"), folder.join("moved.txt")).unwrap();
    fs::write(folder.join("new.txt"), "newword").unwrap();
    let edited = folder.join("edit.txt");
    fs::write(&edited, "replacementword").unwrap();
    fs::set_permissions(&edited, fs::Permissions::from_mode(0o000)).unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(
        files(&home),
        BTreeSet::from(["edit.txt".into(), "moved.txt".into(), "new.txt".into()])
    );
    assert_eq!(home.ok(&["text", "mine", "edit.txt"]), "oldforest");
    assert!(
        home.ok(&["search", "mine", "oldforest", "--words"])
            .contains("edit.txt")
    );
    let rows = lines(&home.ok(&["list", "mine"]));
    let row = rows.iter().find(|r| r["path"] == "edit.txt").unwrap();
    assert!(row["outcome"].as_str().unwrap().starts_with("unopened "));
    assert!(
        home.ok(&["search", "mine", "deleteword", "--words"])
            .is_empty()
    );
    assert!(
        home.ok(&["search", "mine", "moveword", "--words"])
            .contains("moved.txt")
    );
    fs::set_permissions(&edited, fs::Permissions::from_mode(0o600)).unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(home.ok(&["text", "mine", "edit.txt"]), "replacementword");
    home.ok(&["check", "mine"]);
}

#[cfg(unix)]
fn spawn(home: &Home, args: &[&str]) -> Child {
    home.command(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[cfg(any(unix, feature = "planted"))]
fn wait_for_start(home: &Home, child: &mut Child, previous: usize) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while log(home)
        .lines()
        .filter(|line| line.starts_with("start "))
        .count()
        == previous
    {
        assert!(
            child.try_wait().unwrap().is_none(),
            "run ended before start"
        );
        assert!(Instant::now() < deadline, "run hasn't started");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Short slices until nothing is left to do. On a busy computer starting and listing the files
/// can use up a short slice. So once two in a row read next to nothing, the next ones are twice
/// as long. Of 2,000 files at most 40 slices read more than that, which leaves fewer than
/// `Short::MOST` in all.
struct Short {
    ms: u64,
    idle: u32,
}

impl Short {
    const MOST: usize = 90;

    fn new() -> Self {
        Self { ms: 200, idle: 0 }
    }

    fn bound(&self) -> String {
        format!("slice-ms={}", self.ms)
    }

    fn ended(&mut self, line: &str) {
        if field(line, "read").parse::<usize>().unwrap() >= 50 {
            self.idle = 0;
            return;
        }
        self.idle += 1;
        if self.idle > 1 {
            self.ms *= 2;
            assert!(self.ms < 30_000, "no slice gets on: {line}");
        }
    }
}

#[test]
fn two_hundred_millisecond_slices_end_with_the_same_index() {
    let sliced = Home::new();
    let full = Home::new();
    let folder = sliced.folder("notes");
    corpus(&folder, 2_000);
    choose(&sliced, &folder);
    choose(&full, &folder);
    full.ok(&["run"]);
    let mut reasons = Vec::new();
    let mut reads = 0;
    let mut slice = Short::new();
    for _ in 0..Short::MOST {
        sliced.ok(&["run", "--bound", &slice.bound()]);
        let line = end(&sliced);
        assert_eq!(field(&line, "failed"), "0");
        let read = field(&line, "read").parse::<usize>().unwrap();
        reads += read;
        let reason = field(&line, "reason");
        reasons.push(reason.to_owned());
        // The last file can be committed as the slice expires. In that case
        // the next walk has to finish with nothing left to read.
        if reason == "nothing-to-do" {
            assert_eq!(read, 0);
            assert_eq!(field(&line, "complete"), "yes");
            assert_eq!(field(&line, "listed"), "2000");
            break;
        }
        if reason == "done" {
            break;
        }
        slice.ended(&line);
    }
    assert!(matches!(
        reasons.pop().as_deref(),
        Some("done" | "nothing-to-do")
    ));
    assert_eq!(reads, 2_000);
    assert!(!reasons.is_empty());
    assert!(reasons.iter().all(|s| s == "slice-over"), "{reasons:?}");
    let log = log(&sliced);
    assert_eq!(
        log.lines().filter(|l| l.starts_with("start ")).count(),
        reasons.len() + 1
    );
    assert_eq!(
        log.lines().filter(|l| l.starts_with("end ")).count(),
        reasons.len() + 1
    );
    same_index(&sliced, &full, &[]);
    let before = files(&sliced);
    for _ in 0..3 {
        sliced.ok(&["run", "--bound", "slice-ms=1"]);
        assert_eq!(files(&sliced), before);
    }
}

#[cfg(unix)]
#[test]
fn killed_slices_resume_to_the_same_index() {
    let sliced = Home::new();
    let full = Home::new();
    let folder = sliced.folder("notes");
    corpus(&folder, 2_000);
    choose(&sliced, &folder);
    choose(&full, &folder);
    full.ok(&["run"]);
    let mut kills = 0;
    let mut random = 17u64;
    let mut slice = Short::new();
    let mut finished = false;
    // The later kills can meet an index with nothing left to do.
    for _ in 0..Short::MOST {
        let bound = slice.bound();
        let args = ["run", "--bound", &bound];
        sliced.ok(&args);
        let line = end(&sliced);
        finished = matches!(field(&line, "reason"), "done" | "nothing-to-do");
        if finished && kills >= 10 {
            break;
        }
        if !finished {
            slice.ended(&line);
        }
        let previous = log(&sliced)
            .lines()
            .filter(|l| l.starts_with("start "))
            .count();
        let mut child = spawn(&sliced, &args);
        wait_for_start(&sliced, &mut child, previous);
        random = (random * 75 + 74) % 65_537;
        thread::sleep(Duration::from_millis(1 + random % 27));
        child.kill().unwrap();
        let status = child.wait().unwrap();
        // On a busy computer the run can come to its end before the signal does.
        if !log(&sliced).lines().last().unwrap().starts_with("end ") {
            assert!(!status.success());
            kills += 1;
        }
    }
    assert!(finished, "{}", end(&sliced));
    assert!(kills > 0);
    assert_eq!(
        log(&sliced)
            .lines()
            .filter(|l| l.starts_with("died "))
            .count(),
        kills
    );
    same_index(&sliced, &full, &[]);
}

#[cfg(feature = "planted")]
#[test]
fn interruptions_between_the_lock_and_end_recover() {
    for phase in [
        "run-locked",
        "started",
        "scratch-emptied",
        "committed",
        "progress-written",
        "looks-written",
        "before-end",
    ] {
        let home = Home::new();
        let folder = home.folder("notes");
        choose(&home, &folder);
        home.ok(&["run"]);
        fs::write(folder.join("one.txt"), "resumed").unwrap();
        let run = &home.places.run;
        for path in [
            run.join("scratch/stale"),
            run.join(".looks.json.10-14.new"),
            run.join(".progress.json.10-15.new"),
            run.join(".journal.log.10-16.new"),
            home.places.data.join(".indexes.json.10-17.new"),
        ] {
            fs::write(path, b"stale").unwrap();
        }
        fs::write(run.join("foreign"), b"stay").unwrap();
        let stopped = home
            .command(&["run"])
            .env("JSR_STOP_RUN", phase)
            .output()
            .unwrap();
        assert_eq!(stopped.status.code(), Some(99), "{phase}: {stopped:?}");
        home.ok(&["run"]);
        home.ok(&["check", "mine"]);
        assert_eq!(home.ok(&["text", "mine", "one.txt"]), "resumed");
        assert_eq!(
            log(&home)
                .lines()
                .filter(|l| l.starts_with("died "))
                .count(),
            usize::from(phase != "run-locked"),
            "{phase}"
        );
        assert_eq!(fs::read_dir(run.join("scratch")).unwrap().count(), 0);
        assert_eq!(fs::read(run.join("foreign")).unwrap(), b"stay");
        assert!(!home.places.data.join(".indexes.json.10-17.new").exists());
    }
}

#[cfg(feature = "planted")]
#[test]
fn interrupted_walks_keep_all_old_files_until_the_folder_finishes() {
    let interrupted = |after_events: u64| {
        let home = Home::new();
        let early = home.folder("a");
        let late = home.folder("z");
        corpus(&early, 3);
        corpus(&late, 40);
        choose(&home, &early);
        choose(&home, &late);
        home.ok(&["run"]);
        let old = home.ok(&["list", "mine"]);
        fs::remove_file(early.join("00000.txt")).unwrap();
        fs::remove_file(late.join("00001.txt")).unwrap();
        let args = ["run", "--small"];
        let output = home
            .command(&args)
            .env("JSR_TEST_WALK_CUT_AFTER", after_events.to_string())
            .output()
            .unwrap();
        personal_support::success(output, &args);
        let looked = note(&home, "looks.json");
        let line = end(&home);
        assert_eq!(field(&line, "reason"), "slice-over");
        assert_eq!(field(&line, "complete"), "no");
        assert_eq!(field(&line, "listed").parse::<u64>().unwrap(), after_events);
        let after = home.ok(&["list", "mine"]);
        let has_row = |text: &str, folder: &Path, path: &str| {
            lines(text)
                .into_iter()
                .any(|r| r["folder"] == name(folder) && r["path"] == path)
        };
        assert!(has_row(&old, &late, "00001.txt"));
        assert!(
            has_row(&after, &late, "00001.txt"),
            "{after_events}: {looked}"
        );
        assert_eq!(
            has_row(&after, &early, "00000.txt"),
            after_events == 1,
            "{looked}"
        );
        home.ok(&["check", "mine"]);
        home.ok(&["run"]);
        assert!(!has_row(&home.ok(&["list", "mine"]), &late, "00001.txt"));
    };
    // The small driver's many commits mostly wait for the disk, so the three wait together.
    thread::scope(|scope| {
        for after_events in [1, 7, 30] {
            scope.spawn(move || interrupted(after_events));
        }
    });
}

#[cfg(feature = "planted")]
#[test]
fn a_cut_while_matching_old_rows_keeps_the_index_consistent() {
    let home = Home::new();
    let folder = home.folder("notes");
    let archive = folder.join("archive");
    fs::create_dir(&archive).unwrap();
    fs::write(archive.join("old.txt"), "removed").unwrap();
    fs::write(folder.join("kept.txt"), "keepword").unwrap();
    choose(&home, &folder);
    home.ok(&["run", "--light"]);
    let before = files(&home);
    fs::remove_dir_all(archive).unwrap();

    let args = ["run", "--light"];
    let output = home
        .command(&args)
        .env("JSR_TEST_WALK_CUT_ON_OLD_ROW", "1")
        .output()
        .unwrap();
    personal_support::success(output, &args);
    let line = end(&home);
    assert_eq!(field(&line, "reason"), "slice-over");
    assert_eq!(field(&line, "complete"), "no");
    home.ok(&["check", "mine"]);
    assert_eq!(files(&home), before);

    let assert_kept_searchable = || {
        let rows = lines(&home.ok(&["search", "mine", "keepword", "--json"]));
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["path"], "kept.txt");
    };
    assert_kept_searchable();
    home.ok(&args);
    home.ok(&["check", "mine"]);
    assert_eq!(files(&home), BTreeSet::from(["kept.txt".into()]));
    assert_kept_searchable();
}

#[cfg(feature = "planted")]
#[test]
fn changed_paused_and_unreadable_settings_interrupt_an_active_walk() {
    for change in ["edit", "pause", "unreadable"] {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 120);
        choose(&home, &folder);
        let mut child = home
            // The change ends this long walk early, also where changing takes seconds.
            .command(&["run", "--bound", "slice-ms=6000"])
            .env("JSR_TEST_WALK_ENTRY_MS", "45")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        wait_for_start(&home, &mut child, 0);
        match change {
            "edit" => {
                home.ok(&["settings", "pace", "full"]);
            }
            "pause" => {
                home.ok(&["settings", "work", "paused"]);
            }
            _ => fs::write(home.places.settings.join("settings.json"), b"{").unwrap(),
        }
        let ended = Instant::now() + Duration::from_secs(60);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= ended {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{change}: the run goes on");
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(child.wait().unwrap().success());
        assert_eq!(field(&end(&home), "reason"), "settings-changed", "{change}");
        assert_eq!(field(&end(&home), "complete"), "no", "{change}");
        match change {
            "edit" => {
                home.ok(&["run"]);
            }
            "pause" => {
                home.ok(&["run"]);
                assert_eq!(
                    field(log(&home).lines().last().unwrap(), "reason"),
                    "paused"
                );
            }
            _ => assert_eq!(home.jsr(&["run"]).status.code(), Some(1)),
        }
    }
}

#[cfg(feature = "planted")]
#[test]
fn broken_reader_stops_and_recovers_without_charging_files() {
    let home = Home::new();
    let folder = home.folder("notes");
    corpus(&folder, 27);
    choose(&home, &folder);
    let broken = || {
        let output = home
            .command(&["run", "--light"])
            .env("JSR_STREAM_FAULT", "crash:1")
            .env("JSR_FRESH_FAULT", "crash")
            .output()
            .unwrap();
        personal_support::success(output, &["run", "--light"]);
        end(&home)
    };
    let first = broken();
    assert_eq!(field(&first, "stopped"), "reading", "{first}");
    assert_eq!(field(&first, "read"), "20", "{first}");
    assert_eq!(field(&broken(), "read"), "1");
    home.ok(&["run", "--light"]);
    assert!(!end(&home).contains("stopped="));
    assert_eq!(files(&home).len(), 27);
    assert_eq!(
        home.ok(&["text", "mine", "00026.txt"]),
        "sunflower forest 26\n"
    );
    home.ok(&["check", "mine"]);
}

#[cfg(feature = "planted")]
#[test]
fn a_hanging_reader_cannot_hold_a_slice() {
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("old.txt"), "already searchable").unwrap();
    pin_mtime(&folder.join("old.txt"), 41);
    choose(&home, &folder);
    home.ok(&["run", "--light", "--bound", "ms=1500"]);
    fs::write(folder.join("new.txt"), "recovered in another slice").unwrap();
    let helper_log = home.root.join("helpers.log");
    // On a busy computer a short slice can end before the reader has the file, and proves
    // nothing. The longest one still ends while the reader hangs.
    let hung = || fs::read_to_string(&helper_log).is_ok_and(|log| log.contains("hang"));
    for slice in [300, 600, 1_200, 2_400] {
        let bound = format!("slice-ms={slice}");
        let args = ["run", "--light", "--bound", &bound, "--bound", "ms=1500"];
        let started = Instant::now();
        let output = personal_support::finish(
            home.command(&args)
                .env("JSR_STREAM_FAULT", "hang:1")
                .env("JSR_FRESH_FAULT", "hang")
                .env("JSR_HELPER_LOG", &helper_log),
        );
        let elapsed = started.elapsed();
        personal_support::success(output, &args);
        let line = end(&home);
        assert_eq!(field(&line, "reason"), "slice-over", "{elapsed:?} {line}");
        // The slice, the bound of the file in hand and ten seconds for all else.
        let limit = Duration::from_millis(slice + 1_500 + 10_000);
        assert!(elapsed < limit, "{elapsed:?}");
        if hung() {
            break;
        }
    }
    let line = end(&home);
    assert_eq!(field(&line, "failed"), "1", "{line}");
    assert!(hung(), "no slice came to the reader");
    assert_eq!(home.ok(&["text", "mine", "old.txt"]), "already searchable");
    home.ok(&["run", "--light", "--bound", "ms=1500"]);
    assert_eq!(
        home.ok(&["text", "mine", "new.txt"]),
        "recovered in another slice"
    );
    home.ok(&["check", "mine"]);
}

#[cfg(feature = "planted")]
#[test]
fn a_busy_folder_cannot_take_every_reading_turn() {
    let home = Home::new();
    let busy = home.folder("a");
    let quiet = home.folder("z");
    corpus(&quiet, 8);
    choose(&home, &busy);
    choose(&home, &quiet);
    // Turns are counted in files read, not in slices: a crowded machine
    // reads fewer files in a slice. An equal share needs 16 to 20.
    let (mut quiet_served, mut read, mut round, mut turns) = (0, 0, 0, 40);
    while quiet_served < 8 && read < turns {
        assert!(round < 400, "slices that read nothing: {}", end(&home));
        for i in 0..100 {
            fs::write(
                busy.join(format!("busy-{i:03}.txt")),
                format!("busier {round} item {i}"),
            )
            .unwrap();
            // The busy folder can claim an earlier mtime on every new version.
            pin_mtime(&busy.join(format!("busy-{i:03}.txt")), 100 + round);
        }
        let args = ["run", "--light", "--bound", "slice-ms=250"];
        let result = personal_support::finish(home.command(&args).env("JSR_TEST_HELPER_MS", "12"));
        personal_support::success(result, &args);
        read += field(&end(&home), "read").parse::<usize>().unwrap();
        if round == 0 && field(&end(&home), "complete") == "no" {
            // The first slice ended before it saw the quiet folder: the busy
            // files wait longer, and each may be read once before.
            turns += 100;
        }
        round += 1;
        quiet_served = lines(&home.ok(&["list", "mine"]))
            .iter()
            .filter(|row| row["folder"] == name(&quiet) && row["fingerprint"].is_string())
            .count();
    }
    assert_eq!(quiet_served, 8, "after {read} files read");
}

#[cfg(feature = "planted")]
fn an_older_wait_survives_new_arrivals(edited: bool) {
    let home = Home::new();
    let folder = home.folder("notes");
    let target = folder.join("z-waiting.txt");
    choose(&home, &folder);
    if edited {
        fs::write(&target, "old forest").unwrap();
        pin_mtime(&target, 41);
        home.ok(&["run", "--light"]);
    }
    let expected = "waiting file now searchable";
    fs::write(&target, expected).unwrap();
    // Older than every arrival: files that began to wait together are read newest first.
    pin_mtime(&target, 40);
    let arrivals = 24;
    let slice = Cell::new(600);
    let run = |round| {
        for i in 0..arrivals {
            let path = folder.join(format!("arrival-{round:02}-{i:03}.txt"));
            fs::write(&path, format!("fresh text from round {round} item {i}")).unwrap();
            pin_mtime(&path, 42);
        }
        loop {
            let ms = slice.get();
            let bound = format!("slice-ms={ms}");
            let args = ["run", "--light", "--bound", &bound];
            // At a twelfth of the slice for each file, no slice reads all arrivals.
            let result = personal_support::finish(
                home.command(&args)
                    .env("JSR_TEST_HELPER_MS", (ms / 12).to_string()),
            );
            personal_support::success(result, &args);
            let line = end(&home);
            let read = field(&line, "read").parse::<usize>().unwrap();
            assert!(read < arrivals, "{line}");
            if read > 0 {
                return read;
            }
            // On a busy computer a slice can end before its first file.
            assert!(ms < 10_000, "no slice reads: {line}");
            slice.set(ms * 2);
        }
    };
    let found = || home.jsr(&["text", "mine", "z-waiting.txt"]).stdout == expected.as_bytes();
    run(0);
    assert!(!found(), "fixture did not leave the target waiting");
    let waiting = lines(&home.ok(&["list", "mine"]))
        .iter()
        .filter(|row| row["outcome"] == "waiting")
        .count();
    assert!(waiting > 0);
    fs::remove_file(journal(&home)).unwrap();
    let mut smallest = arrivals;
    for round in 1..=waiting + 2 {
        smallest = smallest.min(run(round));
        if found() {
            assert!(round <= waiting.div_ceil(smallest) + 2);
            return;
        }
        assert!(
            round < waiting.div_ceil(smallest) + 2,
            "{waiting} files were waiting and each run read at least {smallest}"
        );
    }
    panic!("the target was still waiting after {waiting} files had their turn");
}

#[cfg(feature = "planted")]
#[test]
fn an_edited_waiting_file_precedes_new_arrivals() {
    an_older_wait_survives_new_arrivals(true);
}

#[cfg(feature = "planted")]
#[test]
fn a_new_waiting_file_precedes_new_arrivals() {
    an_older_wait_survives_new_arrivals(false);
}

#[cfg(target_os = "linux")]
fn sparse(path: &Path) {
    File::create(path).unwrap().set_len(3 << 30).unwrap();
    pin_mtime(path, 42);
}

#[cfg(target_os = "linux")]
#[test]
fn a_fingerprint_in_hand_finishes_past_the_slice() {
    let home = Home::new();
    let a = home.folder("a");
    let b = home.folder("b");
    choose(&home, &a);
    choose(&home, &b);
    // Let the periodic recheck use an older fingerprint on the following run.
    let anchor = a.join("anchor.txt");
    fs::write(&anchor, "older fingerprint").unwrap();
    pin_mtime(&anchor, 41);
    home.ok(&["run", "--light", "--bound", "ms=240000"]);
    let large = b.join("000-giant.txt");
    File::create(&large).unwrap().set_len(4 << 30).unwrap();
    pin_mtime(&large, 42);
    corpus(&a, 3);
    corpus(&b, 3);
    for folder in [&a, &b] {
        for i in 0..3 {
            pin_mtime(&folder.join(format!("{i:05}.txt")), 43);
        }
    }
    let rows = || {
        lines(&home.ok(&["list", "mine"]))
            .into_iter()
            .filter(|row| row["type"] == "place" && row["path"] != "anchor.txt")
            .collect::<Vec<_>>()
    };
    let giant = || {
        rows()
            .into_iter()
            .find(|row| row["path"] == "000-giant.txt")
    };
    // The slice has to end while the giant is in hand. On a busy computer it can end before
    // the giant's turn; then the next one is longer.
    let mut fingerprinted = 0;
    let mut slice = 900;
    let first = loop {
        let bound = format!("slice-ms={slice}");
        let started = Instant::now();
        let report = home.report(&["--light", "--bound", &bound, "--bound", "ms=240000"]);
        let elapsed = started.elapsed();
        let line = end(&home);
        assert_eq!(field(&line, "reason"), "slice-over", "{report} {line}");
        let limit = Duration::from_millis(slice + 240_000 + 30_000);
        assert!(elapsed <= limit, "{elapsed:?}");
        fingerprinted += report["fingerprinted"].as_u64().unwrap();
        let settled = rows()
            .iter()
            .filter(|row| row["outcome"] != "waiting")
            .count();
        assert_eq!(
            fingerprinted, settled as u64,
            "a fingerprint in hand was thrown away: {report} {line}"
        );
        if let Some(giant) = giant().filter(|giant| giant["outcome"] != "waiting") {
            assert_eq!(
                giant["outcome"], "over file-bytes",
                "{giant} {report} {line}"
            );
            break giant;
        }
        assert!(slice < 10_000, "no slice came to the giant: {line}");
        slice *= 2;
    };
    let report = home.report(&["--light", "--bound", "ms=240000"]);
    assert_eq!(report["fingerprinted"], 7 - fingerprinted, "{report}");
    assert_eq!(giant(), Some(first));
    for folder in [&a, &b] {
        for i in 0..3 {
            let path = format!("{i:05}.txt");
            assert_eq!(
                home.ok(&["text", "mine", name(folder), &path]),
                format!("sunflower forest {i}\n"),
            );
        }
    }
    home.ok(&["check", "mine"]);
}

#[cfg(target_os = "linux")]
#[test]
fn fingerprint_timeouts_do_not_stop_reading_and_become_lasting() {
    let home = Home::new();
    let folder = home.folder("notes");
    choose(&home, &folder);
    let giant = folder.join("000-giant.txt");
    fs::write(&giant, "keep serving this text").unwrap();
    pin_mtime(&giant, 41);
    // Too short for the giant on any computer, long enough for the others on a busy one.
    let short = ["--light", "--bound", "ms=500"];
    home.report(&short);
    sparse(&giant);
    corpus(&folder, 3);
    for i in 0..3 {
        pin_mtime(&folder.join(format!("{i:05}.txt")), 43);
    }
    for attempt in 1..=3 {
        let report = home.report(&short);
        let line = end(&home);
        assert_eq!(field(&line, "failed"), "1", "{report} {line}");
        assert_eq!(field(&line, "read"), if attempt == 1 { "3" } else { "0" });
        assert!(
            lines(&home.ok(&["list", "mine"])).iter().any(|row| {
                row["path"] == "000-giant.txt"
                    && row["outcome"] == "failed time bound while fingerprinting"
            }),
            "{report}"
        );
        assert_eq!(
            home.ok(&["text", "mine", "000-giant.txt"]),
            "keep serving this text"
        );
    }
    let fourth = home.report(&short);
    assert_eq!(fourth["fingerprinted"], 0, "{fourth}");
    assert_eq!(field(&end(&home), "failed"), "0", "{fourth}");
    let raised = home.report(&["--light", "--bound", "ms=240000"]);
    assert_eq!(raised["fingerprinted"], 4, "{raised}");
    assert!(
        lines(&home.ok(&["list", "mine"]))
            .iter()
            .any(|row| { row["path"] == "000-giant.txt" && row["outcome"] == "over file-bytes" })
    );
    home.ok(&["check", "mine"]);
}

#[test]
fn an_unchanged_periodic_read_of_a_recent_file_gets_a_second_look() {
    let home = Home::new();
    let folder = home.folder("notes");
    let file = folder.join("z.txt");
    let other = folder.join("a.txt");
    fs::write(&other, "older").unwrap();
    pin_mtime(&other, 17);
    fs::write(&file, "teal").unwrap();
    pin_mtime(&file, 1_000);
    choose(&home, &folder);
    // A file stamped ahead of the first clock becomes recent on a later check.
    home.report(&["--light", "--now", "0"]);
    let both = home.report(&[
        "--light",
        "--now",
        "1000000000000",
        "--bound",
        "period-ms=1",
        "--bound",
        "interval-ms=1",
    ]);
    assert_eq!(both["rechecked"], 2);
    fs::write(&file, "lime").unwrap();
    pin_mtime(&file, 1_000);
    let next = home.report(&["--light", "--now", "1009000000000"]);
    assert_eq!(home.ok(&["text", "mine", "z.txt"]), "lime");
    assert_eq!(next["fingerprinted"], 1);
    assert_eq!(next["rechecked"], 1);
    let quiet = home.report(&["--light", "--now", "1010000000000"]);
    assert_eq!(quiet["fingerprinted"], 0);
    home.ok(&["check", "mine"]);
}

#[test]
fn a_recent_file_is_checked_again_after_a_metadata_preserving_edit() {
    let home = Home::new();
    let folder = home.folder("notes");
    choose(&home, &folder);
    corpus(&folder, 300);
    for i in 0..300 {
        pin_mtime(&folder.join(format!("{i:05}.txt")), 42);
    }
    for _ in 0..2 {
        home.ok(&["run", "--light"]);
    }
    let path = folder.join("recent.txt");
    // The run must read the file within two seconds of its date to count it as recent. A busy
    // computer takes another try, dated ahead to the middle of what the last one took.
    let near = Duration::from_secs(2);
    let mut ahead = Duration::ZERO;
    let mut mtime = SystemTime::UNIX_EPOCH;
    let date = |mtime| {
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(mtime))
            .unwrap();
    };
    let recent = (0..10).any(|_| {
        let started = SystemTime::now();
        mtime = started + ahead;
        fs::write(&path, "first forest").unwrap();
        date(mtime);
        home.ok(&["run", "--light"]);
        let took = started.elapsed().unwrap();
        assert_eq!(home.ok(&["text", "mine", "recent.txt"]), "first forest");
        fs::write(&path, "other forest").unwrap();
        date(mtime);
        let recent = took < ahead + near;
        ahead = (took / 2).min(near - Duration::from_millis(100));
        recent
    });
    assert!(recent, "no light run came to its end within four seconds");
    // A run also looks at the newest changed file. This older one takes that look,
    // so only the second look at a recent file can find the edit.
    thread::sleep(Duration::from_millis(5));
    let newest = folder.join("00299.txt");
    fs::write(&newest, fs::read(&newest).unwrap()).unwrap();
    pin_mtime(&newest, 42);
    // Now the file is no longer recent.
    let old = mtime + Duration::from_millis(2500);
    thread::sleep(old.duration_since(SystemTime::now()).unwrap_or_default());
    home.ok(&["run", "--light"]);
    assert_eq!(home.ok(&["text", "mine", "recent.txt"]), "other forest");
}

#[cfg(all(feature = "planted", target_os = "linux"))]
mod models {
    use super::*;
    use std::process::Command;

    struct Models<'a> {
        home: &'a Home,
        path: PathBuf,
        tessdata: PathBuf,
        ocr: PathBuf,
    }

    impl<'a> Models<'a> {
        fn new(home: &'a Home) -> Self {
            let path = home.fixture_model();
            let runner = path.join("jsr-embed");
            executable(
                &runner,
                r#"#!/usr/bin/env python3
import json
from pathlib import Path
import struct
import sys
import time

config = json.loads(sys.argv[2])
root = Path(config["library"]).parent
with (root / "vectors.log").open("a") as log:
    log.write("start\n")

def field(s):
    data = s.encode()
    return struct.pack("<I", len(data)) + data

def frame(data):
    sys.stdout.buffer.write(struct.pack("<Q", len(data)) + data)
    sys.stdout.buffer.flush()

runtime = bytes.fromhex("fc44112fbe06d7d689c57e11d3862031f64711007e4ee020f8eed5185fd2c1d3")
frame(b"\x00" + field(config["maker"]) + field("fixture") + runtime * 2 + struct.pack("<I", config["threads"]))
while header := sys.stdin.buffer.read(16):
    magic, request, count = struct.unpack("<4sQI", header)
    assert magic == b"EMRQ"
    for _ in range(count):
        size, = struct.unpack("<I", sys.stdin.buffer.read(4))
        passage = sys.stdin.buffer.read(size)
        assert len(passage) == size
        if b"fixturefuturegroup" in passage and (root / "hold-later-groups").is_file():
            sys.exit(7)
    with (root / "vectors.log").open("a") as log:
        log.write(f"request {count}\n")
    if count and (root / "vector-broken").exists():
        sys.exit(7)
    if count and (root / "vector-slow").exists():
        time.sleep(float((root / "vector-slow").read_text() or 0.018))
    row = struct.pack("<IIf", 2, 384, 1.0) + bytes(383 * 4)
    frame(struct.pack("<BQI", 2, request, count) + row * count)
"#,
            );
            let tessdata = home.folder("fixture/tessdata");
            fs::write(tessdata.join("eng.traineddata"), b"fixture language").unwrap();
            let ocr = path.join("tesseract");
            executable(
                &ocr,
                &format!(
                    r#"#!/bin/sh
echo "$1" >> '{path}/ocr.log'
case "$1" in
    -) echo "<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />"; exit 0;;
esac
/bin/cat >/dev/null
if [ -f '{path}/ocr-broken' ]; then exit 7; fi
if [ -f '{path}/ocr-slow' ]; then /bin/sleep 0.018; fi
printf 'level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n5\t1\t1\t1\t1\t1\t10\t10\t90\t20\t95\tzebrafish\n'
"#,
                    path = path.display()
                ),
            );
            Self {
                home,
                path,
                tessdata,
                ocr,
            }
        }

        fn command(&self, flags: &[&str]) -> Command {
            let args = [
                "run",
                "--route",
                "cheap",
                "--tesseract",
                name(&self.ocr),
                "--tessdata",
                name(&self.tessdata),
                "--language",
                "eng",
            ]
            .into_iter()
            .chain(flags.iter().copied())
            .collect::<Vec<_>>();
            let mut command = self.home.model_command(&self.path, &args);
            // Full pace means six helpers and six workers on every test machine.
            command.env("JSR_TEST_PROCESSORS", "12");
            command
        }

        fn calls(&self, file: &str, call: &str) -> usize {
            fs::read_to_string(self.path.join(file))
                .unwrap_or_default()
                .lines()
                .filter(|line| *line == call)
                .count()
        }

        fn run(&self, flags: &[&str]) -> Value {
            report(self.command(flags), flags)
        }
    }

    fn report(mut command: Command, flags: &[&str]) -> Value {
        let stdout = personal_support::success(personal_support::finish(&mut command), flags);
        let report = stdout
            .lines()
            .find_map(|line| line.strip_prefix("report "))
            .unwrap();
        serde_json::from_str(report).unwrap()
    }

    #[test]
    fn state_reports_the_recogniser_and_languages_discovered_by_the_last_run() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 1);
        choose(&home, &folder);
        let fixture = Models::new(&home);
        fixture.run(&[]);
        // The asking program must rely on the note even after the executable is gone.
        fs::remove_file(&fixture.ocr).unwrap();
        let state = home.json(&["state", "--json"]);
        assert_eq!(
            state["found_by_last_run"]["recogniser"],
            "tesseract 5.0.0-stand-in"
        );
        assert_eq!(
            state["found_by_last_run"]["languages"],
            serde_json::json!(["eng"])
        );
        assert_eq!(
            state["found_by_last_run"]["models"],
            serde_json::json!([name(&fixture.path)])
        );
        assert_eq!(state["settings"]["ocr_languages"][0]["installed"], true);
        assert!(
            home.ok(&["search", "mine", "zebrafish", "--json"])
                .contains("tiff")
        );
    }

    fn executable(path: &Path, script: &str) {
        fs::write(path, script).unwrap();
        personal_support::runnable::make_runnable(path, 0o700);
    }

    fn scans(folder: &Path, count: usize) {
        for i in 0..count {
            // A different uncompressed greyscale TIFF on each path.
            let mut image = b"II*\0\x08\0\0\0".to_vec();
            let tags = [
                (256u16, 4u16, 40u32),
                (257, 4, 40),
                (258, 3, 8),
                (259, 3, 1),
                (262, 3, 1),
                (273, 4, 134),
                (277, 3, 1),
                (278, 4, 40),
                (279, 4, 1_600),
                (284, 3, 1),
            ];
            image.extend((tags.len() as u16).to_le_bytes());
            for (tag, kind, value) in tags {
                image.extend(tag.to_le_bytes());
                image.extend(kind.to_le_bytes());
                image.extend(1u32.to_le_bytes());
                image.extend(value.to_le_bytes());
            }
            image.extend(0u32.to_le_bytes());
            image.extend((0..1_600).map(|p| {
                if p % 37 == i % 37 && p / 37 % 7 <= i / 37 {
                    0
                } else {
                    255
                }
            }));
            fs::write(folder.join(format!("scan-{i:02}.tiff")), image).unwrap();
        }
    }

    #[test]
    fn language_changes_keep_text_and_never_write_in_the_system_folder() {
        let home = Home::new();
        let docs = home.folder("scans");
        scans(&docs, 1);
        choose(&home, &docs);
        let bin = home.folder("bin");
        let system = home.folder("system");
        let eng = system.join("eng.traineddata");
        fs::write(&eng, "one").unwrap();
        let script = r#"#!/bin/sh
root='__ROOT__'
case "$1" in
--list-langs)
 echo "List of available languages in \"$root/system\" (2):"
 for lang in eng fra ENG_1;do if [ -f "$root/system/$lang.traineddata" ];then echo "$lang";fi;done
 exit 0;;
-) echo "<meta name='ocr-system' content='tesseract 5.2.0' />"; exit 0;;
esac
/bin/cat >/dev/null
if [ "$4" = "$root/system" ] && [ -f "$root/corrupt" ];then exit 1;fi
if [ "$1" = stdin ] && [ "$6" = fra ] && [ -f "$root/late" ];then /bin/sleep 2.6;fi
case "$*" in *tessedit_create_tsv*) ;; *) echo admission;exit 0;; esac
echo "$6" >> "$root/read"
if [ -f "$root/break" ];then exit 7;fi
case "$6" in eng) word=albatross;; eng+fra) word=montagne;; ENG_1) word=meadow;; *) exit 8;;esac
printf 'level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n5\t1\t1\t1\t1\t1\t10\t10\t90\t20\t95\t%s\n' "$word"
"#;
        executable(
            &bin.join("tesseract"),
            &script.replace("__ROOT__", name(&home.root)),
        );
        let run = || {
            personal_support::success(
                home.command(&["run"]).env("PATH", &bin).output().unwrap(),
                &["run"],
            )
        };
        let found = |q| !home.ok(&["search", "mine", q, "--json"]).trim().is_empty();
        home.ok(&["settings", "ocr-languages", "eng", "fra"]);
        assert!(run().contains("waiting for languages: fra"));
        assert!(found("albatross"));
        let local = home.places.models.join("tessdata/eng.traineddata");
        assert_eq!(fs::read(&local).unwrap(), b"one");
        assert_eq!(fs::read(&eng).unwrap(), b"one");
        assert_eq!(fs::read_dir(&system).unwrap().count(), 1);
        fs::write(&eng, "changed").unwrap();
        run();
        assert_eq!(fs::read(&local).unwrap(), b"changed");
        fs::write(system.join("fra.traineddata"), "two").unwrap();
        let broken = home.root.join("break");
        fs::write(&broken, b"").unwrap();
        run();
        assert!(found("albatross"));
        fs::remove_file(broken).unwrap();
        run();
        assert!(found("montagne"));
        assert!(!found("albatross"));
        let calls = || fs::read_to_string(home.root.join("read")).unwrap();
        let saved = calls();
        run();
        assert_eq!(calls(), saved);

        // A slow second probe is neither absence nor a reason to publish
        // a reading in the first language only.
        let late = home.root.join("late");
        fs::write(&late, b"").unwrap();
        for limit in ["slice-ms=400", "slice-ms=15000"] {
            let out = home
                .command(&["run", "--bound", limit])
                .env("PATH", &bin)
                .output()
                .unwrap();
            personal_support::success(out, &["run"]);
            assert_eq!(field(&end(&home), "waiting_language_pages"), "0");
            assert!(found("montagne"));
            assert_eq!(calls(), saved);
        }
        fs::remove_file(late).unwrap();

        // A new timestamp warrants a fingerprint check. Once the file
        // proves identical, pending OCR must not inherit that provisional wait.
        let scan = docs.join("scan-00.tiff");
        let touch = |secs| {
            let file = fs::File::options().write(true).open(&scan).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
                .unwrap();
        };
        touch(1_700_000_000);
        home.ok(&["settings", "ocr-languages", "eng"]);
        run();
        assert!(calls().len() > saved.len());
        assert!(found("albatross"));

        assert_eq!(field(&end(&home), "waiting_language_pages"), "0");
        let after_touch = calls();
        run();
        assert_eq!(calls(), after_touch);
        fs::write(&scan, fs::read(&scan).unwrap()).unwrap();
        touch(1_700_001_000);
        home.ok(&["settings", "ocr-languages", "eng", "fra"]);
        run();
        assert!(found("montagne"));
        assert!(!found("albatross"));
        assert_eq!(field(&end(&home), "waiting_language_pages"), "0");
        home.ok(&["settings", "ocr-languages", "eng"]);
        run();
        assert!(found("albatross"));

        // This system pack still lists but no longer loads. The private
        // copy just below it remains usable when chosen on its own.
        let corrupt = home.root.join("corrupt");
        fs::write(&corrupt, b"").unwrap();
        run();
        assert_eq!(field(&end(&home), "waiting_language_pages"), "0");
        assert!(found("albatross"));
        fs::remove_file(corrupt).unwrap();

        // The settings grammar includes capitals, digits and underscore.
        fs::write(system.join("ENG_1.traineddata"), "three").unwrap();
        home.ok(&["settings", "ocr-languages", "ENG_1"]);
        run();
        assert!(found("meadow"));
        let saved = calls();
        run();
        assert_eq!(calls(), saved);
        assert_eq!(field(&end(&home), "waiting_language_pages"), "0");

        // A slice ending before any probe cannot mark a served page missing.
        let cut = home
            .command(&["run"])
            .env("PATH", &bin)
            .env("JSR_TEST_WALK_CUT_AFTER", "0")
            .output()
            .unwrap();
        personal_support::success(cut, &["run"]);
        assert_eq!(field(&end(&home), "waiting_language_pages"), "0");
        assert!(found("meadow"));

        // Two native words, as a scan with a typed page label has them: read like any scan,
        // beside its own words, and waiting for a language like any scan.
        fs::write(docs.join("native.pdf"), concat!(
            "%PDF-1.4\n",
            "1 0 obj\n",
            "<< /Type /Catalog /Pages 2 0 R >>\n",
            "endobj\n",
            "2 0 obj\n",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>\n",
            "endobj\n",
            "3 0 obj\n",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\n",
            "endobj\n",
            "4 0 obj\n",
            "<< /Length 49 >>\n",
            "stream\n",
            "BT /F1 14 Tf 10 100 Td (Telescope Sundial) Tj ET\n",
            "endstream\n",
            "endobj\n",
            "5 0 obj\n",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\n",
            "endobj\n",
            "xref\n",
            "0 6\n",
            "0000000000 65535 f \n",
            "0000000009 00000 n \n",
            "0000000058 00000 n \n",
            "0000000115 00000 n \n",
            "0000000241 00000 n \n",
            "0000000339 00000 n \n",
            "trailer\n",
            "<< /Size 6 /Root 1 0 R >>\n",
            "startxref\n",
            "409\n",
            "%%EOF\n",
        )).unwrap();
        run();
        let read = |q| {
            home.ok(&["search", "mine", q, "--json"])
                .contains("native.pdf")
        };
        assert!(read("telescope") && read("meadow"));
        assert_eq!(field(&end(&home), "waiting_pages"), "0");
        let saved = calls();
        run();
        assert_eq!(calls(), saved);
        home.ok(&["settings", "ocr-languages", "ENG_1", "rus"]);
        run();
        assert!(read("telescope") && read("meadow"));
        assert_eq!(field(&end(&home), "waiting_language_pages"), "2");
        assert_eq!(field(&end(&home), "waiting_languages"), "rus");
        assert!(found("meadow"));
        home.ok(&["check", "mine"]);
    }

    include!("personal_support/returned_book.rs");

    #[test]
    fn light_starts_no_models_and_then_full_serves_the_same_records() {
        let light_home = Home::new();
        let full_home = Home::new();
        let source = light_home.folder("notes");
        fs::write(
            source.join("scan.png"),
            include_bytes!("data/scan-memory.png"),
        )
        .unwrap();
        corpus(&source, 6);
        choose(&light_home, &source);
        choose(&full_home, &source);
        let light = Models::new(&light_home);
        let full = Models::new(&full_home);
        light.run(&["--light"]);
        assert!(!light.path.join("ocr.log").exists());
        assert!(!light.path.join("vectors.log").exists());
        let line = end(&light_home);
        assert_eq!(field(&line, "waiting_pages"), "1", "{line}");
        assert!(field(&line, "waiting_vectors").parse::<u64>().unwrap() >= 6);
        assert!(
            log(&light_home)
                .lines()
                .any(|line| line.starts_with("start ") && field(line, "kind") == "light")
        );
        light.run(&[]);
        assert!(
            light.path.join("vectors.log").is_file(),
            "{}",
            end(&light_home)
        );
        assert!(light.path.join("ocr.log").is_file());
        assert!(
            light_home
                .ok(&["text", "mine", "scan.png"])
                .contains("zebrafish")
        );
        assert_eq!(field(&end(&light_home), "waiting_vectors"), "0");
        full.run(&[]);
        same_index(&light_home, &full_home, &[]);
        let sliced_home = Home::new();
        choose(&sliced_home, &source);
        let sliced = Models::new(&sliced_home);
        fs::write(sliced.path.join("vector-slow"), b"").unwrap();
        let mut cuts = 0;
        for _ in 0..20 {
            // Cut short a few times; a busy machine then gets slices it can finish in.
            let slice = if cuts < 5 {
                "slice-ms=90"
            } else {
                "slice-ms=2000"
            };
            sliced.run(&["--bound", slice]);
            if field(&end(&sliced_home), "reason") == "done" {
                break;
            }
            cuts += 1;
        }
        assert!(cuts > 0);
        assert_eq!(field(&end(&sliced_home), "waiting_vectors"), "0");
        same_index(&sliced_home, &full_home, &[]);
        for q in ["forest", "zebrafish", "absent"] {
            let search = |models: &Models<'_>| {
                let args = ["search", "mine", q, "--meaning"];
                let output = models
                    .home
                    .model_command(&models.path, &args)
                    .output()
                    .unwrap();
                personal_support::success(output, &args)
            };
            assert_eq!(search(&light), search(&full), "{q}");
        }
        let wordless = fs::read(light.path.join("ocr.log")).unwrap();
        let vectors = fs::read(light.path.join("vectors.log")).unwrap();
        light.run(&["--light"]);
        assert_eq!(fs::read(light.path.join("ocr.log")).unwrap(), wordless);
        assert_eq!(fs::read(light.path.join("vectors.log")).unwrap(), vectors);
        same_index(&light_home, &full_home, &[]);
        fs::rename(source.join("scan.png"), source.join("moved.png")).unwrap();
        fs::rename(source.join("00000.txt"), source.join("new.txt")).unwrap();
        light.run(&["--light"]);
        assert_eq!(fs::read(light.path.join("ocr.log")).unwrap(), wordless);
        assert_eq!(fs::read(light.path.join("vectors.log")).unwrap(), vectors);
        assert!(
            light_home
                .ok(&["text", "mine", "moved.png"])
                .contains("zebrafish")
        );
        assert_eq!(field(&end(&light_home), "waiting_vectors"), "0");
        light_home.ok(&["check", "mine"]);
    }

    #[test]
    fn an_unchanged_look_does_not_read_finished_scan_records() {
        let small = Home::new();
        let large = Home::new();
        let plain = small.folder("plain");
        let pictures = small.folder("scans");
        corpus(&plain, 200);
        scans(&pictures, 200);
        choose(&small, &plain);
        choose(&large, &plain);
        choose(&large, &pictures);
        let models = Models::new(&large);
        let bytes = |home: &Home| -> u64 {
            let args = [
                "run",
                "--route",
                "cheap",
                "--tesseract",
                name(&models.ocr),
                "--tessdata",
                name(&models.tessdata),
                "--language",
                "eng",
            ];
            let read = |extra| {
                let stdout = personal_support::success(
                    home.command(&args)
                        .env("JSR_TEST_INDEX_READ_BYTES", extra)
                        .output()
                        .unwrap(),
                    &args,
                );
                let report = stdout
                    .lines()
                    .find_map(|line| line.strip_prefix("report "))
                    .unwrap();
                serde_json::from_str::<Value>(report).unwrap()
            };
            read("0");
            let report = read("1");
            assert_eq!(report["recognition"]["waiting"], 0);
            assert_eq!(report["readers_run"], 0);
            assert_eq!(report["scan_visits"], 0);
            report["index_read_bytes"].as_u64().unwrap()
        };
        let plain_bytes = bytes(&small);
        let scanned_bytes = bytes(&large);
        assert!(
            scanned_bytes <= plain_bytes * 3,
            "{plain_bytes} bytes for plain files, {scanned_bytes} with finished scans"
        );
    }

    #[test]
    fn finished_scan_tables_keep_quiet_looks_within_the_byte_budget() {
        let small = Home::new();
        let large = Home::new();
        let plain = small.folder("plain");
        let pictures = small.folder("scans");
        corpus(&plain, 400);
        scans(&pictures, 200);
        // Keep the measured looks outside the two-second recheck window.
        for folder in [&plain, &pictures] {
            for entry in fs::read_dir(folder).unwrap() {
                pin_mtime(&entry.unwrap().path(), 42);
            }
        }
        choose(&small, &plain);
        choose(&large, &plain);
        choose(&large, &pictures);
        let models = Models::new(&large);
        let args = [
            "run",
            "--route",
            "cheap",
            "--tesseract",
            name(&models.ocr),
            "--tessdata",
            name(&models.tessdata),
            "--language",
            "eng",
        ];
        let read = |home: &Home| -> u64 {
            let output = home
                .command(&args)
                .env("JSR_TEST_INDEX_READ_BYTES", "1")
                .output()
                .unwrap();
            let stdout = personal_support::success(output, &args);
            let report = stdout
                .lines()
                .find_map(|line| line.strip_prefix("report "))
                .unwrap();
            let report: Value = serde_json::from_str(report).unwrap();
            assert_eq!(report["recognition"]["waiting"], 0);
            assert_eq!(report["readers_run"], 0);
            assert_eq!(report["scan_visits"], 0);
            report["index_read_bytes"].as_u64().unwrap()
        };
        for home in [&small, &large] {
            home.ok(&args);
            home.ok(&args);
        }
        let mut plain_bytes = 0;
        let mut scanned_bytes = 0;
        // Fingerprint age rows can trigger table upkeep on different runs.
        // Take turns over several looks to include those publications.
        for _ in 0..4 {
            plain_bytes += read(&small);
            scanned_bytes += read(&large);
        }
        // 200 scanned files may add twice the per-file cost of 400 plain files.
        assert!(
            scanned_bytes <= 2 * plain_bytes,
            "{plain_bytes} plain, {scanned_bytes} mixed"
        );
    }

    #[test]
    fn broken_recognisers_and_models_probe_once_and_retry_every_item() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 25);
        corpus(&folder, 25);
        choose(&home, &folder);
        let models = Models::new(&home);
        let ocr_broken = models.path.join("ocr-broken");
        let vector_broken = models.path.join("vector-broken");
        fs::write(&ocr_broken, b"").unwrap();
        fs::write(&vector_broken, b"").unwrap();
        models.run(&[]);
        let line = end(&home);
        assert_eq!(field(&line, "stopped"), "recognition,vectors", "{line}");
        let calls = |file: &str, request: &str| {
            fs::read_to_string(models.path.join(file))
                .unwrap()
                .lines()
                .filter(|line| *line == request)
                .count()
        };
        assert_eq!(calls("ocr.log", "stdin"), 20);
        assert_eq!(calls("vectors.log", "request 1"), 20);
        assert_eq!(field(&line, "waiting_pages"), "25");
        models.run(&[]);
        assert_eq!(calls("ocr.log", "stdin"), 21);
        assert_eq!(calls("vectors.log", "request 1"), 21);
        fs::remove_file(ocr_broken).unwrap();
        fs::remove_file(vector_broken).unwrap();
        models.run(&[]);
        let line = end(&home);
        assert!(!line.contains("stopped="), "{line}");
        assert_eq!(field(&line, "waiting_pages"), "0");
        assert_eq!(field(&line, "waiting_vectors"), "0");
        assert_eq!(calls("ocr.log", "stdin"), 46);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn full_pace_reads_scans_together_and_makes_the_same_index() {
        let homes = [Home::new(), Home::new()];
        let mut most = Vec::new();
        for (home, pace) in homes.iter().zip(["gentle", "full"]) {
            let folder = home.folder("notes");
            scans(&folder, 25);
            corpus(&folder, 5);
            for file in fs::read_dir(&folder).unwrap() {
                pin_mtime(&file.unwrap().path(), 42);
            }
            choose(home, &folder);
            home.ok(&["settings", "pace", pace]);
            let models = Models::new(home);
            let script = fs::read_to_string(&models.ocr).unwrap();
            let log = models.path.join("overlap.log");
            let around = script.replace(
                "/bin/cat >/dev/null\n",
                &format!(
                    "echo + >> '{log}'\n/bin/cat >/dev/null\n/bin/sleep 0.08\necho - >> '{log}'\n",
                    log = log.display()
                ),
            );
            assert_ne!(script, around);
            executable(&models.ocr, &around);
            let report = models.run(&[]);
            let full = pace == "full";
            assert_eq!(report["scan_helpers"], if full { 6 } else { 0 });
            assert_eq!(report["meaning_threads"], if full { 6 } else { 1 });
            assert_eq!(field(&end(home), "reason"), "done");
            assert_eq!(field(&end(home), "waiting_pages"), "0");
            assert_eq!(models.calls("ocr.log", "stdin"), 25, "every page once");
            let (mut now, mut peak) = (0, 0);
            for line in fs::read_to_string(&log).unwrap().lines() {
                now += if line == "+" { 1 } else { -1 };
                peak = peak.max(now);
            }
            most.push(peak);
            // A settled index gives the helpers nothing to do.
            models.run(&[]);
            assert_eq!(models.calls("ocr.log", "stdin"), 25);
        }
        assert_eq!(most[0], 1, "gentle reads one page at a time");
        assert!((3..=7).contains(&most[1]), "{most:?}");
        for home in &homes {
            home.ok(&["check", "mine"]);
        }
        let texts = |home: &Home| {
            lines(&home.ok(&["text", "mine"]))
                .iter()
                .map(|row| {
                    let path = Path::new(row["path"].as_str().unwrap()).file_name();
                    (
                        path.unwrap().to_owned(),
                        row["text"].clone(),
                        row["record"].clone(),
                        row["recognition"].clone(),
                        row["meaning"].clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(texts(&homes[0]), texts(&homes[1]));
    }

    #[test]
    fn a_broken_recogniser_at_full_pace_costs_no_page_its_tries() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 30);
        choose(&home, &folder);
        home.ok(&["settings", "pace", "full"]);
        let models = Models::new(&home);
        let broken = models.path.join("ocr-broken");
        fs::write(&broken, b"").unwrap();
        models.run(&[]);
        assert_eq!(field(&end(&home), "stopped"), "recognition");
        assert_eq!(field(&end(&home), "waiting_pages"), "30");
        let first = models.calls("ocr.log", "stdin");
        assert!((20..=32).contains(&first), "{first}");
        // The next run tries a single page.
        models.run(&[]);
        assert_eq!(models.calls("ocr.log", "stdin"), first + 1);
        fs::remove_file(broken).unwrap();
        for _ in 0..3 {
            models.run(&[]);
        }
        assert_eq!(field(&end(&home), "waiting_pages"), "0");
        let found = home.ok(&["search", "mine", "zebrafish", "--words", "-n", "40"]);
        assert_eq!(found.lines().count(), 30);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn pages_read_together_get_the_time_they_take_from_each_other() {
        let waiting = |pace: &str| {
            let home = Home::new();
            let folder = home.folder("notes");
            scans(&folder, 3);
            choose(&home, &folder);
            home.ok(&["settings", "pace", pace]);
            let models = Models::new(&home);
            let script = fs::read_to_string(&models.ocr).unwrap();
            let slow = script.replace(
                "/bin/cat >/dev/null\n",
                "/bin/cat >/dev/null\n/bin/sleep 3\n",
            );
            assert_ne!(script, slow);
            executable(&models.ocr, &slow);
            models.run(&["--bound", "ms=2500"]);
            field(&end(&home), "waiting_pages").to_owned()
        };
        // Both mostly wait, so they do it at the same time.
        let waiting = thread::scope(|scope| {
            ["gentle", "full"]
                .map(|pace| scope.spawn(move || waiting(pace)))
                .map(|run| run.join().unwrap())
        });
        assert_eq!(waiting, ["3", "0"]);
    }

    /// The system's reader, slowed by `first` before it answers; every page it was given is noted.
    fn own_run(home: &Home, first: &str) -> impl Fn() {
        let bin = home.folder("bin");
        let system = home.folder("system");
        fs::write(system.join("eng.traineddata"), "one").unwrap();
        let script = r#"#!/bin/sh
root='__ROOT__'
case "$1" in
--list-langs) echo "List of available languages in \"$root/system\" (1):"; echo eng; exit 0;;
-) echo "<meta name='ocr-system' content='tesseract 5.2.0' />"; exit 0;;
esac
page=$(/usr/bin/cksum)
case "$*" in *tessedit_create_tsv*) ;; *) echo admission; exit 0;; esac
case "$*" in *'--psm 3'*) echo "$page" >> "$root/read"; __FIRST__;; esac
printf 'level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n5\t1\t1\t1\t1\t1\t10\t10\t90\t20\t95\tzebrafish\n'
"#;
        executable(
            &bin.join("tesseract"),
            &script
                .replace("__FIRST__", first)
                .replace("__ROOT__", name(&home.root)),
        );
        move || {
            let args = ["run", "--bound", "ms=3000"];
            let mut run = home.command(&args);
            personal_support::success(run.env("PATH", &bin).output().unwrap(), &args);
        }
    }

    /// #1325: on a slow computer every page ran out of time three times and was lost for good.
    #[test]
    fn a_slow_computer_loses_no_scan() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 5);
        choose(&home, &folder);
        let run = own_run(&home, "/bin/sleep 5");
        run();
        // Two pages told how slow it is, the others were read in the same run.
        assert_eq!(field(&end(&home), "waiting_pages"), "2");
        assert_eq!(zebrafish(&home), 3);
        run();
        assert_eq!(field(&end(&home), "waiting_pages"), "0");
        assert_eq!(zebrafish(&home), 5);
        home.ok(&["check", "mine"]);
    }

    /// The slowest scan would otherwise begin every run and take its time.
    #[test]
    fn a_scan_out_of_time_comes_after_the_new_ones() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 1);
        let slow = folder.join("scan-00.tiff");
        pin_mtime(&slow, 1_900_000_000);
        choose(&home, &folder);
        let first = "if [ $(/bin/grep -c . \"$root/read\") = 1 ]; then /bin/sleep 60; fi";
        let run = own_run(&home, first);
        run();
        assert_eq!(field(&end(&home), "waiting_pages"), "1");
        // The usual order takes the newest file first.
        let kept = fs::read(&slow).unwrap();
        scans(&folder, 3);
        fs::write(&slow, kept).unwrap();
        pin_mtime(&slow, 1_900_000_000);
        for n in 1..3 {
            pin_mtime(&folder.join(format!("scan-0{n}.tiff")), 1_700_000_000);
        }
        run();
        let read = fs::read_to_string(home.root.join("read")).unwrap();
        let read: Vec<&str> = read.lines().collect();
        assert_eq!(read.len(), 4, "{read:?}");
        assert_eq!(read[0], read[3], "{read:?}");
        assert_eq!(zebrafish(&home), 3);
    }

    /// One page out of time hid the whole file until its last try was through.
    #[test]
    fn a_long_scan_is_found_while_one_page_waits() {
        let home = Home::new();
        let folder = home.folder("notes");
        scanned_pdf(&folder.join("contract.pdf"), 3, 1, 1);
        choose(&home, &folder);
        let second = "if [ $(/bin/grep -c . \"$root/read\") = 2 ]; then /bin/sleep 60; fi";
        let run = own_run(&home, second);
        run();
        assert_eq!(field(&end(&home), "waiting_pages"), "1");
        assert_eq!(zebrafish(&home), 1);
        home.ok(&["check", "mine"]);
        let said = || home.ok(&["text", "mine", "contract.pdf"]);
        assert_eq!(said().matches("zebrafish").count(), 2);
        run();
        assert_eq!(field(&end(&home), "waiting_pages"), "0");
        assert_eq!(said().matches("zebrafish").count(), 3);
        // No page was read again that had been read.
        let read = fs::read_to_string(home.root.join("read")).unwrap();
        assert_eq!(read.lines().count(), 4);
        home.ok(&["check", "mine"]);
    }

    /// The calls of the model and of the page reader in a first run, in order.
    fn first_calls(flags: &[&str]) -> Vec<String> {
        let home = Home::new();
        let folder = home.folder("notes");
        let words: Vec<String> = (0..13_000).map(|i| format!("word{i}")).collect();
        fs::write(folder.join("0-long.txt"), words.join(" ")).unwrap();
        corpus(&folder, 12);
        scans(&folder, 3);
        choose(&home, &folder);
        let models = Models::new(&home);
        let script = fs::read_to_string(&models.ocr).unwrap();
        let logged = script.replace("ocr.log", "vectors.log");
        assert_ne!(script, logged);
        executable(&models.ocr, &logged);
        models.run(flags);
        assert_eq!(field(&end(&home), "waiting_vectors"), "0");
        let log = fs::read_to_string(models.path.join("vectors.log")).unwrap();
        home.ok(&["check", "mine"]);
        log.lines().map(str::to_owned).collect()
    }

    #[test]
    fn short_files_get_vectors_before_scans_and_long_files_after() {
        let calls = first_calls(&[]);
        let first = |call: &str| calls.iter().position(|c| *c == call).unwrap();
        let page = first("stdin");
        let short = calls[..page].iter().filter(|c| *c == "request 1").count();
        assert_eq!(short, 12, "{calls:?}");
        let last_page = calls.iter().rposition(|c| *c == "stdin").unwrap();
        assert!(first("request 16") > last_page, "{calls:?}");
    }

    /// The first commit of scans or vectors can take minutes: until then the note must not
    /// still name the work before it.
    #[test]
    fn scans_and_vectors_are_told_as_they_begin() {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 1);
        scans(&folder, 1);
        choose(&home, &folder);
        let models = Models::new(&home);
        let note = home.places.run.join("progress.json");
        let at = |work: &str| models.path.join(work).display().to_string();
        let note = note.display();
        // What the note says when each program is first given something to do.
        for (program, begin, look) in [
            (
                models.ocr.clone(),
                "/bin/cat >/dev/null\n",
                format!("/bin/cat '{note}' >> '{}'\n", at("recognition")),
            ),
            (
                models.path.join("jsr-embed"),
                "    if count and (root / \"vector-broken\")",
                format!(
                    "    if count: Path('{}').open('a').write(Path('{note}').read_text())\n",
                    at("vectors")
                ),
            ),
        ] {
            let usual = fs::read_to_string(&program).unwrap();
            let looks = usual.replacen(begin, &format!("{look}{begin}"), 1);
            assert_ne!(usual, looks);
            executable(&program, &looks);
        }
        models.run(&[]);
        for work in ["recognition", "vectors"] {
            let seen = fs::read_to_string(at(work)).unwrap();
            let first = seen.split("\"work\":\"").nth(1).unwrap();
            assert!(first.starts_with(work), "{work}: {seen}");
        }
    }

    #[test]
    fn neither_failed_vectors_nor_scans_without_a_reader_are_told_as_work() {
        for (texts, scanned) in [(0, 1), (1, 0)] {
            let home = Home::new();
            let folder = home.folder("notes");
            corpus(&folder, texts);
            scans(&folder, scanned);
            if texts != 0 {
                // Beside a file that succeeds this one fails for good, not the model.
                fs::write(folder.join("fails.txt"), "fixturefuturegroup").unwrap();
            }
            choose(&home, &folder);
            let models = Models::new(&home);
            fs::write(models.path.join("hold-later-groups"), b"").unwrap();
            let run = || {
                if scanned == 0 {
                    models.run(&[]);
                } else {
                    // Not the Tesseract of the computer the test runs on either.
                    let mut command = home.model_command(&models.path, &["run"]);
                    command.env("PATH", &folder);
                    report(command, &[]);
                }
            };
            // Until nothing is left that a run would try again.
            for _ in 0..4 {
                run();
            }
            assert_eq!(field(&end(&home), "reason"), "nothing-to-do");
            let note = home.places.run.join("progress.json");
            let _ = fs::remove_file(&note);
            run();
            let told = fs::read_to_string(&note).unwrap_or_default();
            assert!(
                !told.contains("vectors") && !told.contains("recognition"),
                "{texts} {scanned}: {told}"
            );
        }
    }

    #[test]
    fn a_slice_with_little_time_starts_the_model_once_after_the_scans() {
        let calls = first_calls(&["--bound", "slice-ms=50000"]);
        let last_page = calls.iter().rposition(|c| c == "stdin").unwrap();
        let vectors = calls
            .iter()
            .position(|c| c.starts_with("request "))
            .unwrap();
        assert!(last_page < vectors, "{calls:?}");
    }

    /// Read seventeen scans and kill the run while it reads the last one. The readings of
    /// sixteen pages are committed together.
    fn killed_at_page_17(models: &Models, plant: Option<&str>) {
        killed_at_page(17, models, plant);
    }
    fn killed_at_page(page: usize, models: &Models, plant: Option<&str>) {
        let usual = fs::read_to_string(&models.ocr).unwrap();
        let at = models.path.join("page-reached");
        let hang = format!(
            "/bin/cat >/dev/null\nif [ $(/bin/grep -c stdin '{}') = {page} ]; then echo > '{}'; exec /bin/sleep 30; fi\n",
            models.path.join("ocr.log").display(),
            at.display()
        );
        let slow = usual.replace("/bin/cat >/dev/null\n", &hang);
        assert_ne!(usual, slow);
        executable(&models.ocr, &slow);
        let mut run = models.command(&[]);
        if let Some(plant) = plant {
            run.env("JSR_PLANT", plant);
        }
        let mut run = run.spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(60);
        while !at.exists() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(20));
        }
        run.kill().unwrap();
        run.wait().unwrap();
        executable(&models.ocr, &usual);
    }
    fn zebrafish(home: &Home) -> usize {
        zebrafish_among(home, 40)
    }
    fn zebrafish_among(home: &Home, most: usize) -> usize {
        let most = most.to_string();
        let found = home.ok(&["search", "mine", "zebrafish", "--words", "-n", &most]);
        found.lines().count()
    }

    /// A PDF of scanned pages: on each only a small grey picture, a different one everywhere.
    fn scanned_pdf(path: &Path, pages: usize, seed: usize, days_old: u64) {
        // A page of more than one is larger, so that the reader's input tells them apart.
        let side = if pages == 1 { 40 } else { 60 };
        let mut objects = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            format!(
                "<< /Type /Pages /Count {pages} /Kids [{}] >>",
                (0..pages)
                    .map(|p| format!("{} 0 R ", 3 + 3 * p))
                    .collect::<String>()
            )
            .into_bytes(),
        ];
        for page in 0..pages {
            let at = 3 + 3 * page;
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {side} {side}] /Contents {} 0 R /Resources << /XObject << /I {} 0 R >> >> >>",
                    at + 1,
                    at + 2
                )
                .into_bytes(),
            );
            objects
                .push(b"<< /Length 24 >>\nstream\nq 40 0 0 40 0 0 cm /I Do Q\nendstream".to_vec());
            let mut picture = b"<< /Type /XObject /Subtype /Image /Width 40 /Height 40 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1600 >>\nstream\n".to_vec();
            let mark = 41 * seed + page;
            picture.extend((0..1_600).map(|p| {
                if p % 37 == mark % 37 && p / 37 % 23 <= mark / 37 {
                    0
                } else {
                    255u8
                }
            }));
            picture.extend(b"\nendstream");
            objects.push(picture);
        }
        let mut file = b"%PDF-1.4\n".to_vec();
        let mut places = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            places.push(file.len());
            file.extend(format!("{} 0 obj\n", i + 1).bytes());
            file.extend(object);
            file.extend(b"\nendobj\n");
        }
        let table = file.len();
        file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1).bytes());
        for place in &places {
            file.extend(format!("{place:010} 00000 n \n").bytes());
        }
        file.extend(
            format!(
                "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
                places.len() + 1
            )
            .bytes(),
        );
        fs::write(path, file).unwrap();
        let time = SystemTime::now() - Duration::from_secs(days_old * 86_400);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    /// A first run of these files whose text is served after `files` of them, killed when the
    /// recogniser is given its input number `input`. The sizes of the inputs before it.
    fn killed_at_input(models: &Models, files: usize, input: usize) -> Vec<usize> {
        let usual = fs::read_to_string(&models.ocr).unwrap();
        let (sizes, at) = (models.path.join("sizes"), models.path.join("input-reached"));
        let hang = format!(
            "/usr/bin/wc -c >> '{}'\nif [ $(/usr/bin/wc -l < '{0}') = {input} ]; then echo > '{}'; exec /bin/sleep 30; fi\n",
            sizes.display(),
            at.display()
        );
        let counted = usual.replace("/bin/cat >/dev/null\n", &hang);
        assert_ne!(usual, counted);
        executable(&models.ocr, &counted);
        let mut run = models.command(&["--bound", "publish-ms=600000"]);
        run.env("JSR_TEST_PUBLISH_AFTER", files.to_string());
        let mut run = run.spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(60);
        while !at.exists() {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(20));
        }
        run.kill().unwrap();
        run.wait().unwrap();
        executable(&models.ocr, &usual);
        let sizes = fs::read_to_string(sizes).unwrap();
        sizes.lines().map(|n| n.trim().parse().unwrap()).collect()
    }
    fn notes_found(home: &Home) -> usize {
        let found = home.ok(&["search", "mine", "sunflower", "--words", "-n", "400"]);
        found.lines().count()
    }

    #[test]
    fn a_first_run_finds_words_and_reads_scans_while_files_still_wait() {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 300);
        // Older than every note, so only its place among them brings it forward.
        scanned_pdf(&folder.join("letter.pdf"), 1, 1, 400);
        choose(&home, &folder);
        let models = Models::new(&home);
        killed_at_input(&models, 20, 1);
        home.ok(&["check", "mine"]);
        assert_eq!(notes_found(&home), 19);
        // What the kill left is read by the next run, everything once.
        models.run(&[]);
        home.ok(&["check", "mine"]);
        assert_eq!(field(&self::end(&home), "waiting_pages"), "0");
        assert_eq!((notes_found(&home), zebrafish(&home)), (300, 1));
    }

    #[test]
    fn a_new_scan_after_a_stop_is_read_in_the_next_run() {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 3);
        scans(&folder, 21);
        choose(&home, &folder);
        let models = Models::new(&home);
        let broken = models.path.join("ocr-broken");
        fs::write(&broken, b"").unwrap();
        models.run(&[]);
        let stopped = || home.json(&["state", "--json"])["stopped"].to_string();
        assert!(stopped().contains("recognition"), "{}", stopped());
        // No scan waits when the next run begins.
        for i in 0..21 {
            fs::remove_file(folder.join(format!("scan-{i:02}.tiff"))).unwrap();
        }
        fs::remove_file(broken).unwrap();
        home.ok(&["run", "--light"]);
        scanned_pdf(&folder.join("letter.pdf"), 1, 1, 400);
        models.run(&[]);
        assert_eq!(zebrafish(&home), 1);
        assert!(!stopped().contains("recognition"), "{}", stopped());
    }

    #[test]
    fn a_letter_is_read_before_a_newer_long_scan_in_a_turn_during_the_reading() {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 100);
        scanned_pdf(&folder.join("book.pdf"), 6, 1, 1);
        scanned_pdf(&folder.join("letter.pdf"), 1, 9, 400);
        choose(&home, &folder);
        let models = Models::new(&home);
        let sizes = killed_at_input(&models, 20, 5);
        assert!(sizes[0] < sizes[4], "{sizes:?}");
        models.run(&[]);
        assert_eq!(zebrafish(&home), 2);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn a_large_file_does_not_keep_the_notes_waiting() {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 30);
        scanned_pdf(&folder.join("letter.pdf"), 1, 1, 400);
        fs::write(folder.join("log.txt"), "marigold\n".repeat(200_000)).unwrap();
        choose(&home, &folder);
        let models = Models::new(&home);
        killed_at_input(&models, 31, 1);
        assert_eq!(notes_found(&home), 30);
        let found = home.ok(&["search", "mine", "marigold", "--words", "-n", "4"]);
        assert_eq!(found.lines().count(), 0, "{found}");
        models.run(&[]);
        let found = home.ok(&["search", "mine", "marigold", "--words", "-n", "4"]);
        assert_ne!(found.lines().count(), 0);
    }

    #[test]
    fn a_reader_that_breaks_in_a_turn_during_the_reading_costs_no_scan() {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 100);
        for i in 0..30 {
            scanned_pdf(&folder.join(format!("{i:02}.pdf")), 1, i, 10 + i as u64);
        }
        choose(&home, &folder);
        let models = Models::new(&home);
        let broken = models.path.join("ocr-broken");
        fs::write(&broken, b"").unwrap();
        // Of forty files eight are PDFs. The turn ends on their failures, the stage after the
        // reading on twenty others.
        let mut run = models.command(&["--bound", "publish-ms=600000"]);
        run.env("JSR_TEST_PUBLISH_AFTER", "40");
        report(run, &[]);
        let log = fs::read_to_string(models.path.join("ocr.log")).unwrap();
        assert_eq!(log.lines().filter(|l| *l == "stdin").count(), 28);
        assert_eq!(notes_found(&home), 100);
        // A page is given up after two charged failures. These eight have had none yet: they
        // stand another run, in which the reader recovers and breaks again after one page.
        for i in 8..30 {
            fs::remove_file(folder.join(format!("{i:02}.pdf"))).unwrap();
        }
        fs::remove_file(broken).unwrap();
        let usual = fs::read_to_string(&models.ocr).unwrap();
        let breaks = usual.replace(
            "/bin/cat >/dev/null\n",
            &format!(
                "/bin/cat >/dev/null\nif [ $(/bin/grep -c stdin '{}') -gt 30 ]; then exit 7; fi\n",
                models.path.join("ocr.log").display()
            ),
        );
        assert_ne!(usual, breaks);
        executable(&models.ocr, &breaks);
        models.run(&[]);
        assert_eq!(zebrafish(&home), 1);
        executable(&models.ocr, &usual);
        models.run(&[]);
        assert_eq!(zebrafish(&home), 8);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn a_scan_read_just_before_a_kill_is_found() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 17);
        choose(&home, &folder);
        let models = Models::new(&home);
        killed_at_page_17(&models, None);
        assert_eq!(zebrafish(&home), 16);
        models.run(&[]);
        assert_eq!(field(&self::end(&home), "waiting_pages"), "0");
        assert_eq!(zebrafish(&home), 17);
        home.ok(&["check", "mine"]);
    }

    /// An uncompressed grey TIFF with lines of little hooks.
    fn letter(path: &Path, width: u32) {
        let height = 400;
        let mut image = b"II*\0\x08\0\0\0".to_vec();
        let tags = [
            (256u16, 4u16, width),
            (257, 4, height),
            (258, 3, 8),
            (259, 3, 1),
            (262, 3, 1),
            (273, 4, 134),
            (277, 3, 1),
            (278, 4, height),
            (279, 4, width * height),
            (284, 3, 1),
        ];
        image.extend((tags.len() as u16).to_le_bytes());
        for (tag, kind, value) in tags {
            image.extend(tag.to_le_bytes());
            image.extend(kind.to_le_bytes());
            image.extend(1u32.to_le_bytes());
            image.extend(value.to_le_bytes());
        }
        image.extend(0u32.to_le_bytes());
        image.extend((0..width * height).map(|p| {
            let (x, y) = (p % width % 13, p / width % 40);
            let hook = (x < 2 && y < 10) || (x < 8 && (8..10).contains(&y));
            if hook { 40 } else { 220 }
        }));
        fs::write(path, image).unwrap();
    }
    /// How many pictures were given to the reader before the one this wide.
    fn read_before(models: &Models, width: u32) -> usize {
        let log = fs::read_to_string(models.path.join("widths.log")).unwrap();
        let place = log.lines().position(|line| line == width.to_string());
        place.unwrap_or_else(|| panic!("{width} was never read: {log}"))
    }
    /// The reader notes the width of every picture (a PGM, or a PNG) it is given.
    fn note_widths(models: &Models) {
        let usual = fs::read_to_string(&models.ocr).unwrap();
        let note = format!(
            "/usr/bin/python3 -c 'import sys; d = sys.stdin.buffer.read(); print(int.from_bytes(d[16:20], \"big\") if d[1:4] == b\"PNG\" else d.split(None, 2)[1].decode())' >> '{}'\n",
            models.path.join("widths.log").display()
        );
        let noting = usual.replace("/bin/cat >/dev/null\n", &note);
        assert_ne!(usual, noting);
        executable(&models.ocr, &noting);
    }
    /// A phone's folder: 100 small photos without writing, and older than all of them a letter.
    fn phone(home: &Home) -> PathBuf {
        let pictures = home.folder("pictures");
        let folder = pictures.join("DCIM");
        fs::create_dir(&folder).unwrap();
        scans(&folder, 100);
        letter(&folder.join("letter.tiff"), 601);
        for i in 0..100 {
            pin_mtime(&folder.join(format!("scan-{i:02}.tiff")), 5_000 - i);
        }
        pin_mtime(&folder.join("letter.tiff"), 1_000);
        choose(home, &pictures);
        // Helpers that read ahead keep to the order of time.
        home.ok(&["settings", "pace", "gentle"]);
        folder
    }

    #[test]
    fn an_old_photographed_letter_is_read_before_the_photos_without_writing() {
        let home = Home::new();
        let folder = phone(&home);
        // Neither one that cannot be drawn nor one that goes away stops the others.
        fs::write(folder.join("broken.tiff"), b"II*\0\x08\0\0\0broken").unwrap();
        pin_mtime(&folder.join("broken.tiff"), 1_001);
        let models = Models::new(&home);
        note_widths(&models);
        models.run(&[]);
        let before = read_before(&models, 601);
        assert_eq!(before, 12, "right after the newest");
        assert_eq!(models.calls("widths.log", "40"), 100, "each photo once");
        assert_eq!(field(&self::end(&home), "waiting_pages"), "0");
        assert_eq!(zebrafish_among(&home, 200), 101);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn photos_of_the_chosen_folder_come_before_letters_of_another() {
        let home = Home::new();
        let pictures = phone(&home);
        let other = home.folder("other");
        fs::create_dir(other.join("DCIM")).unwrap();
        for i in 0..40 {
            letter(&other.join(format!("DCIM/{i:02}.tiff")), 700 + i);
        }
        home.ok(&["folders", "add", name(&other)]);
        home.ok(&["folders", "first", name(pictures.parent().unwrap())]);
        home.ok(&["run", "--light"]);
        let models = Models::new(&home);
        note_widths(&models);
        models.run(&[]);
        let log = fs::read_to_string(models.path.join("widths.log")).unwrap();
        let first = log.lines().position(|line| line.starts_with('7'));
        assert_eq!(first, Some(101), "{log}");
        assert_eq!(log.lines().count(), 141);
    }

    #[test]
    fn the_newest_photos_are_kept_when_a_run_is_killed_during_the_looks() {
        let home = Home::new();
        phone(&home);
        let models = Models::new(&home);
        let mut run = models.command(&[]);
        let mut run = run.env("JSR_TEST_LOOKS_HANG", "1").spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while models.calls("ocr.log", "stdin") < 12 {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(20));
        }
        while zebrafish_among(&home, 200) < 12 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
        }
        run.kill().unwrap();
        run.wait().unwrap();
        assert_eq!(zebrafish_among(&home, 200), 12);
        models.run(&[]);
        assert_eq!(models.calls("ocr.log", "stdin"), 101, "nothing twice");
        assert_eq!(zebrafish_among(&home, 200), 101);
    }

    #[test]
    fn photos_already_looked_at_are_read_after_a_kill_and_a_changed_one_anew() {
        let home = Home::new();
        let folder = phone(&home);
        let models = Models::new(&home);
        // The newest 12, the letter and some others are read, the others looked at.
        killed_at_page(40, &models, None);
        letter(&folder.join("scan-90.tiff"), 603);
        // Its date stays old, or the newest would hold it.
        pin_mtime(&folder.join("scan-90.tiff"), 4_000);
        fs::remove_file(folder.join("scan-91.tiff")).unwrap();
        note_widths(&models);
        models.run(&[]);
        let before = read_before(&models, 603);
        assert!(before < 40, "{before}");
        assert_eq!(field(&self::end(&home), "waiting_pages"), "0");
        assert_eq!(zebrafish_among(&home, 200), 100);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn a_scan_an_earlier_version_left_without_its_text_is_repaired() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 17);
        choose(&home, &folder);
        let models = Models::new(&home);
        killed_at_page_17(&models, Some("scan-commits-before-text"));
        assert_eq!(zebrafish(&home), 15);
        // No other scan waits, so only the missing text is due.
        let mut gone = 0;
        for row in lines(&home.ok(&["list", "mine"])) {
            if row["recognition"]["waiting"] == 1 && row["type"] == "place" {
                fs::remove_file(folder.join(row["path"].as_str().unwrap())).unwrap();
                gone += 1;
            }
        }
        assert_eq!(gone, 1);
        let visits = || {
            let mut run = models.command(&[]);
            let done = run.env("JSR_TEST_INDEX_READ_BYTES", "1").output().unwrap();
            assert!(done.status.success(), "{done:?}");
            let out = String::from_utf8(done.stdout).unwrap();
            let report = out.lines().find_map(|l| l.strip_prefix("report "));
            let report: Value = serde_json::from_str(report.unwrap()).unwrap();
            report["scan_visits"].clone()
        };
        let pages = models.calls("ocr.log", "stdin");
        // Alone it starts nothing: every quiet run would look at all files with pages.
        assert_eq!(visits(), 0);
        assert_eq!(zebrafish(&home), 15);
        scans(&folder, 18);
        assert_eq!(
            visits(),
            3,
            "the one removed, the new one and the one without its text"
        );
        assert_eq!(zebrafish(&home), 18);
        home.ok(&["check", "mine"]);
        assert_eq!(visits(), 0, "nothing is due any more");
        assert_eq!(
            models.calls("ocr.log", "stdin"),
            pages + 2,
            "nothing read again"
        );
    }

    #[test]
    fn stopped_page_helpers_die_with_a_killed_indexer() {
        let home = Home::new();
        let docs = home.folder("scans");
        scans(&docs, 1);
        choose(&home, &docs);
        let models = Models::new(&home);
        let usual = fs::read_to_string(&models.ocr).unwrap();
        let marker = models.path.join("reading");
        let held = format!(
            "/bin/cat >/dev/null\necho $$ > '{}'\nexec /bin/sleep 30\n",
            marker.display()
        );
        executable(&models.ocr, &usual.replace("/bin/cat >/dev/null\n", &held));
        let run = models.command(&[]);
        // Pin both children for signaling and cleanup even after reparenting.
        let output = Command::new("python3")
            .args(["-IB", "-c", include_str!("personal_support/kill_page.py")])
            .arg(marker)
            .arg(run.get_program())
            .args(run.get_args())
            .current_dir(run.get_current_dir().unwrap())
            .envs(run.get_envs().filter_map(|(k, v)| Some((k, v?))))
            .output()
            .unwrap();
        personal_support::success(output, &["kill page helpers"]);
        home.ok(&["check", "mine"]);
        executable(&models.ocr, &usual);
        models.run(&[]);
        assert_eq!(zebrafish(&home), 1);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn a_stop_at_full_pace_waits_for_no_hung_page() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 8);
        choose(&home, &folder);
        home.ok(&["settings", "pace", "full"]);
        let models = Models::new(&home);
        let usual = fs::read_to_string(&models.ocr).unwrap();
        let hung = usual.replace(
            "/bin/cat >/dev/null\n",
            "/bin/cat >/dev/null\nexec /bin/sleep 60\n",
        );
        assert_ne!(usual, hung);
        executable(&models.ocr, &hung);
        let mut run = models.command(&["--bound", "ms=7000"]).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(60);
        while !models.path.join("ocr.log").exists() || models.calls("ocr.log", "stdin") == 0 {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(20));
        }
        home.ok(&["settings", "pace", "gentle"]);
        let asked = Instant::now();
        // One page's usual time, and no more. The helpers would get twice as much.
        while run.try_wait().unwrap().is_none() {
            if asked.elapsed() >= Duration::from_secs(12) {
                run.kill().unwrap();
                run.wait().unwrap();
                panic!(
                    "still waiting for a page {:?} after the stop",
                    asked.elapsed()
                );
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_run_shorter_than_a_page_still_finishes_one_at_full_pace() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 3);
        choose(&home, &folder);
        home.ok(&["settings", "pace", "full"]);
        let models = Models::new(&home);
        let usual = fs::read_to_string(&models.ocr).unwrap();
        let takes = models.path.join("page-takes");
        let long = usual.replace(
            "/bin/cat >/dev/null\n",
            &format!(
                "/bin/cat >/dev/null\n/bin/sleep $(/bin/cat '{}')\n",
                takes.display()
            ),
        );
        assert_ne!(usual, long);
        executable(&models.ocr, &long);
        models.run(&["--light"]);
        let pages = || field(&end(&home), "waiting_pages").parse::<u64>().unwrap();
        assert_eq!(pages(), 3);
        let mut slice = 900;
        while pages() > 0 {
            // A page always takes longer than the whole run.
            fs::write(
                &takes,
                format!("{}.{:03}", slice * 2 / 1000, slice * 2 % 1000),
            )
            .unwrap();
            let before = (pages(), models.calls("ocr.log", "stdin"));
            models.run(&["--bound", &format!("slice-ms={slice}")]);
            // Helpers would begin pages that the end of the run throws away.
            let read = models.calls("ocr.log", "stdin") - before.1;
            assert!(read <= 1);
            assert_eq!(pages(), before.0 - read as u64, "a page was thrown away");
            if read == 0 {
                // A busy computer can use up a run before it comes to the scans.
                assert!(slice < 10_000, "no run comes to the scans");
                slice *= 2;
            }
        }
        assert_eq!(pages(), 0);
    }

    #[test]
    fn healthy_pages_behind_bad_pages_are_recognized() {
        let home = Home::new();
        let folder = home.folder("notes");
        scans(&folder, 30);
        // The newest are drawn first, so the pages that fail are the newest.
        for i in 0..30u64 {
            pin_mtime(&folder.join(format!("scan-{i:02}.tiff")), 100 - i);
        }
        choose(&home, &folder);
        let models = Models::new(&home);
        executable(
            &models.ocr,
            r#"#!/usr/bin/env python3
import sys
if sys.argv[1] == "-":
    print("<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />")
    sys.exit(0)
pixels = sys.stdin.buffer.read().split(b"\n", 3)[-1]
if pixels.index(0) < 25:
    sys.exit(7)
print("level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext")
print("5\t1\t1\t1\t1\t1\t1\t1\t20\t20\t95\tzebrafish")
"#,
        );
        models.run(&[]);
        assert_eq!(field(&end(&home), "stopped"), "recognition");
        let hits = || {
            home.ok(&["search", "mine", "zebrafish", "--words", "-n", "30"])
                .lines()
                .count()
        };
        assert_eq!(hits(), 0);
        for _ in 0..5 {
            models.run(&[]);
            if hits() == 5 {
                break;
            }
        }
        assert_eq!(hits(), 5);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn an_edit_is_searchable_while_older_vectors_wait() {
        let home = Home::new();
        let folder = home.folder("notes");
        let edited = folder.join("edited.txt");
        fs::write(&edited, "old forest wording").unwrap();
        pin_mtime(&edited, 41);
        choose(&home, &folder);
        let models = Models::new(&home);
        models.run(&[]);
        corpus(&folder, 45);
        for i in 0..45 {
            pin_mtime(&folder.join(format!("{i:05}.txt")), 42);
        }
        models.run(&["--light"]);
        fs::write(&edited, "replacement sentence about rivers").unwrap();
        let waiting = || {
            let line = end(&home);
            field(&line, "waiting_vectors").parse::<u64>().unwrap()
        };
        let before = waiting();
        let mut slice = 750;
        loop {
            // The older vectors always take longer than the whole slice.
            let each = f64::from(slice) / 1000.0 / 40.0;
            fs::write(models.path.join("vector-slow"), each.to_string()).unwrap();
            models.run(&["--bound", &format!("slice-ms={slice}")]);
            // A busy computer can use up a slice before it does anything.
            if field(&end(&home), "read") != "0" || waiting() < before {
                break;
            }
            assert!(slice < 10_000, "no slice gets on: {}", end(&home));
            slice *= 2;
        }
        let line = end(&home);
        assert_eq!(field(&line, "reason"), "slice-over", "{line}");
        assert!(waiting() > 0);
        assert_eq!(
            home.ok(&["text", "mine", "edited.txt"]),
            "replacement sentence about rivers"
        );
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn time_left_after_model_work_goes_back_to_reading() {
        let home = Home::new();
        let folder = home.folder("notes");
        fs::write(folder.join("old.txt"), "old new england forest").unwrap();
        choose(&home, &folder);
        let models = Models::new(&home);
        models.run(&["--light"]);
        corpus(&folder, 220);
        // The first reading pass of such a slice takes 200 files. The others show the second.
        models.run(&["--bound", "slice-ms=20000"]);
        assert_eq!(field(&end(&home), "read"), "220", "{}", end(&home));
        // On a busy computer the slice can end with vectors left.
        for _ in 0..5 {
            if field(&end(&home), "reason") != "slice-over" {
                break;
            }
            models.run(&["--bound", "slice-ms=20000"]);
        }
        let line = end(&home);
        assert_eq!(field(&line, "reason"), "done", "{line}");
        assert_eq!(field(&line, "waiting_vectors"), "0", "{line}");
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn a_fully_failed_vector_run_below_the_stop_limit_can_recover() {
        let home = Home::new();
        let folder = home.folder("notes");
        corpus(&folder, 6);
        choose(&home, &folder);
        let models = Models::new(&home);
        let broken = models.path.join("vector-broken");
        fs::write(&broken, b"").unwrap();
        models.run(&[]);
        let line = end(&home);
        assert_eq!(field(&line, "failed"), "6", "{line}");
        assert!(!line.contains("stopped="), "{line}");
        fs::remove_file(broken).unwrap();
        models.run(&[]);
        assert_eq!(field(&end(&home), "waiting_vectors"), "0");
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn fresh_folders_and_later_stages_get_time_under_repeated_edits() {
        let home = Home::new();
        let busy = home.folder("a");
        let quiet = home.folder("z");
        let queued = home.folder("queued");
        // Keep standard words in A changing, while allowing each version in B to age.
        corpus(&busy, 35);
        corpus(&quiet, 9);
        // These are supported, distinct images with owed recognition.
        scans(&queued, 12);
        choose(&home, &queued);
        choose(&home, &busy);
        choose(&home, &quiet);
        let models = Models::new(&home);
        models.run(&["--light"]);
        // Leave B to be read again while A keeps creating work. B's versions predate A's.
        for i in 0..9 {
            let file = quiet.join(format!("{i:05}.txt"));
            fs::write(&file, format!("quietforest {i}")).unwrap();
            pin_mtime(&file, 42);
        }
        fs::write(models.path.join("ocr-slow"), b"").unwrap();
        fs::write(models.path.join("vector-slow"), b"").unwrap();
        let mut pages = field(&end(&home), "waiting_pages").parse::<u64>().unwrap();
        assert!(pages > 0);
        let mut vectors = field(&end(&home), "waiting_vectors")
            .parse::<u64>()
            .unwrap();
        // Every file here can owe a vector, none more than one.
        const ALL: u64 = 35 + 9 + 12;
        let (mut still_pages, mut still_vectors) = (0, 0);
        let mut slice = 1_000;
        for round in 0..40 {
            let editing = pages > 0 || round < 6;
            for i in 0..if editing { 35 } else { 0 } {
                fs::write(
                    busy.join(format!("{i:05}.txt")),
                    format!("new forest {i} {round}"),
                )
                .unwrap();
            }
            // At a twentieth of the slice for each file the edits alone would fill it on the
            // fastest machine.
            let bound = format!("slice-ms={slice}");
            let args = ["--bound", bound.as_str()];
            let mut slow = models.command(&args);
            slow.env("JSR_TEST_HELPER_MS", (slice / 20).to_string());
            let report = report(slow, &args);
            let line = end(&home);
            let remaining_pages = field(&line, "waiting_pages").parse().unwrap();
            let remaining_vectors = field(&line, "waiting_vectors").parse().unwrap();
            // The edits read in this slice are new work for the vectors.
            let read = field(&line, "read").parse::<u64>().unwrap();
            let stands = |gets_on: bool, before: u32| if gets_on { 0 } else { before + 1 };
            still_pages = stands(remaining_pages < pages || pages == 0, still_pages);
            still_vectors = stands(
                remaining_vectors < (vectors + read).min(ALL) || remaining_vectors == 0,
                still_vectors,
            );
            // One slow start or disk write can take a whole slice, never three in a row.
            assert!(
                still_pages < 3 && still_vectors < 3,
                "{line}\n{}",
                report["meaning"]
            );
            // A busy computer needs longer slices. The edits take as much of them as before.
            if still_pages > 0 || still_vectors > 0 {
                slice = (slice * 2).min(16_000);
            }
            pages = remaining_pages;
            vectors = remaining_vectors;
            // Some of the changed files can still be waiting to be read.
            if !editing && pages == 0 && vectors == 0 && read == 0 {
                break;
            }
        }
        assert_eq!(pages, 0);
        assert_eq!(vectors, 0);
        assert!(
            home.ok(&["search", "mine", "quietforest", "--words", "-n", "20"])
                .lines()
                .count()
                >= 9
        );
    }
}

#[test]
fn checking_recent_files_does_not_publish_a_queue_per_folder() {
    let home = Home::new();
    let mut files = Vec::new();
    for i in 0..16 {
        let folder = home.folder(&format!("box{i}"));
        let path = folder.join("card.txt");
        fs::write(&path, format!("old ledger {i}")).unwrap();
        pin_mtime(&path, 42);
        choose(&home, &folder);
        files.push(path);
    }
    let first = home.report(&["--light", "--now", "42000000000"]);
    // Recent documents still need a second check even when the listing is identical.
    let again = home.report(&["--light", "--now", "48000000000"]);
    assert_eq!(again["fingerprinted"], 16);
    assert_eq!(again["readers_run"], 0);
    let commits = again["commit"].as_u64().unwrap() - first["commit"].as_u64().unwrap();
    // Allow table upkeep in addition to the queue and completed fingerprints.
    assert!(commits < 8, "{commits} commits for 16 unchanged files");
    fs::write(&files[15], "new ledger 15").unwrap();
    pin_mtime(&files[15], 48);
    home.report(&["--light", "--now", "48000000000"]);
    fs::write(&files[15], "ink ledger 15").unwrap();
    pin_mtime(&files[15], 48);
    home.report(&["--light", "--now", "52000000000"]);
    assert_eq!(
        home.json(&["search", "mine", "ink", "--words", "--all", "--json"])["total"],
        1
    );
    home.ok(&["check", "mine"]);
}
