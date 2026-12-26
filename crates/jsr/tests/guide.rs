//! The Space "How it works": its files, their own small index, and that it stays apart from
//! the person's own files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use jsr_api::{Mine, personal::guide::Guide};
use personal_support::{Home, name};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

/// The pages of the German one lie in a folder of their own, the photos are the same.
fn contents(guide: Guide) -> Vec<(&'static str, Vec<u8>)> {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("guide/files");
    let page = |name: &str| guide == Guide::German && name.ends_with(".pdf");
    let from = |name: &str| {
        if page(name) {
            from.join("de")
        } else {
            from.clone()
        }
    };
    let read = |name: &'static str| (name, fs::read(from(name).join(name)).unwrap());
    guide.names().into_iter().map(read).collect()
}

/// The window makes the guide in a process whose places are those of the profile: so does this.
#[test]
fn made_by_a_window() {
    let Some(made) = std::env::var_os("JSR_TEST_GUIDE") else {
        return;
    };
    let programs = std::env::var_os("JSR_TEST_PROGRAMS").unwrap();
    let mine = Mine::new(programs).unwrap();
    let guide = match std::env::var("JSR_TEST_TONGUE").as_deref() {
        Ok("de") => Guide::German,
        _ => Guide::English,
    };
    let contents = contents(guide);
    let contents: Vec<_> = contents.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let made = made.to_str().unwrap();
    if let Err(why) = mine.make_guide(guide, &contents, made, std::time::Duration::from_secs(30)) {
        println!("refused {why}");
    }
    println!("stands {}", mine.guide_stands(guide, &contents, made));
    let own = mine.settings().unwrap().settings;
    let own = jsr_api::personal::folder_scope(&own);
    let scope = mine.guide_scope(guide);
    println!("scope {}", scope.as_ref().is_some_and(|s| *s != own));
    let data = |scope: &str| {
        let of = Mine::of_scope(mine.programs(), scope).unwrap();
        of.places().data.clone()
    };
    assert_eq!(data(&own), mine.places().data);
    if let Some(scope) = scope {
        assert_eq!(data(&scope), mine.guide(guide).places().data);
    }
}

fn root(home: &Home) -> PathBuf {
    home.places.data.join("how-it-works")
}

fn german(home: &Home) -> PathBuf {
    home.places.data.join("so-funktioniert-es")
}

fn make(home: &Home, made: &str, programs: &Path) -> String {
    made_in("en", home, made, programs)
}

fn made_in(language: &str, home: &Home, made: &str, programs: &Path) -> String {
    let command = home.command(&[]);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "made_by_a_window", "--nocapture"])
        .envs(command.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .env("JSR_TEST_GUIDE", made)
        .env("JSR_TEST_TONGUE", language)
        .env("JSR_TEST_PROGRAMS", programs)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    // Its own result stands in no message of a failed test: tools/checks.py reads those lines.
    let told = String::from_utf8(output.stdout).unwrap();
    told.replace("test made_by_a_window ... ", "")
}

fn programs() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_jsr")).parent().unwrap()
}

#[track_caller]
fn stands(told: &str) {
    assert!(told.contains("stands true"), "{told}");
    assert!(told.contains("scope true"), "{told}");
    assert!(!told.contains("refused"), "{told}");
}

fn inside(home: &Home, args: &[&str]) -> Output {
    within(&root(home), home, args)
}

fn within(guide: &Path, home: &Home, args: &[&str]) -> Output {
    let mut command = home.command(args);
    command.envs(jsr_sys::environment(guide));
    command.output().unwrap()
}

/// Everything below a folder but the guide, by its bytes.
fn others(home: &Home) -> BTreeMap<PathBuf, Vec<u8>> {
    below(&home.root, &root(home))
}

fn walked(at: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    below(at, Path::new(""))
}

fn below(at: &Path, skip: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(at: &Path, skip: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(at).unwrap().flatten() {
            let path = entry.path();
            if path == skip {
                continue;
            }
            if path.is_dir() {
                walk(&path, skip, found);
            } else {
                found.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(at, skip, &mut found);
    found
}

#[test]
fn each_search_finds_only_its_own_files() {
    let home = Home::new();
    // The whole home folder is chosen, and the guide lies in it.
    fs::write(home.home().join("List.txt"), "umbrella, bread, milk").unwrap();
    home.ok(&["folders", "add", name(&home.home())]);
    home.ok(&["run"]);
    let before = others(&home);
    stands(&make(&home, "one", programs()));
    assert_eq!(others(&home), before, "nothing of the person's changes");

    let find = |words: &str| {
        let output = inside(&home, &["search", "mine", words]);
        String::from_utf8(output.stdout).unwrap()
    };
    let found = find("umbrella");
    assert!(found.contains("2 Keep a file.pdf"), "{found}");
    for other in ["List.txt", "1 Find a file.pdf"] {
        assert!(!found.contains(other), "{found}");
    }
    let photos = find("14 march 2026");
    assert_eq!(photos.matches("IMG_52").count(), 4, "{photos}");
    assert!(!photos.contains("IMG_4870"), "{photos}");
    assert!(!find("bread").contains("List.txt"));

    home.ok(&["run"]);
    let own = home.ok(&["search", "mine", "umbrella"]);
    assert!(own.contains("List.txt"), "{own}");
    assert!(!own.contains("Keep a file"), "{own}");
}

/// The exercises work with German words, and neither guide finds or changes anything of the other.
#[test]
fn the_german_guide_stands_beside_the_english_one() {
    let home = Home::new();
    stands(&make(&home, "one", programs()));
    let english = walked(&root(&home));
    stands(&made_in("de", &home, "one", programs()));
    assert!(walked(&root(&home)) == english, "the English one changed");

    let find = |guide: &Path, words: &str| {
        let output = within(guide, &home, &["search", "mine", words]);
        String::from_utf8(output.stdout).unwrap()
    };
    let german = german(&home);
    for typed in ["Regenschirm", "regenschirm"] {
        let found = find(&german, typed);
        assert!(found.contains("2 Datei behalten.pdf"), "{found}");
        assert_eq!(found.matches(".pdf").count(), 1, "{found}");
    }
    for typed in ["14. März 2026", "14.3.2026"] {
        let photos = find(&german, typed);
        assert_eq!(photos.matches("IMG_52").count(), 4, "{typed}: {photos}");
        assert!(!photos.contains("IMG_4870"), "{photos}");
    }
    assert!(!find(&german, "umbrella").contains(".pdf"));
    assert!(!find(&root(&home), "Regenschirm").contains(".pdf"));
    // Its folder is read by nobody else either.
    let refused = home.jsr(&["folders", "add", name(&german.join("files"))]);
    assert!(!refused.status.success(), "{refused:?}");
}

#[test]
fn only_the_guide_itself_may_read_its_folder() {
    let home = Home::new();
    stands(&make(&home, "one", programs()));
    let files = root(&home).join("files");
    // Neither the person whose guide it is, nor somebody else's JustSearch.
    for someone in [&home, &Home::new()] {
        let refused = someone.jsr(&["folders", "add", name(&files)]);
        assert!(!refused.status.success(), "{refused:?}");
    }
    // And the guide no other folder inside a place of JustSearch.
    for other in [
        root(&home),
        home.places.data.clone(),
        root(&home).join("data"),
    ] {
        let refused = inside(&home, &["folders", "add", name(&other)]);
        assert!(!refused.status.success(), "{refused:?}");
    }
}

#[test]
fn it_is_made_anew_when_a_part_is_missing_or_the_program_brings_others() {
    let home = Home::new();
    stands(&make(&home, "one", programs()));
    let made = root(&home).join("made");
    let index = root(&home).join("data/justsearch");
    let index = if cfg!(windows) {
        root(&home).join("data/JustSearch")
    } else {
        index
    };
    let written = || fs::metadata(&made).unwrap().modified().unwrap();
    let first = written();
    stands(&make(&home, "one", programs()));
    assert_eq!(written(), first, "what stands is left alone");
    fs::remove_file(root(&home).join("files/3 Find a photo.pdf")).unwrap();
    stands(&make(&home, "one", programs()));
    fs::remove_dir_all(&index).unwrap();
    stands(&make(&home, "one", programs()));
    let passage = root(&home).join("files/4 Keep a passage.pdf");
    let printed = fs::read(&passage).unwrap();
    fs::write(&passage, "other words").unwrap();
    stands(&make(&home, "one", programs()));
    assert!(fs::read(&passage).unwrap() == printed, "written over");
    fs::write(root(&home).join("files/2 Keep a file.pdf"), "older words").unwrap();
    stands(&make(&home, "two", programs()));
    assert_eq!(fs::read(&made).unwrap(), b"two");
    let found = inside(&home, &["search", "mine", "umbrella"]);
    assert!(String::from_utf8_lossy(&found.stdout).contains("2 Keep a file.pdf"));
}

#[test]
fn what_cannot_be_made_is_said_and_never_taken_for_a_guide() {
    let home = Home::new();
    // No program that could read its files.
    let told = make(&home, "one", &home.folder("nothing here"));
    assert!(
        told.contains("refused") && told.contains("stands false"),
        "{told}"
    );
    assert!(told.contains("scope false"), "{told}");
    // Later it can.
    stands(&make(&home, "one", programs()));
    // Its own settings changed to another folder: nothing of that is shown as the guide.
    let docs = home.folder("Documents");
    fs::write(docs.join("diary.txt"), "umbrella").unwrap();
    assert!(
        inside(&home, &["folders", "add", name(&docs)])
            .status
            .success()
    );
    let settings = root(&home).join("config");
    let changed = others_in(&settings);
    assert!(changed.contains("Documents"), "{changed}");
    let output = make(&home, "one", &home.folder("nothing here"));
    assert!(output.contains("scope false"), "{output}");
}

fn others_in(folder: &Path) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        text += &if path.is_dir() {
            others_in(&path)
        } else {
            fs::read_to_string(path).unwrap_or_default()
        };
    }
    text
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_its_folder_is_never_followed() {
    for part in ["how-it-works", "how-it-works/files"] {
        let home = Home::new();
        stands(&make(&home, "one", programs()));
        let theirs = home.folder("Documents");
        fs::write(theirs.join("made"), "mine").unwrap();
        fs::write(theirs.join("2 Keep a file.pdf"), "mine").unwrap();
        let at = home.places.data.join(part);
        fs::remove_dir_all(&at).unwrap();
        std::os::unix::fs::symlink(&theirs, &at).unwrap();
        let told = make(&home, "two", programs());
        assert!(told.contains("refused"), "{part}: {told}");
        for file in ["made", "2 Keep a file.pdf"] {
            assert_eq!(fs::read(theirs.join(file)).unwrap(), b"mine", "{part}");
        }
        assert_eq!(fs::read_dir(&theirs).unwrap().count(), 2, "{part}");
    }
}
