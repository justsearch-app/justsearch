#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod personal_support;

use personal_support::{Home, lines, name};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn select(home: &Home, folder: &Path) {
    home.ok(&["folders", "add", name(folder)]);
}

fn listed(home: &Home) -> Vec<String> {
    lines(&home.ok(&["list", "mine"]))
        .into_iter()
        .filter_map(|row| row["path"].as_str().map(str::to_owned))
        .collect()
}

fn state(home: &Home) -> Value {
    home.json(&["state", "--json"])
}

#[derive(Debug, PartialEq, Eq)]
enum SnapshotEntry {
    File(Vec<u8>),
    Directory,
    Locked(u64, std::time::SystemTime),
}

fn snapshot(path: &Path) -> BTreeMap<String, SnapshotEntry> {
    fn visit(root: &Path, path: &Path, files: &mut BTreeMap<String, SnapshotEntry>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            let key = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let entry = if path.is_file() {
                match fs::read(&path) {
                    Ok(bytes) => SnapshotEntry::File(bytes),
                    // Windows does not permit reading the run lock's file while held.
                    Err(error)
                        if jsr_sys::lock_violation(&error)
                            && path.file_name().unwrap() == "run-lock" =>
                    {
                        let metadata = path.metadata().unwrap();
                        SnapshotEntry::Locked(metadata.len(), metadata.modified().unwrap())
                    }
                    Err(error) => panic!("{}: {error}", path.display()),
                }
            } else {
                visit(root, &path, files);
                SnapshotEntry::Directory
            };
            files.insert(key, entry);
        }
    }
    let mut files = BTreeMap::new();
    visit(path, path, &mut files);
    files
}

fn read_only_state(home: &Home) -> Value {
    let before = snapshot(&home.home());
    // Note, journal, pin and run-lock files all live inside the temporary home.
    let result = state(home);
    assert_eq!(snapshot(&home.home()), before);
    result
}

fn keys(value: &Value, expected: &[&str]) {
    let actual: BTreeSet<_> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(actual, expected.iter().copied().collect());
}

fn form(value: &Value) {
    keys(
        value,
        &[
            "ahead",
            "at",
            "version",
            "settings",
            "index",
            "folders",
            "files",
            "run",
            "runs",
            "no_run_since",
            "waiting_for_full_run",
            "stopped",
            "found_by_last_run",
            "oldest_check",
            "places",
            "schedule",
            "models",
        ],
    );
    keys(&value["schedule"], &["on", "full_on_battery"]);
    keys(
        &value["settings"],
        &[
            "found",
            "change",
            "last_run_change",
            "work",
            "pace",
            "ocr_languages",
            "last_changes",
        ],
    );
    keys(
        &value["index"],
        &[
            "found",
            "commit",
            "last_commit",
            "made_again_because",
            "unused_folders",
        ],
    );
    keys(
        &value["files"],
        &[
            "listed",
            "findable_by_words",
            "waiting",
            "failed",
            "without_text",
            "unread_kind",
            "not_on_this_machine",
            "with_vectors_share",
        ],
    );
    keys(
        &value["files"]["waiting"],
        &[
            "looks",
            "reading",
            "recognition",
            "recognition_again",
            "vectors",
        ],
    );
    keys(&value["run"], &["lock_held", "run", "work", "since"]);
    keys(
        &value["waiting_for_full_run"],
        &[
            "pages",
            "files_for_vectors",
            "last_full_start",
            "light_runs_since",
        ],
    );
    keys(
        &value["found_by_last_run"],
        &["recogniser", "languages", "models"],
    );
    keys(&value["places"], &["settings", "data", "models", "run"]);
    for folder in value["folders"].as_array().unwrap() {
        keys(
            folder,
            &[
                "path",
                "inside",
                "look",
                "last_complete",
                "left_out_as_a_whole_by",
            ],
        );
    }
    for run in value["runs"].as_array().unwrap() {
        keys(
            run,
            &[
                "run", "start", "end", "kind", "reason", "why", "complete", "not_seen", "read",
                "failed", "peak_mb",
            ],
        );
    }
}

#[test]
fn state_is_read_only_and_tells_which_inputs_it_could_read() {
    let home = Home::new();
    let missing = read_only_state(&home);
    form(&missing);
    assert_eq!(missing["settings"]["found"], "none");
    assert_eq!(missing["index"]["found"], "none");
    assert_eq!(missing["runs"], json!([]));
    let folder = home.folder("notes");
    let inner = home.folder("notes/inner");
    fs::write(inner.join("keep.txt"), "green forest").unwrap();
    select(&home, &folder);
    select(&home, &inner);
    let no_index = read_only_state(&home);
    form(&no_index);
    assert_eq!(no_index["settings"]["found"], "ok");
    assert_eq!(no_index["index"]["found"], "none");
    assert_eq!(no_index["folders"][0]["look"], "never");
    assert_eq!(no_index["folders"][1]["inside"], name(&folder));

    home.ok(&["run", "--light"]);
    let ready = read_only_state(&home);
    form(&ready);
    assert_eq!(ready["index"]["found"], "ok");
    assert!(ready["index"]["commit"].as_u64().unwrap() > 0);
    assert!(
        ready["index"]["last_commit"]
            .as_str()
            .unwrap()
            .ends_with('Z')
    );
    assert_eq!(ready["files"]["listed"], 1);
    assert_eq!(ready["files"]["findable_by_words"], 1);
    assert_eq!(ready["folders"][0]["look"], "complete");
    assert!(ready["folders"][0]["last_complete"].is_string());
    assert_eq!(
        ready["folders"][1]["last_complete"],
        ready["folders"][0]["last_complete"]
    );
    assert_eq!(ready["settings"]["last_run_change"], 2);
    assert_eq!(ready["waiting_for_full_run"]["light_runs_since"], 1);

    let note = home.places.run.join("looks.json");
    fs::remove_file(note).unwrap();
    let without_note = read_only_state(&home);
    assert!(without_note["folders"][0]["last_complete"].is_null());
    assert!(without_note["found_by_last_run"]["recogniser"].is_null());
    assert!(without_note["oldest_check"].is_null());

    let settings = home.places.settings.join("settings.json");
    let readable = fs::read(&settings).unwrap();
    fs::write(&settings, b"{").unwrap();
    let bad_settings = read_only_state(&home);
    assert_eq!(bad_settings["settings"]["found"], "unreadable");
    assert!(bad_settings["settings"]["last_run_change"].is_null());
    assert_eq!(bad_settings["folders"], json!([]));
    assert_eq!(bad_settings["files"]["listed"], 1);
    fs::write(&settings, br#"{"form":100,"change":1}"#).unwrap();
    let refused = || {
        for args in [&["state"][..], &["state", "--json"]] {
            let before = snapshot(&home.home());
            let output = home.jsr(args);
            assert_eq!(snapshot(&home.home()), before);
            assert_eq!(output.status.code(), Some(1));
            let message = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
            assert_eq!(message.lines().count(), 1);
            assert!(
                message.contains("newer") && message.contains("older"),
                "{message}"
            );
            assert!(message.contains("settings"), "{message}");
        }
    };
    refused();

    let commit = home.index().join(format!(
        "commit-{:020}",
        ready["index"]["commit"].as_u64().unwrap()
    ));
    fs::write(commit, b"damaged").unwrap();
    refused();
    fs::write(&settings, readable).unwrap();
    let damaged = read_only_state(&home);
    assert_eq!(damaged["index"]["found"], "damaged");
    assert!(damaged["files"]["listed"].is_null());

    // A formerly independent choice appears once while its old index row leaves.
    let nested = Home::new();
    let outer = nested.folder("notes");
    let inner = nested.folder("notes/inner");
    fs::write(inner.join("keep.txt"), "green forest").unwrap();
    select(&nested, &inner);
    nested.ok(&["run", "--light"]);
    select(&nested, &outer);
    let joined = read_only_state(&nested);
    let folders = joined["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 2, "{folders:?}");
    let inner_state = folders
        .iter()
        .find(|folder| folder["path"] == name(&inner))
        .unwrap();
    assert_eq!(inner_state["inside"], name(&outer));
}

#[test]
fn state_shows_progress_only_for_the_active_start() {
    let home = Home::new();
    let folder = home.folder("notes");
    select(&home, &folder);
    fs::write(folder.join("keep.txt"), "forest").unwrap();
    home.ok(&["run", "--light"]);
    let journal = home.places.run.join("journal.log");
    let progress = home.places.run.join("progress.json");
    fs::write(&journal, concat!(
        "start 2026-12-09T01:00:00Z run=4 version=0.1.0 settings=1 kind=full\n",
        "end 2026-12-09T01:00:01Z run=4 reason=done listed=1 read=1 failed=0 peak_mb=4\n",
        "start 2026-12-09T02:00:00Z run=5 version=0.1.0 settings=1 kind=light\n",
        "end 2026-12-09T02:00:02Z run=5 reason=done listed=1 read=0 failed=0 peak_mb=9 stopped=reading,vectors stopped_why=\"reader\u{005c}nmodel\u{005c}u001b\"\n",
        "start 2026-12-09T03:00:00Z run=6 version=0.1.0 settings=1 kind=light\n",
        "end torn"
    )).unwrap();
    let note =
        |run| {
            fs::write(&progress, json!({
        "run": run, "work": "reading", "since": "2026-12-09T03:00:00Z", "last_commit": null,
    }).to_string()).unwrap()
        };
    note(6);
    let dead = read_only_state(&home);
    assert_eq!(
        dead["run"],
        json!({"lock_held":false,"run":null,"work":null,"since":null})
    );
    assert_eq!(dead["runs"][2]["reason"], "died");
    assert!(dead["runs"][2]["end"].is_null());
    assert_eq!(dead["runs"][1]["peak_mb"], 9);
    assert_eq!(
        dead["stopped"],
        json!([{"stage":"reading","why":"reader"},{"stage":"vectors","why":"model\u{001b}"}])
    );
    assert_eq!(dead["no_run_since"], "2026-12-09T03:00:00Z");
    let text = home.ok(&["state"]);
    assert!(!text.contains('\u{001b}'));
    assert!(text.contains("model"));

    let lock = jsr_sys::owned::lock(&home.places.run.join("run-lock"), false).unwrap();
    note(4);
    let old = read_only_state(&home);
    assert_eq!(
        old["run"],
        json!({"lock_held":true,"run":null,"work":null,"since":null})
    );
    assert!(old["runs"][2]["reason"].is_null());
    note(6);
    let working = read_only_state(&home);
    form(&working);
    assert_eq!(
        working["run"],
        json!({"lock_held":true,"run":6,"work":"reading","since":"2026-12-09T03:00:00Z"})
    );
    fs::write(
        &journal,
        concat!(
            "start 2026-12-09T03:00:00Z run=6 version=0.1.0 settings=1 kind=light\n",
            "died 2026-12-09T03:00:01Z run=6\n",
        ),
    )
    .unwrap();
    let died = read_only_state(&home);
    assert!(died["run"]["run"].is_null());
    assert_eq!(died["runs"][0]["reason"], "died");
    fs::remove_file(journal).unwrap();
    let unknown = read_only_state(&home);
    assert!(unknown["run"]["run"].is_null());
    assert_eq!(unknown["runs"], json!([]));
    lock.unlock().unwrap();
}

/// A state that has asked about the run lock and stands still, and what it says once let go.
#[cfg(feature = "planted")]
fn state_stopped_after_asking(home: &Home, meanwhile: impl FnOnce()) -> Value {
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
    };
    let mut observer = home
        .command(&["state", "--json"])
        .env("JSR_TEST_STATE_WAIT_AFTER_LOCK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(observer.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(line.trim_end(), "run lock observed");
    meanwhile();
    drop(observer.stdin.take());
    line.clear();
    output.read_line(&mut line).unwrap();
    assert!(observer.wait().unwrap().success());
    serde_json::from_str(&line).unwrap()
}

#[cfg(feature = "planted")]
#[test]
fn a_run_can_start_while_state_is_observing_the_run_lock() {
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("keep.txt"), "forest").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let state = state_stopped_after_asking(&home, || {
        home.ok(&["run", "--light"]);
    });
    assert_eq!(state["run"]["lock_held"], false);
    let journal = fs::read_to_string(home.places.run.join("journal.log")).unwrap();
    for event in ["start ", "end "] {
        assert!(
            journal
                .lines()
                .any(|line| line.starts_with(event) && line.contains(" run=2 "))
        );
    }
}

#[cfg(feature = "planted")]
#[test]
fn a_run_that_ends_while_state_looks_is_not_called_dead() {
    let home = Home::new();
    let folder = home.folder("notes");
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let journal = home.places.run.join("journal.log");
    let whole = fs::read_to_string(&journal).unwrap();
    let start = whole.lines().next().unwrap();
    assert!(start.starts_with("start "), "{whole}");
    fs::write(&journal, format!("{start}\n")).unwrap();
    let ended = state_stopped_after_asking(&home, || fs::write(&journal, &whole).unwrap());
    assert!(ended["runs"][0]["end"].is_string(), "{ended}");
    assert_ne!(ended["runs"][0]["reason"], "died");
    fs::write(&journal, format!("{start}\n")).unwrap();
    let dead = state_stopped_after_asking(&home, || {});
    assert_eq!(dead["runs"][0]["reason"], "died");
}

#[test]
fn a_run_waits_a_second_for_a_state_that_holds_the_run_lock() {
    use std::time::{Duration, Instant};
    let home = Home::new();
    let folder = home.folder("notes");
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let path = home.places.run.join("run-lock");
    let held = fs::File::open(&path).unwrap();
    held.lock_shared().unwrap();
    let mut run = home
        .command(&["run", "--light"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    held.unlock().unwrap();
    assert!(run.wait().unwrap().success());

    let _lock = jsr_sys::owned::lock(&path, false).unwrap();
    let asked = Instant::now();
    assert_eq!(home.jsr(&["run"]).status.code(), Some(3));
    assert!(asked.elapsed() >= Duration::from_secs(1));
}

#[cfg(target_os = "linux")]
#[test]
fn a_quiet_full_run_records_the_recogniser_it_finds() {
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("keep.txt"), "forest").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let bin = home.folder("bin");
    let data = home.folder("tessdata");
    let program = bin.join("tesseract");
    let run = || {
        let output = home
            .command(&["run"])
            .env("PATH", &bin)
            .env("LC_ALL", "de_DE.UTF-8")
            .output()
            .unwrap();
        personal_support::success(output, &["run"]);
        read_only_state(&home)
    };
    for version in ["5.0.0-first", "5.0.0-second"] {
        fs::write(
            &program,
            format!(
                "#!/bin/sh\ncase \"$1\" in\n-) echo \"<meta name='ocr-system' content='tesseract {version}' />\";;\n--list-langs) printf '%s\\n' 'List of available languages in \"{}\" (3):' eng deu osd;;\n*) exit 7;;\nesac\n",
                data.display()
            ),
        )
        .unwrap();
        personal_support::runnable::make_runnable(&program, 0o700);
        let state = run();
        assert_eq!(
            state["runs"].as_array().unwrap().last().unwrap()["reason"],
            "nothing-to-do"
        );
        assert_eq!(
            state["found_by_last_run"]["recogniser"],
            format!("tesseract {version}")
        );
        assert_eq!(
            state["found_by_last_run"]["languages"],
            json!(["deu", "eng"])
        );
        assert_eq!(state["settings"]["ocr_languages"][0]["installed"], true);
    }
    fs::remove_file(program).unwrap();
    assert_eq!(
        read_only_state(&home)["found_by_last_run"]["recogniser"],
        "tesseract 5.0.0-second"
    );
    assert!(run()["found_by_last_run"]["recogniser"].is_null());
}

#[test]
fn gone_folders_keep_their_records_and_return_without_readers() {
    for empty in [true, false] {
        let home = Home::new();
        let folder = home.folder("notes");
        let file = folder.join("keep.txt");
        fs::write(&file, "once kept").unwrap();
        select(&home, &folder);
        assert_eq!(home.report(&["--light"])["readers_run"], 1);
        assert_eq!(listed(&home), ["keep.txt"]);
        if empty {
            fs::remove_file(&file).unwrap();
        } else {
            fs::remove_dir_all(&folder).unwrap();
        }
        let output = home.ok(&["run", "--light"]);
        let (prefix, reason) = if empty {
            ("empty ", ": the chosen folder contained no files")
        } else {
            (
                "gone ",
                ": the chosen folder was no longer at this location",
            )
        };
        for notice in [output, home.ok(&["run", "--light"])] {
            assert!(
                notice
                    .lines()
                    .any(|line| line.starts_with(prefix) && line.ends_with(reason)),
                "{notice}"
            );
            assert!(
                !notice
                    .lines()
                    .any(|line| line.ends_with(": files removed from the index"))
            );
        }
        assert!(listed(&home).is_empty());
        assert_eq!(state(&home)["folders"][0]["look"], "complete");
        home.ok(&["check", "mine"]);
        fs::create_dir_all(&folder).unwrap();
        fs::write(&file, "once kept").unwrap();
        assert_eq!(home.report(&["--light"])["readers_run"], 0);
        assert_eq!(listed(&home), ["keep.txt"]);
        assert_eq!(home.ok(&["text", "mine", "keep.txt"]), "once kept");
        home.ok(&["check", "mine"]);
    }
}

#[cfg(unix)]
#[test]
fn inaccessible_root_is_not_seen_and_an_inaccessible_child_protects_only_its_files() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let folder = home.folder("notes");
    let sub = home.folder("notes/sub");
    fs::write(folder.join("outside.txt"), "outside words").unwrap();
    fs::write(sub.join("inside.txt"), "inside words").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let complete = state(&home)["folders"][0]["last_complete"].clone();
    let deny = |path| fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    let allow = |path| fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    deny(&folder);
    let denied = fs::read_dir(&folder).is_err();
    let run = home.jsr(&["run", "--light"]);
    let denied_state = state(&home);
    allow(&folder);
    if !denied {
        eprintln!("mode 000 is readable to this account");
        return;
    }
    let report = personal_support::success(run, &["run"]);
    assert!(report.contains("not seen") && report.contains(complete.as_str().unwrap()));
    assert_eq!(denied_state["folders"][0]["look"], "not-seen");
    assert_eq!(denied_state["folders"][0]["last_complete"], complete);
    assert_eq!(listed(&home), ["outside.txt", "sub/inside.txt"]);
    assert!(
        home.ok(&["state"])
            .contains("Remove it from your chosen folders")
    );

    fs::remove_file(folder.join("outside.txt")).unwrap();
    deny(&sub);
    let run = home.jsr(&["run", "--light"]);
    allow(&sub);
    personal_support::success(run, &["run"]);
    assert_eq!(listed(&home), ["sub/inside.txt"]);
    let incomplete = state(&home);
    assert_eq!(incomplete["folders"][0]["look"], "incomplete");
    assert_eq!(incomplete["folders"][0]["last_complete"], complete);
    home.ok(&["check", "mine"]);
}

#[test]
fn a_lost_registry_reuses_one_marked_index_and_refuses_two_before_start() {
    let home = Home::new();
    let folder = home.folder("notes");
    let file = folder.join("keep.txt");
    fs::write(&file, "still here").unwrap();
    fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_times(
            fs::FileTimes::new().set_modified(
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000),
            ),
        )
        .unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let index = home.index();
    let registry = home.places.data.join("indexes.json");
    fs::remove_file(&registry).unwrap();
    let state_without_registry = read_only_state(&home);
    assert_eq!(state_without_registry["index"]["found"], "none");
    assert_eq!(state_without_registry["folders"][0]["look"], "complete");
    assert!(state_without_registry["folders"][0]["last_complete"].is_string());
    let report = home.report(&["--light"]);
    assert_eq!(home.index(), index);
    assert_eq!(report["fingerprinted"], 0);
    assert_eq!(report["readers_run"], 0);

    let second = home.places.index(2);
    fs::create_dir(&second).unwrap();
    fs::write(second.join(jsr_store::MARKER_NAME), jsr_store::MARKER_BYTES).unwrap();
    fs::remove_file(registry).unwrap();
    let journal = home.places.run.join("journal.log");
    let before = fs::read(&journal).unwrap();
    let failed = home.jsr(&["run", "--light"]);
    assert_eq!(failed.status.code(), Some(1));
    assert_eq!(fs::read(journal).unwrap(), before);
    let message = std::str::from_utf8(&failed.stderr).unwrap();
    assert_eq!(message.lines().count(), 1);
    assert!(
        message.contains(name(&index)) && message.contains(name(&second)),
        "{message}"
    );
}

#[test]
fn malformed_time_and_torn_complete_line_do_not_choose_a_run_number() {
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("keep.txt"), "a note").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let journal = home.places.run.join("journal.log");
    fs::write(
        &journal,
        concat!(
            "start 2026-02-29T03:00:00Z run=90 version=0.1.0 settings=1 kind=full\n",
            "start 2026-12-09T03:00:00Z run=91 version=0.1.0 settings=1 kind=full"
        ),
    )
    .unwrap();
    home.ok(&["run", "--light"]);
    home.ok(&["run", "--light"]);
    let log = fs::read_to_string(&journal).unwrap();
    let starts: Vec<_> = log
        .lines()
        .rev()
        .filter(|line| line.starts_with("start "))
        .take(2)
        .collect();
    assert!(
        starts[0].contains(" run=2 ") && starts[1].contains(" run=1 "),
        "{log}"
    );
    let result = state(&home);
    assert_eq!(result["runs"].as_array().unwrap().len(), 2);
    assert_eq!(result["runs"][0]["run"], 1);
    assert_eq!(result["runs"][1]["run"], 2);
}

#[test]
fn state_names_an_index_of_another_form() {
    use std::sync::Arc;
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("keep.txt"), "forest").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let index = home.index();
    let mut writer = jsr_store::Writer::open(
        Arc::new(jsr_store::disk::RealDisk::new(&index)),
        jsr_store::Options::default(),
    )
    .unwrap();
    writer.put(b"engine-form", &6u32.to_le_bytes()).unwrap();
    writer.commit().unwrap();
    drop(writer);
    assert_eq!(read_only_state(&home)["index"]["found"], "other-form");
}

#[cfg(unix)]
#[test]
fn an_empty_retargeted_choice_keeps_files_and_a_populated_target_is_looked_at() {
    use std::os::unix::fs::symlink;
    let home = Home::new();
    let first = home.folder("first");
    let other = home.folder("other");
    let link = home.root.join("chosen");
    fs::write(first.join("a.txt"), "first words").unwrap();
    symlink(&first, &link).unwrap();
    select(&home, &link);
    home.ok(&["run", "--light"]);
    fs::remove_file(&link).unwrap();
    symlink(&other, &link).unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(listed(&home), ["a.txt"]);
    assert_eq!(state(&home)["folders"][0]["look"], "not-seen");
    fs::write(other.join("b.txt"), "other words").unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(listed(&home), ["b.txt"]);
    fs::remove_file(link).unwrap();
    symlink(&first, home.root.join("chosen")).unwrap();
    assert_eq!(home.report(&["--light"])["readers_run"], 0);
    assert_eq!(listed(&home), ["a.txt"]);
    home.ok(&["check", "mine"]);
}

#[cfg(all(target_os = "linux", feature = "planted"))]
#[test]
fn a_missing_mount_keeps_its_files_while_the_rest_of_the_choice_changes() {
    let home = Home::new();
    let choice = home.folder("notes");
    let mount = home.folder("notes/drive");
    let table = home.root.join("mountinfo");
    let root = "1 0 8:1 / / rw - ext4 /dev/root rw\n";
    let mounted = format!("{root}2 1 0:80 / {} rw - tmpfs tmpfs rw\n", name(&mount));
    fs::write(&table, &mounted).unwrap();
    fs::write(choice.join("old.txt"), "formerly outside").unwrap();
    fs::write(mount.join("kept.txt"), "on second filesystem").unwrap();
    select(&home, &choice);
    let args = ["run", "--light"];
    let run = || {
        let out = home
            .command(&args)
            .env("JSR_TEST_MOUNTINFO", &table)
            .output()
            .unwrap();
        personal_support::success(out, &args)
    };
    run();
    let complete = state(&home)["folders"][0]["last_complete"].clone();
    assert_eq!(listed(&home), ["drive/kept.txt", "old.txt"]);
    let away = home.root.join("away");
    fs::rename(&mount, &away).unwrap();
    // The bare mount point can be absent, or be a directory without entries.
    fs::write(&table, root).unwrap();
    fs::remove_file(choice.join("old.txt")).unwrap();
    fs::write(choice.join("new.txt"), "now outside").unwrap();
    assert!(run().contains("not seen"));
    assert_eq!(listed(&home), ["drive/kept.txt", "new.txt"]);
    fs::create_dir(&mount).unwrap();
    assert!(run().contains("not seen"));
    assert_eq!(listed(&home), ["drive/kept.txt", "new.txt"]);
    assert_eq!(state(&home)["folders"][0]["look"], "incomplete");
    assert_eq!(state(&home)["folders"][0]["last_complete"], complete);
    fs::remove_dir(&mount).unwrap();
    fs::rename(away, mount).unwrap();
    fs::write(&table, mounted).unwrap();
    run();
    assert_eq!(state(&home)["folders"][0]["look"], "complete");
    home.ok(&["check", "mine"]);
}

#[cfg(feature = "planted")]
#[test]
fn offline_entries_and_their_unopened_children_never_go_to_readers() {
    let home = Home::new();
    let folder = home.folder("notes");
    let sub = home.folder("notes/remote");
    fs::write(sub.join("alien.txt"), "remote contents").unwrap();
    fs::write(
        folder.join("offline.txt"),
        "could be read locally if the walk opened this",
    )
    .unwrap();
    fs::write(folder.join("keep.txt"), "present contents").unwrap();
    select(&home, &folder);
    let args = ["run", "--light"];
    let output = home
        .command(&args)
        .env("JSR_TEST_OFFLINE_ENTRY", "offline.txt")
        .output()
        .unwrap();
    personal_support::success(output, &args);
    let listed_rows = lines(&home.ok(&["list", "mine"]));
    assert!(
        listed_rows
            .iter()
            .any(|r| r["path"] == "offline.txt" && r["outcome"] == "not on this machine"),
        "{listed_rows:?}"
    );
    assert_eq!(state(&home)["files"]["not_on_this_machine"], 1);
    assert!(home.ok(&["search", "mine", "locally", "--json"]).is_empty());

    fs::write(sub.join("new.txt"), "never entered").unwrap();
    let output = home
        .command(&args)
        .env("JSR_TEST_OFFLINE_ENTRY", "remote")
        .output()
        .unwrap();
    personal_support::success(output, &args);
    let actual = listed(&home);
    assert!(actual.contains(&"remote/alien.txt".to_owned()));
    assert!(!actual.contains(&"remote/new.txt".to_owned()));
    assert_eq!(state(&home)["folders"][0]["look"], "incomplete");
    assert_eq!(state(&home)["files"]["not_on_this_machine"], 0);
    home.ok(&["check", "mine"]);
}

#[cfg(feature = "planted")]
#[test]
fn gone_removal_can_be_cut_or_killed_and_a_return_is_reconsidered() {
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
    };
    for kill in [false, true] {
        let home = Home::new();
        let folder = home.folder("notes");
        let back = home.root.join("back");
        for i in 0..2100 {
            fs::write(folder.join(format!("file-{i:04}.txt")), "searchable words").unwrap();
        }
        select(&home, &folder);
        home.ok(&["run", "--light"]);
        fs::rename(&folder, &back).unwrap();
        let args = ["run", "--light"];
        let command = || {
            let mut cmd = home.command(&args);
            cmd.env("JSR_TEST_GONE_SMALL_BATCH", "1");
            cmd
        };
        if kill {
            let mut child = command().stdout(Stdio::piped()).spawn().unwrap();
            let mut stdout = BufReader::new(child.stdout.take().unwrap());
            let mut line = String::new();
            while !line.starts_with("committed ") {
                line.clear();
                assert_ne!(stdout.read_line(&mut line).unwrap(), 0);
            }
            child.kill().unwrap();
            assert!(!child.wait().unwrap().success());
        } else {
            let stopped = command()
                .env("JSR_TEST_GONE_CUT_AFTER_COMMIT", "1")
                .output()
                .unwrap();
            personal_support::success(stopped, &args);
            let log = fs::read_to_string(home.places.run.join("journal.log")).unwrap();
            assert!(
                log.lines().last().unwrap().contains(" reason=slice-over "),
                "{log}"
            );
        }
        home.ok(&["check", "mine"]);
        let remaining = listed(&home);
        assert!(
            remaining.len() < 2100 && !remaining.is_empty(),
            "{} remaining",
            remaining.len()
        );
        assert_eq!(
            remaining.iter().collect::<BTreeSet<_>>().len(),
            remaining.len()
        );
        let hits = lines(&home.ok(&["search", "mine", "searchable", "-n", "1000", "--json"]));
        assert_eq!(hits.len(), remaining.len().min(1000));
        let paths: BTreeSet<_> = hits
            .iter()
            .map(|hit| hit["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths.len(), hits.len());
        if kill {
            home.ok(&["run", "--light"]);
            assert!(listed(&home).is_empty());
        } else {
            fs::rename(back, folder).unwrap();
            assert_eq!(home.report(&["--light"])["readers_run"], 0);
            let returned = listed(&home);
            assert_eq!(returned.len(), 2100);
            assert_eq!(returned.iter().collect::<BTreeSet<_>>().len(), 2100);
        }
        home.ok(&["check", "mine"]);
    }
}

#[cfg(feature = "planted")]
#[test]
fn state_reads_a_real_working_run_without_touching_its_home() {
    use std::{
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };
    let home = Home::new();
    let folder = home.folder("notes");
    for i in 0..20 {
        fs::write(folder.join(format!("{i}.txt")), "searchable words").unwrap();
    }
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let mut child = home
        .command(&["run", "--light"])
        .env("JSR_TEST_WALK_ENTRY_MS", "150")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(8);
    let journal = home.places.run.join("journal.log");
    while !fs::read_to_string(&journal)
        .unwrap()
        .lines()
        .any(|line| line.starts_with("start ") && line.contains(" run=2 "))
    {
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("run did not start");
        }
        thread::sleep(Duration::from_millis(5));
    }
    // Let the run settle into its walk after it empties scratch.
    thread::sleep(Duration::from_millis(80));
    let before = snapshot(&home.home());
    let current = state(&home);
    let after = snapshot(&home.home());
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(before, after);
    form(&current);
    assert_eq!(current["run"]["lock_held"], true);
    assert!(current["run"]["run"].is_null(), "{current}");
    assert!(current["runs"][1]["reason"].is_null());
}

#[cfg(windows)]
#[test]
fn windows_offline_file_is_listed_even_when_its_access_is_denied() {
    use std::process::Command;
    let home = Home::new();
    let root = home.folder("notes");
    let path = root.join("offline.txt");
    fs::write(&path, "cannot be opened").unwrap();
    select(&home, &root);
    let native = name(&path).trim_start_matches(r"\\?\");
    let account = std::env::var("USERNAME").unwrap();
    assert!(
        Command::new("attrib.exe")
            .args(["+O", native])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("icacls.exe")
            .args([native, "/deny", &format!("{account}:(F)")])
            .status()
            .unwrap()
            .success()
    );
    let run = home.jsr(&["run", "--light"]);
    let state = state(&home);
    let rows = lines(&home.ok(&["list", "mine"]));
    let reset = Command::new("icacls.exe")
        .args([native, "/remove:d", &account])
        .status()
        .unwrap();
    assert!(reset.success());
    personal_support::success(run, &["run"]);
    assert!(
        rows.iter()
            .any(|row| row["path"] == "offline.txt" && row["outcome"] == "not on this machine")
    );
    assert_eq!(state["files"]["not_on_this_machine"], 1);
    assert_eq!(state["files"]["failed"], json!({}));
    home.ok(&["check", "mine"]);
}

#[cfg(windows)]
#[test]
fn windows_a_hard_link_edit_is_found_by_a_scheduled_fingerprint() {
    use std::{
        fs::{File, FileTimes},
        time::{Duration, SystemTime},
    };
    let home = Home::new();
    let folder = home.folder("notes");
    let path = folder.join("z-last.txt");
    let alias = home.root.join("outside-link.txt");
    let pin = |file: &File| {
        file.set_times(
            FileTimes::new()
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)),
        )
        .unwrap()
    };
    let first = folder.join("a-first.txt");
    fs::write(&first, "unchanged").unwrap();
    pin(&File::options().write(true).open(first).unwrap());
    fs::write(&path, "firstterm").unwrap();
    pin(&File::options().write(true).open(&path).unwrap());
    fs::hard_link(&path, &alias).unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    fs::write(&alias, "otherterm").unwrap();
    assert_eq!(home.report(&["--light"])["fingerprinted"], 0);
    assert_eq!(home.ok(&["text", "mine", "z-last.txt"]), "firstterm");
    assert!(
        home.report(&["--light", "--bound", "period-ms=1"])["rechecked"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert_eq!(home.ok(&["text", "mine", "z-last.txt"]), "otherterm");
    {
        use std::io::Write;
        let mut writer = File::options()
            .write(true)
            .truncate(true)
            .open(path)
            .unwrap();
        writer.write_all(b"changed while still open").unwrap();
        // Windows updates the folder's listing once the writer flushes to the disk or closes.
        writer.sync_all().unwrap();
        home.ok(&["run", "--light"]);
        assert_eq!(
            home.ok(&["text", "mine", "z-last.txt"]),
            "changed while still open"
        );
    }
    home.ok(&["check", "mine"]);
}

#[test]
fn an_empty_listed_part_still_removes_files_when_another_part_is_bounded() {
    let home = Home::new();
    let folder = home.folder("notes");
    let sub = home.folder("notes/sub");
    fs::write(folder.join("outside.txt"), "outside words").unwrap();
    fs::write(sub.join("inside.txt"), "inside words").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    fs::remove_file(folder.join("outside.txt")).unwrap();
    let report = home.report(&["--light", "--bound", "depth=0"]);
    assert_eq!(listed(&home), ["sub/inside.txt"]);
    let root = &report["folders"][0];
    assert_eq!(root["seen"], true);
    assert_eq!(root["walk"], "incomplete");
    assert_eq!(state(&home)["folders"][0]["look"], "incomplete");
    home.ok(&["check", "mine"]);
}

#[test]
fn a_run_keeps_working_when_neither_note_can_be_written() {
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("file.txt"), "first words").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    for name in ["progress.json", "looks.json"] {
        let path = home.places.run.join(name);
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("foreign"), "keep unchanged").unwrap();
    }
    fs::write(folder.join("file.txt"), "more searchable words").unwrap();
    let run = home.jsr(&["run", "--light"]);
    let errors = String::from_utf8_lossy(&run.stderr).into_owned();
    personal_support::success(run, &["run", "--light"]);
    assert!(
        errors.contains("progress.json") && errors.contains("looks.json"),
        "{errors}"
    );
    let log = fs::read_to_string(home.places.run.join("journal.log")).unwrap();
    assert!(
        log.lines().last().unwrap().contains(" reason=done "),
        "{log}"
    );
    assert_eq!(
        home.ok(&["text", "mine", "file.txt"]),
        "more searchable words"
    );
    home.ok(&["check", "mine"]);
}

#[cfg(windows)]
#[test]
fn windows_a_substituted_letter_pointing_to_an_empty_target_keeps_its_files() {
    use std::process::Command;
    fn subst(args: &[&str]) -> bool {
        Command::new("subst.exe")
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    }
    struct Drive(String);
    impl Drop for Drive {
        fn drop(&mut self) {
            let _ = subst(&[&self.0, "/d"]);
        }
    }

    let home = Home::new();
    let original = home.folder("original/notes");
    let moved = home.folder("moved");
    let first = name(original.parent().unwrap()).trim_start_matches(r"\\?\");
    let other = name(&moved).trim_start_matches(r"\\?\");
    fs::write(original.join("keep.txt"), "volume words").unwrap();
    let drive = ('G'..='Z')
        .rev()
        .map(|letter| format!("{letter}:"))
        .find(|drive| subst(&[drive, first]))
        .map(Drive)
        .expect("a free drive letter");
    let choice = format!("{}\\notes", drive.0);
    home.ok(&["folders", "add", &choice]);
    home.ok(&["run", "--light"]);
    assert_eq!(listed(&home), ["keep.txt"]);

    assert!(subst(&[&drive.0, "/d"]));
    assert!(subst(&[&drive.0, other]));
    home.ok(&["run", "--light"]);
    assert_eq!(listed(&home), ["keep.txt"]);
    assert_eq!(state(&home)["folders"][0]["look"], "not-seen");
    fs::create_dir(moved.join("notes")).unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(listed(&home), ["keep.txt"]);
    assert!(subst(&[&drive.0, "/d"]));
    assert!(subst(&[&drive.0, first]));
    assert_eq!(home.report(&["--light"])["readers_run"], 0);
    home.ok(&["check", "mine"]);
}

#[test]
fn state_counts_each_file_once_by_what_became_of_it() {
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("read.txt"), "green forest").unwrap();
    fs::write(folder.join("damaged.docx"), "not a document").unwrap();
    for name in ["one.zzz-unread-kind", "two.zzz-unread-kind"] {
        fs::write(folder.join(name), "untouched content").unwrap();
    }
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let files = read_only_state(&home)["files"].clone();
    // The damaged file has a record, too, but nothing in it can be found.
    assert_eq!(files["listed"], 4);
    assert_eq!(files["findable_by_words"], 1);
    let failed: u64 = files["failed"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(Value::as_u64)
        .sum();
    assert_eq!(failed, 1);
    assert_eq!(files["unread_kind"], 2);
    assert_eq!(files["without_text"], 0);
}

/// One page of a PDF without any words on it, only a grey square, and what its title is.
fn page_with_a_title(title: &str, words: &str) -> Vec<u8> {
    let content = format!("0.5 g 10 10 20 20 re f BT /F1 12 Tf 50 50 Td ({words}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
        format!("<< /Title ({title}) >>"),
    ];
    let mut out = "%PDF-1.4\n".to_owned();
    let mut table = String::new();
    for (i, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let start = out.len();
    out += &format!(
        "xref\n0 7\n0000000000 65535 f \n{table}trailer\n<< /Size 7 /Root 1 0 R /Info 6 0 R >>\nstartxref\n{start}\n%%EOF\n"
    );
    out.into_bytes()
}

/// Counted are the files a search for words can find by what is in them (issue #1322): not a
/// picture without a word, though it has a record, but a PDF of which only the title is known.
#[test]
fn only_files_with_words_count_as_findable_by_words() {
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("title.pdf"), page_with_a_title("Fahrplan", "")).unwrap();
    fs::write(folder.join("blank.txt"), "\n \n").unwrap();
    fs::write(folder.join("words.txt"), "green forest").unwrap();
    fs::write(folder.join("later.txt"), "").unwrap();
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let findable = |what: &str| {
        let files = read_only_state(&home)["files"].clone();
        assert!(
            (home.ok(&["state"]))
                .contains(&format!("Findable by words {}", files["findable_by_words"])),
            "{what}"
        );
        // A search says the same number to an assistant and to a script.
        let output = home.jsr(&["search", "mine", "Fahrplan", "--words", "--json"]);
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        let covers = lines(&said).into_iter().find(|v| !v["covers"].is_null());
        assert_eq!(
            covers.unwrap()["covers"]["text"],
            files["findable_by_words"],
            "{what}"
        );
        (
            files["listed"].as_u64().unwrap(),
            files["findable_by_words"].as_u64().unwrap(),
        )
    };
    assert_eq!(findable("as read"), (4, 2));
    // Words come and go: each file is counted by what it holds now.
    fs::write(folder.join("later.txt"), "a windmill at last").unwrap();
    fs::write(folder.join("words.txt"), "").unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(findable("changed"), (4, 2));
    fs::remove_file(folder.join("later.txt")).unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(findable("one taken away"), (3, 1));
}

/// An index an earlier program wrote has no such count, or one from before that program's
/// changes. It is as sound as any: read as nearly as its outcomes say, and counted once.
#[test]
fn an_index_of_an_earlier_program_gets_its_count_of_files_with_words() {
    use jsr_engine::{Engine, Options, Summary};
    let home = Home::new();
    let folder = home.folder("notes");
    for (name, words) in [
        ("one.txt", "green forest"),
        ("two.txt", "blue lake"),
        ("none.txt", ""),
    ] {
        fs::write(folder.join(name), words).unwrap();
    }
    select(&home, &folder);
    home.ok(&["run", "--light"]);
    let findable = || read_only_state(&home)["files"]["findable_by_words"].clone();
    assert_eq!(findable(), 2);
    let index = home.index();
    let row = b"summary-worded";
    let rewrite = |value: Option<Vec<u8>>| {
        let mut writer = Engine::open(&index, Options::default()).unwrap().writer;
        match value {
            Some(value) => writer.put(row, &value).unwrap(),
            None => writer.delete(row).unwrap(),
        }
        writer.commit().unwrap();
    };
    rewrite(None);
    assert_eq!(findable(), 2, "by what became of each file");
    home.ok(&["check", "mine"]);
    // A count beside totals that are not those of the summary is an old one.
    rewrite(Some(
        [0u64, 9, 9, 9, 9]
            .iter()
            .flat_map(|n| n.to_le_bytes())
            .collect(),
    ));
    assert_eq!(findable(), 2, "a count that is not of this index");
    home.ok(&["check", "mine"]);
    fs::write(folder.join("three.txt"), "red house").unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(findable(), 3);
    let writer = Engine::open(&index, Options::default()).unwrap().writer;
    let kept = writer.reader().get(row).unwrap().unwrap();
    let summary = Summary::decode(&writer.reader().get(b"summary").unwrap().unwrap()).unwrap();
    assert_eq!(
        kept[..8],
        3u64.to_le_bytes(),
        "counted once, before the first change"
    );
    assert_eq!(kept[8..16], summary.places.to_le_bytes());
}

#[cfg(all(target_os = "linux", feature = "planted"))]
#[test]
fn the_folder_record_alone_can_publish_a_completed_identity_change() {
    use std::sync::Arc;
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("keep.zzz-unread-kind"), "untouched content").unwrap();
    let chosen = home.root.join("chosen");
    std::os::unix::fs::symlink(&folder, &chosen).unwrap();
    select(&home, &chosen);
    let table = home.root.join("mountinfo");
    let mount = |source| {
        format!(
            "1 0 8:1 / / rw - ext4 /dev/root rw\n2 1 8:2 / {} rw - ext4 {source} rw\n",
            name(&folder),
        )
    };
    fs::write(&table, mount("/dev/first")).unwrap();
    let args = ["run", "--light"];
    let command = || {
        let mut run = home.command(&args);
        run.env("JSR_TEST_MOUNTINFO", &table);
        run
    };
    let observation = || {
        let disk = Arc::new(jsr_store::disk::RealDisk::new(home.index()));
        let index = jsr_store::Reader::open(disk, jsr_store::Options::default()).unwrap();
        index.range(Some(b"j"), Some(b"k"), 10).unwrap()
    };
    let out = command()
        .env("JSR_TEST_WALK_CUT_AFTER", "0")
        .output()
        .unwrap();
    personal_support::success(out, &args);
    assert!(observation().is_empty());
    let run = || personal_support::success(command().output().unwrap(), &args);
    run();
    let first = observation();
    assert_eq!(first.len(), 1);
    let value = &first[0].1;
    for path in [&chosen, &folder] {
        let path = path.as_os_str().as_encoded_bytes();
        assert!(value.windows(path.len()).any(|bytes| bytes == path));
    }
    let commit = state(&home)["index"]["commit"].as_u64().unwrap();
    let unchanged = run();
    assert!(!unchanged.lines().any(|line| line.starts_with("committed ")));
    assert_eq!(observation(), first);
    fs::write(&table, mount("/dev/second")).unwrap();
    let changed = run();
    assert!(changed.lines().any(|line| line.starts_with("committed ")));
    assert!(state(&home)["index"]["commit"].as_u64().unwrap() > commit);
    assert_ne!(observation(), first);
    home.ok(&["check", "mine"]);
}

#[test]
fn state_says_in_plain_words_when_the_disk_was_full() {
    let home = Home::new();
    let folder = home.folder("notes");
    select(&home, &folder);
    fs::write(folder.join("keep.txt"), "forest").unwrap();
    home.ok(&["run", "--light"]);
    fs::write(home.places.run.join("journal.log"), concat!(
        "start 2026-12-09T01:00:00Z run=4 version=0.1.0 settings=1 kind=full\n",
        "end 2026-12-09T01:00:01Z run=4 reason=failed listed=1 read=0 failed=0 peak_mb=4 why=\"full No space left on device (os error 28)\"\n",
    )).unwrap();
    let text = home.ok(&["state"]);
    assert!(text.contains("The disk is full"), "{text}");
    assert!(text.contains("Free some space"), "{text}");
}

/// A home folder chosen by the command: what programs store directly in it is neither read nor
/// found, and the person is told and can take it in.
#[test]
fn a_home_folder_is_chosen_without_what_programs_store_in_it() {
    let home = Home::new();
    let person = home.root.join("mara");
    for file in [
        "letter.txt",
        "AppData/a.txt",
        ".tool/b.txt",
        "Work/.tool/c.txt",
    ] {
        let file = person.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "words of a person").unwrap();
    }
    let said = home.ok(&["folders", "add", name(&person)]);
    assert!(
        said.contains("left out what programs store in it"),
        "{said}"
    );
    home.ok(&["run"]);
    let ends = |rows: Vec<String>| -> BTreeSet<String> {
        rows.iter()
            .map(|path| path.replace('\\', "/"))
            .map(|path| path.rsplit('/').next().unwrap_or_default().to_owned())
            .collect()
    };
    let own = ["c.txt", "letter.txt"].map(str::to_owned);
    assert_eq!(ends(listed(&home)), BTreeSet::from(own.clone()));
    // A folder of a program that appears later stays out as well.
    fs::create_dir_all(person.join(".later")).unwrap();
    fs::write(person.join(".later/d.txt"), "words of a program").unwrap();
    home.ok(&["run"]);
    assert_eq!(ends(listed(&home)), BTreeSet::from(own));
    home.ok(&["folders", "with-programs", name(&person)]);
    home.ok(&["run"]);
    assert_eq!(listed(&home).len(), 5);
}
