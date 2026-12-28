#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod personal_support;

use personal_support::{Home, lines, name};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File, FileTimes},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

fn file(path: &Path, body: &[u8]) {
    let mut file = File::create(path).unwrap();
    file.write_all(body).unwrap();
    file.set_times(FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(10)))
        .unwrap();
}

fn paths(rows: &[Value]) -> BTreeSet<String> {
    rows.iter()
        .filter_map(|row| row.get("path").and_then(Value::as_str).map(str::to_owned))
        .collect()
}

#[test]
fn nested_exclusions_remove_unseen_files_from_list_text_and_search() {
    let variations = [
        ("moved", "s.txt"),
        ("file", "s.txt"),
        ("empty", "s.txt"),
        ("moved", "*.txt"),
        #[cfg(unix)]
        ("linked", "s.txt"),
        #[cfg(unix)]
        ("closed", "s.txt"),
    ];
    for (variation, entry) in variations {
        let home = Home::new();
        let outer = home.folder("drive");
        let inner = home.folder("drive/mid/inner");
        let chosen = if variation == "linked" {
            let link = home.root.join("alias");
            #[cfg(unix)]
            std::os::unix::fs::symlink("drive/mid", &link).unwrap();
            link.join("inner")
        } else {
            inner.clone()
        };
        let excluded = "mid/inner/s.txt";
        let kept = BTreeSet::from(["outer.txt".into(), "mid/inner/keep.md".into()]);
        file(&inner.join("s.txt"), b"quietstone");
        file(&inner.join("keep.md"), b"innerstone");
        file(&outer.join("outer.txt"), b"outerstone");
        home.ok(&["folders", "add", name(&outer)]);
        home.ok(&["folders", "add", name(&chosen)]);
        home.report(&[]);
        assert_eq!(
            home.ok(&["text", "mine", name(&outer), excluded]),
            "quietstone",
            "{variation}"
        );
        assert_eq!(
            paths(&lines(&home.ok(&[
                "search",
                "mine",
                "quietstone",
                "--json"
            ]))),
            BTreeSet::from([excluded.into()]),
            "{variation}"
        );
        home.ok(&["folders", "leave-out", name(&chosen), entry]);
        let mid = outer.join("mid");
        #[cfg(unix)]
        let original = fs::metadata(&mid).unwrap().permissions();
        if variation == "closed" {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&mid, fs::Permissions::from_mode(0o000)).unwrap();
                if fs::metadata(&inner).is_ok() {
                    fs::set_permissions(&mid, original).unwrap();
                    eprintln!("closed-folder case needs an account that obeys mode 000");
                    continue;
                }
            }
        } else {
            fs::rename(&outer, home.root.join("away")).unwrap();
            if variation == "empty" {
                fs::create_dir(&outer).unwrap();
            } else if variation == "file" {
                fs::write(&outer, "a file replaced the directory").unwrap();
            }
        }
        let run = home.jsr(&["run"]);
        #[cfg(unix)]
        if variation == "closed" {
            fs::set_permissions(&mid, original).unwrap();
        }
        #[cfg(not(unix))]
        let _ = mid;
        personal_support::success(run, &["run", variation]);
        let listed = lines(&home.ok(&["list", "mine"]));
        let gone = matches!(variation, "moved" | "empty" | "linked");
        if gone {
            assert!(paths(&listed).is_empty(), "{variation}");
        } else {
            assert_eq!(paths(&listed), kept, "{variation}");
        }
        assert_eq!(
            listed.iter().filter(|row| row["type"] == "folder").count(),
            1,
            "{variation}"
        );
        let output = home.jsr(&["text", "mine", name(&outer), excluded]);
        assert_eq!(output.status.code(), Some(1), "{variation}");
        assert!(output.stdout.is_empty(), "{variation}");
        if !gone {
            assert_eq!(
                home.ok(&["text", "mine", name(&outer), "mid/inner/keep.md"]),
                "innerstone",
                "{variation}"
            );
        }
        assert!(
            home.ok(&["search", "mine", "quietstone", "--json"])
                .is_empty(),
            "{variation}"
        );
    }
}

#[test]
fn missing_folders_key_leaves_the_index_and_settings_untouched() {
    let home = Home::new();
    let docs = home.folder("docs");
    file(&docs.join("note.txt"), b"quietstone");
    home.ok(&["folders", "add", name(&docs)]);
    home.report(&[]);
    let settings = home.places.settings.join("settings.json");
    let original = fs::read_to_string(&settings).unwrap();
    let mistyped = original.replacen("\"folders\"", "\"Folders\"", 1);
    fs::write(&settings, &mistyped).unwrap();
    let before = home.ok(&["list", "mine"]);
    let output = home.ok(&["run"]);
    assert_eq!(output.lines().count(), 1, "{output}");
    assert!(output.contains("choose folders"), "{output}");
    assert_eq!(home.ok(&["list", "mine"]), before);
    assert_eq!(fs::read_to_string(&settings).unwrap(), mistyped);
    assert!(
        home.ok(&["search", "mine", "quietstone", "--json"])
            .contains("note.txt")
    );
    assert_eq!(home.json(&["folders", "--json"])["folders"], json!([]));
    home.ok(&["settings", "pace", "full"]);
    assert!(
        serde_json::from_slice::<Value>(&fs::read(&settings).unwrap())
            .unwrap()
            .get("folders")
            .is_none()
    );
    home.ok(&["folders", "add", name(&docs)]);
    let mut saved: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(saved["folders"][0]["path"], name(&docs));
    assert!(saved["Folders"].is_array());

    saved["folders"] = Value::Null;
    fs::write(&settings, saved.to_string()).unwrap();
    let bad = home.jsr(&["run"]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("could not read settings"));
    assert_eq!(home.ok(&["list", "mine"]), before);
    saved["folders"] = json!([]);
    fs::write(&settings, saved.to_string()).unwrap();
    home.report(&[]);
    assert!(paths(&lines(&home.ok(&["list", "mine"]))).is_empty());
}

#[test]
fn chosen_folder_commands_use_spelling_without_trailing_separators() {
    let home = Home::new();
    let docs = home.folder("docs");
    file(&docs.join("note.txt"), b"quietstone");
    let separator = std::path::MAIN_SEPARATOR;
    let with_separator = format!("docs{separator}");
    let stored = home.json(&["folders", "add", &with_separator, "--json"]);
    let stored = stored["folders"][0]["path"].as_str().unwrap();
    assert!(!stored.ends_with(separator), "{stored}");
    assert_eq!(Path::new(stored).canonicalize().unwrap(), docs);
    home.report(&[]);
    fs::rename(&docs, home.root.join("away")).unwrap();
    for spelling in ["docs", &with_separator] {
        assert_eq!(
            home.ok(&["text", "mine", spelling, "note.txt"]),
            "quietstone"
        );
    }
    home.ok(&["folders", "leave-out", &with_separator, "note.txt"]);
    home.ok(&["folders", "take-in", "docs", "note.txt"]);
    let settings = home.places.settings.join("settings.json");
    let log = home.places.settings.join("changes.log");
    let before = fs::read(&settings).unwrap();
    let before_log = fs::read(&log).unwrap();
    for (args, reason) in [
        (&["folders", "remove", "other"][..], "not chosen"),
        (&["folders", "leave-out", "other", "note.txt"], "not chosen"),
        (&["folders", "take-in", "other", "note.txt"], "not chosen"),
        (&["folders", "take-in", "docs", "note.txt"], "not left out"),
    ] {
        let answer = home.jsr(args);
        assert_eq!(answer.status.code(), Some(1), "{args:?}");
        assert!(answer.stdout.is_empty(), "{args:?}");
        let line = String::from_utf8(answer.stderr).unwrap();
        assert_eq!(line.lines().count(), 1, "{args:?}: {line}");
        assert!(line.contains(reason), "{args:?}: {line}");
        assert_eq!(fs::read(&settings).unwrap(), before);
        assert_eq!(fs::read(&log).unwrap(), before_log);
    }
    home.ok(&["folders", "remove", "docs"]);
    assert_eq!(home.json(&["folders", "--json"])["folders"], json!([]));
}

#[test]
fn taking_in_an_absent_global_exclusion_refuses_without_writing() {
    let home = Home::new();
    let args = ["settings", "take-in", "note.txt"];
    let refused = || {
        let answer = home.jsr(&args);
        assert_eq!(answer.status.code(), Some(1));
        assert!(answer.stdout.is_empty());
        let line = String::from_utf8(answer.stderr).unwrap();
        assert_eq!(line.lines().count(), 1, "{line}");
        assert!(line.contains("not left out"), "{line}");
    };

    refused();
    assert!(!home.places.settings.exists());

    home.ok(&["settings", "leave-out", "note.txt"]);
    home.ok(&args);
    let settings = home.places.settings.join("settings.json");
    let log = home.places.settings.join("changes.log");
    let before = fs::read(&settings).unwrap();
    let before_log = fs::read(&log).unwrap();
    refused();
    assert_eq!(fs::read(&settings).unwrap(), before);
    assert_eq!(fs::read(&log).unwrap(), before_log);
}

#[test]
fn a_folder_below_a_global_exclusion_names_the_entry() {
    let home = Home::new();
    let docs = home.folder("parent/Chrome/docs");
    file(&docs.join("note.txt"), b"quietstone");
    home.ok(&["folders", "add", name(&docs)]);
    let folders = home.ok(&["folders"]);
    assert!(
        folders.contains("left out as a whole by \"Chrome/\""),
        "{folders}"
    );
    let report = home.report(&[]);
    assert_eq!(
        report["left_out_folders"],
        json!([{"path": name(&docs), "left_out_as_a_whole_by": "Chrome/"}])
    );
    assert!(paths(&lines(&home.ok(&["list", "mine"]))).is_empty());
}

#[test]
fn settings_run_reconciles_nested_excluded_returning_and_removed_files() {
    let home = Home::new();
    let outer = home.folder("outer");
    let inner = home.folder("outer/inner");
    home.folder("outer/outer-private");
    home.folder("outer/inner/nested");
    for relative in [
        "fresh.txt",
        "outer-private/away.txt",
        "inner/keep.txt",
        "inner/nested/away.txt",
        "inner/case.skip.txt",
    ] {
        file(
            &outer.join(relative),
            format!("a commonword and {relative}\n").as_bytes(),
        );
    }
    home.ok(&["folders", "add", name(&inner)]);
    home.ok(&["folders", "add", name(&outer)]);
    home.ok(&["folders", "leave-out", name(&outer), "outer-private/"]);
    home.ok(&["folders", "leave-out", name(&inner), "nested/"]);
    home.ok(&["folders", "leave-out", name(&inner), "*.skip.txt"]);

    let listed = || lines(&home.ok(&["list", "mine"]));
    let expected = || {
        let settings = home.json(&["settings", "--json"]);
        let mut expected = BTreeSet::new();
        let mut directories = vec![outer.clone()];
        while let Some(dir) = directories.pop() {
            for item in fs::read_dir(dir).unwrap() {
                let item = item.unwrap();
                if item.file_type().unwrap().is_dir() {
                    directories.push(item.path());
                    continue;
                }
                let path = item.path();
                let mut excluded = false;
                for folder in settings["folders"].as_array().unwrap() {
                    let root = Path::new(folder["path"].as_str().unwrap());
                    let Ok(relative) = path.strip_prefix(root) else {
                        continue;
                    };
                    for entry in folder["left_out"].as_array().unwrap() {
                        let entry = entry.as_str().unwrap();
                        let basename = relative.file_name().unwrap().to_str().unwrap();
                        excluded |= if let Some(dir) = entry.strip_suffix('/') {
                            relative
                                .ancestors()
                                .skip(1)
                                .any(|p| p.file_name().is_some_and(|n| n == dir))
                        } else if let Some(suffix) = entry.strip_prefix('*') {
                            basename.ends_with(suffix)
                        } else {
                            basename == entry
                        }
                    }
                }
                if !excluded {
                    expected.insert(
                        path.strip_prefix(&outer)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        expected
    };
    assert_eq!(home.report(&[])["readers_run"], 2);
    assert_eq!(paths(&listed()), expected());
    let folders: Vec<_> = listed()
        .into_iter()
        .filter(|row| row["type"] == "folder")
        .collect();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0]["folder"], name(&outer));
    let hits = lines(&home.ok(&["search", "mine", "commonword", "--json"]));
    assert_eq!(paths(&hits), expected());
    assert_eq!(home.report(&[])["fingerprinted"], 0);

    home.ok(&["settings", "leave-out", "fresh.txt"]);
    home.report(&[]);
    assert_eq!(paths(&listed()), BTreeSet::from(["inner/keep.txt".into()]));
    home.ok(&["settings", "take-in", "fresh.txt"]);
    // What was read from it went with the run that no longer had it: it is read anew.
    let returned_globally = home.report(&[]);
    assert_eq!(returned_globally["readers_run"], 1);
    assert_eq!(returned_globally["fingerprinted"], 1);

    // Per-folder rules can take the root's last live paths out.
    home.ok(&["folders", "leave-out", name(&outer), "*.txt"]);
    home.report(&[]);
    assert_eq!(paths(&listed()), expected());
    assert!(paths(&listed()).is_empty());
    assert!(
        home.ok(&["search", "mine", "commonword", "--json"])
            .is_empty()
    );
    assert_eq!(
        home.jsr(&["text", "mine", name(&outer), "fresh.txt"])
            .status
            .code(),
        Some(1)
    );

    home.ok(&["folders", "take-in", name(&outer), "*.txt"]);
    let returned = home.report(&[]);
    assert_eq!(returned["readers_run"], 2);
    assert_eq!(returned["fingerprinted"], 2);
    assert_eq!(paths(&listed()), expected());

    fs::rename(&outer, home.root.join("moved")).unwrap();
    assert_eq!(home.report(&[])["folders"][0]["seen"], true);
    assert!(paths(&listed()).is_empty());
    fs::create_dir(&outer).unwrap();
    assert_eq!(
        home.report(&[])["folders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["folder"] == name(&outer))
            .unwrap()["seen"],
        true
    );
    assert!(paths(&listed()).is_empty());
    home.ok(&["folders", "remove", name(&outer)]);
    home.ok(&["folders", "remove", name(&inner)]);
    home.report(&[]);
    assert!(listed().is_empty());
}

#[test]
fn home_can_be_chosen_and_only_the_programs_own_folders_are_left_out() {
    let temp = Home::new();
    let home = temp.home();
    file(&home.join("keep.txt"), b"plain");
    let nested = temp.folder("home/unrelated/anything");
    file(
        &nested.join("justsearch-place"),
        jsr_sys::PlaceKind::Models.marker().as_bytes(),
    );
    file(&nested.join("found.txt"), b"beside a marker");
    let keys = temp.folder("home/nested/.ssh");
    file(&keys.join("keys.txt"), b"secret");
    let old = temp.folder("home/existing-index");
    file(&old.join(jsr_store::MARKER_NAME), jsr_store::MARKER_BYTES);
    file(&old.join("old.txt"), b"also found");
    // The installed program's data beside the command's own.
    let beside = temp.places.data.with_file_name(if cfg!(windows) {
        "JustSearch Desktop"
    } else {
        "justsearch-desktop"
    });
    fs::create_dir_all(&beside).unwrap();
    fs::write(
        beside.join("justsearch-place"),
        jsr_sys::PlaceKind::Data.marker(),
    )
    .unwrap();
    file(&beside.join("own.txt"), b"the program's own");
    temp.ok(&["folders", "add", name(&home)]);
    temp.report(&[]);
    assert_eq!(temp.report(&[])["fingerprinted"], 0);
    assert_eq!(
        paths(&lines(&temp.ok(&["list", "mine"]))),
        BTreeSet::from([
            "keep.txt".into(),
            "unrelated/anything/found.txt".into(),
            "unrelated/anything/justsearch-place".into(),
            "existing-index/old.txt".into(),
            format!("existing-index/{}", jsr_store::MARKER_NAME),
        ])
    );
    assert_eq!(
        temp.jsr(&["folders", "add", name(&beside)]).status.code(),
        Some(64)
    );
    assert_eq!(
        temp.jsr(&["folders", "add", name(&temp.places.data)])
            .status
            .code(),
        Some(64)
    );
}

#[test]
fn invalid_settings_stay_byte_for_byte_and_mine_stays_readable() {
    let temp = Home::new();
    let folder = temp.folder("notes");
    file(&folder.join("readme.txt"), b"quietstone");
    temp.ok(&["folders", "add", name(&folder)]);
    temp.report(&[]);
    let settings = temp.places.settings.join("settings.json");
    let changes = temp.places.settings.join("changes.log");
    let original_log = fs::read(&changes).unwrap();
    let before = temp.ok(&["list", "mine"]);
    let future = format!(
        r#"{{"form":{},"change":1,"folders":[]}}"#,
        jsr_settings::FORM + 1
    );
    for (bad, message, newer) in [
        (future.as_bytes(), "newer version wrote", true),
        (b"{\n\"form\":1,\n\"change\":".as_slice(), "line 3", false),
    ] {
        fs::write(&settings, bad).unwrap();
        if newer {
            for args in [
                &["list", "mine"][..],
                &["search", "mine", "quietstone"],
                &["text", "mine", name(&folder), "readme.txt"],
                &["check", "mine"],
            ] {
                let output = temp.jsr(args);
                assert_eq!(output.status.code(), Some(1), "{args:?}");
                let error = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
                assert_eq!(error.lines().count(), 1);
                assert!(
                    error.contains("newer") && error.contains("older"),
                    "{error}"
                );
                assert!(error.contains("settings"), "{error}");
                assert_eq!(fs::read(&settings).unwrap(), bad);
                assert_eq!(fs::read(&changes).unwrap(), original_log);
            }
        }
        for args in [
            &["settings"][..],
            &["folders"],
            &["settings", "leave-out", "private/"],
            &["settings", "take-in", ".ssh/"],
            &["settings", "pace", "full"],
            &["settings", "work", "paused"],
            &["settings", "ocr-languages", "deu"],
            &["folders", "add", name(&folder)],
            &["folders", "remove", name(&folder)],
            &["folders", "leave-out", name(&folder), "*.txt"],
            &["folders", "take-in", name(&folder), "*.txt"],
            &["run"],
        ] {
            let output = temp.jsr(args);
            assert_eq!(output.status.code(), Some(1), "{args:?}");
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(error.contains(message), "{error}");
            if newer {
                assert!(
                    error.contains("older") && error.contains("settings"),
                    "{error}"
                );
            }
            assert_eq!(error.lines().count(), 1);
            assert_eq!(fs::read(&settings).unwrap(), bad);
            assert_eq!(fs::read(&changes).unwrap(), original_log);
        }
        if newer {
            continue;
        }
        assert_eq!(temp.ok(&["list", "mine"]), before);
        assert!(
            temp.ok(&["search", "mine", "quietstone"])
                .contains("readme.txt")
        );
        assert_eq!(
            temp.ok(&["text", "mine", name(&folder), "readme.txt"]),
            "quietstone"
        );
        temp.ok(&["check", "mine"]);
    }

    fs::remove_file(settings).unwrap();
    assert!(temp.ok(&["run"]).contains("no settings"));
    assert_eq!(temp.ok(&["list", "mine"]), before);
    for args in [
        &["index", name(&folder), "mine"][..],
        &["update", "mine"],
        &["drop", name(&folder), "mine"],
    ] {
        assert_eq!(temp.jsr(args).status.code(), Some(64), "{args:?}");
    }
    // Without settings nobody knows which files are gone.
    assert!(temp.ok(&["forget", "mine"]).contains("no settings"));
    assert_eq!(temp.ok(&["list", "mine"]), before);
}

#[test]
fn unknown_settings_values_are_kept_verbatim_and_noops_write_nothing() {
    let temp = Home::new();
    let folder = temp.folder("notes");
    temp.ok(&["folders", "add", name(&folder)]);
    let path = temp.places.settings.join("settings.json");
    let log = temp.places.settings.join("changes.log");
    let settings = fs::read_to_string(&path).unwrap();
    let value = r#"{"note" : [0.01e+02, "\u0078", true]}"#;
    let settings = settings
        .replacen('{', &format!("{{ \"future\": {value},"), 1)
        .replace(
            "\"left_out\":",
            &format!("\"nested\": {value}, \"left_out\":"),
        )
        .replace(
            "\"work\": {",
            &format!("\"work\": {{ \"work_extra\": {value},"),
        );
    fs::write(&path, &settings).unwrap();
    let before = fs::read(&log).unwrap();
    temp.ok(&["settings", "pace", "gentle"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), settings);
    assert_eq!(fs::read(&log).unwrap(), before);
    temp.ok(&["settings", "pace", "full"]);
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved.matches(value).count(), 3, "{saved}");
    let log_contents = fs::read_to_string(&log).unwrap();
    assert_eq!(log_contents.lines().count(), 2);
    assert!(log_contents.lines().last().unwrap().starts_with("2 "));
    assert!(log_contents.ends_with("Z command work.pace\n"));

    fs::remove_file(&log).unwrap();
    fs::create_dir(&log).unwrap();
    assert_eq!(
        temp.json(&["settings", "work", "paused", "--json"])["warning"],
        "saved; the record of changes could not be written"
    );
    assert_eq!(temp.json(&["settings", "--json"])["change"], 3);
}

#[test]
fn pace_and_pause_control_the_next_run() {
    let temp = Home::new();
    let folder = temp.folder("notes");
    file(&folder.join("note.txt"), b"blue");
    let defaults = temp.json(&["settings", "--json"]);
    assert_eq!(defaults["sources"]["work"]["pace"], "default");
    assert_eq!(
        defaults["left_out_everywhere"].as_array().unwrap().len(),
        55
    );
    assert_eq!(defaults["change"], Value::Null);
    let unknown = "jsr_fixture_language_72416";
    let language = temp.json(&["settings", "ocr-languages", unknown, "--json"]);
    assert_eq!(language["ocr_languages"], json!([unknown]));
    assert_eq!(
        language["ocr_language_status"][0]["status"],
        "not installed"
    );
    assert_eq!(language["ocr_languages_used"], false);
    assert_eq!(
        temp.jsr(&["settings", "ocr-languages", "x+y"])
            .status
            .code(),
        Some(64)
    );
    temp.ok(&["folders", "add", name(&folder)]);
    temp.ok(&["settings", "work", "paused"]);
    assert_eq!(temp.ok(&["run"]), "work is paused\n");
    assert!(temp.places.run.join("journal.log").is_file());
    assert!(!temp.places.run.join("run-lock").exists());
    assert!(!temp.places.data.join("indexes.json").exists());
    temp.ok(&["settings", "work", "on"]);
    let gentle = temp.report(&[]);
    assert_eq!(gentle["helpers"], 1);
    assert_eq!(gentle["model_threads"], 1);
    assert_eq!(gentle["meaning_threads"], 1);
    assert_eq!(gentle["scan_helpers"], 0);
    temp.ok(&["settings", "pace", "full"]);
    let full = temp.report(&[]);
    assert_eq!(full["helpers"], jsr_engine::Options::default().helpers);
    assert_eq!(full["pace"], "full");
}

#[test]
fn saving_a_folder_keeps_unedited_settings_labelled_as_defaults() {
    let temp = Home::new();
    let before = temp.json(&["settings", "--json"]);
    let folder = temp.folder("notes");
    temp.ok(&["folders", "add", name(&folder)]);
    let mut expected = before["sources"].clone();
    expected["folders"] = json!("own");
    assert_eq!(temp.json(&["settings", "--json"])["sources"], expected);

    temp.ok(&["settings", "leave-out", "private/"]);
    temp.ok(&["settings", "ocr-languages", "jsr_fixture_language"]);
    temp.ok(&["settings", "work", "paused"]);
    temp.ok(&["settings", "pace", "full"]);
    assert_eq!(
        temp.json(&["settings", "--json"])["sources"],
        json!({
            "folders": "own", "left_out_everywhere": "own", "ocr_languages": "own",
            "work": {"state": "own", "pace": "own", "pictures": "default", "recordings": "default"}
        })
    );
    assert_eq!(
        temp.json(&["settings", "pace", "gentle", "--json"])["sources"]["work"]["pace"],
        "default"
    );
    temp.ok(&["folders", "remove", name(&folder)]);
    assert_eq!(
        temp.json(&["settings", "--json"])["sources"]["folders"],
        "own"
    );
}

#[test]
fn invalid_settings_report_the_line_in_the_original_file() {
    let temp = Home::new();
    let folder = temp.folder("notes");
    temp.ok(&["folders", "add", name(&folder)]);
    let path = temp.places.settings.join("settings.json");
    let log = temp.places.settings.join("changes.log");
    let original_log = fs::read(&log).unwrap();
    for (fields, line, field) in [
        ("\n\"work\": {\n\"pace\": \"turbo\"\n}", 4, "pace"),
        (
            "\n\"folders\": [\n{\n\"path\": \"relative\"\n}\n]",
            5,
            "folders",
        ),
        (
            "\n\"left_out_everywhere\": [\n\".env\",\n\"../private/\"\n]",
            5,
            "left_out_everywhere",
        ),
        (
            "\n\"ocr_languages\": [\n\"eng\",\n\"bad+name\"\n]",
            5,
            "ocr_languages",
        ),
        ("\n\"work\": {\n\"pace\": [\n\"gentle\"\n]\n}", 4, "pace"),
    ] {
        let invalid = format!("{{\n\"form\": 1, \"change\": 1,{fields}\n}}\n");
        fs::write(&path, &invalid).unwrap();
        for args in [&["settings", "pace", "full"][..], &["folders"], &["run"]] {
            let output = temp.jsr(args);
            assert_eq!(output.status.code(), Some(1), "{args:?}");
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(error.contains(&format!("line {line}: {field}:")), "{error}");
            assert_eq!(error.lines().count(), 1);
            assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
            assert_eq!(fs::read(&log).unwrap(), original_log);
        }
    }
    assert!(temp.places.run.join("journal.log").is_file());
    assert!(!temp.places.run.join("run-lock").exists());
    assert!(!temp.places.data.join("indexes.json").exists());
}

/// Such a file can lie in anything downloaded, also one nobody may read.
#[test]
fn a_file_named_like_a_marker_hides_no_chosen_folder() {
    let temp = Home::new();
    let folder = temp.folder("papers");
    file(&folder.join("old.txt"), b"old content");
    temp.ok(&["folders", "add", name(&folder)]);
    temp.report(&[]);
    let marker = folder.join(jsr_sys::PLACE_MARKER);
    file(&marker, jsr_sys::PlaceKind::Data.marker().as_bytes());
    file(
        &folder.join(jsr_store::MARKER_NAME),
        jsr_store::MARKER_BYTES,
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&marker, fs::Permissions::from_mode(0o000)).unwrap();
    }
    file(&temp.folder("papers/sub").join("fresh.txt"), b"quietstone");
    let output = temp.ok(&["run"]);
    assert!(!output.contains("not walked"), "{output}");
    assert!(
        temp.ok(&["search", "mine", "quietstone"])
            .contains("fresh.txt")
    );
    let marked = temp.folder("marked");
    file(
        &marked.join(jsr_sys::PLACE_MARKER),
        jsr_sys::PlaceKind::Data.marker().as_bytes(),
    );
    temp.ok(&["folders", "add", name(&marked)]);
}

/// An index written with `jsr index` into the folder it reads doesn't read itself.
#[test]
fn an_index_inside_its_own_folder_is_not_read() {
    let temp = Home::new();
    let folder = temp.folder("papers");
    file(&folder.join("a.txt"), b"alpha");
    let index = folder.join("index");
    for _ in 0..2 {
        temp.ok(&["index", name(&folder), name(&index)]);
        assert_eq!(
            paths(&lines(&temp.ok(&["list", name(&index)]))),
            BTreeSet::from(["a.txt".into()])
        );
    }
}

#[test]
fn first_run_is_raced_and_uses_one_registered_index() {
    let temp = Home::new();
    let folder = temp.folder("notes");
    file(&folder.join("note.txt"), b"one");
    temp.ok(&["folders", "add", name(&folder)]);
    jsr_sys::owned::ensure(&temp.places.data, jsr_sys::PlaceKind::Data).unwrap();
    jsr_sys::owned::ensure(&temp.places.run, jsr_sys::PlaceKind::Run).unwrap();
    let hold = jsr_sys::owned::lock(&temp.places.run.join("run-lock"), false).unwrap();
    let busy = temp.jsr(&["run"]);
    assert_eq!(busy.status.code(), Some(3), "{busy:?}");
    assert!(!temp.places.data.join("indexes.json").exists());
    hold.unlock().unwrap();
    let mut first = temp
        .command(&["run"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let second = temp.jsr(&["run"]);
    assert!(matches!(second.status.code(), Some(0 | 3)), "{second:?}");
    let status = first.wait().unwrap();
    assert!(matches!(status.code(), Some(0 | 3)), "{status:?}");
    assert!(status.success() || second.status.success());
    let registry = temp.registry();
    assert_eq!(registry["indexes"].as_array().unwrap().len(), 1);
    let index = temp.places.data.join("index-1");
    assert_eq!(registry["indexes"][0]["number"], 1);
    assert_eq!(registry["indexes"][0]["path"], name(&index));

    // The run place is a sibling of the index on Windows, not a second index.
    let mut expected = BTreeSet::from([index]);
    if cfg!(windows) {
        expected.insert(temp.places.data.join("run"));
    }
    let directories = fs::read_dir(&temp.places.data)
        .unwrap()
        .map(Result::unwrap)
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.path())
        .collect::<BTreeSet<_>>();
    assert_eq!(directories, expected);
    assert_eq!(
        paths(&lines(&temp.ok(&["list", "mine"]))),
        BTreeSet::from(["note.txt".into()])
    );
}

#[test]
fn preexisting_foreign_path_is_untouched_and_a_slot_is_registered_first() {
    let temp = Home::new();
    let folder = temp.folder("notes");
    file(&folder.join("note.txt"), b"safe");
    temp.ok(&["folders", "add", name(&folder)]);
    let foreign = temp.places.index(1);
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("foreign"), b"leave it").unwrap();
    let refused = temp.jsr(&["run"]);
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(fs::read_dir(&temp.places.data).unwrap().count(), 1);
    fs::write(
        temp.places.data.join("justsearch-place"),
        jsr_sys::PlaceKind::Data.marker(),
    )
    .unwrap();
    temp.report(&[]);
    assert_ne!(temp.index(), foreign);
    assert_eq!(fs::read(foreign.join("foreign")).unwrap(), b"leave it");
}

#[test]
fn interruption_recovers_from_registration_and_store_publication() {
    // The test runs the store's existing operation stop even without the
    // test-only place-stop feature. Planted builds cover the earlier moments too.
    let mut phases = vec![
        (None, Some("1")),
        (None, Some("4")),
        (None, Some("10")),
        (None, Some("20")),
    ];
    if cfg!(feature = "planted") {
        phases.extend([
            (Some("run-directory"), None),
            (Some("run-marker-open"), None),
            (Some("data-directory"), None),
            (Some("data-marker-open"), None),
            (Some("data-marked"), None),
            (Some("registered"), None),
        ]);
    }
    for (phase, disk_stop) in phases {
        let temp = Home::new();
        let folder = temp.folder("notes");
        file(&folder.join("note.txt"), b"resumed");
        temp.ok(&["folders", "add", name(&folder)]);
        let mut call = temp.command(&["run", "--small"]);
        if let Some(phase) = phase {
            call.env("JSR_STOP_RUN", phase);
        }
        if let Some(stop) = disk_stop {
            call.args(["--stop-after-disk-ops", stop]);
        }
        let stopped = call.output().unwrap();
        assert_eq!(
            stopped.status.code(),
            Some(99),
            "{phase:?}/{disk_stop:?}: {stopped:?}"
        );
        if phase == Some("registered") || disk_stop.is_some() {
            assert_eq!(temp.registry()["indexes"].as_array().unwrap().len(), 1);
        }
        temp.report(&[]);
        assert_eq!(temp.registry()["indexes"].as_array().unwrap().len(), 1);
        assert_eq!(
            paths(&lines(&temp.ok(&["list", "mine"]))),
            BTreeSet::from(["note.txt".into()])
        );
    }
}

#[test]
fn code_and_plain_text_share_decoding_and_work_in_containers() {
    let temp = Home::new();
    let folder = temp.folder("docs");
    let bytes = b"\xef\xbb\xbffirwood\r\n";
    for f in [
        "example.RS",
        "project.YAML",
        "CMakeLists.txt",
        "README",
        "ref.txt",
    ] {
        file(&folder.join(f), bytes);
    }
    let archive = File::create(folder.join("cases.zip")).unwrap();
    let mut zip = zip::ZipWriter::new(archive);
    zip.start_file("script.PY", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"memberfirwood").unwrap();
    zip.finish().unwrap();
    file(&folder.join("mail.eml"), b"Subject: example\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=Makefile\r\n\r\nmailfirwood\r\n");
    temp.ok(&["folders", "add", name(&folder)]);
    temp.report(&[]);
    let reference = temp.ok(&["text", "mine", "ref.txt"]);
    for f in ["example.RS", "project.YAML", "CMakeLists.txt", "README"] {
        assert_eq!(temp.ok(&["text", "mine", f]), reference);
    }
    assert_eq!(
        paths(&lines(&temp.ok(&[
            "search", "mine", "firwood", "--kind", "code", "--json"
        ]))),
        BTreeSet::from(["example.RS".into(), "CMakeLists.txt".into()])
    );
    assert!(
        temp.ok(&["text", "mine", "cases.zip"])
            .contains("memberfirwood")
    );
    assert!(
        temp.ok(&["text", "mine", "mail.eml"])
            .contains("mailfirwood")
    );
    let chosen = temp.json(&["folders", "--json"]);
    assert_eq!(chosen["working_set"], json!([{"path": name(&folder)}]));
}

#[test]
fn ordinary_path_commands_and_manual_changes_stay_independent_of_settings() {
    let temp = Home::new();
    let folder = temp.folder("notes");
    let other = temp.folder("other");
    file(&folder.join("note.txt"), b"blue");
    file(&other.join("other.txt"), b"red");
    temp.ok(&["folders", "add", name(&folder)]);
    temp.report(&[]);
    let index = temp.index();
    temp.ok(&["index", name(&other), name(&index)]);
    temp.ok(&["drop", name(&folder), name(&index)]);
    temp.ok(&["forget", name(&index)]);
    assert_eq!(
        paths(&lines(&temp.ok(&["list", "mine"]))),
        BTreeSet::from(["other.txt".into()])
    );
    temp.report(&[]);
    assert_eq!(
        paths(&lines(&temp.ok(&["list", "mine"]))),
        BTreeSet::from(["note.txt".into()])
    );
    let literal = PathBuf::from("./mine");
    temp.ok(&["index", name(&other), name(&literal)]);
    assert_eq!(
        paths(&lines(&temp.ok(&["list", name(&literal)]))),
        BTreeSet::from(["other.txt".into()])
    );
}

#[cfg(unix)]
#[test]
fn a_chosen_link_that_now_leads_into_a_place_is_unseen() {
    let temp = Home::new();
    let docs = temp.folder("docs");
    file(&docs.join("old.txt"), b"was visible");
    let choice = temp.root.join("alias");
    std::os::unix::fs::symlink(&docs, &choice).unwrap();
    temp.ok(&["folders", "add", name(&choice)]);
    temp.report(&[]);
    let private = temp.places.data.join("contents");
    fs::create_dir(&private).unwrap();
    file(&private.join("hidden.txt"), b"in a program place");
    fs::remove_file(&choice).unwrap();
    std::os::unix::fs::symlink(&private, &choice).unwrap();
    let output = temp.ok(&["run"]);
    assert!(output.contains("inside a JustSearch place"), "{output}");
    let report: Value = serde_json::from_str(
        output
            .lines()
            .find_map(|line| line.strip_prefix("report "))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(report["folders"][0]["seen"], false);
    assert!(paths(&lines(&temp.ok(&["list", "mine"]))).is_empty());
}

#[test]
fn path_commands_fingerprint_files_over_the_reader_byte_bound() {
    let temp = Home::new();
    let folder = temp.folder("docs");
    let index = temp.root.join("path-index");
    let path = folder.join("large.txt");
    let bounds = ["--bound", "ms=0", "--bound", "file-bytes=1"];
    file(&path, b"initial body");
    temp.ok(&[&["index", name(&folder), name(&index)][..], &bounds].concat());
    let fingerprint = || {
        temp.ok(&["check", name(&index)]);
        let row = lines(&temp.ok(&["list", name(&index)]))
            .into_iter()
            .find(|row| row["path"] == "large.txt")
            .unwrap();
        assert_eq!(row["outcome"], "over file-bytes", "{row}");
        assert!(row["fingerprint"].is_string(), "{row}");
        row["fingerprint"].clone()
    };
    let initial = fingerprint();
    file(&path, b"updated body with a different size");
    temp.ok(&[&["update", name(&index)][..], &bounds].concat());
    assert_ne!(fingerprint(), initial);
}

#[test]
fn an_existing_index_reads_only_the_newly_supported_files() {
    use jsr_engine::{Engine, Options, Place, Summary};
    let temp = Home::new();
    let docs = temp.folder("docs");
    file(&docs.join("native.txt"), b"original");
    let index = temp.root.join("old");
    temp.ok(&["index", name(&docs), name(&index)]);
    {
        let engine = Engine::open(&index, Options::default()).unwrap();
        let mut writer = engine.writer;
        let mut summary =
            Summary::decode(&writer.reader().get(b"summary").unwrap().unwrap()).unwrap();
        for (filename, body) in [
            ("notes.toml", b"configcontent".as_slice()),
            ("script.rs", b"sourcecontent".as_slice()),
        ] {
            file(&docs.join(filename), body);
            let meta = fs::metadata(docs.join(filename)).unwrap();
            let place = Place {
                reader_record: Vec::new(),
                recognition: Default::default(),
                size: meta.len(),
                mtime: meta
                    .modified()
                    .unwrap()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos() as i128,
                kind: "unread-kind".into(),
                outcome: "unread-kind".into(),
                seen: true,
                again: false,
                tries: 0,
                deaths: 0,
                attempt: String::new(),
                attempted_fingerprint: Vec::new(),
                served: None,
                waiting_since: 0,
            };
            let mut key = vec![b'p'];
            key.extend_from_slice(&1u64.to_be_bytes());
            key.push(0);
            key.extend_from_slice(filename.as_bytes());
            writer.put(&key, &place.encode()).unwrap();
            summary.places += 1;
            *summary.outcomes.entry("unread-kind".into()).or_default() += 1;
        }
        writer.put(b"summary", &summary.encode()).unwrap();
        writer.commit().unwrap();
    }
    let output = temp.ok(&["update", name(&index)]);
    let report: Value = serde_json::from_str(
        output
            .lines()
            .find_map(|line| line.strip_prefix("report "))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(report["readers_run"], 2);
    assert_eq!(report["fingerprinted"], 2);
    assert_eq!(
        temp.ok(&["text", name(&index), "script.rs"]),
        "sourcecontent"
    );
    assert_eq!(
        temp.ok(&["text", name(&index), "notes.toml"]),
        "configcontent"
    );
}

// A personal choice remembers the spelling given to folders add, not necessarily
// the verbatim Windows path returned by canonicalize (as used in Home::new).
#[test]
fn personal_filter_accepts_chosen_spelling_and_keeps_each_folder_distinct() {
    let home = Home::new();
    let root = home.folder("selected");
    let other = home.folder("second");
    let child = root.join("docs");
    let single = child.join("same.txt");
    for folder in [&child, &root.join("docs-old"), &other.join("docs")] {
        fs::create_dir_all(folder).unwrap();
        file(&folder.join("same.txt"), b"winterbirch");
    }
    file(&child.join("second.txt"), b"winterbirch");
    // Only its name can find one of these.
    for folder in [&child, &root.join("docs-old")] {
        file(&folder.join("second.psd"), b"");
    }
    let nested = child.join("März");
    fs::create_dir(&nested).unwrap();
    file(&nested.join("Ecke.txt"), b"thunderstorm");
    let ordinary = |path: &Path| name(path).trim_start_matches(r"\\?\").to_string();
    let chosen = ordinary(&root);
    home.ok(&["folders", "add", &chosen]);
    home.ok(&["folders", "add", &ordinary(&other)]);
    home.report(&[]);

    let query = |flag: &str, path: &str, expected: &[&str]| {
        let hits = lines(&home.ok(&[
            "search",
            "mine",
            "winterbirch",
            "--words",
            "--json",
            flag,
            path,
        ]));
        assert_eq!(hits.len(), expected.len(), "scope {path}: {hits:?}");
        assert_eq!(
            paths(&hits),
            expected.iter().map(|s| s.to_string()).collect()
        );
        assert!(hits.iter().all(|hit| hit["folder"] == chosen));
    };
    let both = ["docs/same.txt", "docs/second.txt"];
    query(
        "--in",
        &chosen,
        &["docs/same.txt", "docs/second.txt", "docs-old/same.txt"],
    );
    query("--in", &ordinary(&child), &both);
    query("--in", &ordinary(&child).replace('\\', "/"), &both);
    query("--in", name(&child), &both);
    query("--in", &ordinary(&single), &["docs/same.txt"]);
    query(
        "--in-hex",
        &jsr_engine::hex(ordinary(&single).as_bytes()),
        &["docs/same.txt"],
    );
    #[cfg(windows)]
    query(
        "--in",
        &chosen.to_uppercase(),
        &["docs/same.txt", "docs/second.txt", "docs-old/same.txt"],
    );
    let outside = home.folder("selected-old");
    assert_eq!(
        home.jsr(&[
            "search",
            "mine",
            "winterbirch",
            "--words",
            "--in",
            &ordinary(&outside)
        ])
        .status
        .code(),
        Some(64)
    );
    // Use the recorded spelling on output even if the request used
    // different case. Never include a sibling, prefix collision or other root.
    let by_name = || {
        let docs = ordinary(&root.join("DOCS"));
        let one = ordinary(&child.join("SAME.TXT"));
        let hit = ["docs/same.txt"];
        query("--in", &docs, if cfg!(windows) { &both } else { &[] });
        query("--in", &one, if cfg!(windows) { &hit } else { &[] });
        query(
            "--in-hex",
            &jsr_engine::hex(format!("{docs}/SAME.TXT").as_bytes()),
            if cfg!(windows) { &hit } else { &[] },
        );
        query("--in", &format!("{docs}/SAME"), &[]);
        // The list of names beside the content hits keeps the same limit.
        let named = |scope: &str| {
            let page = home.json(&["search", "mine", "second", "--all", "--json", "--in", scope]);
            let found = page["hits"].as_array().unwrap();
            found
                .iter()
                .map(|hit| hit["path"].as_str().unwrap().to_owned())
                .collect::<BTreeSet<_>>()
        };
        let inside = ["docs/second.psd", "docs/second.txt"].map(str::to_owned);
        let inside = BTreeSet::from(inside);
        assert_eq!(named(&format!("{chosen}/docs")), inside);
        assert_eq!(
            named(&docs),
            if cfg!(windows) {
                inside
            } else {
                BTreeSet::new()
            }
        );
        let nested = |relative: &str| {
            paths(&lines(&home.ok(&[
                "search",
                "mine",
                "thunderstorm",
                "--json",
                "--in",
                &format!("{chosen}/{relative}"),
            ])))
        };
        let expected = BTreeSet::from(["docs/März/Ecke.txt".to_owned()]);
        assert_eq!(nested("docs/März/Ecke.txt"), expected);
        assert_eq!(
            nested("DOCS/MÄRZ/ecke.TXT"),
            if cfg!(windows) {
                expected
            } else {
                BTreeSet::new()
            }
        );
    };
    by_name();
    fs::rename(&root, home.root.join("moved")).unwrap();
    query("--in", &ordinary(&child), &both);
    by_name();
}

#[test]
fn a_folder_left_out_without_its_slash_is_refused_with_what_to_write() {
    let home = Home::new();
    let root = home.folder("papers");
    fs::create_dir_all(root.join("tax").join("Private")).unwrap();
    file(
        &root.join("tax").join("Private").join("a.txt"),
        b"quietwalnut",
    );
    home.ok(&["folders", "add", name(&root)]);
    for entry in ["tax/Private", "tax"] {
        let refused = home.jsr(&["folders", "leave-out", name(&root), entry]);
        assert_eq!(refused.status.code(), Some(64), "{refused:?}");
        let said = String::from_utf8_lossy(&refused.stderr).into_owned();
        assert!(said.contains(&format!("write {entry}/")), "{said}");
    }
    // A name no folder has is a file's, also one that comes later.
    home.ok(&["folders", "leave-out", name(&root), "later.txt"]);
    home.ok(&["folders", "leave-out", name(&root), "tax/Private/"]);
    home.report(&[]);
    let found = home.ok(&["search", "mine", "quietwalnut", "--json"]);
    assert!(!found.contains("{\"path\""), "{found}");
    // A folder with that name taken for a file can still be taken in again.
    home.ok(&["folders", "take-in", name(&root), "tax/Private/"]);
}

#[test]
fn saved_passwords_already_in_an_index_leave_it_on_the_next_check_text_included() {
    let home = Home::new();
    let root = home.folder("thunderbird");
    file(&root.join("profiles.ini"), b"[Profile0]\nPath=m.default\n");
    let profile = root.join("m.default");
    fs::create_dir_all(&profile).unwrap();
    file(
        &profile.join("logins.json"),
        b"{\"hostname\": \"secretwalnut\"}",
    );
    file(
        &profile.join("prefs.js"),
        b"user_pref(\"quietharbour\", 1);",
    );
    let recipes = root.join("Recipes").join("Cookies");
    fs::create_dir_all(&recipes).unwrap();
    file(&recipes.join("Oatmeal.txt"), b"oatmealcrumble with honey");
    home.ok(&["folders", "add", name(&root)]);
    // As before the new default: the person's list did not hold the name.
    home.ok(&["settings", "take-in", "logins.json"]);
    home.report(&[]);
    let found = |q: &str| {
        home.ok(&["search", "mine", q, "--json"])
            .lines()
            .filter(|l| l.starts_with("{\"path\""))
            .count()
    };
    assert_eq!(found("secretwalnut"), 1);
    assert_eq!(found("quietharbour"), 0, "a profile's prefs.js stays out");
    home.ok(&["settings", "leave-out", "logins.json"]);
    home.report(&[]);
    assert_eq!(found("secretwalnut"), 0);
    let text = home.jsr(&["text", "mine", "m.default/logins.json"]);
    assert!(
        !String::from_utf8_lossy(&text.stdout).contains("secretwalnut"),
        "{text:?}"
    );
    assert_eq!(
        found("oatmealcrumble"),
        1,
        "a folder named Cookies is not touched"
    );
}
