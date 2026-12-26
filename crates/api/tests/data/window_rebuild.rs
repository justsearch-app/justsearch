//! End-to-end tests for the foreground action exposed by Letter.
//! A normal search continues to use the registered source, never the incomplete stage.
use super::{Home, fs, hide, indexed, json, save_registry, tree};
use std::path::Path;
const AGAIN: &[&str] = &["rebuild", "--keep-serving", "--light"];
fn read(path: impl AsRef<Path>) -> Vec<u8> {
    fs::read(path).unwrap()
}
fn answer(home: &Home, question: &str, file: &str) -> bool {
    home.ok(&["search", "mine", question]).contains(file)
}
#[test]
fn requested_rebuild_publishes_a_different_complete_index_and_keeps_originals_and_unknown_settings()
{
    let (h, docs) = indexed();
    let mut reg = h.registry();
    reg["future_option"] = json!({"keep":"root"});
    reg["indexes"][0]["future_entry"] = json!(["keep", 17]);
    reg["indexes"][0]["forms"]["future_form"] = json!(9);
    save_registry(&h, &reg);
    let first = h.index();
    let before = tree(&first);
    fs::write(
        docs.join("compass.txt"),
        b"The compass uses a citrine dial.",
    )
    .unwrap();
    let inputs = tree(&docs);
    let settings = h.places.settings.join("settings.json");
    let original = read(&settings);
    assert!(!answer(&h, "citrine", "compass.txt"));
    h.ok(AGAIN);
    assert_ne!(h.index(), first);
    assert!(answer(&h, "citrine", "compass.txt"));
    assert!(answer(&h, "railway", "bridge.txt"));
    let later = h.registry();
    for tag in ["future_option", "model_consents"] {
        assert_eq!(reg[tag], later[tag]);
    }
    assert_eq!(
        reg["indexes"][0]["future_entry"],
        later["indexes"][0]["future_entry"]
    );
    assert_eq!(
        reg["indexes"][0]["forms"]["future_form"],
        later["indexes"][0]["forms"]["future_form"]
    );
    assert_eq!(before, tree(&first));
    assert_eq!(inputs, tree(&docs));
    assert_eq!(original, read(settings));
    let state = h.json(&["state", "--json"]);
    let runs = state["runs"].as_array().unwrap();
    let last = runs.last().unwrap();
    let journal = fs::read_to_string(h.places.run.join("journal.log")).unwrap();
    assert!(
        journal
            .lines()
            .last()
            .unwrap()
            .contains("rebuild=published")
    );
    assert_eq!(last["reason"], "done");
    assert!(later["indexes"][0]["number"].as_u64().unwrap() > 1);
}
#[test]
fn disconnected_folder_cannot_replace_searchable_results_or_their_actual_check_time() {
    let (h, docs) = indexed();
    let old = h.index();
    let contents = tree(&old);
    let note = h.places.run.join("looks.json");
    let was = read(&note);
    let registry = h.places.data.join("indexes.json");
    let before = read(&registry);
    let _absent = hide(&h, &docs);
    let run = h.jsr(AGAIN);
    assert_eq!(run.status.code(), Some(5), "{run:?}");
    assert_eq!(before, read(&registry));
    assert_eq!(was, read(&note));
    assert_eq!(contents, tree(&old));
    assert!(answer(&h, "railway", "bridge.txt"));
    let state = h.json(&["state", "--json"]);
    let runs = state["runs"].as_array().unwrap();
    let last = runs.last().unwrap();
    assert_eq!(last["reason"], "nothing-to-do");
    let journal = fs::read_to_string(h.places.run.join("journal.log")).unwrap();
    let end = journal.lines().last().unwrap();
    assert!(end.contains("rebuild=kept") && end.contains("current index"));
}
#[test]
fn a_stale_folder_dialog_cannot_write_a_staging_index() {
    let (h, docs) = indexed();
    let old = h.index();
    // On Windows the run place, with the journal of this attempt, lies in the data place.
    let saved = || {
        let mut saved = tree(&h.places.data);
        saved.remove(Path::new("run\\journal.log"));
        saved
    };
    let before = saved();
    let rev = h.json(&["state", "--json"])["settings"]["change"]
        .as_u64()
        .unwrap();
    h.ok(&["settings", "pace", "full"]);
    let run = h.jsr(&[
        "rebuild",
        "--keep-serving",
        "--light",
        &format!("--saved-choices={rev}"),
    ]);
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("choices changed"));
    assert_eq!(old, h.index());
    assert_eq!(before, saved());
    assert!(docs.join("bridge.txt").is_file());
}
#[test]
#[cfg(feature = "planted")]
fn either_side_of_publication_survives_an_actual_process_exit() {
    let (h, docs) = indexed();
    let old = h.index();
    let before = tree(&old);
    let r = h.places.data.join("indexes.json");
    let was = read(&r);
    let n = h.places.run.join("looks.json");
    let old_note = read(&n);
    fs::write(docs.join("second.txt"), b"A citrine compass dial.").unwrap();
    let inputs = tree(&docs);
    let stopped = |at| h.command(AGAIN).env("JSR_STOP_RUN", at).output().unwrap();
    assert_eq!(
        stopped("rebuild-before-publication").status.code(),
        Some(99)
    );
    assert_eq!(was, read(&r));
    assert_eq!(old_note, read(&n));
    assert_eq!(old, h.index());
    assert!(answer(&h, "railway", "bridge.txt"));
    assert!(!answer(&h, "citrine", "second.txt"));
    let reservation: serde_json::Value =
        serde_json::from_slice(&read(h.places.run.join("rebuild-stage.json"))).unwrap();
    assert_eq!(stopped("rebuild-after-publication").status.code(), Some(99));
    assert_eq!(h.registry()["indexes"][0]["number"], reservation["to"]);
    assert!(answer(&h, "citrine", "second.txt"));
    let published = h.index();
    let finished = tree(&published);
    h.ok(AGAIN);
    assert_ne!(published, h.index());
    assert_eq!(finished, tree(&published));
    assert_eq!(before, tree(&old));
    assert_eq!(inputs, tree(&docs));
}
#[test]
#[cfg(all(feature = "planted", target_os = "linux"))]
fn a_newly_empty_mountpoint_inside_an_otherwise_readable_choice_cannot_drop_searchable_files() {
    let h = Home::new();
    let root = h.folder("shelves/notes");
    let drive = h.folder("shelves/notes/drive");
    let info = h.root.join("mountinfo");
    let base = "1 0 8:1 / / rw - ext4 /dev/root rw\n";
    let both = format!("{base}2 1 0:80 / {} rw - tmpfs tmpfs rw\n", drive.display());
    fs::write(&info, &both).unwrap();
    let cli = |args: &[&str]| {
        h.command(args)
            .env("JSR_TEST_MOUNTINFO", &info)
            .output()
            .unwrap()
    };
    fs::write(root.join("still.txt"), b"The compass points north.").unwrap();
    fs::write(drive.join("kept.txt"), b"A caliper drawn in turquoise.").unwrap();
    h.ok(&["folders", "add", root.to_str().unwrap()]);
    assert!(cli(&["run", "--light"]).status.success());
    assert!(answer(&h, "turquoise", "kept.txt"));
    let original = h.index();
    let before = tree(&original);
    // Expanding a chosen folder can change the stored root without changing which
    // earlier file is still in scope. The existing disk and a bare mountpoint are not equivalent.
    let parent = h.root.join("shelves");
    h.ok(&["folders", "add", parent.to_str().unwrap()]);
    let away = h.root.join("drive-away");
    fs::rename(&drive, &away).unwrap();
    fs::create_dir(&drive).unwrap();
    fs::write(&info, base).unwrap();
    let missing = cli(AGAIN);
    assert_eq!(
        missing.status.code(),
        Some(5),
        "an unrelated readable file must not allow the old mounted file to disappear"
    );
    assert_eq!(h.index(), original);
    assert_eq!(tree(&original), before);
    assert!(answer(&h, "turquoise", "kept.txt"));
    fs::remove_dir(&drive).unwrap();
    fs::rename(&away, &drive).unwrap();
    fs::write(&info, &both).unwrap();
    assert!(cli(AGAIN).status.success());
    assert!(answer(&h, "turquoise", "kept.txt"));
    assert_ne!(h.index(), original);
}
