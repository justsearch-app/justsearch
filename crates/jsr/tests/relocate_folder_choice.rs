#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use serde_json::Value;
use std::fs;

#[test]
fn relocating_one_missing_choice_keeps_scope_order_and_priority_without_moving_originals() {
    let home = Home::new();
    let a = home.folder("Score cards");
    let other = home.folder("Common");
    let first = home.folder("Earlier");
    let to = home.root.join("Filed season");
    for r in [&a, &other] {
        fs::create_dir(r.join("Outtakes")).unwrap();
    }
    fs::write(a.join("mix.txt"), "Copperbird main take.").unwrap();
    fs::write(a.join("Outtakes/slow.txt"), "Copperbird workshop practice.").unwrap();
    fs::write(
        other.join("Outtakes/robin.txt"),
        "Copperbird from the second studio.",
    )
    .unwrap();
    for r in [&first, &a, &other] {
        home.ok(&["folders", "add", name(r)]);
    }
    home.ok(&["folders", "leave-out", name(&a), "Outtakes/"]);
    home.ok(&["folders", "first", name(&a)]);
    home.report(&["--light"]);
    let state = || home.json(&["folders", "--json"]);
    let before = state();
    fs::rename(&a, &to).unwrap();
    home.ok(&["folders", "relocate", name(&a), name(&to)]);
    let after = state();
    assert_eq!(
        after["change"].as_u64().unwrap(),
        before["change"].as_u64().unwrap() + 1
    );
    let mut expected = before["folders"].clone();
    expected[1]["path"] = Value::from(name(&to));
    assert_eq!(after["folders"], expected);
    home.report(&["--light"]);
    let hits = home.json(&["search", "mine", "Copperbird", "--all", "--json"]);
    let got = hits["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["folder"].as_str().unwrap(), r["path"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(got.len(), 2);
    assert!(
        got.contains(&(name(&to), "mix.txt"))
            && got.contains(&(name(&other), "Outtakes/robin.txt"))
    );
    assert!(!a.exists());
    assert_eq!(
        fs::read_to_string(to.join("Outtakes/slow.txt")).unwrap(),
        "Copperbird workshop practice."
    );
}

#[test]
fn conflicting_or_unconfirmed_relocations_do_not_change_any_setting() {
    let home = Home::new();
    let a = home.folder("Field notes");
    let already = home.folder("Other notes");
    let to = home.folder("New notes");
    for p in [&a, &already] {
        home.ok(&["folders", "add", name(p)]);
    }
    home.ok(&["folders", "first", name(&a)]);
    let state = || home.json(&["folders", "--json"]);
    let before = state();
    let check = |old: &std::path::Path, dest: &std::path::Path| {
        let r = home.jsr(&["folders", "relocate", name(old), name(dest)]);
        assert!(!r.status.success());
        assert_eq!(state(), before);
    };
    check(&a, &to); // Still-present original: this is not a copy-settings command.
    fs::remove_dir(&a).unwrap();
    check(&a, &already);
    check(&to, &a);
    check(&a, &home.root.join("No such new folder"));
    check(&a, &home.root); // Don't widen a selected choice to its own ancestor.
    let below = already.join("Child");
    fs::create_dir(&below).unwrap();
    check(&a, &below);
}

/// A folder found again at its new place answers from what was read at the old one, with its
/// own leave-outs, until a run has walked the new place; moved twice too; afterwards once.
#[test]
fn a_relocated_folder_answers_as_before_until_a_run_has_walked_its_new_place() {
    let home = Home::new();
    let a = home.folder("Letters");
    let b = home.root.join("Letters moved");
    let c = home.root.join("Letters moved again");
    fs::write(a.join("heating.txt"), "Zebraletter about the heating.").unwrap();
    fs::write(a.join("vault.txt"), "Zebraletter holding a password.").unwrap();
    home.ok(&["folders", "add", name(&a)]);
    home.report(&["--light"]);
    home.ok(&["settings", "work", "paused"]);
    home.ok(&["folders", "leave-out", name(&a), "vault.txt"]);
    let found = || {
        let hits = home.json(&["search", "mine", "Zebraletter", "--all", "--json"]);
        hits["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["path"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(found(), ["heating.txt"]);
    fs::rename(&a, &b).unwrap();
    home.ok(&["folders", "relocate", name(&a), name(&b)]);
    assert_eq!(
        found(),
        ["heating.txt"],
        "found while paused after the move"
    );
    let text = home.jsr(&["text", "mine", name(&a), "vault.txt"]);
    assert_eq!(text.status.code(), Some(1), "its own leave-out holds");
    fs::rename(&b, &c).unwrap();
    home.ok(&["folders", "relocate", name(&b), name(&c)]);
    assert_eq!(found(), ["heating.txt"], "and after a second move");
    assert_eq!(
        home.ok(&["text", "mine", name(&a), "heating.txt"]),
        "Zebraletter about the heating."
    );
    home.ok(&["settings", "work", "on"]);
    home.report(&["--light"]);
    let hits = home.json(&["search", "mine", "Zebraletter", "--all", "--json"]);
    let got: Vec<_> = hits["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["folder"].as_str().unwrap(), r["path"].as_str().unwrap()))
        .collect();
    assert_eq!(got, [(name(&c), "heating.txt")], "once, at its new place");
}
