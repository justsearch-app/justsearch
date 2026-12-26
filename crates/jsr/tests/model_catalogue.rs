#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, name};
use serde_json::{Value, json};
use std::{fs, path::Path};

#[test]
fn the_catalogue_and_state_are_read_only() {
    let home = Home::new();
    let listing = home.json(&["models", "--json"]);
    assert_eq!(listing["place"], name(&home.places.models));
    let entries = listing["models"].as_array().unwrap();
    assert_eq!(entries.len(), if cfg!(windows) { 4 } else { 127 });
    assert_eq!(entries[0]["name"], "bekko-a8m");
    assert_eq!(entries[1]["name"], "ppocr6-small");
    assert_eq!(entries[1]["files"].as_array().unwrap().len(), 8);
    assert_eq!(entries[0]["hosts"], json!(["huggingface.co", "*.hf.co"]));
    for entry in entries {
        assert_eq!(entry["state"], "not asked");
        assert!(entry.get("why").is_none());
        assert_eq!(entry["bytes"], Value::Null);
        assert_eq!(entry["digest"].as_str().unwrap().len(), 64);
    }
    let state = home.json(&["state", "--json"]);
    let expected: Vec<_> = entries
        .iter()
        .map(|entry| json!({"name": entry["name"], "state": "not asked"}))
        .collect();
    assert_eq!(state["models"], json!(expected));
    let text = home.ok(&["models"]);
    assert!(text.contains("bekko-a8m — not asked"));
    assert!(text.contains("servers under hf.co"));
    assert!(text.contains("164462521 bytes"));
    assert!(text.contains("Licence MIT"));
    assert!(text.contains(entries[0]["files"][0]["url"].as_str().unwrap()));
    assert_eq!(fs::read_dir(home.home()).unwrap().count(), 0);
}

#[test]
fn check_names_the_expected_paths_and_never_adopts_an_unmarked_models_place() {
    let home = Home::new();
    let unknown = home.jsr(&["models", "check", "../../unknown"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert_eq!(fs::read_dir(home.home()).unwrap().count(), 0);
    let listing = home.json(&["models", "--json"]);
    let files = listing["models"][0]["files"].as_array().unwrap();
    let result = home.jsr(&["models", "check", "bekko-a8m"]);
    assert_eq!(result.status.code(), Some(1));
    let diagnostic = String::from_utf8_lossy(&result.stderr);
    for file in files {
        let path = file["path"].as_str().unwrap();
        assert!(diagnostic.contains(path), "{path:?} in {diagnostic:?}");
        assert!(Path::new(path).parent().unwrap().is_dir());
    }
    for place in [&home.places.data, &home.places.models] {
        assert!(place.join("justsearch-place").is_file());
    }
    let note = home.json(&["models", "--json"]);
    assert_eq!(note["models"][0]["state"], "failed");
    assert_eq!(note["models"][0]["why"], diagnostic.trim_end());
    let state = home.json(&["state", "--json"]);
    assert_eq!(state["models"][0]["why"], note["models"][0]["why"]);
    fs::remove_file(home.places.models.join("justsearch-place")).unwrap();
    fs::write(home.places.models.join("precious"), b"original bytes").unwrap();
    let refused = home.jsr(&["models", "check", "bekko-a8m"]);
    assert_eq!(refused.status.code(), Some(1));
    let why = String::from_utf8_lossy(&refused.stderr);
    for word in ["move the files out", "run check once", "put them back"] {
        assert!(why.contains(word), "{why}");
    }
    assert!(!home.places.models.join("justsearch-place").exists());
    assert_eq!(
        fs::read(home.places.models.join("precious")).unwrap(),
        b"original bytes"
    );
}

#[test]
fn the_recovery_instructions_work_with_or_without_a_data_marker() {
    use jsr_sys::{PlaceKind, owned, place_marker};

    for data_marked in [false, true] {
        let home = Home::new();
        let check = ["models", "check", "bekko-a8m"];
        let listing = home.json(&["models", "--json"]);
        let file = Path::new(listing["models"][0]["files"][0]["path"].as_str().unwrap());
        let relative = file.strip_prefix(&home.places.models).unwrap();
        if data_marked {
            owned::ensure(&home.places.data, PlaceKind::Data).unwrap();
        }
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"user file").unwrap();

        let refused = home.jsr(&check);
        assert_eq!(refused.status.code(), Some(1));
        let advice = String::from_utf8_lossy(&refused.stderr);
        assert_eq!(place_marker(&home.places.models).unwrap(), None);
        assert_eq!(
            place_marker(&home.places.data).unwrap(),
            data_marked.then_some(PlaceKind::Data)
        );
        assert_eq!(fs::read(file).unwrap(), b"user file");

        assert!(advice.contains("move the files out"), "{advice}");
        let backup = home.folder("saved files");
        for item in fs::read_dir(&home.places.models).unwrap() {
            let item = item.unwrap();
            fs::rename(item.path(), backup.join(item.file_name())).unwrap();
        }
        if !data_marked && advice.contains("move the empty models folder out") {
            fs::rename(&home.places.models, home.root.join("empty models")).unwrap();
        }
        let missing = home.jsr(&check);
        assert_eq!(missing.status.code(), Some(1));
        let diagnostic = String::from_utf8_lossy(&missing.stderr);
        assert_eq!(
            place_marker(&home.places.data).unwrap(),
            Some(PlaceKind::Data),
            "after following {advice:?}: {diagnostic}"
        );
        assert_eq!(
            place_marker(&home.places.models).unwrap(),
            Some(PlaceKind::Models)
        );
        assert!(diagnostic.contains(name(file)), "{diagnostic}");
        fs::rename(backup.join(relative), file).unwrap();
        assert_eq!(fs::read(file).unwrap(), b"user file");
    }
}
