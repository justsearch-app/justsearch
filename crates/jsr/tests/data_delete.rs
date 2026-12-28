//! `jsr data delete`: everything JustSearch keeps goes, and nothing else does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use jsr_sys::{Places, owned};
use personal_support::{Home, copy_program, name};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

const PROGRAM: &str = if cfg!(windows) { "jsr.exe" } else { "jsr" };

const LETTER: &str = if cfg!(windows) {
    "letter.exe"
} else {
    "letter"
};

fn write(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Every path below a folder with its bytes; links and folders by what they are.
fn tree(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, kind) = (entry.path(), entry.file_type().unwrap());
        if kind.is_symlink() {
            found.insert(path, b"link".to_vec());
        } else if kind.is_dir() {
            found.append(&mut tree(&path));
            found.insert(path, b"folder".to_vec());
        } else {
            let bytes = match fs::read(&path) {
                // On Windows nobody else reads a held lock file (ERROR_LOCK_VIOLATION). It is empty.
                Err(e) if cfg!(windows) && e.raw_os_error() == Some(33) => {
                    assert_eq!(fs::metadata(&path).unwrap().len(), 0, "{path:?}");
                    Vec::new()
                }
                read => read.unwrap(),
            };
            found.insert(path, bytes);
        }
    }
    found
}

#[cfg(unix)]
fn link(from: PathBuf, to: &Path) {
    std::os::unix::fs::symlink(to, from).unwrap();
}
/// A junction: any person may make one.
#[cfg(windows)]
fn link(from: PathBuf, to: &Path) {
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&from, &to.to_path_buf()])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

struct Full {
    home: Home,
    /// Everything that must never change: documents and what planted links lead to.
    others: PathBuf,
    before: BTreeMap<PathBuf, Vec<u8>>,
}

impl Full {
    /// A profile with everything JustSearch can have made, and a link inside each kind of folder.
    fn new() -> Self {
        let home = Home::new();
        let others = home.folder("Documents");
        for n in 0..3 {
            write(others.join(format!("letter {n}.txt")), "a seaglass lantern");
        }
        write(others.join("elsewhere/thesis.docx"), "years of work");
        home.ok(&["folders", "add", name(&others)]);
        home.ok(&["run"]);
        let Places {
            settings,
            data,
            models,
            run,
        } = home.places.clone();
        // An index that a newer format replaced: nobody's registry names it any more.
        fs::create_dir(data.join("index-2")).unwrap();
        for entry in fs::read_dir(data.join("index-1")).unwrap().flatten() {
            fs::copy(entry.path(), data.join("index-2").join(entry.file_name())).unwrap();
        }
        home.jsr(&["models", "check", "bekko-a8m"]);
        for file in [
            "agreed.json",
            "bekko-a8m.lock",
            "bekko-a8m.fetch.json",
            "bekko-a8m-c1c2d91b/onnx/model.onnx.part",
            "bekko-a8m-c1c2d91b/.bekko-a8m-probe/onnx/model.onnx",
            "bekko-a8m-0123abcd/onnx/model.onnx",
            "agreed.lock",
            ".agreed.json.41-99.new",
        ] {
            write(models.join(file), "model");
        }
        if !cfg!(windows) {
            // The last one is a language of this system that the catalogue does not know.
            for file in [
                "deu.lock",
                "deu.system.json",
                "tessdata/deu.traineddata",
                "tessdata/eng.traineddata.0123abcd.part",
                "tessdata/.fra-probe/fra.traineddata",
                "Latin.lock",
                "tessdata/Latin.traineddata",
            ] {
                write(models.join(file), "model");
            }
            write(
                models.join("Latin.system.json"),
                r#"{"source":{"size":5},"local":{"size":5}}"#,
            );
        }
        for file in [
            "window.json",
            ".settings.json.41-99.new",
            "updates.json",
            "updates-lock",
            ".updates.json.41-99.new",
        ] {
            write(settings.join(file), "{}");
        }
        write(data.join("cache/view/EBWebView/Default/Cookies"), "view");
        for file in [
            "spaces.json",
            "spaces-lock",
            "spaces.damaged-1.json",
            "spaces.damaged-9.json",
            ".spaces.json.41-99.new",
            "cards.json",
            ".cards.json.41-99.new",
            "added.json",
            ".added.json.41-99.new",
            "feedback.json",
            "feedback-lock",
            "feedback-drafts.json",
            ".feedback.json.41-99.new",
            "days.bin",
            ".days.bin.41-99.new",
            "how-it-works/made",
            "how-it-works/lock",
            "how-it-works/files/2 Keep a file.pdf",
            "how-it-works/files/IMG_5201.jpg",
            "how-it-works/files/.IMG_5204.jpg.41-99.new",
            "how-it-works/config/justsearch/settings.json",
            "how-it-works/data/justsearch/index-1/anything",
            "how-it-works/state/justsearch/run.json",
            "so-funktioniert-es/made",
            "so-funktioniert-es/files/2 Datei behalten.pdf",
            "so-funktioniert-es/files/IMG_5201.jpg",
            "so-funktioniert-es/data/justsearch/index-1/anything",
        ] {
            write(data.join(file), "kept files");
        }
        write(run.join("letter-events.log"), "event");
        write(run.join("window-lock"), "");
        write(run.join("window-call"), "left");
        for file in [
            "update-lock",
            "update/version.json",
            "update/version.json.sig",
            "update/package.part",
            "update/package-setup.exe",
            if cfg!(windows) {
                "update-work/jsr.exe"
            } else {
                "update-work/jsr"
            },
        ] {
            write(run.join(file), "a newer version");
        }
        fs::remove_dir(run.join("scratch")).unwrap();
        write(run.join("justsearch-light.xml"), "task");
        for folder in [
            data.join("index-1/run-00000000000000000000-link"),
            data.join("index-2/pin-00000000000000000000"),
            models.join("bekko-a8m-0123abcd/tokenizer.json"),
            data.join("cache/view/EBWebView/link"),
            data.join("cache/view/storage"),
            run.join("scratch"),
            models.join("bekko-a8m-89abcdef"),
        ] {
            link(folder, &others.join("elsewhere"));
        }
        let before = tree(&others);
        Self {
            home,
            others,
            before,
        }
    }

    fn delete(&self, stage: Option<&str>) -> Output {
        let mut command = self.command(&["data", "delete", "--wait", "1"]);
        if let Some(stage) = stage {
            command.env("JSR_STOP_RUN", stage);
        }
        command.output().unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.home.command(args);
        quiet(&self.home, &mut command);
        command
    }

    fn places(&self) -> [&PathBuf; 4] {
        let p = &self.home.places;
        [&p.settings, &p.data, &p.models, &p.run]
    }

    #[track_caller]
    fn untouched(&self) {
        assert_eq!(tree(&self.others), self.before);
    }

    #[track_caller]
    fn nothing_left(&self) {
        for place in self.places() {
            assert!(fs::symlink_metadata(place).is_err(), "{:?}", tree(place));
        }
        self.untouched();
    }

    #[track_caller]
    fn starts_as_new(&self) {
        assert!(!self.home.ok(&["folders"]).contains("Documents"));
        self.home.ok(&["folders", "add", name(&self.others)]);
        self.home.ok(&["run"]);
        let found = self.home.ok(&["search", "mine", "seaglass"]);
        // Three identical letters: which one leads follows their times.
        assert!(found.contains("[3 locations"), "{found}");
    }
}

/// No service manager: the test must never meet the real one of whoever runs it.
fn quiet(home: &Home, command: &mut Command) {
    if !cfg!(windows) {
        command.env("PATH", home.folder("no programs"));
    }
}

#[track_caller]
fn code(output: &Output, expected: i32) -> String {
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
    text
}

#[test]
fn data_delete_takes_everything_of_ours_and_follows_no_link() {
    let full = Full::new();
    if !cfg!(windows) {
        let units = full.home.home().join("config/systemd/user");
        write(units.join("justsearch.timer"), "ours");
        write(units.join("backup.timer"), "theirs");
    }
    let all = tree(&full.home.root);
    let told = full.home.ok(&["data"]);
    for place in full.places() {
        assert!(told.contains(&*place.to_string_lossy()), "{told}");
    }
    assert_eq!(tree(&full.home.root), all, "looking deletes nothing");
    let told = code(&full.delete(None), 0);
    assert!(
        told.starts_with("Deleted") && told.lines().count() == 1,
        "{told}"
    );
    full.nothing_left();
    if !cfg!(windows) {
        let units = full.home.home().join("config/systemd/user");
        assert!(!units.join("justsearch.timer").exists());
        assert!(units.join("backup.timer").exists());
    }
    assert!(code(&full.delete(None), 0).contains("keeps nothing"));
    full.starts_as_new();
}

/// What is said at the end comes from the window's program, which can't know any more what was chosen.
#[cfg(unix)]
#[test]
fn data_delete_from_the_window_says_goodbye_in_its_language() {
    use std::os::unix::fs::PermissionsExt;
    let full = Full::new();
    let folder = full.home.folder("app");
    copy_program(env!("CARGO_BIN_EXE_jsr"), folder.join(PROGRAM));
    let letter = folder.join(LETTER);
    write(
        letter.clone(),
        "#!/bin/sh\necho \"$@\" >>\"${0%/*}/said\"\n",
    );
    fs::set_permissions(&letter, fs::Permissions::from_mode(0o755)).unwrap();
    for language in ["de", "en"] {
        full.home.speaks(language);
        let template = full.command(&["data", "delete", "--after-window"]);
        let mut command = Command::new(folder.join(PROGRAM));
        command.args(template.get_args()).stdin(Stdio::null());
        command.envs(template.get_envs().filter_map(|(k, v)| Some((k, v?))));
        code(&command.output().unwrap(), 0);
        full.nothing_left();
        full.home.ok(&["folders", "add", name(&full.others)]);
    }
    let said = fs::read_to_string(folder.join("said")).unwrap();
    let said: Vec<_> = said.lines().collect();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said.iter()
            .all(|line| line.starts_with("--tell done Deleted"))
    );
    assert!(
        said[0].ends_with(" de") && !said[1].ends_with(" de"),
        "{said:?}"
    );
}

#[test]
fn data_delete_leaves_and_names_what_it_did_not_make() {
    let full = Full::new();
    let p = &full.home.places;
    let theirs = [
        p.settings.join("notes.txt"),
        p.data.join("so-funktioniert-es/notes.txt"),
        p.data.join("Photos/1.jpg"),
        p.data.join("index-1/thesis.docx"),
        p.data.join("index-old/thesis.docx"),
        p.data.join("cache/other/file"),
        p.models.join("my-model.onnx"),
        p.models.join("notes.json"),
        p.models.join("tessdata/readme.txt"),
        p.run.join("journal.log.txt"),
        // Names that only look like ours.
        p.models.join("backup-20261218/diary.txt"),
        p.models.join("new.json"),
        p.models.join("old.lock"),
        p.models.join("bekko-a8m-c1c2d91b/onnx/notes.txt"),
        p.models.join("bekko-a8m-0123abcd/justsearch-index"),
        p.models.join("tessdata/deu_mine.traineddata"),
        p.data.join("cache/view/papers/thesis.docx"),
        p.data.join("spaces.damaged-10.json"),
        p.data.join("spaces.json.txt"),
        p.data.join("feedback.txt"),
        p.data.join("how-it-works/notes.txt"),
        p.data.join("how-it-works/files/holiday.jpg"),
        p.run.join("update/notes.txt"),
    ];
    for file in &theirs {
        write(file.clone(), "mine");
    }
    let told = code(&full.delete(None), 0);
    for file in &theirs {
        assert_eq!(fs::read(file).unwrap(), b"mine");
    }
    assert!(told.contains("more") || told.lines().count() > theirs.len());
    for named in ["notes.txt", "backup-20261218", "new.json"] {
        assert!(told.contains(named), "{named}: {told}");
    }
    let mut left: Vec<_> = full
        .places()
        .iter()
        .flat_map(|place| tree(place))
        .filter(|(path, bytes)| bytes != b"folder" && !path.ends_with("justsearch-place"))
        .map(|(path, _)| path)
        .collect();
    left.sort();
    left.dedup();
    let mut expected = theirs.to_vec();
    expected.sort();
    assert_eq!(left, expected);
    full.untouched();
    full.starts_as_new();
    code(&full.delete(None), 0);
    for file in &theirs {
        assert_eq!(fs::read(file).unwrap(), b"mine");
    }
}

/// The settings refuse such a choice; a hand edit does not, nor does a link made later.
#[test]
fn data_delete_refuses_while_a_chosen_folder_stands_inside() {
    for case in ["models", "web view", "newer settings", "linked"] {
        let full = Full::new();
        let p = &full.home.places;
        let papers = match case {
            "web view" => p.data.join("cache/view/mediakeys/papers"),
            _ => p.models.join("papers"),
        };
        write(papers.join("thesis.docx"), "years of work");
        let mut chosen = papers.clone();
        if case == "linked" {
            chosen = full.home.root.join("papers");
            link(chosen.clone(), &papers);
        }
        let file = p.settings.join("settings.json");
        let mut settings: serde_json::Value =
            serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        settings["folders"][0]["path"] = name(&chosen).into();
        if case == "newer settings" {
            settings["form"] = 9999.into();
        }
        fs::write(&file, settings.to_string()).unwrap();
        let before: Vec<_> = full.places().iter().map(|place| tree(place)).collect();
        let told = code(&full.delete(None), 20);
        assert!(told.contains("papers"), "{case}: {told}");
        let after: Vec<_> = full.places().iter().map(|place| tree(place)).collect();
        assert_eq!(after, before, "{case}");
        // Somewhere else, or gone, it is in nobody's way.
        fs::remove_dir_all(&papers).unwrap();
        code(&full.delete(None), 0);
        full.nothing_left();
    }
}

#[test]
fn data_delete_refuses_as_a_whole_when_one_place_is_not_ours() {
    for n in 0..4 {
        for case in ["no marker", "another marker", "damaged marker", "link"] {
            let full = Full::new();
            let place = full.places()[n].clone();
            let marker = place.join("justsearch-place");
            match case {
                "no marker" => fs::remove_file(marker).unwrap(),
                "another marker" => {
                    let other = full.places()[(n + 1) % 4].join("justsearch-place");
                    fs::copy(other, marker).map(|_| ()).unwrap();
                }
                "damaged marker" => fs::write(marker, "justsea").unwrap(),
                _ => {
                    let moved = full.home.root.join("moved");
                    fs::rename(&place, &moved).unwrap();
                    link(place.clone(), &moved);
                }
            }
            let before = tree(&full.home.root);
            let told = code(&full.delete(None), 20);
            assert!(
                told.contains(&*place.to_string_lossy()),
                "{n} {case}: {told}"
            );
            let mut after = tree(&full.home.root);
            after.remove(&full.home.root.join("no programs"));
            assert_eq!(after, before, "{n} {case}");
        }
    }
}

#[test]
fn data_delete_waits_for_a_run_and_names_a_download() {
    let full = Full::new();
    let run = owned::lock(&full.home.places.run.join("run-lock"), false).unwrap();
    let count = tree(&full.home.places.data).len();
    code(&full.delete(None), 11);
    assert_eq!(tree(&full.home.places.data).len(), count);
    run.unlock().unwrap();
    let lock = full.home.places.models.join("bekko-a8m.lock");
    fs::write(&lock, "").unwrap();
    let download = owned::lock(&lock, false).unwrap();
    code(&full.delete(None), 19);
    assert_eq!(tree(&full.home.places.data).len(), count);
    drop(download);
    code(&full.delete(None), 0);
    full.nothing_left();
}

/// Copies of `jsr`, one of them under the window's name.
fn programs(full: &Full) -> PathBuf {
    let bin = full.home.folder("bin");
    let jsr = Path::new(env!("CARGO_BIN_EXE_jsr"));
    for copy in [jsr.file_name().unwrap().to_str().unwrap(), LETTER] {
        copy_program(jsr, bin.join(copy));
    }
    let loader = jsr.with_file_name("WebView2Loader.dll");
    if cfg!(windows) && loader.is_file() {
        fs::copy(loader, bin.join("WebView2Loader.dll")).unwrap();
    }
    bin
}

fn here(full: &Full, bin: &Path, program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(bin.join(program));
    for (key, value) in full.command(&[]).get_envs() {
        command.env(key, value.unwrap());
    }
    command.args(args);
    command
}

fn window(full: &Full, bin: &Path) -> Child {
    let mut window = here(full, bin, LETTER, &["tokens"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    while !jsr_sys::program_in_use(&bin.join(LETTER)) {
        assert!(window.try_wait().unwrap().is_none());
    }
    window
}

fn close(mut window: Child) {
    drop(window.stdin.take());
    window.wait().unwrap();
}

#[test]
fn data_delete_is_refused_while_the_window_is_open() {
    for installed_for_all in [false, true] {
        let full = Full::new();
        let bin = programs(&full);
        if installed_for_all {
            // As in /usr/lib: nobody may write the programs, running or not.
            let mut mode = fs::metadata(bin.join(LETTER)).unwrap().permissions();
            mode.set_readonly(true);
            fs::set_permissions(bin.join(LETTER), mode).unwrap();
            if cfg!(windows) {
                continue;
            }
        }
        let delete = || here(&full, &bin, PROGRAM, &["data", "delete"]).output();
        let window = window(&full, &bin);
        let before = tree(&full.home.places.data);
        let told = code(&delete().unwrap(), 10);
        assert!(told.contains("nothing was deleted"), "{told}");
        assert_eq!(tree(&full.home.places.data), before);
        close(window);
        code(&delete().unwrap(), 0);
        full.nothing_left();
    }
}

/// The kernel names a replaced program like this, and a file can really be called so.
#[cfg(target_os = "linux")]
#[test]
fn data_delete_is_not_stopped_by_a_program_with_the_name_of_a_replaced_one() {
    let full = Full::new();
    let bin = programs(&full);
    let name = format!("{LETTER} (deleted)");
    copy_program(bin.join(LETTER), bin.join(&name));
    let mut other = here(&full, &bin, &name, &["tokens"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    while !jsr_sys::program_in_use(&bin.join(&name)) {
        assert!(other.try_wait().unwrap().is_none());
    }
    code(
        &here(&full, &bin, PROGRAM, &["data", "delete"])
            .output()
            .unwrap(),
        0,
    );
    full.nothing_left();
    close(other);
}

/// An update can exchange the program file under an open window.
#[cfg(target_os = "linux")]
#[test]
fn data_delete_sees_an_open_window_whose_program_was_replaced() {
    for installed_for_all in [false, true] {
        let full = Full::new();
        let bin = programs(&full);
        let window = window(&full, &bin);
        let (new, at) = (bin.join("new"), bin.join(LETTER));
        copy_program(&at, &new);
        let mut mode = fs::metadata(&new).unwrap().permissions();
        mode.set_readonly(installed_for_all);
        fs::set_permissions(&new, mode).unwrap();
        fs::rename(&new, &at).unwrap();
        let before = tree(&full.home.places.data);
        let delete = || here(&full, &bin, PROGRAM, &["data", "delete"]).output();
        code(&delete().unwrap(), 10);
        assert_eq!(tree(&full.home.places.data), before);
        close(window);
        code(&delete().unwrap(), 0);
        full.nothing_left();
    }
}

#[test]
fn data_delete_gives_up_when_the_window_is_opened_while_it_waits() {
    let full = Full::new();
    let bin = programs(&full);
    let settings = full.home.places.settings.join("settings.json");
    let run = owned::lock(&full.home.places.run.join("run-lock"), false).unwrap();
    let (asked, before) = (fs::read(&settings).unwrap(), tree(&full.home.places.data));
    let delete = here(&full, &bin, PROGRAM, &["data", "delete"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // It asks the run to stop, and waits.
    while fs::read(&settings).unwrap() == asked {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let window = window(&full, &bin);
    run.unlock().unwrap();
    let told = code(&delete.wait_with_output().unwrap(), 10);
    assert!(told.contains("nothing was deleted"), "{told}");
    assert_eq!(tree(&full.home.places.data), before);
    assert!(full.home.ok(&["folders"]).contains("Documents"));
    close(window);
    code(&full.delete(None), 0);
    full.nothing_left();
}

#[test]
fn data_delete_names_what_stands_where_its_note_goes() {
    let full = Full::new();
    let note = full.home.places.data.join("deleting");
    write(note.join("mine.txt"), "mine");
    let before = tree(&full.home.places.data);
    let told = code(&full.delete(None), 20);
    assert!(told.contains(name(&note)), "{told}");
    assert!(told.contains("Nothing was deleted"), "{told}");
    assert_eq!(tree(&full.home.places.data), before);
}

/// Settings that another program holds are still whole, and the program starts with them.
#[cfg(unix)]
#[test]
fn data_delete_that_leaves_the_settings_lets_the_program_start() {
    use std::os::unix::fs::PermissionsExt;
    let full = Full::new();
    let settings = full.home.places.settings.clone();
    let mode = |mode| fs::set_permissions(&settings, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let told = code(&full.delete(None), 20);
    assert!(told.contains("settings.json"), "{told}");
    assert!(!full.home.places.data.exists() && !full.home.places.run.exists());
    mode(0o755);
    assert!(full.home.ok(&["folders"]).contains("Documents"));
    full.home.ok(&["run"]);
    code(&full.delete(None), 0);
    full.nothing_left();
}

/// A home reached over a link, and Windows' long form of a path, name the same folder twice.
#[cfg(unix)]
#[test]
fn data_delete_does_not_take_its_own_place_for_another_copy() {
    let full = Full::new();
    let linked = full.home.root.join("linked");
    link(linked.clone(), &full.home.home());
    let run = |args: &[&str]| {
        let mut command = full.command(&["--installed"]);
        for (key, folder) in [
            ("HOME", ""),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_STATE_HOME", "state"),
        ] {
            command.env(key, linked.join(folder));
        }
        command.args(args).output().unwrap()
    };
    code(&full.delete(None), 0);
    code(&run(&["folders", "add", name(&full.others)]), 0);
    let mine = full.home.home().join("config/justsearch-desktop/notes.txt");
    write(mine.clone(), "mine");
    let told = code(&run(&["data", "delete"]), 0);
    assert!(told.contains("notes.txt"), "{told}");
    assert!(!told.contains("Another copy"), "{told}");
    assert_eq!(fs::read(mine).unwrap(), b"mine");
}

#[test]
fn data_delete_works_when_the_profile_cannot_be_opened() {
    let full = Full::new();
    let p = &full.home.places;
    fs::write(p.data.join("indexes.json"), r#"{"form":9999,"new":1}"#).unwrap();
    fs::write(p.settings.join("settings.json"), "not json").unwrap();
    assert!(!full.home.jsr(&["run"]).status.success());
    code(&full.delete(None), 0);
    full.nothing_left();
}

/// Windows refuses to delete a file that another program holds; here a folder refuses changes.
#[cfg(unix)]
#[test]
fn data_delete_tells_what_could_not_go_and_can_be_repeated() {
    use std::os::unix::fs::PermissionsExt;
    let full = Full::new();
    let stuck = full.home.places.models.join("bekko-a8m-0123abcd/onnx");
    let mode = |mode| fs::set_permissions(&stuck, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let told = code(&full.delete(None), 20);
    assert!(told.contains("bekko-a8m-0123abcd"), "{told}");
    assert!(stuck.join("model.onnx").exists());
    assert!(!full.home.places.settings.exists());
    assert!(!full.home.places.data.join("index-1").exists());
    full.untouched();
    full.starts_as_new();
    mode(0o755);
    code(&full.delete(None), 0);
    full.nothing_left();
}

#[test]
fn data_delete_names_the_places_of_another_copy() {
    let full = Full::new();
    full.home
        .ok(&["--installed", "folders", "add", name(&full.others)]);
    let mut command = full.command(&["--installed", "data", "delete"]);
    let told = code(&command.output().unwrap(), 0);
    assert!(told.contains("Another copy"), "{told}");
    assert!(full.home.places.data.join("index-1").is_dir());
    let found = full.home.ok(&["search", "mine", "seaglass"]);
    // Three identical letters: which one leads follows their times.
    assert!(found.contains("[3 locations"), "{found}");
    let other = full.home.ok(&["--installed", "data"]);
    assert!(other.contains("keeps nothing"), "{other}");
}

/// Cut short after any single removal, nothing uses the rest, and a second call finishes.
#[cfg(feature = "planted")]
#[test]
fn data_delete_cut_short_anywhere_is_seen_and_finished() {
    let mut step = 0;
    loop {
        let full = Full::new();
        let stage = if step == 0 {
            "erase-note".to_owned()
        } else {
            format!("erase-{step}")
        };
        let output = full.delete(Some(&stage));
        if output.status.code() == Some(0) {
            full.nothing_left();
            break;
        }
        code(&output, 99);
        full.untouched();
        let p = &full.home.places;
        let before: Vec<_> = full.places().iter().map(|place| tree(place)).collect();
        if p.data.join("deleting").exists() {
            for args in [
                &["run"][..],
                &["state", "--json"],
                &["search", "mine", "seaglass"],
            ] {
                let output = full.home.jsr(args);
                let text = [output.stdout, output.stderr].concat();
                let text = String::from_utf8_lossy(&text);
                assert!(text.contains("cut short"), "{stage} {args:?}: {text}");
            }
            let after: Vec<_> = full.places().iter().map(|place| tree(place)).collect();
            assert_eq!(after, before, "{stage}: something was written");
            assert!(full.home.ok(&["data"]).contains("cut short"));
        } else {
            // Only an empty place is left, which is as good as none.
            assert!(
                before.iter().all(|place| place.len() <= 1),
                "{stage}: {before:?}"
            );
        }
        code(&full.delete(None), 0);
        full.nothing_left();
        step += 1;
    }
    assert!(step > 30, "only {step} steps");
}
