//! The program as a user runs it: index a folder, search, change the folder, re-run, check.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("jsr-cli-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn jsr(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
    )
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn dated_text(folder: &Path, name: &str, text: &str) {
    let path = folder.join(name);
    fs::write(&path, text).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1))
        .unwrap();
}

fn answers(ix: &Path) -> Vec<(i32, String)> {
    [
        vec!["list", s(ix)],
        vec!["dump", s(ix)],
        vec!["check", s(ix)],
        vec!["search", s(ix), "alpha", "--json"],
        vec!["search", s(ix), "\"alpha beta\"", "--json"],
        vec!["search", s(ix), "absentword", "--json"],
    ]
    .iter()
    .map(|args| {
        let answer = jsr(args);
        assert_eq!(answer.0, 0, "{args:?}: {}", answer.1);
        answer
    })
    .collect()
}

fn answers_without_generation(ix: &Path) -> Vec<(i32, String)> {
    let mut out = answers(ix);
    let generation = out[2].1.split_whitespace().nth(2).unwrap().to_owned();
    for (_, text) in &mut out {
        *text = text
            .replace(&format!("\"commit\":{generation}"), "\"commit\":0")
            .replace(&format!("ok generation {generation} files"), "ok files");
    }
    out
}

fn records_and_words(ix: &Path) -> std::collections::BTreeMap<std::ffi::OsString, Vec<u8>> {
    fs::read_dir(ix)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("rec-") || name.starts_with("piece-")
        })
        .map(|entry| (entry.file_name(), fs::read(entry.path()).unwrap()))
        .collect()
}

/// The program as the helper of a reader, by its full path: Windows confines no other. A test built
/// on Linux knows its path without the drive.
fn helper_command() -> Vec<std::ffi::OsString> {
    let program = std::path::absolute(env!("CARGO_BIN_EXE_jsr")).unwrap();
    vec![program.into(), "helper".into()]
}

#[test]
fn unchanged_fingerprint_all_commits_nothing() {
    let t = Tmp::new("unchanged-all");
    let (folder, ix) = (t.0.join("docs"), t.0.join("ix"));
    fs::create_dir(&folder).unwrap();
    for (name, text) in [
        ("a.txt", "alpha beta gamma"),
        ("b.txt", "alpha delta"),
        ("c.txt", "alpha beta gamma"),
    ] {
        dated_text(&folder, name, text);
    }
    let initial = jsr(&["index", s(&folder), s(&ix), "--now", "10000000000"]);
    assert_eq!(initial.0, 0, "{}", initial.1);
    assert!(initial.1.contains("committed "), "{}", initial.1);
    let before = answers(&ix);
    for _ in 0..2 {
        let (code, out) = jsr(&[
            "index",
            s(&folder),
            s(&ix),
            "--now",
            "10000000000",
            "--fingerprint-all",
            "--commit-every",
            "1",
        ]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("\"fingerprinted\":3"), "{out}");
        assert!(out.contains("\"readers_run\":0"), "{out}");
        assert!(!out.contains("committed "), "{out}");
        assert_eq!(answers(&ix), before);
    }
    let (code, out) = jsr(&["index", s(&folder), s(&ix), "--now", "10000000000"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("\"fingerprinted\":0"), "{out}");
    assert!(out.contains("\"readers_run\":0"), "{out}");
    assert!(!out.contains("committed "), "{out}");
    assert_eq!(answers(&ix), before);
    // A changed file among the unchanged rechecks must still replace its served words.
    dated_text(&folder, "b.txt", "alpha updated");
    let (code, out) = jsr(&[
        "index",
        s(&folder),
        s(&ix),
        "--now",
        "10000000000",
        "--fingerprint-all",
        "--commit-every",
        "1",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("committed "), "{out}");
    assert_eq!(found(&ix, "updated"), ["b.txt"]);
    assert!(found(&ix, "delta").is_empty());
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[test]
fn unchanged_bounds_settle_once_but_changed_readings_commit() {
    let t = Tmp::new("unchanged-bounds");
    let (folder, ix) = (t.0.join("docs"), t.0.join("ix"));
    fs::create_dir(&folder).unwrap();
    dated_text(&folder, "a.txt", "alpha beta gamma");
    dated_text(&folder, "b.txt", "alpha beta");
    assert_eq!(
        jsr(&["index", s(&folder), s(&ix), "--now", "10000000000"]).0,
        0
    );
    let before = answers_without_generation(&ix);
    let files = records_and_words(&ix);
    for bound in ["chars=1000", "chars=10485760", "ms=30000", "ms=60000"] {
        for repeat in 0..3 {
            let (code, out) = jsr(&[
                "index",
                s(&folder),
                s(&ix),
                "--now",
                "10000000000",
                "--bound",
                bound,
                "--commit-every",
                "1",
            ]);
            assert_eq!(code, 0, "{out}");
            assert!(
                out.matches("committed ").count() <= usize::from(repeat == 0),
                "{bound}: {out}"
            );
            assert!(out.contains("\"readers_run\":0"), "{bound}: {out}");
            if repeat > 0 {
                assert!(out.contains("\"fingerprinted\":0"), "{bound}: {out}");
            }
            assert_eq!(answers_without_generation(&ix), before, "{bound}");
            assert_eq!(records_and_words(&ix), files, "{bound}");
        }
    }
    // Start with a cut reading, then raise the bound enough to change its text and outcome.
    let cut = t.0.join("cut");
    let (code, out) = jsr(&[
        "index",
        s(&folder),
        s(&cut),
        "--now",
        "10000000000",
        "--bound",
        "chars=5",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("committed "), "{out}");
    assert!(jsr(&["list", s(&cut)]).1.contains("cut chars"));
    let before = answers_without_generation(&cut);
    let files = records_and_words(&cut);
    for bound in ["chars=4", "chars=5"] {
        for repeat in 0..3 {
            let (code, out) = jsr(&[
                "index",
                s(&folder),
                s(&cut),
                "--now",
                "10000000000",
                "--bound",
                bound,
                "--commit-every",
                "1",
            ]);
            assert_eq!(code, 0, "{out}");
            assert!(
                out.matches("committed ").count() <= usize::from(repeat == 0),
                "{bound}: {out}"
            );
            assert!(out.contains("\"readers_run\":0"), "{bound}: {out}");
            if repeat > 0 {
                assert!(out.contains("\"fingerprinted\":0"), "{bound}: {out}");
            }
            assert_eq!(answers_without_generation(&cut), before);
            assert_eq!(records_and_words(&cut), files);
        }
    }
    // Raising a different bound requires a reader, whose answer can still be identical.
    for memory in ["memory-bytes=536870913", "memory-bytes=536870912"] {
        for repeat in 0..3 {
            let (code, out) = jsr(&[
                "index",
                s(&folder),
                s(&cut),
                "--now",
                "10000000000",
                "--bound",
                "chars=5",
                "--bound",
                memory,
                "--commit-every",
                "1",
            ]);
            assert_eq!(code, 0, "{out}");
            assert!(
                out.matches("committed ").count() <= usize::from(repeat == 0),
                "{memory}: {out}"
            );
            let readers = if repeat == 0 && memory == "memory-bytes=536870913" {
                2
            } else {
                0
            };
            assert!(
                out.contains(&format!("\"readers_run\":{readers}")),
                "{memory}: {out}"
            );
            if repeat > 0 {
                assert!(out.contains("\"fingerprinted\":0"), "{memory}: {out}");
            }
            assert_eq!(answers_without_generation(&cut), before);
            assert_eq!(records_and_words(&cut), files);
        }
    }
    for (bound, outcome) in [("chars=10", "cut chars"), ("chars=1000", "full")] {
        let before = answers(&cut);
        let (code, out) = jsr(&[
            "index",
            s(&folder),
            s(&cut),
            "--now",
            "10000000000",
            "--bound",
            bound,
        ]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("committed "), "{bound}: {out}");
        assert!(
            jsr(&["list", s(&cut)])
                .1
                .contains(&format!("\"outcome\":\"{outcome}\""))
        );
        assert_ne!(answers(&cut), before);
    }
    assert_eq!(found(&cut, "gamma"), ["a.txt"]);
}

#[test]
fn unchanged_recent_file_rechecks_settle_once() {
    let t = Tmp::new("unchanged-recent");
    let (folder, ix) = (t.0.join("docs"), t.0.join("ix"));
    fs::create_dir(&folder).unwrap();
    dated_text(&folder, "a.txt", "alpha beta");
    dated_text(&folder, "b.txt", "alpha delta");
    // The real file's mtime is one second; use the public clock option to avoid sleeps.
    let initial = jsr(&["index", s(&folder), s(&ix), "--now", "2000000000"]);
    assert_eq!(initial.0, 0, "{}", initial.1);
    assert!(initial.1.contains("committed "), "{}", initial.1);
    let before = answers_without_generation(&ix);
    let files = records_and_words(&ix);
    for now in ["2500000000", "4000000000", "5000000000", "6000000000"] {
        let (code, out) = jsr(&[
            "index",
            s(&folder),
            s(&ix),
            "--now",
            now,
            "--commit-every",
            "1",
        ]);
        assert_eq!(code, 0, "{out}");
        let fingerprinted = if now == "2500000000" || now == "4000000000" {
            2
        } else {
            0
        };
        assert!(
            out.contains(&format!("\"fingerprinted\":{fingerprinted}")),
            "{now}: {out}"
        );
        assert!(out.contains("\"readers_run\":0"), "{now}: {out}");
        assert!(
            out.matches("committed ").count() <= usize::from(now == "4000000000"),
            "{now}: {out}"
        );
        assert_eq!(answers_without_generation(&ix), before);
        assert_eq!(records_and_words(&ix), files);
    }
    // Same size and mtime: the required recheck still catches changed content after aging.
    let ix = t.0.join("changed-ix");
    assert_eq!(
        jsr(&["index", s(&folder), s(&ix), "--now", "2000000000"]).0,
        0
    );
    dated_text(&folder, "a.txt", "alpha zeta");
    let (code, out) = jsr(&["index", s(&folder), s(&ix), "--now", "5000000000"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("committed "), "{out}");
    assert_eq!(found(&ix, "zeta"), ["a.txt"]);
    assert!(found(&ix, "beta").is_empty());
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[test]
fn drop_matches_recorded_paths_after_the_folder_is_gone() {
    let t = Tmp::new("drop-gone");
    for state in ["deleted", "file", "relative", "trailing"] {
        let folder = t.0.join(state);
        let ix = t.0.join(format!("ix-{state}"));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.txt"), "kept content").unwrap();
        assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
        let before = jsr(&["list", s(&ix)]);
        assert_ne!(jsr(&["drop", s(&t.0.join("never-recorded")), s(&ix)]).0, 0);
        assert_eq!(jsr(&["list", s(&ix)]), before);
        fs::remove_dir_all(&folder).unwrap();
        if state == "file" {
            fs::write(&folder, "now a file").unwrap();
        }
        let arg = if state == "trailing" {
            format!("{}/", s(&folder))
        } else {
            s(&folder).to_owned()
        };
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_jsr"));
        cmd.arg("drop");
        if state == "relative" {
            cmd.current_dir(&t.0).arg(state);
        } else {
            cmd.arg(arg);
        }
        let out = cmd.arg(&ix).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(jsr(&["list", s(&ix)]).1, "");
    }
}

fn found(ix: &Path, q: &str) -> Vec<String> {
    let (code, out) = jsr(&["search", s(ix), q]);
    assert_eq!(code, 0);
    out.lines()
        .map(|l| l.split('\t').nth(1).unwrap().to_string())
        .collect()
}

#[test]
fn index_search_change_rerun_check() {
    let t = Tmp::new("flow");
    let folder = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir_all(folder.join("sub")).unwrap();
    fs::write(folder.join("alpha.txt"), "apples and pears").unwrap();
    fs::write(folder.join("sub/beta.md"), "# Pears\nonly pears here").unwrap();
    fs::write(folder.join("ignored.dat"), "apples").unwrap();
    fs::write(folder.join("broken.pdf"), "not really a pdf").unwrap();
    let (code, out) = jsr(&["index", s(&folder), s(&ix)]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("\"places\":4") && out.contains("\"readers_run\":3"),
        "{out}"
    );
    assert_eq!(found(&ix, "apples"), ["alpha.txt"]);
    assert_eq!(found(&ix, "pears").len(), 2);
    assert_eq!(found(&ix, "broken"), ["broken.pdf"]);

    // Nothing changed: nothing read again.
    let (_, out) = jsr(&["index", s(&folder), s(&ix)]);
    assert!(out.contains("\"readers_run\":0"), "{out}");

    fs::write(
        folder.join("alpha.txt"),
        "only cherries now, a longer text than before",
    )
    .unwrap();
    fs::remove_file(folder.join("sub/beta.md")).unwrap();
    fs::write(folder.join("gamma.txt"), "pears again").unwrap();
    let (code, out) = jsr(&["index", s(&folder), s(&ix)]);
    assert_eq!(code, 0);
    assert!(
        out.contains("\"places\":4") && out.contains("\"readers_run\":2"),
        "{out}"
    );
    assert!(found(&ix, "apples").is_empty());
    assert_eq!(found(&ix, "cherries"), ["alpha.txt"]);
    assert_eq!(found(&ix, "pears"), ["gamma.txt"]);

    // The re-run index holds what a fresh index of the same folder holds.
    let fresh = t.0.join("fresh");
    jsr(&["index", s(&folder), s(&fresh)]);
    let sorted = |ix: &Path| {
        let mut v: Vec<String> = jsr(&["dump", s(ix)])
            .1
            .lines()
            .map(str::to_string)
            .collect();
        v.sort();
        v
    };
    assert_eq!(sorted(&ix), sorted(&fresh));
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[test]
fn damage_and_misuse_have_their_exit_codes() {
    let t = Tmp::new("codes");
    let folder = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("a.txt"), "words to find").unwrap();
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    let seg = fs::read_dir(&ix)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.file_name().unwrap().to_str().unwrap().starts_with("run-"))
        .unwrap();
    let mut b = fs::read(&seg).unwrap();
    let mid = b.len() / 2;
    b[mid] ^= 0x20;
    fs::write(&seg, b).unwrap();
    assert_eq!(jsr(&["check", s(&ix)]).0, 2);
    assert_eq!(jsr(&["search", s(&ix), "words"]).0, 2);
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 2);
    assert_eq!(jsr(&["nonsense"]).0, 64);
    assert_ne!(jsr(&["index", "/nonexistent/folder", s(&ix)]).0, 0);
}

#[test]
fn first_form_word_pieces_are_refused_unchanged_by_every_opener() {
    let t = Tmp::new("first-form");
    let folder = t.0.join("docs");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("one.txt"), "alpha beta alpha").unwrap();
    fs::write(folder.join("two.txt"), "beta gamma").unwrap();
    let files = |dir: &Path| {
        fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name(), fs::read(entry.path()).unwrap())
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    // Made once from those two text files with an earlier version (662bf26):
    // `jsr index <folder> <index> --helpers 1`. The folder's name in it was made neutral later.
    let fixture = files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/first-form-index"));
    for command in ["search", "dump", "check", "index", "drop", "forget", "list"] {
        let ix = t.0.join(command);
        fs::create_dir(&ix).unwrap();
        for (name, bytes) in &fixture {
            fs::write(ix.join(name), bytes).unwrap();
        }
        // Isolate the word form from the absent row marker of this older fixture: the
        // current row form (6).
        let disk = std::sync::Arc::new(jsr_store::disk::RealDisk::new(&ix));
        let mut writer = jsr_store::Writer::open(disk, jsr_store::Options::default()).unwrap();
        writer.put(b"engine-form", &6u32.to_le_bytes()).unwrap();
        writer.commit().unwrap();
        drop(writer);
        let before = files(&ix);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_jsr"));
        cmd.arg(command);
        if matches!(command, "index" | "drop") {
            cmd.arg(&folder);
        }
        cmd.arg(&ix);
        if command == "search" {
            cmd.arg("alpha");
        }
        let out = cmd.output().unwrap();
        assert_eq!(files(&ix), before, "{command} changed the index");
        assert_eq!(out.status.code(), Some(1), "{command}: {out:?}");
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(
            error.contains("form word piece is of another form"),
            "{command}: {error}"
        );
    }
}

#[test]
#[cfg(unix)] // folder modes are a Unix call
fn a_rerun_keeps_files_of_a_folder_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    let t = Tmp::new("unreadable");
    let folder = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir_all(folder.join("sub")).unwrap();
    fs::write(folder.join("sub/kept.txt"), "kept words").unwrap();
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    fs::set_permissions(folder.join("sub"), fs::Permissions::from_mode(0o000)).unwrap();
    let blocked = fs::read_dir(folder.join("sub")).is_err();
    let (code, out) = jsr(&["index", s(&folder), s(&ix)]);
    fs::set_permissions(folder.join("sub"), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, 0, "{out}");
    if blocked {
        assert!(out.contains("\"walk\":\"incomplete\""), "{out}");
    }
    assert_eq!(found(&ix, "kept"), ["sub/kept.txt"]);
}

#[cfg(unix)]
#[test]
fn native_bytes_in_root_and_index_arguments_are_preserved() {
    use std::os::unix::ffi::OsStringExt;
    let t = Tmp::new("native-args");
    let folder =
        t.0.join(std::ffi::OsString::from_vec(b"docs-\xff".to_vec()));
    let ix =
        t.0.join(std::ffi::OsString::from_vec(b"index-\xfe".to_vec()));
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.txt"), "alpha").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .arg("index")
        .arg(&folder)
        .arg(&ix)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .arg("list")
        .arg(&ix)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("folder_hex"));
    let output = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["search"])
        .arg(&ix)
        .args(["alpha", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("folder_hex"));
}

#[test]
#[cfg(unix)] // links to folders are made by a Unix call
fn drop_finds_the_folder_as_typed_and_where_it_leads() {
    let t = Tmp::new("drop-typed");
    let root = t.0.canonicalize().unwrap();
    for case in [
        "now-a-link",
        "dots",
        "gone-with-dots",
        "through-a-link",
        "relative-dots",
    ] {
        let folder = root.join(case);
        let ix = root.join(format!("ix-{case}"));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.txt"), "kept content").unwrap();
        // "through-a-link": the folder is typed through a link when it is recorded and when
        // it is dropped; what is recorded is where the link leads.
        let link = root.join(format!("link-to-{case}"));
        if case == "through-a-link" {
            std::os::unix::fs::symlink(&folder, &link).unwrap();
            assert_eq!(jsr(&["index", s(&link), s(&ix)]).0, 0);
        } else {
            assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
        }
        let before = jsr(&["list", s(&ix)]);
        assert!(before.1.contains(case), "{}", before.1);
        // A path that leads nowhere recorded, typed either way, changes nothing.
        let other = root.join(format!("other-{case}"));
        fs::create_dir(&other).unwrap();
        for unrecorded in [
            s(&other).to_owned(),
            format!("{}/../other-{case}/.", s(&folder)),
        ] {
            assert_ne!(jsr(&["drop", &unrecorded, s(&ix)]).0, 0);
            assert_eq!(jsr(&["list", s(&ix)]), before);
        }
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_jsr"));
        cmd.arg("drop");
        match case {
            "now-a-link" => {
                // The recorded folder was moved away and a link to another folder put there.
                fs::rename(&folder, root.join("moved-away")).unwrap();
                std::os::unix::fs::symlink(&other, &folder).unwrap();
                cmd.arg(&folder);
            }
            "dots" => {
                cmd.arg(format!("{}/./sub/..//", s(&folder)));
            }
            "gone-with-dots" => {
                fs::remove_dir_all(&folder).unwrap();
                cmd.arg(format!("{}/../{case}/", s(&folder)));
            }
            "through-a-link" => {
                cmd.arg(&link);
            }
            _ => {
                fs::remove_dir_all(&folder).unwrap();
                cmd.current_dir(&other).arg(format!("../{case}"));
            }
        }
        let out = cmd.arg(&ix).output().unwrap();
        assert!(
            out.status.success(),
            "{case}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(jsr(&["list", s(&ix)]).1, "", "{case}");
        assert_eq!(jsr(&["check", s(&ix)]).0, 0);
    }
}

#[test]
fn a_recorded_folder_that_is_gone_does_not_stop_the_run() {
    let t = Tmp::new("gone-folder");
    let root = t.0.canonicalize().unwrap();
    let (stays, goes, ix) = (root.join("stays"), root.join("goes"), root.join("ix"));
    for folder in [&stays, &goes] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(stays.join("a.txt"), "staying words").unwrap();
    fs::write(goes.join("b.txt"), "leaving words").unwrap();
    assert_eq!(jsr(&["index", s(&stays), s(&goes), s(&ix)]).0, 0);
    fs::remove_dir_all(&goes).unwrap();
    fs::write(stays.join("c.txt"), "later words").unwrap();
    let (code, out) = jsr(&["index", s(&stays), s(&goes), s(&ix)]);
    assert_eq!(code, 0, "{out}");
    // The report says it of the folder; the other folder was walked and read.
    let report = out.lines().last().unwrap();
    assert!(report.contains("\"seen\":false"), "{report}");
    assert_eq!(found(&ix, "later"), ["c.txt"]);
    // Its files stay and are found, and every answer says that a folder was not seen.
    assert_eq!(found(&ix, "leaving"), ["b.txt"]);
    let listing = jsr(&["list", s(&ix)]).1;
    assert!(
        listing
            .lines()
            .any(|l| l.contains("b.txt") && l.contains("\"seen\":false")),
        "{listing}"
    );
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["search", s(&ix), "leaving"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("\"folders_not_seen\":1"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    // A folder that was never recorded and does not exist is still refused.
    assert_ne!(
        jsr(&["index", s(&stays), s(&root.join("never")), s(&ix)]).0,
        0
    );
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

/// A one-page PDF with a title and an author in its information dictionary.
fn pdf_with_author() -> Vec<u8> {
    let content = "BT /F1 12 Tf 72 700 Td (Body words here) Tj ET";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len() + 1),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        "<< /Title (A Title) /Author (Ada Lovelace) >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
    for off in offsets {
        out.extend(format!("{off:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .bytes(),
    );
    out
}

#[test]
fn the_author_a_reader_finds_is_kept() {
    use std::io::Write;
    let t = Tmp::new("author");
    let folder = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("paper.pdf");
    fs::write(&file, pdf_with_author()).unwrap();
    // Read directly and through the helper: the same answer, author included.
    let read = |args: &[&str]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_jsr"))
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{}", s(&file)).unwrap();
        let out = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
        // All but the time taken.
        out.split(",\"ms\":").next().unwrap().to_owned()
    };
    let direct = read(&["read"]);
    assert!(direct.contains("\"author\":\"Ada Lovelace\""), "{direct}");
    assert!(direct.contains("\"title\":\"A Title\""), "{direct}");
    assert_eq!(read(&["read", "--through-helper"]), direct);
    // Indexed, the record holds it as a field: 12 bytes with the checksum of the name.
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    let dump = jsr(&["dump", s(&ix)]).1;
    assert!(
        dump.contains("{\"name\":\"field-author\",\"bytes\":12,\"sha256\":\"76740216171591903cdbd18fbc770df447c5b1671005ca0020922a465bba0172\"}"),
        "{dump}"
    );
    assert_eq!(found(&ix, "body"), ["paper.pdf"]);
}

#[test]
#[cfg(unix)] // a folder given as the input is a read error on Unix
fn a_helper_that_cannot_read_its_input_says_so_and_keeps_nothing() {
    let t = Tmp::new("unread");
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["helper", "text"])
        .stdin(fs::File::open(&t.0).unwrap())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(74), "{o:?}");
    let reason = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(reason.contains("directory"), "{reason}");
    assert!(!reason.contains("outcome"), "{reason}");
}

#[test]
fn a_changed_byte_in_a_word_piece_is_damage_to_a_search() {
    let t = Tmp::new("piece-damage");
    let folder = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.txt"), "alpha beta gamma").unwrap();
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    assert_eq!(found(&ix, "alpha"), ["a.txt"]);
    let piece = fs::read_dir(&ix)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("piece-")
        })
        .unwrap();
    let mut bytes = fs::read(&piece).unwrap();
    for byte in bytes.iter_mut().skip(64).step_by(5) {
        *byte ^= 0x20;
    }
    fs::write(&piece, bytes).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["search", s(&ix), "alpha"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// A link from `link` to the folder `target`: a symbolic link on Unix, a junction on Windows
/// (the test user there cannot make symbolic links).
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let o = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(o.status.success(), "{o:?}");
    }
}

/// `jsr drop <given> <ix>` run in `cwd`: its exit code and the error it wrote.
fn drop_in(cwd: &Path, given: &str, ix: &Path) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .current_dir(cwd)
        .args(["drop", given, s(ix)])
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// A path as `list` writes it: a JSON string.
fn listed(p: &Path) -> String {
    format!("\"folder\":\"{}\"", s(p).replace('\\', "\\\\"))
}

#[test]
fn drop_a_gone_folder_whose_parent_is_gone_by_any_spelling() {
    let t = Tmp::new("drop-parent-gone");
    let sep = std::path::MAIN_SEPARATOR_STR;
    for (i, form) in ["dot", "dotdot", "doubled", "forward"].iter().enumerate() {
        let parent = t.0.join(format!("parent-{i}"));
        let folder = parent.join("folder");
        let ix = t.0.join(format!("ix-{form}"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), "kept content").unwrap();
        assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
        fs::remove_dir_all(&parent).unwrap();
        let p = s(&parent);
        let given = match *form {
            "dot" => format!("{p}{sep}.{sep}folder{sep}."),
            "dotdot" => format!("{p}{sep}..{sep}parent-{i}{sep}never{sep}..{sep}folder"),
            "doubled" => format!("{p}{sep}{sep}folder{sep}{sep}"),
            _ => format!("{p}/folder/").replace('\\', "/"),
        };
        let (code, err) = drop_in(&t.0, &given, &ix);
        assert_eq!(code, 0, "{form} {given}: {err}");
        assert_eq!(jsr(&["list", s(&ix)]).1, "", "{form}");
        assert_eq!(jsr(&["check", s(&ix)]).0, 0, "{form}");
    }
}

#[test]
fn index_given_a_gone_folder_as_typed_keeps_it_and_updates_the_live_one() {
    let t = Tmp::new("index-typed-gone");
    // Neither path is resolved first: both are given as a person types them.
    let (stays, goes, ix) = (t.0.join("stays"), t.0.join("goes"), t.0.join("ix"));
    for folder in [&stays, &goes] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(stays.join("a.txt"), "staying words").unwrap();
    fs::write(goes.join("b.txt"), "leaving words").unwrap();
    assert_eq!(jsr(&["index", s(&stays), s(&goes), s(&ix)]).0, 0);
    fs::remove_dir_all(&goes).unwrap();
    fs::write(stays.join("c.txt"), "later words").unwrap();
    let gone = format!("{}{}", s(&goes), std::path::MAIN_SEPARATOR);
    let (code, out) = jsr(&["index", s(&stays), &gone, s(&ix)]);
    assert_eq!(code, 0, "{out}");
    let report = out.lines().last().unwrap();
    assert!(report.contains("\"seen\":false"), "{report}");
    assert_eq!(found(&ix, "later"), ["c.txt"]);
    assert_eq!(found(&ix, "leaving"), ["b.txt"]);
    let listing = jsr(&["list", s(&ix)]).1;
    assert!(
        listing
            .lines()
            .any(|l| l.contains("b.txt") && l.contains("\"seen\":false")),
        "{listing}"
    );
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[test]
fn a_gone_folder_with_a_non_ascii_name_is_dropped() {
    let t = Tmp::new("drop-non-ascii");
    let folder = t.0.join("Grüße-日本-ñ");
    let ix = t.0.join("ix");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.txt"), "kept content").unwrap();
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    fs::remove_dir_all(&folder).unwrap();
    let (code, err) = drop_in(&t.0, s(&folder), &ix);
    assert_eq!(code, 0, "{err}");
    assert_eq!(jsr(&["list", s(&ix)]).1, "");
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[cfg(windows)]
#[test]
fn a_gone_folder_typed_with_a_lowercase_drive_letter_is_dropped() {
    let t = Tmp::new("drop-drive-case");
    let folder = t.0.join("folder");
    let ix = t.0.join("ix");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.txt"), "kept content").unwrap();
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    fs::remove_dir_all(&folder).unwrap();
    let typed = s(&folder);
    assert!(typed.as_bytes()[1] == b':', "{typed}");
    let lower = format!("{}{}", typed[..1].to_ascii_lowercase(), &typed[1..]);
    let other = jsr(&["list", s(&ix)]);
    assert_ne!(drop_in(&t.0, &lower.replace("folder", "never"), &ix).0, 0);
    assert_eq!(jsr(&["list", s(&ix)]), other);
    let (code, err) = drop_in(&t.0, &lower, &ix);
    assert_eq!(code, 0, "{lower}: {err}");
    assert_eq!(jsr(&["list", s(&ix)]).1, "");
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[test]
fn a_recorded_folder_replaced_by_a_link_to_another_drops_itself_only() {
    let t = Tmp::new("drop-link-to-recorded");
    let (a, b, ix) = (t.0.join("a"), t.0.join("b"), t.0.join("ix"));
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("a.txt"), "alpha words").unwrap();
    fs::write(b.join("b.txt"), "beta words").unwrap();
    assert_eq!(jsr(&["index", s(&a), s(&b), s(&ix)]).0, 0);
    fs::remove_dir_all(&a).unwrap();
    link_folder(&b, &a);
    let (code, err) = drop_in(&t.0, s(&a), &ix);
    assert_eq!(code, 0, "{err}");
    assert_eq!(found(&ix, "alpha"), Vec::<String>::new());
    assert_eq!(found(&ix, "beta"), ["b.txt"]);
    let listing = jsr(&["list", s(&ix)]).1;
    assert!(
        listing.contains(&listed(&b.canonicalize().unwrap())),
        "{listing}"
    );
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
    // A link to a live recorded folder drops that folder.
    let link = t.0.join("link-to-b");
    link_folder(&b, &link);
    let (code, err) = drop_in(&t.0, s(&link), &ix);
    assert_eq!(code, 0, "{err}");
    assert_eq!(jsr(&["list", s(&ix)]).1, "");
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[test]
fn an_unrecorded_path_near_a_recorded_folder_is_refused_unchanged() {
    let t = Tmp::new("drop-unrecorded");
    let parent = t.0.join("parent");
    let (folder, sibling, ix) = (
        parent.join("folder"),
        parent.join("sibling"),
        t.0.join("ix"),
    );
    fs::create_dir_all(folder.join("child")).unwrap();
    fs::create_dir(&sibling).unwrap();
    fs::write(folder.join("a.txt"), "kept content").unwrap();
    assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    let mut unrecorded = vec![
        s(&sibling).to_owned(),
        s(&parent.join("never")).to_owned(),
        s(&parent).to_owned(),
        s(&folder.join("child")).to_owned(),
        s(&folder.join("never")).to_owned(),
    ];
    if cfg!(windows) {
        // The same path on another drive letter.
        let p = s(&folder);
        let other = if p.starts_with(['C', 'c']) { "D" } else { "C" };
        unrecorded.push(format!("{other}{}", &p[1..]));
    }
    for gone in [false, true] {
        if gone {
            fs::remove_dir_all(&folder).unwrap();
        }
        let before = (jsr(&["list", s(&ix)]), jsr(&["check", s(&ix)]));
        assert_eq!(before.1.0, 0);
        for given in &unrecorded {
            assert_ne!(drop_in(&t.0, given, &ix).0, 0, "{given}");
            // Indexing refuses it too, except the sibling: a folder that may be added.
            if *given != s(&sibling) {
                assert_ne!(jsr(&["index", given, s(&ix)]).0, 0, "{given}");
            }
            let after = (jsr(&["list", s(&ix)]), jsr(&["check", s(&ix)]));
            assert_eq!(after, before, "{given}");
        }
    }
}

#[test]
fn drop_of_a_gone_folder_keeps_content_another_folder_shares() {
    let t = Tmp::new("drop-shared");
    let (a, b, ix) = (t.0.join("a"), t.0.join("b"), t.0.join("ix"));
    for folder in [&a, &b] {
        fs::create_dir(folder).unwrap();
        fs::write(folder.join("same.txt"), "shared words").unwrap();
    }
    assert_eq!(jsr(&["index", s(&a), s(&b), s(&ix)]).0, 0);
    assert_eq!(found(&ix, "shared").len(), 2);
    fs::remove_dir_all(&a).unwrap();
    let (code, err) = drop_in(&t.0, s(&a), &ix);
    assert_eq!(code, 0, "{err}");
    assert_eq!(found(&ix, "shared"), ["same.txt"]);
    let listing = jsr(&["list", s(&ix)]).1;
    assert!(
        listing.contains(&listed(&b.canonicalize().unwrap())),
        "{listing}"
    );
    assert!(!listing.contains(&listed(&a)), "{listing}");
    assert_eq!(jsr(&["check", s(&ix)]).0, 0);
}

#[test]
fn an_index_records_a_folder_as_canonicalisation_gives_it() {
    let t = Tmp::new("recorded-form");
    let folder = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.txt"), "words").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .current_dir(&t.0)
        .args(["index", "docs", "ix"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
    let listing = jsr(&["list", s(&ix)]).1;
    let first = listing.lines().next().unwrap();
    let canonical = folder.canonicalize().unwrap();
    assert!(first.contains(&listed(&canonical)), "{first}");
    if cfg!(windows) {
        assert!(s(&canonical).starts_with(r"\\?\"), "{}", s(&canonical));
    }
}

#[test]
fn drawing_memory_refusal_waits_for_a_larger_helper_bound() {
    use jsr_engine::Bounds;
    use jsr_scans::drawing::{Drawing, Page};
    let t = Tmp::new("drawing-memory");
    let path = t.0.join("page.png");
    let bytes = include_bytes!("data/scan-memory.png");
    fs::write(&path, bytes).unwrap();
    let fp = jsr_record::checksum(bytes);
    let command = helper_command();
    for memory in [524_288, 8_388_608] {
        let mut drawing = Drawing::open(
            fs::File::open(&path).unwrap(),
            fp,
            "picture",
            &command,
            Bounds {
                memory_bytes: memory,
                ..Bounds::default()
            }
            .scans(),
            50_000_000,
        )
        .unwrap()
        .unwrap();
        drawing.start(|_| {}).unwrap().unwrap();
        let result = drawing.page(1).unwrap();
        if memory == 524_288 {
            assert_eq!(result, Page::Died);
        } else {
            assert!(matches!(result, Page::Pixels(_)));
        }
    }
}

#[test]
fn index_text_pipe_matches_inherited_file_readings() {
    use jsr_engine::helper::{Answer, HelperResult, run};
    use jsr_engine::{Bounds, Engine, FolderSource, Options};

    let t = Tmp::new("text-pipe");
    let folder = t.0.join("docs");
    fs::create_dir(&folder).unwrap();
    let edge = "x".repeat(65_535);
    let edge_cut = format!("{edge}€");
    let edge_text = format!("{edge_cut} tail");
    let at_edge = format!("{edge}a");
    let past_edge = format!("{edge}b!");
    let past_edge_cut = format!("{edge}b");
    let bounds = Bounds {
        chars: 65_536,
        ..Bounds::default()
    };
    let mut cases = vec![
        ("empty.md", vec![], "no-text", ""),
        ("spaces.txt", b" \t\r\n ".to_vec(), "no-text", ""),
        (
            "nul.txt",
            b"before\0after".to_vec(),
            "failed binary content",
            "",
        ),
        (
            "bom.TXT",
            b"\xef\xbb\xbfbom text".to_vec(),
            "full",
            "bom text",
        ),
        ("le.txt", b"\xff\xfeh\0i\0!".to_vec(), "full", "hi"),
        ("be.txt", b"\xfe\xff\0o\0k".to_vec(), "full", "ok"),
        ("cp1252.md", b"caf\xe9 \x80".to_vec(), "full", "café €"),
        ("broken.txt", b"word \xc3".to_vec(), "full", "word Ã"),
        ("edge-minus.txt", edge.as_bytes().to_vec(), "full", &edge),
        ("edge-at.txt", at_edge.as_bytes().to_vec(), "full", &at_edge),
        (
            "edge-plus.txt",
            past_edge.as_bytes().to_vec(),
            "cut chars",
            &past_edge_cut,
        ),
        (
            "edge-utf8.txt",
            edge_text.as_bytes().to_vec(),
            "cut chars",
            &edge_cut,
        ),
        (
            "Große Datei 漢字.md",
            b"native name".to_vec(),
            "full",
            "native name",
        ),
    ];
    if cfg!(unix) {
        cases.push((
            "two\nlines.txt",
            b"newline name".to_vec(),
            "full",
            "newline name",
        ));
    }
    let cmd = helper_command();
    for (name, bytes, outcome, expected) in &cases {
        fs::write(folder.join(name), bytes).unwrap();
        let file = fs::File::options()
            .write(true)
            .open(folder.join(name))
            .unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1))
            .unwrap();
        let mut file = fs::File::open(folder.join(name)).unwrap();
        let HelperResult::Answer(answer) = run(&mut file, "text", &cmd, &bounds).unwrap() else {
            panic!("no inherited-file answer for {name}");
        };
        let want = if outcome.starts_with("failed ") {
            Answer::failed(outcome)
        } else {
            let notes = if *outcome == "cut chars" {
                b"reading incomplete: chars=65536 bound reached".to_vec()
            } else {
                vec![]
            };
            let mut parts = vec![
                ("notes".into(), notes),
                ("outcome".into(), outcome.as_bytes().to_vec()),
            ];
            if matches!(*outcome, "full" | "cut chars") {
                parts.push(("text".into(), expected.as_bytes().to_vec()));
            }
            Answer { parts }
        };
        assert_eq!(answer, want, "{name}");
    }
    let inherited = t.0.join("inherited");
    let options = Options {
        helper: cmd,
        helpers: 1,
        bounds,
        reader_makers: jsr_extract::routing::KINDS
            .into_iter()
            .map(|k| (k.name().into(), k.maker()))
            .collect(),
        ..Options::default()
    };
    let roots = jsr_engine::canonical_folders(std::slice::from_ref(&folder), &inherited).unwrap();
    Engine::open(&inherited, options)
        .unwrap()
        .run(&roots, &FolderSource, &mut Vec::new())
        .unwrap();

    let pipe = t.0.join("pipe");
    let log = t.0.join("helpers");
    let indexed = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args([
            "index",
            s(&folder),
            s(&pipe),
            "--helpers",
            "1",
            "--bound",
            "chars=65536",
        ])
        .env("JSR_HELPER_LOG", &log)
        .output()
        .unwrap();
    assert!(indexed.status.success(), "{indexed:?}");
    for view in ["dump", "list"] {
        let (code, expected) = jsr(&[view, s(&inherited)]);
        assert_eq!(code, 0);
        assert_eq!(jsr(&[view, s(&pipe)]), (0, expected));
    }
    #[cfg(feature = "planted")]
    {
        let log = fs::read_to_string(log).expect("index must start a stream helper");
        assert_eq!(
            log.lines()
                .filter(|l| l.starts_with("start stream "))
                .count(),
            1,
            "{log}"
        );
        assert_eq!(
            log.lines().filter(|l| l.starts_with("request ")).count(),
            cases.len(),
            "{log}"
        );
        assert!(!log.lines().any(|l| l.starts_with("start text ")), "{log}");
    }
}

#[cfg(feature = "planted")]
fn index_with_helper_log(
    folder: &Path,
    index: &Path,
    log: &Path,
    options: &[&str],
    faults: &[(&str, &str)],
) -> String {
    if log.exists() {
        fs::remove_file(log).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["index", s(folder), s(index), "--helpers", "1"])
        .args(options)
        .env("JSR_HELPER_LOG", log)
        .envs(faults.iter().copied())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::read_to_string(log).unwrap()
}

#[test]
#[cfg(feature = "planted")]
fn text_stream_memory_cap_is_applied_again() {
    let t = Tmp::new("text-memory");
    let folder = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir(&folder).unwrap();
    dated_text(&folder, "a.txt", "first reading");
    dated_text(&folder, "b.txt", &"line of words ".repeat(100_000));
    let log = index_with_helper_log(
        &folder,
        &ix,
        &t.0.join("helpers"),
        &["--bound", "memory-bytes=131072"],
        &[],
    );
    assert_eq!(
        log.lines()
            .filter(|l| l.starts_with("start stream "))
            .count(),
        1,
        "{log}"
    );
    assert_eq!(
        log.lines().filter(|l| l.starts_with("start text ")).count(),
        1,
        "{log}"
    );
    let (_, list) = jsr(&["list", s(&ix)]);
    assert!(
        !list
            .lines()
            .find(|l| l.contains("b.txt"))
            .unwrap()
            .contains("\"outcome\":\"full\""),
        "{list}"
    );
}

#[test]
#[cfg(feature = "planted")]
fn text_stream_retires_after_one_hundred_requests() {
    let t = Tmp::new("text-restart");
    let folder = t.0.join("docs");
    fs::create_dir(&folder).unwrap();
    let log_path = t.0.join("helpers");
    for n in 1..=100 {
        dated_text(&folder, &format!("{n:03}.txt"), &format!("file count {n}"));
    }
    for (n, sizes) in [(100, vec![100]), (101, vec![100, 1])] {
        if n == 101 {
            dated_text(&folder, "101.txt", "file count 101");
        }
        let ix = t.0.join(format!("ix-{n}"));
        let log = index_with_helper_log(&folder, &ix, &log_path, &[], &[]);
        let pids: Vec<_> = log
            .lines()
            .filter_map(|l| l.strip_prefix("start stream "))
            .collect();
        assert_eq!(pids.len(), sizes.len(), "{log}");
        assert!(!log.lines().any(|l| l.starts_with("start text ")), "{log}");
        for (pid, size) in pids.iter().zip(sizes) {
            let prefix = format!("request {pid} ");
            let requests: Vec<_> = log
                .lines()
                .filter_map(|l| {
                    l.strip_prefix(&prefix)?
                        .split_whitespace()
                        .next()?
                        .parse::<u32>()
                        .ok()
                })
                .collect();
            assert_eq!(requests, (1..=size).collect::<Vec<_>>());
        }
        assert!(log.contains(&format!("end {} limit\n", pids[0])), "{log}");
        let (_, list) = jsr(&["list", s(&ix)]);
        assert!(
            list.lines()
                .find(|l| l.contains("100.txt"))
                .unwrap()
                .contains("\"outcome\":\"full\""),
            "{list}"
        );
    }
}

#[test]
#[cfg(feature = "planted")]
fn text_stream_is_reaped_at_normal_end() {
    let t = Tmp::new("text-reaped");
    let folder = t.0.join("docs");
    fs::create_dir(&folder).unwrap();
    dated_text(&folder, "a.txt", "last reading");
    let log = index_with_helper_log(&folder, &t.0.join("ix"), &t.0.join("helpers"), &[], &[]);
    let id = log
        .lines()
        .find_map(|l| l.strip_prefix("start stream "))
        .unwrap();
    // The parent writes "idle" after wait(), before exiting. EOF after parent exit is different.
    assert!(log.contains(&format!("end {id} idle\n")), "{log}");
}

#[test]
#[cfg(feature = "planted")]
fn only_the_fresh_retry_counts_toward_failure() {
    for (fault, outcomes) in [
        ("unread", &["unopened reading: planted unread"][..]),
        ("crash", &["waiting", "died"][..]),
        ("hang", &["waiting", "waiting", "failed time bound"][..]),
    ] {
        let t = Tmp::new(&format!("text-fresh-{fault}"));
        let folder = t.0.join("docs");
        let ix = t.0.join("ix");
        fs::create_dir(&folder).unwrap();
        dated_text(&folder, "b.txt", "fault target");
        for (n, outcome) in outcomes.iter().enumerate() {
            dated_text(&folder, &format!("a{n}.txt"), &format!("new reading {n}"));
            let log = index_with_helper_log(
                &folder,
                &ix,
                &t.0.join("helpers"),
                &["--bound", "ms=1000"],
                &[("JSR_STREAM_FAULT", "crash:2"), ("JSR_FRESH_FAULT", fault)],
            );
            assert_eq!(
                log.lines()
                    .filter(|l| l.starts_with("fault ") && l.ends_with(" 2 crash"))
                    .count(),
                1,
                "{log}"
            );
            assert_eq!(
                log.lines().filter(|l| l.starts_with("start text ")).count(),
                1,
                "{log}"
            );
            let (_, list) = jsr(&["list", s(&ix)]);
            assert!(
                list.lines()
                    .find(|l| l.contains("b.txt"))
                    .unwrap()
                    .contains(&format!("\"outcome\":\"{outcome}\"")),
                "{fault}: {list}"
            );
        }
    }
}

#[test]
fn text_stream_exchanges_two_files_over_pipes() -> Result<(), Box<dyn std::error::Error>> {
    use jsr_engine::{Bounds, helper::Answer};
    use jsr_scans::drawing::read_u64;
    use std::{
        io::{Read, Write},
        process::Stdio,
    };

    let mut child = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["helper", "stream", "ms=5000"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("no input pipe")?;
    let mut output = child.stdout.take().ok_or("no output pipe")?;
    let exchanges = (|| -> Result<(), Box<dyn std::error::Error>> {
        for (n, text) in ["first file", "second file\nwith a newline"]
            .into_iter()
            .enumerate()
        {
            let token = n as u64 + 1;
            input.write_all(&(text.len() as u64).to_le_bytes())?;
            input.write_all(text.as_bytes())?;
            input.write_all(&token.to_le_bytes())?;
            let mut status = [0];
            if read_u64(&mut output)? != token {
                return Err("wrong reply token".into());
            }
            output.read_exact(&mut status)?;
            let length = read_u64(&mut output)?;
            if status != [0] || length > 256 {
                return Err("invalid reply header".into());
            }
            let mut wire = vec![0; length as usize];
            output.read_exact(&mut wire)?;
            let answer = Answer::parse("text", &wire, &Bounds::default())?;
            if answer.outcome()? != "full" || answer.text()? != text {
                return Err("reply belongs to different input".into());
            }
            let confirm = !token;
            input.write_all(&confirm.to_le_bytes())?;
            if read_u64(&mut output)? != confirm {
                return Err("invalid reply acknowledgement".into());
            }
        }
        Ok(())
    })();
    drop(input);
    drop(output);
    let status = child.wait()?;
    exchanges?;
    assert!(status.success(), "{status:?}");
    Ok(())
}

#[test]
fn search_cites_stored_matches_in_single_batch_and_fallback_answers() {
    use serde_json::{Value, json};
    use std::io::Write;
    use std::process::Stdio;

    let t = Tmp::new("search-lines");
    let (folder, ix) = (t.0.join("docs"), t.0.join("ix"));
    fs::create_dir(&folder).unwrap();
    let text = "old header\nalpha between beta\nunrelated\nfolded ＡＬＰＨＡ\nbeta continues\nclosing context\n";
    dated_text(&folder, "needle.txt", text);
    assert_eq!(
        jsr(&["index", s(&folder), s(&ix), "--now", "10000000000"]).0,
        0
    );
    fs::remove_dir_all(&folder).unwrap();

    let phrase = "\"alpha beta\"";
    let (code, output) = jsr(&["search", s(&ix), phrase, "--json"]);
    assert_eq!(code, 0, "{output}");
    let hit: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(
        hit["lines"],
        json!([
            {"line": 3, "text": "unrelated"},
            {"line": 4, "text": "folded ＡＬＰＨＡ"},
            {"line": 5, "text": "beta continues"},
            {"line": 6, "text": "closing context"}
        ])
    );
    let (_, plain) = jsr(&["search", s(&ix), phrase]);
    assert_eq!(plain.lines().count(), 1, "{plain}");
    assert_eq!(plain.split('\t').nth(1), Some("needle.txt"));
    assert!(plain.contains("line 4 folded ＡＬＰＨＡ"), "{plain}");

    let (_, name) = jsr(&["search", s(&ix), "needle", "--json"]);
    let name: Value = serde_json::from_str(&name).unwrap();
    assert_eq!(name["lines"], json!([]));

    let mut batch = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["search", s(&ix), "-", "--meaning"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(batch.stdin.take().unwrap(), "{phrase}").unwrap();
    let result = batch.wait_with_output().unwrap();
    assert!(result.status.success());
    let batch: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(batch["hits"][0], hit);
    assert_eq!(batch["mode"], "words");
}

#[test]
fn search_keeps_late_unicode_fragments_and_multiple_occurrences_within_the_wire_bound() {
    use serde_json::Value;

    let t = Tmp::new("search-long-lines");
    let (folder, ix) = (t.0.join("docs"), t.0.join("ix"));
    fs::create_dir(&folder).unwrap();
    let prefix = "東京".repeat(2000);
    let controls = "\t\"\\".repeat(2000);
    let text =
        format!("{prefix} ＳＩＧＮＡＬ {controls}\r\nnearby\r\n{prefix} signal {controls}\n");
    dated_text(&folder, "long.txt", &text);
    assert_eq!(
        jsr(&["index", s(&folder), s(&ix), "--now", "10000000000"]).0,
        0
    );

    let (_, stored) = jsr(&["text", s(&ix), s(&folder), "long.txt"]);
    let (code, output) = jsr(&["search", s(&ix), "signal", "--json"]);
    assert_eq!(code, 0, "{output}");
    assert!(output.len() <= 4096, "{}", output.len());
    let hit: Value = serde_json::from_str(&output).unwrap();
    let lines = hit["lines"].as_array().unwrap();
    let originals: Vec<_> = stored.lines().collect();
    for expected in ["ＳＩＧＮＡＬ", "signal"] {
        assert!(
            lines
                .iter()
                .any(|line| line["text"].as_str().unwrap().contains(expected)),
            "{output}"
        );
    }
    for entry in lines {
        let original = originals[entry["line"].as_u64().unwrap() as usize - 1];
        let offset = entry["offset"].as_u64().unwrap_or(0) as usize;
        let cited = entry["text"].as_str().unwrap();
        assert_eq!(original.get(offset..offset + cited.len()), Some(cited));
    }
}

#[test]
fn search_cites_integer_range_members_and_disambiguates_repeated_phrases() {
    use serde_json::{Value, json};

    let t = Tmp::new("search-targets");
    let (folder, ix) = (t.0.join("docs"), t.0.join("ix"));
    fs::create_dir(&folder).unwrap();
    dated_text(
        &folder,
        "inspection.txt",
        "2001 is outside\nwill will not pass\n---\nblank marker\n2078x is not an integer token\n---\nfitting 2078 on this row\n---\nwe will will\npass\nfinal remark\n",
    );
    assert_eq!(
        jsr(&["index", s(&folder), s(&ix), "--now", "10000000000"]).0,
        0
    );

    let (code, output) = jsr(&[
        "search",
        s(&ix),
        "inspection between 2070 and 2080",
        "--json",
    ]);
    assert_eq!(code, 0, "{output}");
    let hit: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(
        hit["lines"],
        json!([
            {"line": 6, "text": "---"},
            {"line": 7, "text": "fitting 2078 on this row"},
            {"line": 8, "text": "---"}
        ])
    );

    let (code, output) = jsr(&["search", s(&ix), "\"will will pass\"", "--json"]);
    assert_eq!(code, 0, "{output}");
    let hit: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(
        hit["lines"],
        json!([
            {"line": 8, "text": "---"},
            {"line": 9, "text": "we will will"},
            {"line": 10, "text": "pass"},
            {"line": 11, "text": "final remark"}
        ])
    );
}

#[cfg(unix)]
#[test]
fn lines_preserve_raw_path_identity_and_a_single_plain_record() {
    use serde_json::Value;
    use std::os::unix::ffi::OsStrExt;

    let t = Tmp::new("search-raw-path");
    let (folder, ix) = (t.0.join("docs"), t.0.join("ix"));
    fs::create_dir(&folder).unwrap();
    let name = b"raw\xff\tline\n.txt";
    fs::write(
        folder.join(std::ffi::OsStr::from_bytes(name)),
        "needle\rinside LF line\n",
    )
    .unwrap();
    assert_eq!(
        jsr(&["index", s(&folder), s(&ix), "--now", "10000000000"]).0,
        0
    );
    let (code, output) = jsr(&["search", s(&ix), "needle", "--json"]);
    assert_eq!(code, 0, "{output}");
    let hit: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(hit["path_hex"], "726177ff096c696e650a2e747874");
    let (_, stored) = jsr(&["text", s(&ix)]);
    let stored: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(
        hit["lines"][0]["text"],
        stored["text"].as_str().unwrap().trim_end_matches('\n')
    );
    let (_, plain) = jsr(&["search", s(&ix), "needle"]);
    assert_eq!(plain.lines().count(), 1, "{plain:?}");
    assert_eq!(
        plain.trim_end_matches('\n').split('\t').count(),
        4,
        "{plain:?}"
    );
}

/// A hit's cited lines depend on its file and question, not on how many commits the index has
/// seen: an index updated to a two-digit commit cites what a fresh one cites.
#[test]
fn citations_do_not_depend_on_the_index_history() {
    let t = Tmp::new("citation-history");
    let folder = t.0.join("docs");
    fs::create_dir_all(&folder).unwrap();
    let notes: Vec<String> = (0..120)
        .map(|i| {
            format!(
                "line {i} has the word open somewhere in a long sentence about gardens {}",
                "filler words ".repeat(12)
            )
        })
        .collect();
    fs::write(folder.join("notes.txt"), notes.join("\n")).unwrap();
    let cited = |ix: &Path| -> (u64, String) {
        let (code, out) = jsr(&["search", s(ix), "open", "--json"]);
        assert_eq!(code, 0, "{out}");
        let hit = out
            .lines()
            .find(|l| l.contains("\"path\":\"notes.txt\""))
            .unwrap_or_else(|| panic!("{out}"));
        let commit = hit.split("\"commit\":").nth(1).unwrap();
        let commit = commit[..commit.find(|c: char| !c.is_ascii_digit()).unwrap()]
            .parse()
            .unwrap();
        (commit, hit[hit.find("\"lines\":").unwrap()..].to_string())
    };
    let ix = t.0.join("ix");
    for i in 0..12 {
        fs::write(folder.join("other.txt"), format!("nothing {i}")).unwrap();
        assert_eq!(jsr(&["index", s(&folder), s(&ix)]).0, 0);
    }
    let fresh = t.0.join("fresh");
    assert_eq!(jsr(&["index", s(&folder), s(&fresh)]).0, 0);
    let (updated, fresh) = (cited(&ix), cited(&fresh));
    assert!(updated.0 >= 10 && fresh.0 < 10, "{} {}", updated.0, fresh.0);
    assert_eq!(updated.1, fresh.1);
}

fn run_in(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_jsr"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

fn successful(cwd: &Path, args: &[&str]) -> std::process::Output {
    let output = run_in(cwd, args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn help_shows_the_workflow_and_preserves_option_values() {
    let t = Tmp::new("agent-help");
    let main = successful(&t.0, &["--help"]).stdout;
    let message = std::str::from_utf8(&main).unwrap();
    for phrase in [
        "jsr search",
        "jsr text",
        "folder and lines",
        "stdin",
        "unindexed",
    ] {
        assert!(message.contains(phrase), "{message}");
    }
    for args in [&["-h"][..], &["help"]] {
        let o = successful(&t.0, args);
        assert_eq!(o.stdout, main);
        assert!(o.stderr.is_empty());
    }
    for args in [&[][..], &["help", "unknown"]] {
        let o = run_in(&t.0, args);
        assert_eq!(o.status.code(), Some(64));
        assert!(o.stdout.is_empty());
        assert!(o.stderr.starts_with(&main));
    }
    for cmd in [
        "search", "text", "list", "index", "update", "check", "dump", "forget", "drop", "read",
        "tokens", "schedule",
    ] {
        let expected = successful(&t.0, &["help", cmd]).stdout;
        assert!(expected.starts_with(format!("jsr {cmd}").as_bytes()));
        for flag in ["--help", "-h"] {
            let o = successful(&t.0, &[cmd, flag]);
            assert_eq!(o.stdout, expected);
            assert!(o.stderr.is_empty());
        }
        if matches!(cmd, "index" | "update") {
            let msg = std::str::from_utf8(&expected).unwrap();
            assert!(msg.contains("tesseract on PATH") && msg.contains("--route heavy"));
            let bare = run_in(&t.0, &[cmd]);
            assert_eq!(bare.status.code(), Some(64));
            let err = String::from_utf8(bare.stderr).unwrap();
            assert!(err.contains("tesseract on PATH") && err.contains("--route heavy"));
        }
    }

    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(&docs, "help.txt", "literal help query\n");
    successful(&t.0, &["index", "docs", "./--help"]);
    let read = successful(&t.0, &["index", "docs", "made", "--maker", "--help"]);
    assert!(
        String::from_utf8(read.stdout)
            .unwrap()
            .contains("\nreport ")
    );
    assert!(t.0.join("made").join("justsearch-index").exists());
    let literal = successful(&t.0, &["search", "made", "--help"]).stdout;
    assert!(String::from_utf8_lossy(&literal).contains("literal help query"));
    for flag in ["--help", "-h"] {
        let value = successful(&t.0, &["search", "made", "--help", "--meaning-model", flag]);
        assert_eq!(value.stdout, literal);
        let help = successful(&t.0, &["search", "made", "--help", "-n", "1", flag]);
        assert_eq!(help.stdout, successful(&t.0, &["help", "search"]).stdout);
    }
}

fn assert_slice(output: std::process::Output, expected: &[u8], summary: &str) {
    assert_eq!(output.stdout.len(), expected.len());
    assert!(output.stdout == expected, "slice bytes differ");
    let stderr = String::from_utf8(output.stderr).unwrap();
    let mut lines = stderr.lines();
    let place: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert!(place["commit"].is_u64(), "{place}");
    assert_eq!(lines.next(), Some(summary));
    assert_eq!(lines.next(), None);
}

#[test]
fn text_keeps_legacy_unsliced_positional_precedence() {
    let t = Tmp::new("text-legacy");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(&docs, "-ledger.txt", "Ledger entries");
    dated_text(&docs, "note.txt", "First project");
    successful(&t.0, &["index", "docs", "ix"]);
    assert_eq!(
        successful(&t.0, &["text", "ix", "docs", "-ledger.txt"]).stdout,
        b"Ledger entries"
    );
    fs::rename(t.0.join("ix"), t.0.join("--visible")).unwrap();
    fs::rename(&docs, t.0.join("offline")).unwrap();
    let second = t.0.join("second");
    fs::create_dir(&second).unwrap();
    dated_text(&second, "note.txt", "Second project");
    dated_text(&second, "only-here.txt", "Only in the second index");
    successful(&t.0, &["index", "second", "docs"]);
    successful(&t.0, &["index", "second", "unrecorded"]);
    assert_eq!(
        successful(&t.0, &["text", "--visible", "docs", "note.txt"]).stdout,
        b"First project"
    );
    assert_eq!(
        successful(&t.0, &["text", "--", "docs", "note.txt"]).stdout,
        b"Second project"
    );
    for (folder, path, status) in [("docs", "only-here.txt", 1), ("unrecorded", "note.txt", 64)] {
        successful(&t.0, &["text", folder, path]);
        let expected = run_in(&t.0, &["text", "./--visible", folder, path]);
        assert_eq!(expected.status.code(), Some(status), "{expected:?}");
        assert!(expected.stdout.is_empty(), "{expected:?}");
        assert_eq!(run_in(&t.0, &["text", "--visible", folder, path]), expected);
    }
    fs::rename(t.0.join("--visible"), t.0.join("-ix")).unwrap();
    assert_eq!(
        successful(&t.0, &["text", "-ix"]).stdout,
        successful(&t.0, &["text", "--", "-ix"]).stdout
    );
    for name in ["--", "--lines"] {
        fs::rename(t.0.join("-ix"), t.0.join(name)).unwrap();
        assert_eq!(
            successful(&t.0, &["text", "--", name, "docs", "note.txt"]).stdout,
            b"First project"
        );
        fs::rename(t.0.join(name), t.0.join("-ix")).unwrap();
    }
}

#[test]
fn text_stream_opens_literal_syntax_names() {
    let t = Tmp::new("text-literal-stream");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(&docs, "note.txt", "First project");
    successful(&t.0, &["index", "docs", "ix"]);
    let expected = successful(&t.0, &["text", "ix"]);
    assert!(String::from_utf8_lossy(&expected.stdout).contains("First project"));
    for name in ["--lines", "--around", "--", "--visible"] {
        fs::rename(t.0.join("ix"), t.0.join(name)).unwrap();
        let actual = successful(&t.0, &["text", name]);
        assert_eq!(actual.stdout, expected.stdout, "{name}");
        assert_eq!(actual.stderr, expected.stderr, "{name}");
        fs::rename(t.0.join(name), t.0.join("ix")).unwrap();
    }
}

#[test]
fn text_by_path_keeps_the_same_result_with_an_explicit_separator() {
    let t = Tmp::new("text-by-path");
    for folder in ["docs", "other"] {
        let dir = t.0.join(folder);
        fs::create_dir(&dir).unwrap();
        dated_text(&dir, "note.txt", "First project");
        dated_text(&dir, "-note.txt", "A dash-prefixed path");
    }
    successful(&t.0, &["index", "docs", "single"]);
    successful(&t.0, &["index", "docs", "./-single"]);
    successful(&t.0, &["index", "docs", "other", "multi"]);
    for (index, path, code) in [
        ("single", "note.txt", 0),
        ("single", "absent.txt", 1),
        ("multi", "note.txt", 64),
        ("single", "../note.txt", 64),
        ("absent-index", "note.txt", 1),
    ] {
        let expected = run_in(&t.0, &["text", "--", index, path]);
        assert_eq!(expected.status.code(), Some(code), "{index} {path}");
        assert_eq!(
            run_in(&t.0, &["text", index, path]),
            expected,
            "{index} {path}"
        );
    }
    let dash = successful(&t.0, &["text", "--", "-single", "-note.txt"]);
    assert_eq!(dash.stdout, b"A dash-prefixed path");
    let refused = run_in(&t.0, &["text", "-single", "-note.txt"]);
    assert_eq!(refused.status.code(), Some(64));
    assert!(refused.stdout.is_empty());
}

#[test]
fn text_unrecorded_folder_shows_the_next_step() {
    let t = Tmp::new("text-unrecorded-folder");
    let mut folders: Vec<_> = (0..12).map(|i| format!("source-{i:02}")).collect();
    folders[7].push_str(" with space");
    folders[8].push_str("'s");
    for folder in &folders {
        fs::create_dir(t.0.join(folder)).unwrap();
    }
    let (index, folder, path) = ("caller-index-xyz", "caller-folder-xyz", "caller-path-xyz");
    let mut setup = vec!["index"];
    setup.extend(folders.iter().map(String::as_str));
    setup.push(index);
    successful(&t.0, &setup);

    for options in [&[][..], &["--around", "1"], &["--lines", "1:2"], &["--"]] {
        let mut args = vec!["text"];
        args.extend_from_slice(options);
        args.extend([index, folder, path]);
        let output = run_in(&t.0, &args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(output.stderr).unwrap();
        let header = "jsr: usage folder not recorded: name a folder by its recorded path, or one that exists\n\
                      Use jsr text [--around LINE] <index> [<folder>] <path>.\n\
                      For a name inside an archive or mailbox, give the archive or mailbox path and read the line a search cites.\n\
                      Recorded folders:\n";
        assert!(err.starts_with(header), "{err}");
        let listed: Vec<_> = err[header.len()..].lines().collect();
        assert_eq!(listed.len(), 11, "{err}");
        for (line, folder) in listed.iter().zip(&folders[..10]) {
            let canonical = t.0.join(folder).canonicalize().unwrap();
            let expected = jsr_engine::format_path(canonical.as_os_str().as_encoded_bytes());
            assert_eq!(*line, format!("  {expected}"), "{err}");
            // Preserve the basename check even if the shared formatter regresses.
            let path = line.strip_suffix('\'').unwrap_or(line);
            let quote = if line.starts_with("  $'") {
                "\\'"
            } else {
                "'\\''"
            };
            assert!(path.ends_with(&folder.replace('\'', quote)), "{err}");
        }
        assert_eq!(listed[10], "  (2 more)");
        for absent in [index, folder, path, &folders[10], &folders[11]] {
            assert!(!err.contains(absent), "{err}");
        }
    }

    let malformed = run_in(&t.0, &["text", index, folder, "../outside"]);
    assert_eq!(malformed.status.code(), Some(64));
    assert!(malformed.stdout.is_empty());
    assert_eq!(
        malformed.stderr,
        b"jsr: usage expected a path inside the folder\n"
    );
}

#[test]
fn text_member_refusal_prints_the_windowed_call() {
    let t = Tmp::new("text-member-window");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(&docs, "note.txt", "one\ntwo\nthree\n");
    successful(&t.0, &["index", "docs", "ix"]);
    let third = "member-name-omitted-from-stderr";
    for (before, after, options) in [
        (&[][..], &["--around", "2"][..], "--around 2"),
        (&[], &["--lines", "1:2"], "--lines 1:2"),
        (&["--around", "002"], &[], "--around 2"),
        (&["--lines", "01:02"], &[], "--lines 1:2"),
    ] {
        let mut args = vec!["text"];
        args.extend(before);
        args.extend(["ix", "note.txt", third]);
        args.extend(after);
        let output = run_in(&t.0, &args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!(
                "jsr: usage folder not recorded: name a folder by its recorded path, or one that exists\n\
                 Run this instead (a name inside the file is not an argument; read it at the line a search cites):\n  \
                 jsr text {options} -- ix note.txt\n"
            ),
            "{args:?}"
        );
    }
}

#[test]
fn text_member_refusal_prints_the_line_placeholder() {
    let t = Tmp::new("text-member-line");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(&docs, "note.txt", "one\ntwo\nthree\n");
    dated_text(&docs, "empty.txt", "");
    successful(&t.0, &["index", "docs", "ix"]);
    assert!(
        successful(&t.0, &["text", "--", "ix", "empty.txt"])
            .stdout
            .is_empty()
    );

    for path in ["note.txt", "empty.txt"] {
        let args = ["text", "ix", path, "member-name-omitted-from-stderr"];
        let output = run_in(&t.0, &args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!(
                "jsr: usage folder not recorded: name a folder by its recorded path, or one that exists\n\
                 Run this instead, with a line number the search cites for LINE (a name inside the file is not an argument):\n  \
                 jsr text --around LINE -- ix {path}\n"
            ),
            "{args:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn text_member_refusal_windowed_call_pastes_into_bash() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let t = Tmp::new("text-member-paste");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_jsr"));
    let inherited_path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(binary.parent().unwrap().to_path_buf())
            .chain(std::env::split_paths(&inherited_path)),
    )
    .unwrap();
    for name in [
        b"two words".as_slice(),
        b"single'quote",
        b"new\nline",
        b"$(touch pwned)",
        b"-leading-dash",
        b"--visible",
        b"--lines",
        b"byte-\xff",
    ] {
        let index = OsStr::from_bytes(name);
        let file_name = [name, b".txt"].concat();
        let file = OsStr::from_bytes(&file_name);
        fs::write(docs.join(file), b"one\ntwo\nthree\n").unwrap();
        let run = |args: &[&OsStr]| {
            Command::new(binary)
                .current_dir(&t.0)
                .args(args)
                .output()
                .unwrap()
        };
        let setup = run(&[
            OsStr::new("index"),
            OsStr::new("docs"),
            Path::new(".").join(index).as_os_str(),
        ]);
        assert!(setup.status.success(), "{index:?}: {setup:?}");
        let args = ["text", "--lines", "2:2", "--"].map(OsStr::new);
        let mut args = args.to_vec();
        args.extend([index, file]);
        let direct = run(&args);
        assert_eq!(direct.status.code(), Some(0), "{args:?}: {direct:?}");
        assert_eq!(direct.stdout, b"two\n");

        args.push(OsStr::new("member-name-omitted-from-stderr"));
        let refused = run(&args);
        assert_eq!(refused.status.code(), Some(64), "{args:?}");
        assert!(refused.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(refused.stderr).unwrap();
        let command = err.lines().nth(2).unwrap();
        assert!(command.starts_with("  jsr text "), "{err}");
        let pasted = Command::new("bash")
            .current_dir(&t.0)
            .env("PATH", &path)
            .env_remove("BASH_ENV")
            .arg("-c")
            .arg(command)
            .output()
            .unwrap();
        assert!(!t.0.join("pwned").exists(), "{command}");
        assert_eq!(pasted, direct, "{command}");
    }
}

#[test]
fn text_member_refusal_preserves_other_refusals() {
    let t = Tmp::new("text-member-preservation");
    let docs = t.0.join("docs");
    let other = t.0.join("other");
    fs::create_dir_all(docs.join("nested")).unwrap();
    fs::create_dir(&other).unwrap();
    dated_text(&docs, "note.txt", "one\ntwo\nthree\n");
    dated_text(&docs, "unsupported.qzz", "no reader");
    for name in ["--visible", "--lines"] {
        dated_text(&docs, name, "a plain note whose name looks like an option");
    }
    successful(&t.0, &["index", "docs", "ix"]);
    successful(&t.0, &["index", "docs", "other", "multi"]);
    let output = run_in(&t.0, &["text", "--", "ix", "unsupported.qzz"]);
    assert_eq!(output.status.code(), Some(5), "{output:?}");
    // Small notes without an ending are read; after `--` these names are still files.
    for file in ["--visible", "--lines"] {
        let output = run_in(&t.0, &["text", "--", "ix", file]);
        assert_eq!(output.status.code(), Some(0), "{file}: {output:?}");
        assert_eq!(
            output.stdout, b"a plain note whose name looks like an option",
            "{file}"
        );
    }

    let first_line =
        "jsr: usage folder not recorded: name a folder by its recorded path, or one that exists\n";
    let path = |folder: &Path| {
        jsr_engine::format_path(
            folder
                .canonicalize()
                .unwrap()
                .as_os_str()
                .as_encoded_bytes(),
        )
    };
    let general = format!(
        "{first_line}Use jsr text [--around LINE] <index> [<folder>] <path>.\n\
         For a name inside an archive or mailbox, give the archive or mailbox path and read the line a search cites.\n\
         Recorded folders:\n  {}\n",
        path(&docs)
    );
    let multiple = format!("{general}  {}\n", path(&other));
    let malformed = "jsr: usage expected a path inside the folder\n";
    let readable = |file: &str| {
        format!(
            "{first_line}Run this instead (a name inside the file is not an argument; \
             read it at the line a search cites):\n  jsr text --around 2 -- ix {file}\n"
        )
    };
    let absolute = docs.join("note.txt");
    for (index, second, third, expected) in [
        ("multi", "note.txt", "member", multiple.as_str()),
        ("ix", "nested", "member", &general),
        ("ix", "missing.txt", "member", &general),
        ("ix", s(&absolute), "member", &general),
        ("ix", "unsupported.qzz", "member", &general),
        ("ix", "--visible", "member", &readable("--visible")),
        ("ix", "--lines", "member", &readable("--lines")),
        ("ix", "note.txt", "../outside", malformed),
    ] {
        let args = ["text", "--around", "2", "--", index, second, third];
        let output = run_in(&t.0, &args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            expected,
            "{args:?}"
        );
    }
    let explicit = successful(&t.0, &["text", "ix", "docs", "note.txt"]);
    assert_eq!(explicit.stdout, b"one\ntwo\nthree\n");
}

#[test]
fn text_empty_folder_name_is_an_unrecorded_folder() {
    let t = Tmp::new("text-empty-folder");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(&docs, "note.txt", "First project");
    successful(&t.0, &["index", "docs", "ix"]);
    for options in [&[][..], &["--around", "1"], &["--"]] {
        let mut args = vec!["text"];
        args.extend_from_slice(options);
        args.extend(["ix", "", "note.txt"]);
        let output = run_in(&t.0, &args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(output.stderr).unwrap();
        assert!(err.starts_with("jsr: usage folder not recorded"), "{err}");
        assert!(err.contains("[--around LINE]"), "{err}");
        assert!(err.contains("Recorded folders:\n  "), "{err}");
    }
    // The path is still validated first.
    let malformed = run_in(&t.0, &["text", "ix", "", "../outside"]);
    assert_eq!(
        malformed.stderr,
        b"jsr: usage expected a path inside the folder\n"
    );
}

#[test]
fn text_folder_refusals_keep_unicode_line_separators_on_one_line() {
    let t = Tmp::new("text-separator-folders");
    let folders = ["source-\u{2028}line", "source-\u{2029}paragraph"];
    for folder in folders {
        fs::create_dir(t.0.join(folder)).unwrap();
    }
    successful(&t.0, &["index", folders[0], folders[1], "ix"]);
    for args in [
        &["text", "ix", "note.txt"][..],
        &["text", "ix", "unrecorded", "note.txt"],
    ] {
        let output = run_in(&t.0, args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        let err = String::from_utf8(output.stderr).unwrap();
        assert!(!err.contains(['\u{2028}', '\u{2029}']), "{err}");
        let listed: Vec<_> = err.lines().filter(|line| line.starts_with("  ")).collect();
        assert_eq!(listed.len(), 2, "{err}");
        assert!(listed[0].ends_with("source-\\xe2\\x80\\xa8line'"), "{err}");
        assert!(
            listed[1].ends_with("source-\\xe2\\x80\\xa9paragraph'"),
            "{err}"
        );
    }
}

#[cfg(unix)]
#[test]
fn text_folder_refusals_quote_recorded_paths_losslessly() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let t = Tmp::new("text-quoted-folders");
    let folders =
        [b"source-\nline".as_slice(), b"source-\xfe", b"source-\xff"].map(OsStr::from_bytes);
    for folder in folders {
        fs::create_dir(t.0.join(folder)).unwrap();
    }
    let setup = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .current_dir(&t.0)
        .arg("index")
        .args(folders)
        .arg("ix")
        .output()
        .unwrap();
    assert!(setup.status.success(), "{setup:?}");

    for args in [
        &["text", "ix", "unrecorded", "note.txt"][..],
        &["text", "ix", "note.txt"],
    ] {
        let output = run_in(&t.0, args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(output.stderr).unwrap();
        let quoted = |suffix: &str| {
            err.lines()
                .filter(|line| line.starts_with("  $'") && line.ends_with(suffix))
                .count()
        };
        assert_eq!(quoted("/source-\\nline'"), 1, "{err:?}");
        assert_eq!(quoted("/source-\\xfe'"), 1, "{err:?}");
        assert_eq!(quoted("/source-\\xff'"), 1, "{err:?}");
        assert!(!err.chars().any(|c| c != '\n' && c.is_control()), "{err:?}");
        assert!(!err.contains("source-\nline"), "{err:?}");
    }
}

#[test]
fn text_around_past_the_end_prints_an_empty_slice() {
    let t = Tmp::new("text-past-end");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(&docs, "small.txt", "one\ntwo\nthree\n");
    successful(&t.0, &["index", "docs", "ix"]);
    for line in [4, usize::MAX] {
        assert_slice(
            successful(
                &t.0,
                &["text", "ix", "small.txt", "--around", &line.to_string()],
            ),
            b"",
            "slice: lines 0..0 of 3 (0 bytes)",
        );
    }
}

#[test]
fn text_targets_an_offline_single_folder_and_preserves_raw_lines() {
    let t = Tmp::new("text-window");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    let raw = "one\r\n\r\nthree\r\nlast";
    dated_text(&docs, "-note.txt", raw);
    dated_text(&docs, "empty.txt", "");
    dated_text(&docs, "crlf.txt", "one\r\ntwo");
    dated_text(&docs, "unsupported.qzz", "ignored");
    successful(&t.0, &["index", "docs", "./--visible"]);
    fs::rename(&docs, t.0.join("offline")).unwrap();
    let index = "./--visible";

    let all = successful(&t.0, &["text", "--visible"]);
    assert!(all.stderr.is_empty());
    assert_eq!(
        all.stdout,
        successful(&t.0, &["text", "--", "--visible"]).stdout
    );
    let list = String::from_utf8(all.stdout).unwrap();
    let row: serde_json::Value = list
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .find(|row| row["path"] == "-note.txt")
        .unwrap();
    assert_eq!(row["text"], raw);

    let explicit = successful(&t.0, &["text", "--", index, "docs", "-note.txt"]);
    let implicit = successful(&t.0, &["text", "--", index, "-note.txt"]);
    assert_eq!(implicit.stdout, raw.as_bytes());
    assert_eq!(implicit.stdout, explicit.stdout);
    assert_eq!(implicit.stderr, explicit.stderr);
    assert_slice(
        successful(&t.0, &["text", "--lines", "2:3", "--", index, "-note.txt"]),
        b"\r\nthree\r\n",
        "slice: lines 2..3 of 4 (9 bytes)",
    );
    assert_slice(
        successful(
            &t.0,
            &["text", index, "docs", "--lines", "4:9", "--", "-note.txt"],
        ),
        b"last",
        "slice: lines 4..4 of 4 (4 bytes)",
    );
    assert_slice(
        successful(
            &t.0,
            &["text", "--around", "4", "--", index, "docs", "-note.txt"],
        ),
        raw.as_bytes(),
        "slice: lines 1..4 of 4 (18 bytes)",
    );
    assert_slice(
        successful(&t.0, &["text", "--lines", "5:10", "--", index, "-note.txt"]),
        b"",
        "slice: lines 0..0 of 4 (0 bytes)",
    );
    for (path, line, total) in [("empty.txt", 1, 0), ("crlf.txt", usize::MAX, 2)] {
        assert_slice(
            successful(
                &t.0,
                &["text", "--around", &line.to_string(), "--", index, path],
            ),
            b"",
            &format!("slice: lines 0..0 of {total} (0 bytes)"),
        );
    }
    let no_text = run_in(&t.0, &["text", index, "unsupported.qzz", "--lines", "1:2"]);
    assert_eq!(no_text.status.code(), Some(5));
    assert!(no_text.stdout.is_empty());
    let missing = run_in(&t.0, &["text", index, "missing.txt", "--around", "1"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
}

#[test]
fn search_compacts_citations_for_a_repetitive_hit() {
    let t = Tmp::new("compact-citations");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    dated_text(
        &docs,
        "decoy.txt",
        &"before\nneedle on a decoy line\nafter\n".repeat(80),
    );
    successful(&t.0, &["index", "docs", "ix"]);
    let hits = successful(&t.0, &["search", "ix", "needle", "--json"]).stdout;
    assert!(hits.len() < 2_000, "{} bytes", hits.len());
    let hit: serde_json::Value = serde_json::from_slice(&hits).unwrap();
    let lines = hit["lines"].as_array().unwrap();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line["text"] == "needle on a decoy line")
            .count(),
        5
    );
    assert!(lines.len() <= 9);
}

#[test]
fn text_rejects_bad_windows_and_ambiguous_folders() {
    let t = Tmp::new("text-ambiguous");
    let folders: Vec<_> = (0..12).map(|i| format!("source-{i:02}")).collect();
    for folder in &folders {
        let dir = t.0.join(folder);
        fs::create_dir(&dir).unwrap();
        dated_text(&dir, "note.txt", "first line\nsecond line");
    }
    let dirs: Vec<_> = folders.iter().map(String::as_str).collect();
    let mut index = vec!["index"];
    index.extend(&dirs);
    index.push("multi");
    successful(&t.0, &index);
    let refusal = run_in(&t.0, &["text", "multi", "note.txt"]);
    assert_eq!(refusal.status.code(), Some(64));
    let err = String::from_utf8(refusal.stderr).unwrap();
    assert!(err.contains("jsr text <index> <folder> <path>"), "{err}");
    for folder in &folders[..10] {
        assert!(err.contains(folder), "{err}");
    }
    for folder in &folders[10..] {
        assert!(!err.contains(folder), "{err}");
    }
    assert!(err.contains("(2 more)"), "{err}");

    successful(&t.0, &["index", &folders[0], "single"]);
    assert_eq!(
        successful(&t.0, &["text", "single", "note.txt"]).stdout,
        b"first line\nsecond line"
    );
    assert_slice(
        successful(&t.0, &["text", "single", "note.txt", "--lines", "2:2"]),
        b"second line",
        "slice: lines 2..2 of 2 (11 bytes)",
    );
    for opts in [
        &["--around"][..],
        &["--around", "0"],
        &["--around", "-1"],
        &["--around", "+1"],
        &["--around", "２"],
        &["--lines"],
        &["--lines", "0:1"],
        &["--lines", "2:1"],
        &["--lines", "1"],
        &["--lines", "1:2:3"],
        &["--lines", "1:x"],
        &["--lines", "1:2", "--around", "1"],
        &["--unknown"],
    ] {
        let mut args = vec!["text", "single", "note.txt"];
        args.extend(opts);
        let output = run_in(&t.0, &args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    for args in [
        &["text", "single", "--around", "1"][..],
        &["text", "single", "--lines", "1:2"],
    ] {
        assert_eq!(run_in(&t.0, args).status.code(), Some(64), "{args:?}");
    }

    successful(&t.0, &["drop", &folders[0], "single"]);
    let empty = run_in(&t.0, &["text", "single", "note.txt"]);
    assert_eq!(empty.status.code(), Some(64));
    let err = String::from_utf8(empty.stderr).unwrap();
    assert!(
        err.contains("records 0 folders") && err.contains("<folder>"),
        "{err}"
    );
}

#[test]
fn text_caps_large_windows_at_line_or_utf8_boundaries() {
    let t = Tmp::new("text-cap");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    let wide = format!("{}\n", "x".repeat(4_000));
    let long_line = format!("{}🦀 end", "a".repeat(65_534));
    dated_text(
        &docs,
        "lines.txt",
        &format!("{}center\nend", wide.repeat(20)),
    );
    dated_text(&docs, "wide.txt", &long_line);
    successful(&t.0, &["index", "docs", "ix"]);
    assert_slice(
        successful(&t.0, &["text", "ix", "lines.txt", "--lines", "1:22"]),
        wide.repeat(16).as_bytes(),
        "slice: lines 1..16 of 22 (64016 bytes; clipped at 65536 bytes)",
    );
    let around = format!("{}center\nend", wide.repeat(16));
    assert_slice(
        successful(&t.0, &["text", "--around", "21", "ix", "lines.txt"]),
        around.as_bytes(),
        "slice: lines 5..22 of 22 (64026 bytes; clipped at 65536 bytes)",
    );
    for (flag, line) in [("--lines", "1:1"), ("--around", "1")] {
        assert_slice(
            successful(&t.0, &["text", flag, line, "ix", "wide.txt"]),
            &long_line.as_bytes()[..65_534],
            "slice: lines 1..1 of 1 (65534 bytes; clipped at 65536 bytes)",
        );
    }
}

#[test]
fn explicit_filter_finds_a_moved_root_without_crossing_its_boundary() {
    let t = Tmp::new("explicit-scope");
    let root = t.0.canonicalize().unwrap();
    for name in ["März", "other"] {
        for child in ["docs", "docs-old"] {
            let folder = root.join(name).join(child);
            fs::create_dir_all(&folder).unwrap();
            dated_text(&folder, "note.txt", "winterbirch");
        }
    }
    let recorded = root.join("März").canonicalize().unwrap();
    successful(&root, &["index", "März", "other", "ix"]);
    let query = |flag: &str, scope: &str, expected: &[&str]| {
        let out = run_in(
            &root,
            &[
                "search",
                "ix",
                "winterbirch",
                "--words",
                "--json",
                flag,
                scope,
            ],
        );
        if expected.is_empty() {
            assert_eq!(out.status.code(), Some(64), "{flag} {scope}: {out:?}");
            assert!(out.stdout.is_empty());
            return;
        }
        assert!(out.status.success(), "{flag} {scope}: {out:?}");
        let mut paths = Vec::new();
        for line in String::from_utf8(out.stdout).unwrap().lines() {
            let hit: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(hit["folder"], s(&recorded));
            paths.push(hit["path"].as_str().unwrap().to_owned());
        }
        paths.sort();
        assert_eq!(paths, expected, "{flag} {scope}");
    };
    let one = ["docs/note.txt"];
    let both = ["docs-old/note.txt", "docs/note.txt"];
    link_folder(&t.0.join("März"), &t.0.join("alias"));
    query("--in", "alias/docs", &one);
    fs::rename(root.join("März"), root.join("moved")).unwrap();
    query("--in", "März", &both);
    query("--in", "März/docs", &one);
    query("--in", "März-old/docs", &[]);
    query("--in", "moved", &[]);
    query("--in", "MÄRZ", if cfg!(windows) { &both } else { &[] });
    let alternate: &[&str] = if cfg!(windows) { &one } else { &[] };
    query("--in", "MÄRZ/docs", alternate);
    query("--in", s(&root.join("MÄRZ").join("DOCS")), alternate);
    query(
        "--in-hex",
        &jsr_engine::hex("MÄRZ/DOCS/NOTE.TXT".as_bytes()),
        alternate,
    );

    // A later drive can reuse the same name with another spelling. Keep both
    // recorded identities even when neither drive is present anymore.
    fs::rename(root.join("other"), root.join("MÄRZ")).unwrap();
    successful(&root, &["index", "MÄRZ", "ix"]);
    fs::rename(root.join("MÄRZ"), root.join("away")).unwrap();
    query("--in", "März", &both);
    query("--in", "märz", &[]);
}

#[test]
fn offline_scope_keeps_the_chosen_parent_when_the_file_is_missing() {
    // These Deseret letters have distinct names on stock Windows, but the
    // search name comparison folds them together. Both parents have evidence.
    let t = Tmp::new("scope-twins");
    for (name, file) in [("𐐀Tree", "One.txt"), ("𐐨Tree", "Two.txt")] {
        let parent = t.0.join("Selected").join(name);
        fs::create_dir_all(&parent).unwrap();
        dated_text(&parent, file, "winterbirch");
    }
    successful(&t.0, &["index", "Selected", "ix"]);
    fs::rename(t.0.join("Selected"), t.0.join("away")).unwrap();
    let query = |flag: &str, path: &str| {
        run_in(
            &t.0,
            &[
                "search",
                "ix",
                "winterbirch",
                "--words",
                "--json",
                flag,
                path,
            ],
        )
    };
    for (parent, file, missing) in [
        ("𐐀Tree", "One.txt", "Two.txt"),
        ("𐐨Tree", "Two.txt", "One.txt"),
    ] {
        let path = format!("{parent}/{file}");
        let out = query("--in", &format!("Selected/{path}"));
        assert!(out.status.success());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["path"],
            path
        );
        let wrong = format!("Selected/{parent}/{missing}");
        for out in [
            query("--in", &wrong),
            query("--in-hex", &jsr_engine::hex(wrong.as_bytes())),
        ] {
            assert!(out.status.success() && out.stdout.is_empty(), "{out:?}");
        }
    }
    if cfg!(windows) {
        let ambiguous = query("--in", r"SELECTED\𐐨TREE/One.txt");
        assert_eq!(ambiguous.status.code(), Some(64));
        assert!(ambiguous.stdout.is_empty());
    }
}
