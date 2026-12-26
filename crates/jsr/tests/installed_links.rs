//! An earlier profile can point into an otherwise usable new location.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
#[allow(dead_code)]
mod personal_support;

#[test]
fn installed_rejects_an_earlier_alias_to_the_new_settings() {
    use std::{fs, os::unix::fs::symlink};
    let h = personal_support::Home::new();
    let new = h.home().join("config/justsearch-desktop");
    fs::create_dir_all(&new).unwrap();
    symlink(&new, &h.places.settings).unwrap();
    let result = h.jsr(&["--installed", "settings", "work", "paused"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(fs::read_dir(&new).unwrap().next().is_none());
}

#[test]
fn installed_follows_dangling_earlier_links() {
    use std::{fs, os::unix::fs::symlink};
    // A leftover link to a removed drive is harmless and must not block startup.
    let h = personal_support::Home::new();
    fs::create_dir_all(h.places.settings.parent().unwrap()).unwrap();
    symlink(h.root.join("gone/drive"), &h.places.settings).unwrap();
    let docs = h.folder("documents");
    let added = h.jsr(&["--installed", "folders", "add", docs.to_str().unwrap()]);
    assert!(
        added.status.success(),
        "{}",
        String::from_utf8_lossy(&added.stderr)
    );
    // One that would lead into the new place once created is refused before any write.
    let h = personal_support::Home::new();
    let new = h.home().join("config/justsearch-desktop");
    fs::create_dir_all(h.places.settings.parent().unwrap()).unwrap();
    symlink(&new, &h.places.settings).unwrap();
    let result = h.jsr(&["--installed", "settings", "work", "paused"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(!new.exists());
}

#[test]
fn exact_target_of_an_earlier_link_explains_why_it_is_reserved() {
    use std::{fs, os::unix::fs::symlink};
    let h = personal_support::Home::new();
    let target = h.root.join("missing/old-archive");
    fs::create_dir_all(h.places.settings.parent().unwrap()).unwrap();
    symlink(&target, &h.places.settings).unwrap();
    for exists in [false, true] {
        if exists {
            fs::create_dir_all(&target).unwrap()
        }
        let out = h.jsr(&["--installed", "folders", "add", target.to_str().unwrap()]);
        assert!(!out.status.success());
        let why = String::from_utf8(out.stderr).unwrap();
        assert!(
            why.contains("older JustSearch location") && why.contains("points to this folder"),
            "{why}"
        );
        assert_eq!(fs::read_link(&h.places.settings).unwrap(), target);
        assert_eq!(target.exists(), exists);
        if exists {
            assert_eq!(fs::read_dir(&target).unwrap().count(), 0)
        }
    }
    let other = h.folder("ordinary-neighbour");
    assert!(
        h.jsr(&["--installed", "folders", "add", other.to_str().unwrap()])
            .status
            .success()
    );
}
