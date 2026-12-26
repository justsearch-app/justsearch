//! An explicit-path index of another form is refused unchanged by every command, and the
//! folders are indexed into a new one. A first run that stopped is finished by `update`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Arc,
};

struct Temp(PathBuf);
impl Temp {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("jsr-{tag}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::create_dir(path.join("docs")).unwrap();
        fs::write(path.join("docs/one.txt"), "alpha beta alpha").unwrap();
        fs::write(path.join("docs/two.txt"), "beta gamma").unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn files(path: &Path) -> BTreeMap<OsString, Vec<u8>> {
    fs::read_dir(path)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (entry.file_name(), fs::read(entry.path()).unwrap())
        })
        .collect()
}

fn jsr(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jsr"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn ok(root: &Path, args: &[&str]) -> String {
    let output = jsr(root, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn every_command_refuses_an_index_of_another_form_unchanged() {
    for form in ["unmarked", "earlier"] {
        let temp = Temp::new(form);
        let old = temp.0.join("old");
        if form == "unmarked" {
            // The genuine layout from before engine rows had a form number.
            fs::create_dir(&old).unwrap();
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/unmarked-index");
            for (name, bytes) in files(&fixture) {
                fs::write(old.join(name), bytes).unwrap();
            }
        } else {
            ok(&temp.0, &["index", "docs", "old"]);
            let disk = Arc::new(jsr_store::disk::RealDisk::new(&old));
            let mut writer = jsr_store::Writer::open(disk, jsr_store::Options::default()).unwrap();
            assert_eq!(
                writer.reader().get(b"engine-form").unwrap(),
                Some(6u32.to_le_bytes().to_vec())
            );
            writer.put(b"engine-form", &5u32.to_le_bytes()).unwrap();
            writer.commit().unwrap();
        }
        let before = files(&old);
        for args in [
            &["index", "docs", "old"][..],
            &["update", "old"],
            &["search", "old", "alpha"],
            &["list", "old"],
            &["dump", "old"],
            &["check", "old"],
            &["forget", "old"],
            &["drop", "docs", "old"],
        ] {
            let output = jsr(&temp.0, args);
            assert_eq!(output.status.code(), Some(1), "{form} {args:?}: {output:?}");
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(error.contains("form engine rows"), "{args:?}: {error}");
            assert_eq!(files(&old), before, "{form} {args:?} changed the index");
        }
        ok(&temp.0, &["index", "docs", "new"]);
        assert!(ok(&temp.0, &["search", "new", "gamma"]).contains("two.txt"));
        ok(&temp.0, &["check", "new"]);
        assert_eq!(files(&old), before);
    }
}

#[test]
fn a_first_run_stopped_after_a_commit_is_finished_by_update() {
    let temp = Temp::new("stopped-first-run");
    ok(&temp.0, &["index", "docs", "whole"]);
    let hits = |index: &str| {
        ok(&temp.0, &["search", index, "beta", "--json"])
            .lines()
            .map(|line| {
                let hit: serde_json::Value = serde_json::from_str(line).unwrap();
                (hit["path"].clone(), hit["score"].clone())
            })
            .collect::<Vec<_>>()
    };
    let want = hits("whole");
    let mut resumed = 0;
    for stop in 1.. {
        let index = format!("stop-{stop}");
        let output = jsr(
            &temp.0,
            &[
                "index",
                "docs",
                &index,
                "--commit-every",
                "1",
                "--stop-after-disk-ops",
                &stop.to_string(),
            ],
        );
        if output.status.success() {
            break;
        }
        let path = temp.0.join(&index);
        let committed = path.exists()
            && files(&path).keys().any(|name| {
                let name = name.to_string_lossy();
                name.strip_prefix("commit-").is_some_and(|rest| {
                    rest.len() == 20 && rest.bytes().all(|b| b.is_ascii_digit())
                })
            });
        if committed {
            ok(&temp.0, &["update", &index]);
            assert_eq!(hits(&index), want, "stop {stop}");
            resumed += 1;
        }
    }
    assert!(resumed > 0);
}
