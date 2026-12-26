//! `jsr programs`: installing over, beside and after everything an installer can meet.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use jsr_sys::owned;
use personal_support::{Home, copy_program};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

const LETTER: &str = if cfg!(windows) {
    "letter.exe"
} else {
    "letter"
};
const JSR: &str = if cfg!(windows) { "jsr.exe" } else { "jsr" };

struct Trial {
    home: Home,
    target: PathBuf,
}

impl Trial {
    fn new() -> Self {
        let home = Home::new();
        // A name with a space and a letter outside ASCII, as a Windows user folder can have.
        let target = home.root.join("Programme ä").join("JustSearch Desktop");
        Self { home, target }
    }

    fn unpacked(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let folder = self.home.root.join(name);
        fs::create_dir(&folder).unwrap();
        let mut list = String::new();
        for (file, text) in files {
            fs::write(folder.join(file), text).unwrap();
            let sum = jsr_engine::hex(&Sha256::digest(text));
            list.push_str(&format!("{sum}  {file}\n"));
        }
        fs::write(folder.join("programs.txt"), list).unwrap();
        fs::write(folder.join("uninstall.exe"), format!("uninstall {name}")).unwrap();
        folder
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.home.command(&["programs"]);
        // No service manager: the test must never meet the real one of whoever runs it.
        if !cfg!(windows) {
            let nothing = self.home.root.join("no programs");
            let _ = fs::create_dir(&nothing);
            command.env("PATH", nothing);
        }
        command.args(args);
        command
    }

    fn install(&self, unpacked: &Path, stage: Option<&str>) -> Output {
        let mut command = self.command(&["install"]);
        command
            .arg(unpacked)
            .arg(&self.target)
            .args(["--wait", "1"]);
        if let Some(stage) = stage {
            command.env("JSR_STOP_RUN", stage);
        }
        command.output().unwrap()
    }

    fn remove(&self) -> Output {
        let mut command = self.command(&["remove"]);
        command.arg(&self.target).args(["--wait", "1"]);
        command.output().unwrap()
    }

    /// `remove`, then what the uninstaller does after it: its entries, itself and the rest.
    #[track_caller]
    fn uninstall(&self) {
        good(&self.remove());
        // An entry must never be left without the program it starts.
        for left in ["uninstall.exe", "programs.txt"] {
            assert!(self.target.join(left).is_file(), "{left}");
        }
        for gone in [LETTER, JSR, "gone.dll"] {
            assert!(!self.target.join(gone).exists(), "{gone}");
        }
        fs::remove_file(self.target.join("uninstall.exe")).unwrap();
        good(&self.remove());
    }

    fn app(&self, args: &[&str]) -> String {
        self.home.ok(&[&["--installed"], args].concat())
    }

    fn neighbours(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.target.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

#[track_caller]
fn good(output: &Output) {
    assert!(output.status.success(), "{output:?}");
}

fn tree(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if entry.file_type().unwrap().is_dir() {
            for (inner, bytes) in tree(&entry.path()) {
                found.insert(format!("{name}/{inner}"), bytes);
            }
        } else {
            found.insert(name, fs::read(entry.path()).unwrap());
        }
    }
    found
}

const ONE: &[(&str, &str)] = &[
    (LETTER, "window 1"),
    (JSR, "search 1"),
    ("gone.dll", "only in 1"),
];
const TWO: &[(&str, &str)] = &[
    (LETTER, "window 2"),
    (JSR, "search 2"),
    ("new.dll", "only in 2"),
];

#[test]
fn programs_install_and_update_keep_what_is_not_ours() {
    let t = Trial::new();
    let (one, two) = (t.unpacked("one", ONE), t.unpacked("two", TWO));
    good(&t.install(&one, None));
    assert_eq!(tree(&t.target), tree(&one));
    // Someone's own file, a folder with their portable index, and a name the update brings.
    fs::write(t.target.join("notes.txt"), "mine").unwrap();
    fs::write(t.target.join("new.dll"), "mine too").unwrap();
    fs::create_dir(t.target.join("Letter.profile")).unwrap();
    fs::write(t.target.join("Letter.profile/index"), "hours of work").unwrap();
    good(&t.install(&two, None));
    let mut expected = tree(&two);
    expected.insert("notes.txt".into(), b"mine".to_vec());
    expected.insert("kept-1-new.dll".into(), b"mine too".to_vec());
    expected.insert("Letter.profile/index".into(), b"hours of work".to_vec());
    assert_eq!(tree(&t.target), expected);
    good(&t.install(&two, None));
    assert_eq!(tree(&t.target), expected);
    assert_eq!(t.neighbours(), ["JustSearch Desktop"]);
}

#[test]
fn programs_damaged_or_missing_files_change_nothing() {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    good(&t.install(&one, None));
    for (case, spoil) in [
        ("damaged", Some("window X")),
        ("missing", None),
        ("unlisted", Some("window 2")),
    ] {
        let two = t.unpacked(case, TWO);
        match spoil {
            Some(text) => fs::write(two.join(LETTER), text).unwrap(),
            None => fs::remove_file(two.join(LETTER)).unwrap(),
        }
        if case == "unlisted" {
            fs::write(two.join("programs.txt"), "0000  letter.exe\n").unwrap();
        }
        let output = t.install(&two, None);
        assert_eq!(code(&output), 1, "{case}: {output:?}");
        assert_eq!(tree(&t.target), tree(&one), "{case}");
        assert_eq!(t.neighbours(), ["JustSearch Desktop"], "{case}");
    }
}

#[test]
fn programs_refuse_a_folder_that_is_not_ours() {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    fs::create_dir_all(&t.target).unwrap();
    fs::write(t.target.join("thesis.docx"), "years").unwrap();
    let before = tree(&t.target);
    assert_eq!(code(&t.install(&one, None)), 1);
    assert_eq!(code(&t.remove()), 1);
    assert_eq!(tree(&t.target), before);
    // A list that names a file outside the folder is no list of ours.
    let sum = "0".repeat(64);
    for name in ["../thesis.docx", "..", "a/b", "a\\b", "c:x", ".hidden"] {
        fs::write(t.target.join("programs.txt"), format!("{sum}  {name}\n")).unwrap();
        assert_eq!(code(&t.remove()), 1, "{name}");
        assert!(t.target.join("thesis.docx").is_file());
    }
}

#[cfg(unix)]
#[test]
fn programs_never_follow_a_link() {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    let elsewhere = t.home.folder("elsewhere");
    fs::write(elsewhere.join("thesis.docx"), "years").unwrap();
    fs::copy(one.join("programs.txt"), elsewhere.join("programs.txt")).unwrap();
    let before = tree(&elsewhere);
    for ending in ["", ".new", ".old"] {
        let mut link = t.target.clone().into_os_string();
        link.push(ending);
        let link = PathBuf::from(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
        assert_eq!(code(&t.install(&one, None)), 1, "{ending}");
        assert_eq!(tree(&elsewhere), before, "{ending}");
        fs::remove_file(link).unwrap();
    }
}

/// A program that keeps running from the installed folder until its input closes.
fn busy(t: &Trial, name: &str) -> Child {
    let path = t.target.join(name);
    let mut command = Command::new(&path);
    for (key, value) in t.home.command(&[]).get_envs() {
        command.env(key, value.unwrap());
    }
    let mut child = command
        .arg("tokens")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let began = Instant::now();
    while !jsr_sys::program_in_use(&path) {
        assert!(child.try_wait().unwrap().is_none(), "ended early");
        assert!(began.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(5));
    }
    child
}

fn in_use(name: &str, expected: i32) {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    good(&t.install(&one, None));
    copy_program(env!("CARGO_BIN_EXE_jsr"), t.target.join(name));
    let loader = Path::new(env!("CARGO_BIN_EXE_jsr")).with_file_name("WebView2Loader.dll");
    if cfg!(windows) && loader.is_file() {
        fs::copy(loader, t.target.join("WebView2Loader.dll")).unwrap();
    }
    let before = tree(&t.target);
    let mut child = busy(&t, name);
    let two = t.unpacked("two", TWO);
    let refusals = [t.install(&two, None), t.remove()];
    drop(child.stdin.take());
    child.wait().unwrap();
    for refusal in refusals {
        assert_eq!(code(&refusal), expected, "{refusal:?}");
    }
    assert_eq!(tree(&t.target), before);
    assert_eq!(t.neighbours(), ["JustSearch Desktop"]);
    good(&t.install(&two, None));
    assert_eq!(fs::read(t.target.join(LETTER)).unwrap(), b"window 2");
}

#[test]
fn programs_wait_for_the_window_to_close() {
    in_use(LETTER, 10);
}

#[test]
fn programs_wait_for_an_assistant_to_close() {
    in_use(JSR, 12);
}

#[test]
fn programs_ask_a_working_run_to_stop_and_change_no_choice() {
    let t = Trial::new();
    let (one, two) = (t.unpacked("one", ONE), t.unpacked("two", TWO));
    good(&t.install(&one, None));
    let docs = t.home.folder("docs");
    fs::write(docs.join("a.txt"), "seaglass").unwrap();
    t.app(&["folders", "add", docs.to_str().unwrap()]);
    t.app(&["run", "--light"]);
    let (settings, run) = if cfg!(windows) {
        (
            t.home.home().join("config/JustSearch Desktop"),
            t.home.home().join("data/JustSearch Desktop/run"),
        )
    } else {
        (
            t.home.home().join("config/justsearch-desktop"),
            t.home.home().join("state/justsearch-desktop"),
        )
    };
    let read = || -> serde_json::Value {
        serde_json::from_slice(&fs::read(settings.join("settings.json")).unwrap()).unwrap()
    };
    let before = read();
    let hold = owned::lock(&run.join("run-lock"), false).unwrap();
    let refused = t.install(&two, None);
    assert_eq!(code(&refused), 11, "{refused:?}");
    assert_eq!(tree(&t.target), tree(&one));
    let mut asked = read();
    assert_eq!(
        asked["change"],
        before["change"].as_u64().unwrap() + 1,
        "a working run stops at its next commit when this number changes"
    );
    asked["change"] = before["change"].clone();
    assert_eq!(asked, before);
    hold.unlock().unwrap();
    good(&t.install(&two, None));
    assert_eq!(tree(&t.target), tree(&two));
    // Nobody is asked to stop when nothing works, and the next run works as before.
    assert_eq!(read()["change"], before["change"].as_u64().unwrap() + 1);
    fs::write(docs.join("b.txt"), "nightjar").unwrap();
    t.app(&["run", "--light"]);
    assert!(
        t.app(&["search", "mine", "nightjar", "--json"])
            .contains("b.txt")
    );
}

#[test]
fn programs_remove_leaves_data_and_foreign_files() {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    good(&t.install(&one, None));
    let docs = t.home.folder("docs");
    fs::write(docs.join("a.txt"), "seaglass").unwrap();
    t.app(&["folders", "add", docs.to_str().unwrap()]);
    t.app(&["run", "--light"]);
    fs::write(t.target.join("notes.txt"), "mine").unwrap();
    t.uninstall();
    assert_eq!(
        tree(&t.target),
        BTreeMap::from([
            ("notes.txt".to_owned(), b"mine".to_vec()),
            ("programs.txt".to_owned(), Vec::new())
        ])
    );
    // Nothing is left to remove, and the file never stands in the way of installing again.
    assert_eq!(code(&t.remove()), 1);
    good(&t.install(&one, None));
    assert_eq!(fs::read(t.target.join("notes.txt")).unwrap(), b"mine");
    assert_eq!(t.neighbours(), ["JustSearch Desktop"]);
    fs::remove_file(t.target.join("notes.txt")).unwrap();
    assert!(
        t.app(&["search", "mine", "seaglass", "--json"])
            .contains("a.txt")
    );
    t.uninstall();
    assert!(!t.target.exists());
    assert!(
        t.app(&["search", "mine", "seaglass", "--json"])
            .contains("a.txt")
    );
}

#[test]
fn programs_install_where_the_profile_is_not_ours() {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    let name = if cfg!(windows) {
        "data/JustSearch Desktop"
    } else {
        "data/justsearch-desktop"
    };
    let foreign = t.home.home().join(name);
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("other.txt"), "not ours").unwrap();
    good(&t.install(&one, None));
    assert_eq!(tree(&t.target), tree(&one));
    // The schedule goes by its names, so nobody has to keep programs they cannot use.
    t.uninstall();
    assert!(!t.target.exists());
    assert_eq!(fs::read(foreign.join("other.txt")).unwrap(), b"not ours");
}

/// The first run was killed between making its folder and marking it.
#[test]
fn programs_leave_an_unfinished_run_place_usable() {
    let t = Trial::new();
    let data = t.home.home().join(if cfg!(windows) {
        "data/JustSearch Desktop"
    } else {
        "state/justsearch-desktop"
    });
    let run = if cfg!(windows) {
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("justsearch-place"), "justsearch data 1\n").unwrap();
        data.join("run")
    } else {
        data
    };
    fs::create_dir_all(&run).unwrap();
    good(&t.install(&t.unpacked("one", ONE), None));
    assert!(tree(&run).is_empty());
    let docs = t.home.folder("docs");
    fs::write(docs.join("a.txt"), "seaglass").unwrap();
    t.app(&["folders", "add", docs.to_str().unwrap()]);
    t.app(&["run", "--light"]);
}

/// Somebody moved the index to another disk and put a link in its place.
#[cfg(unix)]
#[test]
fn programs_can_be_removed_when_the_data_folder_is_a_link() {
    let t = Trial::new();
    good(&t.install(&t.unpacked("one", ONE), None));
    let other = t.home.folder("other disk");
    fs::write(other.join("indexes.json"), "theirs").unwrap();
    let data = t.home.home().join("data");
    fs::create_dir_all(&data).unwrap();
    std::os::unix::fs::symlink(&other, data.join("justsearch-desktop")).unwrap();
    t.uninstall();
    assert!(!t.target.exists());
    assert_eq!(
        tree(&other),
        BTreeMap::from([("indexes.json".to_owned(), b"theirs".to_vec())])
    );
}

#[test]
fn programs_older_than_the_data_are_not_installed_but_can_be_removed() {
    let t = Trial::new();
    let (one, two) = (t.unpacked("one", ONE), t.unpacked("two", TWO));
    good(&t.install(&one, None));
    let docs = t.home.folder("docs");
    fs::write(docs.join("a.txt"), "seaglass").unwrap();
    t.app(&["folders", "add", docs.to_str().unwrap()]);
    t.app(&["run", "--light"]);
    let name = if cfg!(windows) {
        "data/JustSearch Desktop/indexes.json"
    } else {
        "data/justsearch-desktop/indexes.json"
    };
    let registry = t.home.home().join(name);
    let mut newer: serde_json::Value =
        serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap();
    newer["form"] = 9999.into();
    fs::write(&registry, newer.to_string()).unwrap();
    assert_eq!(code(&t.install(&two, None)), 18);
    assert_eq!(tree(&t.target), tree(&one));
    assert_eq!(t.neighbours(), ["JustSearch Desktop"]);
    good(&t.remove());
    assert_eq!(fs::read_to_string(&registry).unwrap(), newer.to_string());
}

#[test]
fn programs_name_a_download_that_goes_on_without_the_window() {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    good(&t.install(&one, None));
    // Nothing is downloaded yet, so the check fails; it makes the models place.
    let mut check = t
        .home
        .command(&["--installed", "models", "check", "bekko-a8m"]);
    assert_eq!(code(&check.output().unwrap()), 1);
    let models = t.home.home().join(if cfg!(windows) {
        "data/JustSearch Desktop/models"
    } else {
        "data/justsearch-desktop/models"
    });
    fs::create_dir_all(&models).unwrap();
    let _download = owned::lock(&models.join("bekko-a8m.lock"), false).unwrap();
    // Alone the lock is no reason to wait: nothing of the programs is in use.
    good(&t.install(&one, None));
    copy_program(env!("CARGO_BIN_EXE_jsr"), t.target.join(JSR));
    let mut child = busy(&t, JSR);
    let refusal = t.install(&one, None);
    drop(child.stdin.take());
    child.wait().unwrap();
    assert_eq!(code(&refusal), 19, "{refusal:?}");
}

#[test]
fn programs_beside_a_list_use_the_installed_profile() {
    let t = Trial::new();
    let bin = t.home.folder("bin");
    for program in [env!("CARGO_BIN_EXE_jsr"), env!("CARGO_BIN_EXE_jsr-run")] {
        let name = Path::new(program).file_name().unwrap();
        copy_program(program, bin.join(name));
    }
    let docs = t.home.folder("docs");
    fs::write(docs.join("a.txt"), "seaglass").unwrap();
    t.app(&["folders", "add", docs.to_str().unwrap()]);
    let start = |name: &str, args: &[&str]| {
        let mut command = Command::new(bin.join(name));
        for (key, value) in t.home.command(&[]).get_envs() {
            command.env(key, value.unwrap());
        }
        let output = command.args(args).output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(!start(JSR, &["folders", "--json"]).contains("docs"));
    fs::write(bin.join("programs.txt"), "any").unwrap();
    assert!(start(JSR, &["folders", "--json"]).contains("docs"));
    start(
        if cfg!(windows) {
            "jsr-run.exe"
        } else {
            "jsr-run"
        },
        &["--light"],
    );
    assert!(start(JSR, &["search", "mine", "seaglass", "--json"]).contains("a.txt"));
}

/// Killed at each stage, the last or the new programs stand whole in their place, except
/// between the two renames; installing again always repairs it and loses nothing foreign.
#[cfg(feature = "planted")]
#[test]
fn programs_killed_at_any_stage_are_repaired_by_the_next_install() {
    for (stage, standing) in [
        ("programs-copied", Some(1)),
        ("programs-apart", None),
        ("programs-swapped", Some(2)),
        ("programs-tidying", Some(2)),
        ("programs-removing", Some(2)),
    ] {
        let t = Trial::new();
        let (one, two) = (t.unpacked("one", ONE), t.unpacked("two", TWO));
        good(&t.install(&one, None));
        fs::write(t.target.join("notes.txt"), "mine").unwrap();
        assert_eq!(code(&t.install(&two, Some(stage))), 99, "{stage}");
        match standing {
            Some(1) => assert_eq!(fs::read(t.target.join(LETTER)).unwrap(), b"window 1"),
            Some(_) => assert_eq!(fs::read(t.target.join(LETTER)).unwrap(), b"window 2"),
            None => assert!(!t.target.exists(), "{stage}"),
        }
        good(&t.install(&two, None));
        let mut expected = tree(&two);
        expected.insert("notes.txt".into(), b"mine".to_vec());
        assert_eq!(tree(&t.target), expected, "{stage}");
        assert_eq!(t.neighbours(), ["JustSearch Desktop"], "{stage}");
    }
}

#[cfg(feature = "planted")]
#[test]
fn programs_come_back_when_the_new_ones_cannot_be_placed() {
    let t = Trial::new();
    let (one, two) = (t.unpacked("one", ONE), t.unpacked("two", TWO));
    good(&t.install(&one, None));
    assert_eq!(code(&t.install(&two, Some("programs-lost"))), 1);
    assert_eq!(tree(&t.target), tree(&one));
    assert_eq!(t.neighbours(), ["JustSearch Desktop"]);
}

#[cfg(feature = "planted")]
#[test]
fn programs_come_back_when_a_new_file_is_taken_away_at_once() {
    let t = Trial::new();
    let (one, two) = (t.unpacked("one", ONE), t.unpacked("two", TWO));
    assert_eq!(code(&t.install(&one, Some("programs-spoiled"))), 1);
    assert!(!t.target.exists());
    good(&t.install(&one, None));
    assert_eq!(code(&t.install(&two, Some("programs-spoiled"))), 1);
    assert_eq!(tree(&t.target), tree(&one));
    assert_eq!(t.neighbours(), ["JustSearch Desktop"]);
}

/// Wherever a removal is cut short, what the uninstaller needs to start again is still there
/// as long as any other program file is.
#[cfg(feature = "planted")]
#[test]
fn programs_killed_while_removing_can_be_removed_again() {
    for n in 0..3 {
        let t = Trial::new();
        good(&t.install(&t.unpacked("one", ONE), None));
        let mut command = t.command(&["remove"]);
        command
            .arg(&t.target)
            .env("JSR_STOP_RUN", format!("programs-removing-{n}"));
        assert_eq!(code(&command.output().unwrap()), 99, "{n}");
        assert!(t.target.join("programs.txt").is_file(), "{n}");
        for needed in [JSR, "uninstall.exe"] {
            let others = [LETTER, "gone.dll"]
                .iter()
                .any(|f| t.target.join(f).exists());
            assert!(!others || t.target.join(needed).is_file(), "{n}: {needed}");
        }
        t.uninstall();
        assert_eq!(t.neighbours(), Vec::<String>::new(), "{n}");
    }
}

#[test]
fn programs_removed_take_the_remains_of_cut_short_updates_along() {
    let t = Trial::new();
    good(&t.install(&t.unpacked("one", ONE), None));
    // As an update leaves them that was killed while tidying, and one while copying.
    let mut old = t.target.clone().into_os_string();
    old.push(".old");
    fs::rename(t.unpacked("zero", ONE), &old).unwrap();
    let mut new = t.target.clone().into_os_string();
    new.push(".new");
    fs::create_dir(&new).unwrap();
    fs::write(PathBuf::from(&new).join("part.dll"), "part").unwrap();
    t.uninstall();
    assert_eq!(t.neighbours(), Vec::<String>::new());
}

/// A terminal that stood in the folder can leave it behind empty.
#[test]
fn programs_take_an_empty_folder_and_leave_none() {
    let t = Trial::new();
    let one = t.unpacked("one", ONE);
    fs::create_dir_all(&t.target).unwrap();
    good(&t.install(&one, None));
    assert_eq!(t.neighbours(), ["JustSearch Desktop"]);
    let mut old = t.target.clone().into_os_string();
    old.push(".old");
    fs::create_dir(&old).unwrap();
    t.uninstall();
    assert_eq!(t.neighbours(), Vec::<String>::new());
}

/// The setup reads what it shows from a file: whole letters, and no more than it can hold.
#[test]
fn programs_tell_the_setup_in_whole_letters_and_within_its_room() {
    let trial = Trial::new();
    good(&trial.install(&trial.unpacked("one", ONE), None));
    let documents = trial.home.folder("Documents");
    trial.app(&["folders", "add", documents.to_str().unwrap()]);
    let settings = trial.home.places.settings.with_file_name(if cfg!(windows) {
        "JustSearch Desktop"
    } else {
        "justsearch-desktop"
    });
    for n in 0..30 {
        let file = format!("Prüfung {n} {}.txt", "ü".repeat(90));
        fs::write(settings.join(file), "mine").unwrap();
    }
    let told = trial.home.root.join("told.txt");
    let mut command = trial.command(&["remove"]);
    command.arg(&trial.target).args(["--data", "--wait", "1"]);
    good(&command.arg("--told").arg(&told).output().unwrap());
    let units: Vec<_> = fs::read(&told)
        .unwrap()
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    assert!(units.len() < 940, "{}", units.len());
    let text = String::from_utf16(&units).unwrap();
    assert!(text.starts_with("Deleted"), "{text}");
    assert!(
        text.contains("Prüfung ") && text.contains("ü.txt"),
        "{text}"
    );
    assert!(text.lines().last().unwrap().starts_with("and "), "{text}");
    let mut command = trial.command(&["remove"]);
    command.arg(&trial.target).args(["--wait", "1"]);
    let told = trial.home.root.join("told2.txt");
    command.arg("--told").arg(&told);
    fs::remove_file(trial.target.join("programs.txt")).unwrap();
    assert_ne!(code(&command.output().unwrap()), 0);
    assert!(fs::metadata(&told).unwrap().len() > 20);
}
