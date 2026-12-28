#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../api/tests/data/window_rebuild.rs"]
mod keep_serving;
mod personal_support;
use jsr_store::{Options, disk::RealDisk};
use personal_support::{Home, lines, name, success};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::Arc,
};

fn choose(home: &Home) -> PathBuf {
    let folder = home.folder("notes");
    fs::write(
        folder.join("bridge.txt"),
        b"A railway bridge beside the willow.\n",
    )
    .unwrap();
    fs::write(folder.join("river.txt"), b"The willow beside the river.\n").unwrap();
    home.ok(&["folders", "add", name(&folder)]);
    folder
}

fn indexed() -> (Home, PathBuf) {
    let home = Home::new();
    let docs = choose(&home);
    home.ok(&["run", "--light"]);
    (home, docs)
}

fn save_registry(home: &Home, registry: &Value) {
    fs::write(
        home.places.data.join("indexes.json"),
        serde_json::to_vec(registry).unwrap(),
    )
    .unwrap();
}

// Exercise the real automatic path without compiling a second executable in
// every test run. The separate binary test below uses actual form variants.
fn earlier_search_form(home: &Home) {
    let mut registry = home.registry();
    registry["indexes"][0]["forms"]["engine"] = json!(jsr_engine::PERSONAL_ENGINE_FORM - 1);
    save_registry(home, &registry);
}

fn tree(path: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn add(root: &Path, path: &Path, result: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_path_buf();
            if entry.file_type().unwrap().is_dir() {
                result.insert(relative, None);
                add(root, &path, result);
            } else {
                result.insert(relative, Some(fs::read(path).unwrap()));
            }
        }
    }
    let mut result = BTreeMap::new();
    add(path, path, &mut result);
    result
}

fn bin(home: &Home, exe: &Path, args: &[&str]) -> Command {
    let template = home.command(&[]);
    let mut cmd = Command::new(exe);
    cmd.envs(
        template
            .get_envs()
            .filter_map(|(key, value)| Some((key, value?))),
    )
    .current_dir(&home.root)
    .env("ORT_DISABLE_TELEMETRY", "1")
    .args(args);
    cmd
}

fn refusal(output: Output, reason: &str) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let err = String::from_utf8(output.stderr).unwrap();
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(
        err.contains("A newer version's data is here. This program is older."),
        "{err}"
    );
    assert!(err.contains(reason), "{err}");
    assert!(output.stdout.is_empty());
}

fn words(home: &Home) -> Value {
    let args = ["search", "mine", "-", "--words", "--json"];
    batch(home.command(&args), &args)
}

fn batch(mut command: Command, args: &[&str]) -> Value {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "willow").unwrap();
    lines(&success(child.wait_with_output().unwrap(), args))
        .pop()
        .unwrap()
}

#[test]
fn ordinary_runs_reuse_the_same_index_when_forms_match() {
    let (home, _) = indexed();
    let old = home.index();
    let data = fs::read(home.places.data.join("indexes.json")).unwrap();
    assert_eq!(home.report(&["--light"])["readers_run"], 0);
    assert_eq!(
        fs::read(home.places.data.join("indexes.json")).unwrap(),
        data
    );
    assert_eq!(home.index(), old);
    let sound = home.jsr(&["rebuild", "--light"]);
    assert_eq!(sound.status.code(), Some(1), "{sound:?}");
    assert!(String::from_utf8_lossy(&sound.stderr).contains("is sound"));
    assert!(!home.places.index(2).exists());
}

fn hits(result: &Value) -> Vec<Value> {
    result["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| json!({"path": hit["path"], "score": hit["score"], "lines": hit["lines"]}))
        .collect()
}

fn hide(home: &Home, docs: &Path) -> PathBuf {
    let offline = home.root.join("offline");
    fs::rename(docs, &offline).unwrap();
    fs::write(docs, b"a nondirectory stands for an unreachable root").unwrap();
    offline
}

fn older_commands(home: &Home, path: &Path, reason: &str) {
    let docs = name(path);
    for args in [
        vec!["run", "--light"],
        vec!["rebuild"],
        vec!["search", "mine", "willow"],
        vec!["check", "mine"],
        vec!["state", "--json"],
        vec!["settings", "work", "paused"],
        vec!["folders", "remove", docs],
        vec!["models", "check", "bekko-a8m"],
        vec!["models", "fetch", "bekko-a8m", "--agree"],
        vec!["schedule", "off"],
        vec!["forget", docs],
        vec!["drop", docs, docs],
    ] {
        refusal(home.jsr(&args), reason);
    }
    refusal(
        bin(home, Path::new(env!("CARGO_BIN_EXE_jsr-run")), &["--light"])
            .output()
            .unwrap(),
        reason,
    );
    let mut mcp = home
        .command(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = mcp.stdin.take().unwrap();
        for (id, tool) in ["search", "read", "state"].into_iter().enumerate() {
            writeln!(
                input,
                "{}",
                json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name":tool}})
            )
            .unwrap();
        }
    }
    let output = mcp.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 3, "{text}");
    for line in text.lines() {
        let reply: Value = serde_json::from_str(line).unwrap();
        assert_eq!(reply["result"]["isError"], true);
        assert!(
            reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("search connection again")
        );
    }
}

#[test]
fn older_commands_write_nothing_and_settings_take_precedence() {
    let (home, docs) = indexed();
    let mut registry = home.registry();
    registry["form"] = json!(jsr_api::personal::REGISTRY_FORM + 1);
    save_registry(&home, &registry);
    let before = tree(&home.home());
    older_commands(&home, &docs, "index-refused");
    assert_eq!(tree(&home.home()), before);
    let path = home.places.settings.join("settings.json");
    let mut settings: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    settings["form"] = json!(jsr_settings::FORM + 1);
    fs::write(&path, settings.to_string()).unwrap();
    let before = tree(&home.home());
    older_commands(&home, &docs, "settings-unreadable");
    assert_eq!(tree(&home.home()), before);
}

#[test]
fn a_newer_marker_refuses_direct_open_even_without_a_registry() {
    let (home, _) = indexed();
    let old = home.index();
    let marker = old.join(jsr_store::MARKER_NAME);
    let mut bytes = jsr_store::MARKER_BYTES.to_vec();
    bytes.extend(b"JSSEARCH");
    bytes.extend((jsr_store::SEARCH_FORM + 1).to_le_bytes());
    fs::write(marker, bytes).unwrap();
    fs::remove_file(home.places.data.join("indexes.json")).unwrap();
    let before = tree(&home.home());
    refusal(home.jsr(&["check", name(&old)]), "index-refused");
    refusal(home.jsr(&["run", "--light"]), "index-refused");
    assert_eq!(tree(&home.home()), before);
}

fn newer_marker() -> Vec<u8> {
    let mut bytes = jsr_store::MARKER_BYTES.to_vec();
    bytes.extend(b"JSSEARCH");
    bytes.extend((jsr_store::SEARCH_FORM + 1).to_le_bytes());
    bytes
}

#[test]
fn newer_personal_slots_refuse_even_without_a_matching_registry_entry() {
    for case in [
        "truncated",
        "no-settings",
        "bad-settings",
        "stale",
        "unlisted",
    ] {
        let (home, docs) = indexed();
        let current = home.index();
        let registry = home.places.data.join("indexes.json");
        let settings = home.places.settings.join("settings.json");
        let index = if case == "unlisted" {
            let other = home.places.index(2);
            fs::create_dir(&other).unwrap();
            other
        } else {
            current.clone()
        };
        fs::write(index.join(jsr_store::MARKER_NAME), newer_marker()).unwrap();
        match case {
            "stale" => {
                let mut value = home.registry();
                value["indexes"][0]["path"] = json!(home.places.index(999));
                save_registry(&home, &value);
            }
            "truncated" | "no-settings" | "bad-settings" => fs::write(&registry, "{").unwrap(),
            _ => {}
        }
        if case == "no-settings" {
            fs::remove_file(settings).unwrap();
        } else if case == "bad-settings" {
            fs::write(settings, r#"{"form":1,"change":false}"#).unwrap();
        }
        let other = home.folder("other");
        let before = tree(&home.home());
        for args in [
            &["state", "--json"][..],
            &["run", "--light"],
            &["folders", "add", name(&other)],
        ] {
            let output = home.jsr(args);
            assert_eq!(tree(&home.home()), before, "{case} {args:?} wrote files");
            assert_eq!(output.status.code(), Some(1), "{case} {args:?}");
            refusal(output, "index-refused");
        }
        older_commands(&home, &docs, "index-refused");
        for args in [
            &["search", "mine", "-", "--json"][..],
            &["search", "mine", "-", "--all", "--json"],
            &["names", "mine", "-"],
            &["text", "--json", "mine", "bridge.txt"],
            &["text", "--json", "--jump", "0:0:1", "mine", "bridge.txt"],
        ] {
            let output = home.jsr(args);
            assert_eq!(output.status.code(), Some(1), "{case} {args:?}");
            // A names batch also repeats its refusal for a person.
            assert!(args[0] == "names" || output.stderr.is_empty(), "{output:?}");
            let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(reply["error"]["kind"], "other-form", "{reply}");
            let message = reply["error"]["message"].as_str().unwrap();
            assert!(message.contains(jsr_store::NEWER_DATA), "{reply}");
            assert!(message.contains("index-refused"), "{reply}");
        }
        refusal(home.jsr(&["check", name(&index)]), "index-refused");
        if case == "unlisted" {
            home.ok(&["check", name(&current)]);
        }
        assert_eq!(tree(&home.home()), before);
    }
}

#[test]
fn a_live_mcp_connection_refuses_when_a_newer_personal_slot_appears() {
    use std::io::{BufRead, BufReader};

    let (home, _) = indexed();
    let mut child = home
        .command(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut call = |tool: &str, arguments: Value| {
        writeln!(
            input,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": tool, "arguments": arguments}})
        )
        .unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let before_reply = call("search", json!({"question": "willow", "mode": "words"}));
    let new = home.places.index(2);
    fs::create_dir(&new).unwrap();
    fs::write(new.join(jsr_store::MARKER_NAME), newer_marker()).unwrap();
    let before = tree(&home.home());
    let replies = [
        call("search", json!({"question": "willow", "mode": "words"})),
        call("read", json!({"path": "bridge.txt"})),
        call("state", json!({})),
    ];
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(
        before_reply["result"]["isError"].is_null(),
        "{before_reply}"
    );
    assert!(before_reply["result"]["content"][0]["text"].is_string());
    for reply in replies {
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        let message = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(message.contains(jsr_store::NEWER_DATA), "{reply}");
        assert!(message.contains("search connection again"), "{reply}");
    }
    assert_eq!(tree(&home.home()), before);
}

#[test]
fn a_pinned_personal_batch_rechecks_forms_between_questions() {
    pinned_batch(
        &["search", "mine", "-", "--words", "--json"],
        "willow",
        Some(2),
    );
}

#[test]
fn a_pinned_discovery_batch_rechecks_forms_between_questions() {
    pinned_batch(&["search", "mine", "-", "--all", "--json"], "willow", None);
}

#[test]
fn a_pinned_names_batch_rechecks_forms_between_questions() {
    pinned_batch(&["names", "mine", "-"], "bridge", Some(1));
}

fn pinned_batch(args: &[&str], question: &str, expected: Option<usize>) {
    use std::io::{BufRead, BufReader};

    let (home, _) = indexed();
    let mut child = home
        .command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ask = || {
        writeln!(input, "{question}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let initial = ask();
    let new = home.places.index(2);
    fs::create_dir(&new).unwrap();
    fs::write(new.join(jsr_store::MARKER_NAME), newer_marker()).unwrap();
    let before = tree(&home.home());
    let refused = ask();
    drop(input);
    let finished = child.wait_with_output().unwrap();
    assert_eq!(finished.status.code(), Some(1));
    assert!(
        args[0] == "names" || finished.stderr.is_empty(),
        "{finished:?}"
    );
    let found = hits(&initial).len();
    assert!(found > 0, "{initial}");
    assert!(expected.is_none_or(|count| count == found), "{initial}");
    assert_eq!(refused["error"]["kind"], "other-form", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains(jsr_store::NEWER_DATA),
        "{refused}"
    );
    assert_eq!(tree(&home.home()), before);
}

#[test]
fn the_slot_guard_keeps_current_damage_and_ignores_unrelated_names() {
    let (home, _) = indexed();
    let index = home.index();
    for unrelated in ["index-0", "index-02", "index-2-backup"] {
        let unrelated = home.places.data.join(unrelated);
        fs::create_dir(&unrelated).unwrap();
        fs::write(unrelated.join(jsr_store::MARKER_NAME), newer_marker()).unwrap();
    }
    let registry = home.places.data.join("indexes.json");
    fs::write(&registry, "{").unwrap();
    let before = tree(&home.home());
    let indexed_bytes = tree(&index);
    let state = home.json(&["state", "--json"]);
    assert_eq!(state["settings"]["found"], "ok");
    assert_eq!(state["index"]["found"], "damaged");
    assert_eq!(tree(&home.home()), before);
    let output = home.jsr(&["run", "--light"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("EOF while parsing an object"), "{message}");
    assert_eq!(tree(&index), indexed_bytes);
    home.ok(&["check", name(&index)]);
}

#[cfg(unix)]
#[test]
fn the_slot_guard_does_not_follow_directory_or_marker_links() {
    use std::os::unix::fs::symlink;

    let (home, _) = indexed();
    let elsewhere = home.folder("elsewhere");
    let marker = elsewhere.join(jsr_store::MARKER_NAME);
    fs::write(&marker, newer_marker()).unwrap();
    symlink(&elsewhere, home.places.index(2)).unwrap();
    let third = home.places.index(3);
    fs::create_dir(&third).unwrap();
    symlink(&marker, third.join(jsr_store::MARKER_NAME)).unwrap();
    home.ok(&["state", "--json"]);
    home.ok(&["run", "--light"]);
    assert_eq!(fs::read(marker).unwrap(), newer_marker());
}

#[cfg(unix)]
#[test]
fn a_registered_slot_spelling_cannot_hide_a_directory_link() {
    use std::os::unix::fs::symlink;

    let (home, docs) = indexed();
    let slot = home.index();
    let outside = home.root.join("separate-index");
    let mut registry = home.registry();
    registry["indexes"][0]["path"] = json!(slot.join("."));
    save_registry(&home, &registry);
    home.ok(&["check", "mine"]);
    fs::rename(&slot, &outside).unwrap();
    symlink(&outside, &slot).unwrap();
    fs::write(
        docs.join("bridge.txt"),
        b"An updated note for the old program.",
    )
    .unwrap();
    let before = tree(&outside);
    let run = home.jsr(&["run", "--light"]);
    assert_eq!(tree(&outside), before, "the run changed the linked index");
    for output in [run, home.jsr(&["check", "mine"])] {
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("expected an index folder"), "{message}");
    }
}

#[test]
fn an_index_whose_home_was_renamed_is_read_where_it_is_now() {
    let (home, docs) = indexed();
    let old = home.root.join("before").join("index-1");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("mine.txt"), b"another folder of the same name").unwrap();
    let recorded = |path: &Path| {
        let mut registry = home.registry();
        registry["indexes"][0]["path"] = json!(path);
        save_registry(&home, &registry);
    };
    let there = tree(&old);
    recorded(&old);
    let state = home.json(&["state", "--json"]);
    assert_eq!(state["index"]["found"], "ok");
    home.ok(&["check", "mine"]);
    fs::write(docs.join("later.txt"), b"A heron on the weir.\n").unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(home.json(&["state", "--json"])["files"]["listed"], 3);
    assert_eq!(tree(&old), there, "the old place was touched");

    // Another number, another name, or no index here: the record is no guide to one.
    for path in [
        home.root.join("before").join("index-2"),
        home.root.join("before").join("notes"),
    ] {
        recorded(&path);
        let state = home.json(&["state", "--json"]);
        assert_eq!(state["index"]["found"], "damaged", "{path:?}");
    }
    recorded(&old);
    fs::rename(home.places.index(1), home.root.join("away")).unwrap();
    let state = home.json(&["state", "--json"]);
    assert_eq!(state["index"]["found"], "damaged");
    assert_eq!(tree(&old), there);
}

#[test]
#[ignore = "requires older and raised search-form executables"]
fn an_older_build_refuses_a_real_unlisted_newer_index() {
    let older = PathBuf::from(std::env::var_os("JSR_STEP9_OLDER").unwrap());
    let newer = PathBuf::from(std::env::var_os("JSR_STEP9_SEARCH").unwrap());
    let old_home = Home::new();
    let new_home = Home::new();
    for (home, exe) in [(&old_home, &older), (&new_home, &newer)] {
        let notes = home.folder("notes");
        fs::write(notes.join("bridge.txt"), b"Willow").unwrap();
        for args in [&["folders", "add", name(&notes)][..], &["run", "--light"]] {
            success(bin(home, exe, args).output().unwrap(), args);
        }
    }
    let older_index = old_home.index();
    let newer_index = new_home.index();
    let unlisted = old_home.places.index(2);
    fs::rename(&newer_index, &unlisted).unwrap();
    let before = tree(&old_home.home());
    let other = old_home.folder("other");
    for args in [
        &["state", "--json"][..],
        &["run", "--light"],
        &["folders", "add", name(&other)],
    ] {
        refusal(
            bin(&old_home, &older, args).output().unwrap(),
            "index-refused",
        );
        assert_eq!(tree(&old_home.home()), before);
    }
    let args = ["check", name(&older_index)];
    success(bin(&old_home, &older, &args).output().unwrap(), &args);
    refusal(
        bin(&old_home, &older, &["check", name(&unlisted)])
            .output()
            .unwrap(),
        "index-refused",
    );
    assert_eq!(tree(&old_home.home()), before);
    fs::rename(unlisted, newer_index).unwrap();
    let args = ["check", "mine"];
    success(bin(&new_home, &newer, &args).output().unwrap(), &args);
}

/// Whether the index in use is this one, sound and the only one registered.
fn settled(home: &Home, number: u64) {
    let registry = home.registry();
    assert_eq!(registry["indexes"].as_array().unwrap().len(), 1);
    assert_eq!(registry["indexes"][0]["number"], number);
    home.ok(&["check", "mine"]);
}

/// The index folders `jsr state` says nothing uses any more.
fn unused(home: &Home) -> Value {
    let state = home.json(&["state", "--json"]);
    state["index"]["unused_folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|folder| folder["path"].clone())
        .collect()
}

#[test]
fn a_changed_format_starts_a_new_index_from_the_files() {
    for changed in ["registry", "marker", "rows", "commit-", "run-", "words"] {
        let (home, _) = indexed();
        let old = home.index();
        let before = words(&home);
        let extension = json!({"future": [true, null, {"another": 11}]});
        let mut registry = home.registry();
        registry["extension"] = extension.clone();
        registry["model_consents"] = json!([extension.clone()]);
        save_registry(&home, &registry);
        match changed {
            "registry" => earlier_search_form(&home),
            "marker" => {
                let mut bytes = jsr_store::MARKER_BYTES.to_vec();
                bytes.extend(b"JSSEARCH");
                bytes.extend((jsr_store::SEARCH_FORM - 1).to_le_bytes());
                fs::write(old.join(jsr_store::MARKER_NAME), bytes).unwrap();
            }
            "commit-" => stored_form(&old, changed, jsr_store::COMMIT_FORM - 1),
            "run-" => stored_form(&old, changed, jsr_store::RUN_FORM - 1),
            "words" => {
                let mut words = b"JSRWI002".to_vec();
                words.extend([0; 256]);
                let mut writer =
                    jsr_store::Writer::open(Arc::new(RealDisk::new(&old)), Options::default())
                        .unwrap();
                writer.add_piece("older-words", &words).unwrap();
                writer.commit().unwrap();
            }
            _ => {
                let mut writer =
                    jsr_store::Writer::open(Arc::new(RealDisk::new(&old)), Options::default())
                        .unwrap();
                let form = jsr_engine::PERSONAL_ENGINE_FORM - 1;
                writer.put(b"engine-form", &form.to_le_bytes()).unwrap();
                writer.commit().unwrap();
            }
        }
        let kept = tree(&old);
        let output = home.ok(&["run", "--light"]);
        assert!(output.contains("new index: its format changed"), "{output}");
        assert!(output.contains(r#""readers_run":2"#), "{output}");
        assert!(
            output.contains(&format!(
                "is removed once the new one is a week old and has everything: {}",
                name(&old)
            )),
            "{output}"
        );
        assert_eq!(tree(&old), kept);
        settled(&home, 2);
        let registry = home.registry();
        assert_eq!(registry["extension"], extension);
        assert_eq!(registry["model_consents"][0], extension);
        let after = words(&home);
        assert_eq!(after["covers"], before["covers"]);
        assert_eq!(hits(&after), hits(&before));
        let journal = fs::read_to_string(home.places.run.join("journal.log")).unwrap();
        assert!(
            journal.contains(r#" new_index="its format changed""#),
            "{journal}"
        );
        let state = home.json(&["state", "--json"]);
        assert_eq!(state["index"]["made_again_because"], "its format changed");
        assert_eq!(unused(&home), json!([name(&old)]));
        assert_eq!(home.report(&["--light"])["readers_run"], 0);
        settled(&home, 2);
        assert_eq!(tree(&old), kept);
        fs::remove_dir_all(&old).unwrap();
        assert_eq!(unused(&home), json!([]));
        settled(&home, 2);
    }
}

#[test]
fn jsr_rebuild_makes_a_damaged_index_again() {
    for damaged in ["piece-", "commit-"] {
        let (home, _) = indexed();
        let old = home.index();
        let file = fs::read_dir(&old)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let name = path.file_name().unwrap().to_string_lossy();
                name.starts_with(damaged)
            })
            .max()
            .unwrap();
        fs::write(file, b"damaged").unwrap();
        assert_eq!(home.jsr(&["check", "mine"]).status.code(), Some(2));
        let output = home.ok(&["rebuild", "--light"]);
        assert!(output.contains("new index: you asked for it"), "{output}");
        settled(&home, 2);
        assert_eq!(hits(&words(&home)).len(), 2);
        let again = home.jsr(&["rebuild", "--light"]);
        assert_eq!(again.status.code(), Some(1), "{again:?}");
        settled(&home, 2);
    }
}

/// The word pieces have a form of their own, which no other recorded form speaks for.
#[test]
fn jsr_rebuild_refuses_words_of_a_newer_form() {
    let (home, _) = indexed();
    let old = home.index();
    let mut words = b"JSRWI999".to_vec();
    words.extend([0; 256]);
    let mut writer =
        jsr_store::Writer::open(Arc::new(RealDisk::new(&old)), Options::default()).unwrap();
    writer.add_piece("newer-words", &words).unwrap();
    writer.commit().unwrap();
    drop(writer);
    let kept = tree(&old);
    for args in [
        &["rebuild", "--light"][..],
        &["run", "--light"],
        &["search", "mine", "willow"],
    ] {
        refusal(home.jsr(args), "index-refused");
        assert_eq!(tree(&old), kept, "{args:?}");
    }
    assert_eq!(home.index(), old);
}

#[cfg(feature = "planted")]
#[test]
fn an_index_without_a_commit_answers_nothing() {
    let (home, _) = indexed();
    earlier_search_form(&home);
    ended(&home, "index-opened");
    let new = home.index();
    assert!(new.join(jsr_store::MARKER_NAME).is_file());
    for args in [
        &["search", "mine", "willow", "--words"][..],
        &["names", "mine", "bridge"],
        &["check", "mine"],
        &["list", "mine"],
    ] {
        let output = home.jsr(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(said.contains("no personal index yet"), "{args:?}: {said}");
    }
    assert_eq!(home.json(&["state", "--json"])["index"]["found"], "none");
    home.ok(&["run", "--light"]);
    settled(&home, 2);
    assert_eq!(hits(&words(&home)).len(), 2);
}

/// Files that could not be read during a replacement come back with their drive.
#[test]
fn a_replacement_without_a_drive_finds_its_files_when_it_returns() {
    let (home, docs) = indexed();
    let before = hits(&words(&home));
    earlier_search_form(&home);
    let offline = hide(&home, &docs);
    home.ok(&["run", "--light"]);
    home.ok(&["run", "--light"]);
    assert_eq!(hits(&words(&home)).len(), 0);
    let state = home.json(&["state", "--json"]);
    assert_eq!(state["folders"][0]["look"], "not-seen", "{state}");
    fs::remove_file(&docs).unwrap();
    fs::rename(offline, &docs).unwrap();
    home.ok(&["run", "--light"]);
    settled(&home, 2);
    assert_eq!(hits(&words(&home)), before);
}

/// Whatever stands beside the index in use stays as it is, and `jsr state` names what looks
/// like an index.
#[test]
fn a_replacement_leaves_every_other_folder_alone() {
    let (home, docs) = indexed();
    let old = home.index();
    let other = home.places.index(2);
    let named = home.places.data.join("from-last-year");
    home.ok(&["index", name(&docs), name(&other)]);
    home.ok(&["index", name(&docs), name(&named)]);
    let notes = home.places.data.join("notes");
    fs::create_dir(&notes).unwrap();
    fs::write(notes.join("letter.txt"), b"not an index").unwrap();
    fs::write(old.join("letter.txt"), b"not an index file").unwrap();
    earlier_search_form(&home);
    let all = || [&old, &other, &named, &notes].map(|path| tree(path));
    let kept = all();
    home.ok(&["run", "--light"]);
    assert_eq!(home.index(), home.places.index(3));
    assert_eq!(all(), kept);
    assert_eq!(hits(&words(&home)).len(), 2);
    home.ok(&["run", "--light"]);
    assert_eq!(all(), kept);
    assert_eq!(
        unused(&home),
        json!([name(&named), name(&old), name(&other)])
    );
}

/// Lists of replaced indexes were once a reason to remove folders. Whoever wrote them, they
/// are kept as unknown fields and nothing they name is touched.
#[test]
fn recorded_replacements_in_the_registry_remove_nothing() {
    let (home, docs) = indexed();
    let old = home.index();
    let other = home.places.index(2);
    home.ok(&["index", name(&docs), name(&other)]);
    let replaced = json!([{"number": 2, "created": true}]);
    let marked = json!([{"number": 2, "marker": "00"}]);
    let mut registry = home.registry();
    registry["replaced"] = replaced.clone();
    registry["replaced_indexes"] = marked.clone();
    save_registry(&home, &registry);
    let kept = [tree(&old), tree(&other)];
    earlier_search_form(&home);
    for _ in 0..2 {
        home.ok(&["run", "--light"]);
        assert_eq!(home.index(), home.places.index(3));
        assert_eq!([tree(&old), tree(&other)], kept);
        assert_eq!(home.registry()["replaced"], replaced);
        assert_eq!(home.registry()["replaced_indexes"], marked);
    }
    assert_eq!(hits(&words(&home)).len(), 2);
}

#[cfg(all(unix, feature = "planted"))]
#[test]
fn a_link_in_the_place_of_the_old_folder_is_not_followed() {
    use std::os::unix::fs::symlink;
    let (home, _) = indexed();
    let old = home.index();
    earlier_search_form(&home);
    ended(&home, "replace-registered");
    let outside = home.root.join("elsewhere");
    fs::rename(&old, &outside).unwrap();
    symlink(&outside, &old).unwrap();
    let kept = tree(&outside);
    home.ok(&["run", "--light"]);
    assert_eq!(tree(&outside), kept);
    assert_eq!(fs::read_link(&old).unwrap(), outside);
    assert_eq!(hits(&words(&home)).len(), 2);
}

#[cfg(feature = "planted")]
fn ended(home: &Home, stage: &str) {
    let output = home
        .command(&["run", "--light"])
        .env("JSR_STOP_RUN", stage)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(99), "{stage}: {output:?}");
}

#[cfg(feature = "planted")]
#[test]
fn a_replacement_stopped_anywhere_is_finished_by_the_next_run() {
    for stage in ["replace-before-registry", "replace-registered", "committed"] {
        let (home, _) = indexed();
        let old = home.index();
        let before = words(&home);
        let intact = tree(&old);
        earlier_search_form(&home);
        ended(&home, stage);
        match stage {
            "replace-before-registry" => assert_eq!(home.index(), old),
            _ => assert_eq!(home.index(), home.places.index(2)),
        }
        if stage == "replace-registered" {
            let state = home.json(&["state", "--json"]);
            assert_eq!(state["index"]["found"], "none");
            assert_eq!(unused(&home), json!([name(&old)]));
            // The old index's looks say nothing about the new one.
            assert_eq!(state["folders"][0]["look"], "never", "{state}");
            let search = home.jsr(&["search", "mine", "willow", "--words"]);
            assert_eq!(search.status.code(), Some(1));
        }
        home.ok(&["run", "--light"]);
        settled(&home, 2);
        assert_eq!(hits(&words(&home)), hits(&before), "{stage}");
        assert_eq!(tree(&old), intact, "{stage}");
    }
}

#[test]
fn an_open_assistant_connection_moves_on_to_the_new_index() {
    use std::io::{BufRead, BufReader};
    let (home, docs) = indexed();
    let mut child = home
        .command(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ask = || {
        writeln!(
            input,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params":
                {"name": "search", "arguments": {"question": "willow", "mode": "words"}}})
        )
        .unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert!(reply["result"]["isError"].is_null(), "{reply}");
        reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(ask().contains("river.txt"));
    fs::write(docs.join("grove.txt"), b"A willow grove.\n").unwrap();
    earlier_search_form(&home);
    home.ok(&["run", "--light"]);
    assert!(ask().contains("grove.txt"));
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[cfg(unix)]
#[test]
fn a_search_batch_open_during_a_replacement_never_answers_wrongly() {
    use std::io::{BufRead, BufReader};
    let (home, _) = indexed();
    let mut child = home
        .command(&["search", "mine", "-", "--words", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |question: &str| {
        writeln!(input, "{question}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    assert_eq!(hits(&ask("willow")).len(), 2);
    earlier_search_form(&home);
    home.ok(&["run", "--light"]);
    for (question, count) in [("willow", 2), ("bridge", 1)] {
        let reply = ask(question);
        if reply["error"].is_null() {
            assert_eq!(hits(&reply).len(), count, "{reply}");
        }
    }
    drop(input);
    child.wait().unwrap();
    assert_eq!(hits(&words(&home)).len(), 2);
}

#[cfg(feature = "test-new-search")]
#[test]
#[ignore = "requires the older executable and three feature variants"]
fn compiled_programs_replace_forward_and_refuse_in_the_opposite_direction() {
    let older = PathBuf::from(std::env::var_os("JSR_STEP9_OLDER").unwrap());
    let search = PathBuf::from(std::env::var_os("JSR_STEP9_SEARCH").unwrap());
    let settings = PathBuf::from(std::env::var_os("JSR_STEP9_SETTINGS").unwrap());
    let both = PathBuf::from(std::env::var_os("JSR_STEP9_BOTH").unwrap());
    let home = Home::new();
    let docs = home.folder("mixed");
    fs::write(docs.join("bridge.txt"), b"The bridge over the willow.\n").unwrap();
    let run = |exe: &Path, args: &[&str]| success(bin(&home, exe, args).output().unwrap(), args);
    run(&older, &["folders", "add", name(&docs)]);
    run(&older, &["run", "--light"]);
    let old = home.index();
    // Raised settings alone change neither the index nor the saved settings.
    let original = fs::read(home.places.settings.join("settings.json")).unwrap();
    run(&settings, &["run", "--light"]);
    assert_eq!(home.index(), old);
    assert_eq!(
        fs::read(home.places.settings.join("settings.json")).unwrap(),
        original
    );
    let kept = tree(&old);
    run(&search, &["run", "--light"]);
    assert_eq!(tree(&old), kept);
    assert_eq!(home.index(), home.places.index(2));
    let before = tree(&home.home());
    for args in [&["run", "--light"][..], &["rebuild", "--light"]] {
        refusal(bin(&home, &older, args).output().unwrap(), "index-refused");
        assert_eq!(tree(&home.home()), before);
    }
    run(&search, &["check", "mine"]);
    run(&both, &["settings", "pace", "full"]);
    let before = tree(&home.home());
    refusal(
        bin(&home, &search, &["run", "--light"]).output().unwrap(),
        "settings-unreadable",
    );
    assert_eq!(tree(&home.home()), before);
}

#[test]
fn changing_an_enclosing_choice_preserves_the_offline_child() {
    for widen in [true, false] {
        let home = Home::new();
        let outer = home.folder("outer");
        let child = home.folder("outer/C");
        let sibling = home.folder("outer/C2");
        let kept = child.join("kept.txt");
        fs::write(&kept, "A willow beside the original bridge.").unwrap();
        fs::write(child.join("excluded.txt"), "A willow to leave out.").unwrap();
        fs::write(sibling.join("other.txt"), "A willow in the sibling.").unwrap();
        home.ok(&["folders", "add", name(&child)]);
        if !widen {
            home.ok(&["folders", "add", name(&outer)]);
        }
        home.ok(&["run", "--light"]);
        let index = home.index();
        let expected = hits(&words(&home))
            .into_iter()
            .find(|hit| hit["path"] == if widen { "kept.txt" } else { "C/kept.txt" })
            .unwrap();
        if widen {
            home.ok(&["folders", "add", name(&outer)]);
        } else {
            home.ok(&["folders", "remove", name(&outer)]);
        }
        home.ok(&["folders", "leave-out", name(&child), "excluded.txt"]);
        let offline = hide(&home, &outer);
        assert_eq!(home.report(&["--light"])["readers_run"], 0);
        let got = words(&home);
        let found = hits(&got);
        assert_eq!(found.len(), 1, "widen={widen}: {got}");
        let relative = if widen { "C/kept.txt" } else { "kept.txt" };
        let root = if widen { &outer } else { &child };
        assert_eq!(found[0]["path"], relative);
        assert!(
            home.ok(&["text", "mine", name(root), relative])
                .contains("original bridge")
        );
        assert_eq!(found[0]["lines"], expected["lines"]);
        assert_eq!(got["covers"]["listed"], 1);
        let state = home.json(&["state", "--json"]);
        assert_eq!(state["folders"][0]["look"], "not-seen");

        fs::remove_file(&outer).unwrap();
        fs::rename(offline, &outer).unwrap();
        home.ok(&["run", "--light"]);
        assert_eq!(hits(&words(&home)).len(), if widen { 2 } else { 1 });
        assert_eq!(home.index(), index);
        home.ok(&["check", "mine"]);
    }
}

#[cfg(all(feature = "planted", target_os = "linux", target_arch = "x86_64"))]
#[test]
fn changing_an_enclosing_choice_keeps_the_offline_childs_vectors() {
    let home = Home::new();
    let programs = home.fixture_model();
    let embed = programs.join("jsr-embed");
    let program = |text: &str| {
        fs::write(&embed, text).unwrap();
        personal_support::runnable::make_runnable(&embed, 0o700);
    };
    program(include_str!("data/mcp_model.py"));
    let outer = home.folder("outer");
    let child = home.folder("outer/C");
    fs::write(child.join("kept.txt"), "A willow beside a railway bridge.").unwrap();
    home.ok(&["folders", "add", name(&child)]);
    let path = std::env::join_paths([&programs, Path::new("/usr/bin"), Path::new("/bin")]).unwrap();
    let command = |args: &[&str]| {
        let mut command = home.model_command(&programs, args);
        command.env("PATH", &path).env("LANG", "C");
        command
    };
    success(command(&["run"]).output().unwrap(), &["run"]);
    assert_eq!(words(&home)["covers"]["vectors"], 1);
    home.ok(&["folders", "add", name(&outer)]);
    let _offline = hide(&home, &outer);
    program("#!/bin/sh\ntouch \"${0%/*}/embed-called\"\nexit 97\n");
    success(
        command(&["run", "--light"]).output().unwrap(),
        &["run", "--light"],
    );
    assert!(!programs.join("embed-called").exists());
    let moved = words(&home);
    assert_eq!(moved["covers"]["vectors"], 1, "{moved}");
    assert_eq!(hits(&moved)[0]["path"], "C/kept.txt", "{moved}");
    program(include_str!("data/mcp_model.py"));
    let args = ["search", "mine", "-", "--meaning", "--json"];
    let found = batch(command(&args), &args);
    assert_eq!(hits(&found)[0]["path"], "C/kept.txt", "{found}");
    home.ok(&["check", "mine"]);
}

#[cfg(unix)]
#[test]
fn a_proven_absence_follows_its_linked_root_when_the_parent_goes_offline() {
    use std::os::unix::fs::symlink;
    let home = Home::new();
    let outer = home.folder("outer");
    let child = home.folder("outer/C");
    let alias = home.root.join("alias");
    symlink(&child, &alias).unwrap();
    fs::write(child.join("removed.txt"), "A willow that has gone.").unwrap();
    fs::write(
        child.join("kept.txt"),
        "A willow with the original wording.",
    )
    .unwrap();
    home.ok(&["folders", "add", name(&alias)]);
    home.ok(&["run", "--light"]);
    fs::remove_file(child.join("removed.txt")).unwrap();
    fs::write(child.join("kept.txt"), "A willow with the latest wording.").unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(home.json(&["state", "--json"])["files"]["listed"], 1);

    home.ok(&["folders", "add", name(&outer)]);
    let offline = hide(&home, &outer);
    for _ in 0..2 {
        assert_eq!(home.report(&["--light"])["readers_run"], 0);
        let result = words(&home);
        let found = hits(&result);
        assert_eq!(result["covers"]["listed"], 1, "{result}");
        assert_eq!(found.len(), 1, "{result}");
        assert_eq!(found[0]["path"], "C/kept.txt");
        assert!(
            home.ok(&["text", "mine", name(&outer), "C/kept.txt"])
                .contains("latest wording")
        );
    }
    fs::remove_file(&outer).unwrap();
    fs::rename(offline, &outer).unwrap();
    home.ok(&["run", "--light"]);
    assert_eq!(hits(&words(&home)).len(), 1);
    home.ok(&["check", "mine"]);
}

#[test]
fn a_regular_file_at_a_chosen_directory_is_only_listed_under_its_parent() {
    let home = Home::new();
    let outer = home.folder("outer");
    let child = home.folder("outer/child.txt");
    home.ok(&["folders", "add", name(&child)]);
    let offline = hide(&home, &child);
    fs::write(&child, "A willow in the regular file.").unwrap();

    home.ok(&["folders", "add", name(&outer)]);
    home.ok(&["run", "--light"]);
    assert_eq!(hits(&words(&home))[0]["path"], "child.txt");
    home.ok(&["folders", "remove", name(&outer)]);
    home.ok(&["run", "--light"]);
    let narrowed = words(&home);
    assert_eq!(narrowed["covers"]["listed"], 0, "{narrowed}");
    assert!(hits(&narrowed).is_empty(), "{narrowed}");
    let state = home.json(&["state", "--json"]);
    assert_eq!(state["folders"][0]["look"], "not-seen", "{state}");

    home.ok(&["folders", "add", name(&outer)]);
    home.ok(&["run", "--light"]);
    let found = hits(&words(&home));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["path"], "child.txt");
    fs::remove_file(&child).unwrap();
    fs::rename(offline, &child).unwrap();
    fs::write(child.join("kept.txt"), "A willow in the directory.").unwrap();
    home.ok(&["run", "--light"]);
    let found = hits(&words(&home));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["path"], "child.txt/kept.txt");
    home.ok(&["check", "mine"]);
}

#[test]
fn malformed_registry_headers_keep_the_baseline_state_diagnosis() {
    for form in [Value::Null, json!(0), json!("1")] {
        let (home, _) = indexed();
        let mut registry = home.registry();
        if form.is_null() {
            registry.as_object_mut().unwrap().remove("form");
        } else {
            registry["form"] = form.clone();
        }
        save_registry(&home, &registry);
        let saved = tree(&home.home());
        let output = home.jsr(&["state", "--json"]);
        let state: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(state["index"]["found"], "other-form", "{form}");
        assert!(output.status.success());
        assert_eq!(tree(&home.home()), saved);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn known_numbered_markers_refuse_without_listing_the_data_parent() {
    use std::os::unix::fs::PermissionsExt;

    for case in ["registered", "other", "damaged", "absent", "supported"] {
        let (home, _) = indexed();
        let data = &home.places.data;
        let current = home.index();
        let other = home.places.index(2);
        let marker_path = if case == "other" {
            fs::create_dir(&other).unwrap();
            let mut registry = home.registry();
            let mut slot = registry["indexes"][0].clone();
            slot["number"] = json!(2);
            slot["path"] = json!(other);
            registry["indexes"].as_array_mut().unwrap().push(slot);
            save_registry(&home, &registry);
            other.join(jsr_store::MARKER_NAME)
        } else {
            current.join(jsr_store::MARKER_NAME)
        };
        match case {
            "damaged" => fs::write(data.join("indexes.json"), "{").unwrap(),
            "absent" => fs::remove_file(data.join("indexes.json")).unwrap(),
            _ => {}
        }
        if case != "supported" {
            fs::write(&marker_path, newer_marker()).unwrap();
        }
        let before = tree(&home.home());
        let permissions = data.metadata().unwrap().permissions();
        fs::set_permissions(data, fs::Permissions::from_mode(0o300)).unwrap();
        let listing = fs::read_dir(data);
        let marker = fs::read(&marker_path);
        let output = home.jsr(&["settings", "pace", "full"]);
        fs::set_permissions(data, permissions).unwrap();
        assert_eq!(
            listing.unwrap_err().kind(),
            std::io::ErrorKind::PermissionDenied
        );
        if case == "supported" {
            success(output, &["settings", "pace", "full"]);
        } else {
            assert_eq!(marker.unwrap(), newer_marker());
            refusal(output, "index-refused");
            assert_eq!(tree(&home.home()), before, "{case} wrote files");
        }
    }
}

#[cfg(target_os = "linux")]
fn try_settings_with_unlistable_directory(home: &Home, directory: &Path, marker: &Path) -> Output {
    use std::os::unix::fs::PermissionsExt;

    let expected = fs::read(marker).unwrap();
    let permissions = directory.metadata().unwrap().permissions();
    fs::set_permissions(directory, fs::Permissions::from_mode(0o300)).unwrap();
    let listing = fs::read_dir(directory);
    let readable = fs::read(marker);
    let output = home.jsr(&["settings", "pace", "full"]);
    fs::set_permissions(directory, permissions).unwrap();
    assert_eq!(
        listing.unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert_eq!(readable.unwrap(), expected);
    output
}

#[cfg(target_os = "linux")]
fn known_noninitial_slot(case: &str, saved: &BTreeMap<PathBuf, Option<Vec<u8>>>, newer: bool) {
    let (home, _) = indexed();
    let slot = home.places.index(2);
    fs::create_dir(&slot).unwrap();
    let marker = slot.join(jsr_store::MARKER_NAME);
    for (path, bytes) in saved {
        let target = slot.join(path);
        if let Some(bytes) = bytes {
            fs::write(target, bytes).unwrap();
        } else {
            fs::create_dir(target).unwrap();
        }
    }
    let outside = home.folder("elsewhere").join("index-77");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join(jsr_store::MARKER_NAME), newer_marker()).unwrap();

    let mut registry = home.registry();
    let mut entry = registry["indexes"][0].clone();
    entry["number"] = if case == "slot" {
        json!(2)
    } else {
        json!("invalid")
    };
    entry["path"] = json!(slot.join("."));
    if case == "outside" {
        entry["path"] = json!(outside);
    }
    registry["indexes"].as_array_mut().unwrap().push(entry);
    save_registry(&home, &registry);

    let before = tree(&home.home());
    let directory = if case == "slot" {
        &slot
    } else {
        &home.places.data
    };
    let output = try_settings_with_unlistable_directory(&home, directory, &marker);
    let after = tree(&home.home());
    if newer && case != "outside" {
        refusal(output, "index-refused");
        assert_eq!(after, before, "{case} wrote files");
    } else {
        success(output, &["settings", "pace", "full"]);
        let changed: Vec<_> = after
            .iter()
            .filter(|(path, bytes)| before.get(*path) != Some(*bytes))
            .map(|(path, _)| path.file_name().unwrap().to_str().unwrap())
            .collect();
        assert!(changed.contains(&"settings.json"), "{case}: {changed:?}");
        assert!(
            changed
                .iter()
                .all(|f| matches!(*f, "settings.json" | "changes.log"))
        );
        assert!(before.keys().all(|path| after.contains_key(path)));
    }
}

#[cfg(target_os = "linux")]
fn slot_marker(bytes: &[u8]) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    BTreeMap::from([(PathBuf::from(jsr_store::MARKER_NAME), Some(bytes.to_vec()))])
}

#[cfg(target_os = "linux")]
#[test]
fn a_known_marker_is_readable_without_listing_its_slot() {
    known_noninitial_slot("slot", &slot_marker(&newer_marker()), true);
    known_noninitial_slot("slot", &slot_marker(jsr_store::MARKER_BYTES), false);
}

#[cfg(target_os = "linux")]
#[test]
fn damaged_registry_paths_and_references_find_known_slots_without_listing() {
    for case in ["path", "outside"] {
        known_noninitial_slot(case, &slot_marker(&newer_marker()), true);
        known_noninitial_slot(case, &slot_marker(jsr_store::MARKER_BYTES), false);
    }
}

#[cfg(all(target_os = "linux", not(feature = "test-new-search")))]
#[test]
#[ignore = "requires a raised search-form executable"]
fn real_newer_markers_refuse_when_their_slots_or_parent_cannot_be_listed() {
    let newer = PathBuf::from(std::env::var_os("JSR_STEP9_SEARCH").unwrap());
    let home = Home::new();
    let notes = home.folder("notes");
    fs::write(notes.join("bridge.txt"), b"Willow").unwrap();
    for args in [&["folders", "add", name(&notes)][..], &["run", "--light"]] {
        success(bin(&home, &newer, args).output().unwrap(), args);
    }
    let raised = home.index();
    let marker = fs::read(raised.join(jsr_store::MARKER_NAME)).unwrap();
    assert_eq!(marker, newer_marker());
    let (supported, _) = indexed();
    for (index, newer) in [(raised, true), (supported.index(), false)] {
        let saved = tree(&index);
        for case in ["slot", "path"] {
            known_noninitial_slot(case, &saved, newer);
        }
    }
}

#[test]
fn entry_descriptions_do_not_establish_a_newer_form() {
    let (home, _) = indexed();
    let mut registry = home.registry();
    registry["indexes"][0]["forms"]["engine"] = json!(jsr_engine::PERSONAL_ENGINE_FORM + 1);
    registry["indexes"][0]["forms"]["commit"] = json!(jsr_store::COMMIT_FORM + 1);
    registry["indexes"][0]["forms"]["run_table"] = json!(jsr_store::RUN_FORM + 1);
    save_registry(&home, &registry);

    let before = tree(&home.home());
    home.ok(&["check", "mine"]);
    assert_eq!(hits(&words(&home)).len(), 2);
    assert_eq!(tree(&home.home()), before);
    home.ok(&["settings", "pace", "full"]);
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum RecordedPath {
    Missing,
    Slot(u64),
    Invalid,
}

#[cfg(target_os = "linux")]
type SlotContents = BTreeMap<PathBuf, Option<Vec<u8>>>;

#[cfg(target_os = "linux")]
fn check_registry_locations(
    number: Option<u64>,
    recorded: [RecordedPath; 2],
    newer: Option<(u64, &SlotContents)>,
) {
    use std::fmt::Write as _;

    let (home, _) = indexed();
    let supported = tree(&home.index());
    for location in [2, 3] {
        let slot = home.places.index(location);
        fs::create_dir(&slot).unwrap();
        let raised = newer.filter(|(number, _)| *number == location);
        for (path, bytes) in raised.map_or(&supported, |(_, saved)| saved) {
            let path = slot.join(path);
            if let Some(bytes) = bytes {
                fs::write(path, bytes).unwrap();
            } else {
                fs::create_dir(path).unwrap();
            }
        }
    }

    let mut registry = home.registry();
    let mut entry = registry["indexes"][0].clone();
    entry["number"] = json!(number);
    entry.as_object_mut().unwrap().remove("path");
    for (field, representation) in ["path", "path_hex"].into_iter().zip(recorded) {
        match representation {
            RecordedPath::Missing => {}
            RecordedPath::Invalid => entry[field] = json!("invalid"),
            RecordedPath::Slot(number) => {
                let path = home.places.index(number).join(".");
                if field == "path" {
                    entry[field] = json!(path);
                } else {
                    let mut hex = String::new();
                    for byte in path.as_os_str().as_encoded_bytes() {
                        write!(hex, "{byte:02x}").unwrap();
                    }
                    entry[field] = json!(hex);
                }
            }
        }
    }
    registry["indexes"]
        .as_array_mut()
        .unwrap()
        .push(entry.clone());
    save_registry(&home, &registry);

    let marker = home
        .places
        .index(newer.map_or(2, |(number, _)| number))
        .join(jsr_store::MARKER_NAME);
    let before = tree(&home.home());
    let output = try_settings_with_unlistable_directory(&home, &home.places.data, &marker);
    if let Some((location, _)) = newer {
        assert_eq!(
            output.status.code(),
            Some(1),
            "newer {location}, {entry}: {output:?}"
        );
        refusal(output, "index-refused");
        home.ok(&["check", name(&home.index())]);
        assert_eq!(tree(&home.home()), before);
    } else {
        success(output, &["settings", "pace", "full"]);
        let mut after = tree(&home.home());
        for file in ["settings.json", "changes.log"] {
            let path = home.places.settings.join(file);
            let relative = path.strip_prefix(home.home()).unwrap();
            assert_ne!(after.get(relative), before.get(relative));
            after.insert(relative.to_path_buf(), before[relative].clone());
        }
        assert_eq!(after, before);
        let state = home.json(&["state", "--json"]);
        assert_eq!(state["index"]["found"], "damaged", "{entry}");
    }
}

#[cfg(target_os = "linux")]
fn check_disagreeing_registered_locations(saved: &SlotContents) {
    use RecordedPath::{Missing, Slot};

    for recorded in [[Slot(3), Missing], [Missing, Slot(3)]] {
        check_registry_locations(Some(2), recorded, None);
        for location in [2, 3] {
            check_registry_locations(Some(2), recorded, Some((location, saved)));
        }
    }
    check_registry_locations(Some(2), [Slot(2), Missing], Some((2, saved)));
}

#[cfg(target_os = "linux")]
fn check_independent_path_representations(saved: &SlotContents) {
    use RecordedPath::{Invalid, Missing, Slot};

    for number in [None, Some(3)] {
        for recorded in [
            [Slot(2), Missing],
            [Missing, Slot(2)],
            [Slot(2), Slot(2)],
            [Slot(2), Slot(3)],
            [Slot(3), Slot(2)],
            [Invalid, Slot(2)],
            [Slot(2), Invalid],
        ] {
            check_registry_locations(number, recorded, None);
            check_registry_locations(number, recorded, Some((2, saved)));
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_registered_number_still_identifies_its_physical_slot() {
    check_disagreeing_registered_locations(&slot_marker(&newer_marker()));
}

#[cfg(target_os = "linux")]
#[test]
fn each_recorded_path_can_identify_a_newer_slot() {
    check_independent_path_representations(&slot_marker(&newer_marker()));
}

#[cfg(all(target_os = "linux", not(feature = "test-new-search")))]
#[test]
#[ignore = "requires a raised search-form executable"]
fn real_newer_slots_are_found_through_disagreeing_registry_locations() {
    let exe = PathBuf::from(std::env::var_os("JSR_STEP9_SEARCH").unwrap());
    let home = Home::new();
    let folder = home.folder("notes");
    fs::write(folder.join("bridge.txt"), b"Willow").unwrap();
    for args in [
        &["folders", "add", name(&folder)][..],
        &["run", "--light"],
        &["check", "mine"],
    ] {
        success(bin(&home, &exe, args).output().unwrap(), args);
    }
    let saved = tree(&home.index());
    assert_eq!(
        saved[Path::new(jsr_store::MARKER_NAME)].as_deref(),
        Some(newer_marker().as_slice())
    );
    check_disagreeing_registered_locations(&saved);
    check_independent_path_representations(&saved);
}

#[test]
fn compatibility_reads_the_committed_engine_form_even_with_a_current_marker() {
    for described in [false, true] {
        let (home, docs) = indexed();
        let index = home.index();
        let newer = jsr_engine::PERSONAL_ENGINE_FORM + 2;
        let mut writer =
            jsr_store::Writer::open(Arc::new(RealDisk::new(&index)), Options::default()).unwrap();
        writer.put(b"engine-form", &newer.to_le_bytes()).unwrap();
        writer.commit().unwrap();
        drop(writer);
        if described {
            let mut registry = home.registry();
            registry["indexes"][0]["forms"]["engine"] = json!(newer);
            save_registry(&home, &registry);
        }
        let before = tree(&home.home());
        refusal(home.jsr(&["settings", "pace", "full"]), "index-refused");
        older_commands(&home, &docs, "index-refused");
        assert_eq!(tree(&home.home()), before);
    }
}

#[test]
fn compatibility_keeps_registered_recovered_locations() {
    for hex in [false, true] {
        let (home, _) = indexed();
        let mut registry = home.registry();
        let path = home.places.data.join("recovered");
        fs::rename(home.index(), &path).unwrap();
        let entry = &mut registry["indexes"][0];
        if hex {
            entry.as_object_mut().unwrap().remove("path");
            entry["path_hex"] = json!(jsr_engine::hex(path.as_os_str().as_encoded_bytes()));
        } else {
            entry["path"] = json!(path);
        }
        save_registry(&home, &registry);
        home.ok(&["settings", "pace", "full"]);
        fs::write(path.join(jsr_store::MARKER_NAME), newer_marker()).unwrap();
        let before = tree(&home.home());
        refusal(home.jsr(&["settings", "pace", "gentle"]), "index-refused");
        assert_eq!(tree(&home.home()), before);
    }
}

#[test]
fn compatibility_holds_an_unverifiable_newer_description() {
    let (home, _) = indexed();
    let mut registry = home.registry();
    registry["indexes"][0]["forms"]["engine"] = json!(jsr_engine::PERSONAL_ENGINE_FORM + 1);
    save_registry(&home, &registry);
    let marker = home.index().join(jsr_store::MARKER_NAME);
    let bytes = fs::read(&marker).unwrap();
    fs::remove_file(&marker).unwrap();
    let before = tree(&home.home());
    for command in [&["settings", "pace", "full"][..], &["rebuild", "--light"]] {
        let output = home.jsr(command);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("index-refused"));
        assert_eq!(tree(&home.home()), before);
    }
    fs::write(marker, bytes).unwrap();
    home.ok(&["settings", "pace", "full"]);
}

/// Gives the newest commit or table file of an index another form number.
fn stored_form(index: &Path, prefix: &str, form: u32) {
    let path = fs::read_dir(index)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with(prefix))
        .max()
        .unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let end = if prefix == "run-" { 60 } else { bytes.len() };
    bytes[8..12].copy_from_slice(&form.to_le_bytes());
    let sum = jsr_record::checksum(&bytes[..end - 32]);
    bytes[end - 32..end].copy_from_slice(&sum);
    fs::write(path, bytes).unwrap();
}

#[test]
fn compatibility_checks_committed_store_forms_in_the_right_direction() {
    for (prefix, form) in [
        ("commit-", jsr_store::COMMIT_FORM),
        ("run-", jsr_store::RUN_FORM),
    ] {
        for delta in [-1, 1] {
            let (home, _) = indexed();
            let index = home.index();
            stored_form(&index, prefix, form.checked_add_signed(delta).unwrap());
            let before = tree(&home.home());
            if delta > 0 {
                refusal(home.jsr(&["settings", "pace", "full"]), "index-refused");
                assert_eq!(tree(&home.home()), before);
            } else {
                home.ok(&["settings", "pace", "full"]);
            }
        }
    }
}

#[test]
fn compatibility_checks_the_index_that_a_run_would_register() {
    let (home, _) = indexed();
    let recovered = home.places.data.join("recovered");
    fs::rename(home.index(), &recovered).unwrap();
    let mut store =
        jsr_store::Writer::open(Arc::new(RealDisk::new(&recovered)), Options::default()).unwrap();
    let newer = jsr_engine::PERSONAL_ENGINE_FORM + 2;
    store.put(b"engine-form", &newer.to_le_bytes()).unwrap();
    store.commit().unwrap();
    drop(store);
    fs::remove_file(home.places.data.join("indexes.json")).unwrap();
    let before = tree(&home.home());
    refusal(home.jsr(&["run", "--light"]), "index-refused");
    assert_eq!(tree(&home.home()), before);
}

#[test]
fn unverified_description_has_one_diagnostic_per_request() {
    let (home, _) = indexed();
    let mut registry = home.registry();
    registry["indexes"][0]["forms"]["engine"] = json!(jsr_engine::PERSONAL_ENGINE_FORM + 1);
    save_registry(&home, &registry);
    fs::remove_file(home.index().join(jsr_store::MARKER_NAME)).unwrap();
    let before = tree(&home.home());
    for args in [
        &["search", "mine", "-", "--json"][..],
        &["text", "--json", "mine", "bridge.txt"],
    ] {
        let output = home.jsr(args);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stderr.is_empty(), "{output:?}");
        let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(reply["error"]["kind"], "other-form");
        let message = reply["error"]["message"].as_str().unwrap();
        assert!(message.contains("index-refused"));
        assert!(!message.contains(jsr_store::NEWER_DATA));
        assert_eq!(tree(&home.home()), before);
    }
}
