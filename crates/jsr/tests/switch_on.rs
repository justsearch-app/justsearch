#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use serde_json::{Value, json};
use std::fs;

#[test]
fn personal_paths_are_derived_only_from_checked_entries() {
    let home = Home::new();
    for cmd in [&["run"][..], &["search", "mine", "bridge"], &["mcp"]] {
        for option in [
            "--meaning-model",
            "--runtime",
            "--meaning-runner",
            "--models",
            "--runner",
        ] {
            let args = [cmd, &[option, "unmanaged"]].concat();
            let result = home.jsr(&args);
            assert_eq!(result.status.code(), Some(64), "{args:?}");
            assert!(String::from_utf8_lossy(&result.stderr).contains("jsr models"));
        }
    }
    let docs = home.folder("docs");
    fs::write(docs.join("note.txt"), "bridge\n").unwrap();
    home.ok(&["folders", "add", name(&docs)]);
    let check = home.jsr(&["models", "check", "bekko-a8m"]);
    assert_eq!(check.status.code(), Some(1));
    let entry = &home.json(&["models", "--json"])["models"][0];
    let stamps = entry["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            let path = file["path"].as_str().unwrap();
            let data = fs::File::create(path).unwrap();
            data.set_len(file["size"].as_u64().unwrap()).unwrap();
            drop(data);
            let meta = fs::metadata(path).unwrap();
            let t = meta
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap();
            json!({"size":meta.len(),"modified":[t.as_secs(),t.subsec_nanos()]})
        })
        .collect::<Vec<_>>();
    let note =
        json!({"form":1,"digest":entry["digest"],"result":{"state":"usable","files":stamps}});
    fs::write(home.places.models.join("bekko-a8m.json"), note.to_string()).unwrap();
    // Stamps alone permit selection, never an actual model with the wrong bytes.
    assert_eq!(
        home.json(&["models", "--json"])["models"][0]["state"],
        "usable"
    );
    let run = home.report(&[]);
    assert_eq!(
        run["meaning"]["stage"],
        "not run: model files differ from the pins"
    );
    fs::write(entry["files"][1]["path"].as_str().unwrap(), "replaced").unwrap();
    let run = home.report(&[]);
    assert_eq!(run["meaning"]["stage"], "off: no model");
    let answered = home.jsr(&["search", "mine", "bridge", "--json"]);
    assert!(answered.status.success());
    let meta: Value = serde_json::from_slice(&answered.stderr).unwrap();
    assert_eq!(meta["lists"]["meaning"], "off: no model");
    assert_eq!(meta["searched"], json!(["words"]));
    assert_eq!(meta.get("waiting_for_languages"), Some(&Value::Null));
}

#[test]
fn a_light_run_never_claims_to_have_resolved_missing_languages() {
    use std::io::Write;
    let home = Home::new();
    let docs = home.folder("docs");
    fs::write(docs.join("note.txt"), "river\n").unwrap();
    home.ok(&["folders", "add", name(&docs)]);
    home.ok(&["run", "--light"]);
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(home.places.run.join("journal.log"))
        .unwrap();
    let event = "2026-12-10T12:00:00Z run=2";
    writeln!(log, "start {event} version=1 settings=1 kind=full").unwrap();
    writeln!(log,"end {event} reason=done listed=2 read=1 failed=0 peak_mb=1 waiting_pages=9 waiting_language_pages=6 waiting_languages=fra,deu").unwrap();
    drop(log);
    home.ok(&["run", "--light"]);
    let answer = home.jsr(&["search", "mine", "river", "--json"]);
    assert!(answer.status.success());
    let meta: Value = serde_json::from_slice(&answer.stderr).unwrap();
    assert_eq!(
        meta["waiting_for_languages"],
        json!({"pages":6,"languages":["fra","deu"]})
    );
    assert!(
        home.ok(&["state"])
            .contains("6 scanned pages waiting for languages: fra, deu")
    );
    home.ok(&["run"]);
    let fresh = home.jsr(&["search", "mine", "river", "--json"]);
    let meta: Value = serde_json::from_slice(&fresh.stderr).unwrap();
    assert_eq!(meta["waiting_for_languages"], Value::Null);
}

#[test]
fn a_missing_reader_is_named_even_after_a_light_run() {
    let home = Home::new();
    let docs = home.folder("scans");
    fs::write(
        docs.join("photo.png"),
        include_bytes!("../../api/src/personal/models/language.png"),
    )
    .unwrap();
    fs::write(docs.join("ordinary.txt"), "amethyst").unwrap();
    home.ok(&["folders", "add", name(&docs)]);
    let run = home
        .command(&["run"])
        .env("PATH", home.folder("empty"))
        .output()
        .unwrap();
    let out = personal_support::success(run, &["run"]);
    let instruction = "jsr models fetch ppocr6-small";
    assert!(out.contains(instruction), "{out}");
    let guidance = out.lines().find(|line| line.contains(instruction)).unwrap();
    let (existing, _) = guidance.split_once(instruction).unwrap();
    assert!(
        existing.contains("jsr models check ppocr6-small"),
        "{guidance}"
    );
    let journal = fs::read_to_string(home.places.run.join("journal.log")).unwrap();
    assert!(
        journal
            .lines()
            .last()
            .unwrap()
            .contains("waiting_reader_pages=1")
    );
    home.ok(&["run", "--light"]);
    let state = home.ok(&["state"]);
    assert!(state.contains(instruction));
    assert!(state.contains(guidance), "{state}");
    let answer = home.jsr(&["search", "mine", "amethyst", "--json"]);
    assert!(answer.status.success());
    assert!(String::from_utf8_lossy(&answer.stdout).contains("ordinary.txt"));
    let meta: Value = serde_json::from_slice(&answer.stderr).unwrap();
    assert_eq!(
        meta["waiting_for_reader"],
        json!({"pages":1,"entry":"ppocr6-small"})
    );
    assert_eq!(meta["waiting_for_languages"], Value::Null);
    let missing = home.jsr(&["search", "mine", "unfindable", "--words"]);
    assert!(String::from_utf8_lossy(&missing.stderr).contains(instruction));
    assert!(String::from_utf8_lossy(&missing.stderr).contains(guidance));
}
