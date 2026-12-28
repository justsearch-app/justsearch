//! What JustSearch forgets, and when: looked for in every file of the data place, not only in
//! what a search finds.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod personal_support;
use personal_support::{Home, name};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn holds(folder: &Path, word: &str) -> bool {
    fs::read_dir(folder).unwrap().flatten().any(|entry| {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            return holds(&path, word);
        }
        fs::read(&path).is_ok_and(|bytes| {
            bytes
                .windows(word.len())
                .any(|part| part == word.as_bytes())
        })
    })
}

fn kept(home: &Home, word: &str) -> bool {
    holds(&home.places.data, word)
}

fn found(home: &Home, word: &str) -> usize {
    home.ok(&["search", "mine", word, "--words"])
        .matches(".txt")
        .count()
}

/// Two folders, each with a letter of its own.
fn two() -> (Home, PathBuf, PathBuf) {
    let home = Home::new();
    let (a, b) = (home.folder("letters"), home.folder("diaries"));
    fs::write(a.join("one.txt"), b"The sentinelwillow beside the river.\n").unwrap();
    fs::write(a.join("two.txt"), b"The sentinelbridge over it.\n").unwrap();
    fs::write(b.join("day.txt"), b"The sentineldiary of a day.\n").unwrap();
    home.ok(&["folders", "add", name(&a)]);
    home.ok(&["folders", "add", name(&b)]);
    home.ok(&["run"]);
    for word in ["sentinelwillow", "sentinelbridge", "sentineldiary"] {
        assert!(kept(&home, word), "{word}");
        assert_eq!(found(&home, word), 1, "{word}");
    }
    (home, a, b)
}

/// The others are found as before, and the index is whole.
fn sound(home: &Home, words: &[&str]) {
    home.ok(&["check", "mine"]);
    for word in words {
        assert_eq!(found(home, word), 1, "{word}");
    }
}

fn asked(home: &Home) -> bool {
    home.places.run.join("forget-now").exists()
}

fn journal(home: &Home) -> String {
    fs::read_to_string(home.places.run.join("journal.log")).unwrap()
}

#[test]
fn asked_for_it_goes_now_and_the_rest_stays() {
    let (home, a, _) = two();
    fs::remove_file(a.join("one.txt")).unwrap();
    home.ok(&["run"]);
    assert!(kept(&home, "sentinelwillow"));
    home.ok(&["forget", "mine"]);
    assert!(!kept(&home, "sentinelwillow"));
    assert!(!kept(&home, "one.txt"));
    assert!(!asked(&home));
    assert!(journal(&home).contains(" forgotten=1"));
    // It read nothing: the next full look is still to come.
    let runs = journal(&home);
    let last = runs.lines().rfind(|line| line.starts_with("start "));
    assert!(last.unwrap().ends_with(" purpose=forget"), "{runs}");
    sound(&home, &["sentinelbridge", "sentineldiary"]);
    // Nothing left to forget is no fault.
    home.ok(&["forget", "mine"]);
}

/// It counts nothing, so what the last look at the files counted still waits.
#[test]
fn what_waits_still_waits_after_forgetting() {
    let (home, a, _) = two();
    home.ok(&["settings", "pictures", "on"]);
    home.ok(&["settings", "recordings", "on"]);
    home.ok(&["run"]);
    let mut runs = journal(&home);
    let end = runs.rfind("\nend ").unwrap();
    let mut counted = runs.split_off(end);
    for (kind, n) in [("looks", 4), ("sounds", 5), ("photos", 3), ("scenes", 2)] {
        let none = format!(" waiting_{kind}=0");
        assert!(counted.contains(&none), "{counted}");
        counted = counted.replace(&none, &format!(" waiting_{kind}={n}"));
    }
    fs::write(home.places.run.join("journal.log"), runs + &counted).unwrap();
    let waiting = || {
        let waiting = home.json(&["state", "--json"])["files"]["waiting"].clone();
        ["looks", "sounds", "photos", "scenes"].map(|kind| waiting[kind].as_u64().unwrap_or(0))
    };
    assert_eq!(waiting(), [4, 5, 3, 2]);
    fs::remove_file(a.join("one.txt")).unwrap();
    home.ok(&["forget", "mine"]);
    assert!(journal(&home).contains(" purpose=forget"));
    assert_eq!(waiting(), [4, 5, 3, 2]);
    // The next look counts anew.
    home.ok(&["run"]);
    assert_eq!(waiting(), [0; 4]);
}

#[test]
fn an_earlier_version_goes_and_the_present_one_stays() {
    let (home, a, _) = two();
    fs::write(
        a.join("one.txt"),
        b"The sentinelpoplar beside the river now.\n",
    )
    .unwrap();
    home.ok(&["run"]);
    home.ok(&["forget", "mine"]);
    assert!(!kept(&home, "sentinelwillow"));
    sound(&home, &["sentinelpoplar", "sentinelbridge"]);
}

#[test]
fn while_reading_is_paused_only_this_is_done() {
    let (home, a, _) = two();
    fs::remove_file(a.join("one.txt")).unwrap();
    fs::write(a.join("new.txt"), b"The sentinelnew letter.\n").unwrap();
    home.ok(&["settings", "work", "paused"]);
    home.ok(&["run"]);
    assert!(kept(&home, "sentinelwillow"));
    home.ok(&["forget", "mine"]);
    assert!(!kept(&home, "sentinelwillow") && !kept(&home, "sentinelnew"));
    sound(&home, &["sentinelbridge", "sentineldiary"]);
    home.ok(&["settings", "work", "on"]);
    home.ok(&["run"]);
    sound(&home, &["sentinelnew"]);
}

#[test]
fn a_folder_that_cannot_be_reached_keeps_everything() {
    let (home, a, b) = two();
    let away = home.root.join("away");
    fs::rename(&b, &away).unwrap();
    // As a mount point without its drive.
    fs::write(&b, b"not a folder").unwrap();
    fs::remove_file(a.join("one.txt")).unwrap();
    home.ok(&["forget", "mine"]);
    assert!(!kept(&home, "sentinelwillow"));
    assert!(kept(&home, "sentineldiary"));
    fs::remove_file(&b).unwrap();
    fs::rename(&away, &b).unwrap();
    assert_eq!(home.report(&[])["readers_run"], 0);
    sound(&home, &["sentineldiary", "sentinelbridge"]);
}

#[test]
fn a_folder_that_was_removed_goes_with_the_next_run() {
    let (home, a, b) = two();
    fs::write(b.join("day.txt"), b"The sentinellater of a day, longer.\n").unwrap();
    home.ok(&["run"]);
    home.ok(&["folders", "remove", name(&b)]);
    home.ok(&["run"]);
    for word in ["sentineldiary", "sentinellater", "day.txt"] {
        assert!(!kept(&home, word), "{word}");
    }
    sound(&home, &["sentinelwillow", "sentinelbridge"]);
    // Left out by name works alike.
    home.ok(&["folders", "leave-out", name(&a), "two.txt"]);
    home.ok(&["run"]);
    assert!(!kept(&home, "sentinelbridge"));
    sound(&home, &["sentinelwillow"]);
}

#[test]
fn a_program_that_holds_the_index_open_only_puts_it_off() {
    let (home, a, _) = two();
    let held = jsr_engine::Index::open(&home.index()).unwrap();
    fs::remove_file(a.join("one.txt")).unwrap();
    let output = home.jsr(&["forget", "mine"]);
    assert_eq!(output.status.code(), Some(4), "{output:?}");
    assert!(!asked(&home) && kept(&home, "sentinelwillow"));
    assert!(journal(&home).contains("forget_waits=open-elsewhere"));
    held.check().unwrap();
    drop(held);
    home.ok(&["run"]);
    assert!(!kept(&home, "sentinelwillow"));
    sound(&home, &["sentinelbridge", "sentineldiary"]);
}

/// Another request was answered while this one waited: with something left, which only the other
/// was told.
#[test]
fn a_second_request_says_itself_what_is_left() {
    let (home, a, _) = two();
    let held = jsr_engine::Index::open(&home.index()).unwrap();
    fs::remove_file(a.join("one.txt")).unwrap();
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(home.places.run.join("run-lock"))
        .unwrap();
    lock.lock().unwrap();
    let mut second = home.command(&["forget", "mine"]).spawn().unwrap();
    // It waits for the lock, and the request it made is answered.
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(asked(&home));
    fs::remove_file(home.places.run.join("forget-now")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1800));
    lock.unlock().unwrap();
    assert_eq!(second.wait().unwrap().code(), Some(4));
    assert!(kept(&home, "sentinelwillow") && !asked(&home));
    drop(held);
    assert_eq!(home.jsr(&["forget", "mine"]).status.code(), Some(0));
    assert!(!kept(&home, "sentinelwillow"));
    sound(&home, &["sentinelbridge", "sentineldiary"]);
}

/// Its text would only have to be read again: with scans that can take days.
#[test]
fn a_file_that_moved_a_moment_ago_keeps_its_text() {
    let (home, a, b) = two();
    fs::rename(a.join("one.txt"), b.join("moved.txt")).unwrap();
    fs::remove_file(a.join("two.txt")).unwrap();
    let output = home.jsr(&["forget", "mine"]);
    assert_eq!(output.status.code(), Some(4), "{output:?}");
    assert!(kept(&home, "sentinelwillow") && !kept(&home, "sentinelbridge"));
    assert!(!asked(&home));
    assert_eq!(home.report(&[])["readers_run"], 0);
    home.ok(&["run"]);
    sound(&home, &["sentinelwillow", "sentineldiary"]);
}

#[test]
fn what_seemed_to_have_moved_goes_once_the_new_file_was_read() {
    let (home, a, b) = two();
    let (gone, new) = (a.join("one.txt"), b.join("other.txt"));
    let time = fs::metadata(&gone).unwrap().modified().unwrap();
    fs::remove_file(&gone).unwrap();
    // As long and as old, and another text.
    fs::write(&new, b"The sentinelpoplar beside the river.\n").unwrap();
    let file = fs::File::options().write(true).open(&new).unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    assert_eq!(home.jsr(&["forget", "mine"]).status.code(), Some(4));
    home.ok(&["run"]);
    home.ok(&["run"]);
    assert!(!kept(&home, "sentinelwillow"));
    sound(&home, &["sentinelpoplar", "sentineldiary"]);
}

fn again(home: &Home) -> PathBuf {
    let old = home.index();
    home.ok(&["rebuild", "--keep-serving"]);
    assert_ne!(home.index(), old);
    old
}

#[test]
fn the_index_before_a_new_one_goes_when_asked_and_no_other_folder_does() {
    let (home, a, _) = two();
    let own = home.places.data.join("index-9");
    home.ok(&["index", name(&a), name(&own)]);
    let old = again(&home);
    fs::write(old.join("mine.txt"), b"not of an index").unwrap();
    home.ok(&["run"]);
    assert!(old.join("mine.txt").exists() && holds(&old, "sentinelwillow"));
    home.ok(&["forget", "mine"]);
    let left: Vec<_> = fs::read_dir(&old).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0].file_name(), "mine.txt");
    assert!(holds(&own, "sentinelwillow"));
    assert!(journal(&home).contains("earlier_indexes_removed=1"));
    sound(
        &home,
        &["sentinelwillow", "sentinelbridge", "sentineldiary"],
    );
    home.ok(&["run"]);
    assert!(holds(&own, "sentinelwillow"));
}

/// 0.9.0 wrote down nothing about the index it replaced.
#[test]
fn the_index_an_earlier_program_replaced_goes_too() {
    let (home, a, _) = two();
    let own = home.places.data.join("index-9");
    home.ok(&["index", name(&a), name(&own)]);
    let old = again(&home);
    fs::remove_file(home.places.run.join("earlier-indexes.json")).unwrap();
    fs::remove_file(a.join("one.txt")).unwrap();
    home.ok(&["run"]);
    assert!(holds(&old, "sentinelwillow"), "not before its week");
    home.ok(&["forget", "mine"]);
    assert!(!old.exists());
    assert!(holds(&own, "sentinelwillow"), "made by the person");
    sound(&home, &["sentinelbridge", "sentineldiary"]);
}

/// One that is still being made stays, and goes once nobody can go on with it.
#[test]
fn an_index_that_was_never_finished_goes_too() {
    let (home, a, _) = two();
    let live = home.index();
    // A file that can't be read yet keeps the new index from taking over.
    let away = home.root.join("away");
    fs::rename(home.root.join("diaries"), &away).unwrap();
    home.jsr(&["rebuild", "--keep-serving"]);
    assert_eq!(home.index(), live);
    let begun = home.places.data.join("index-2");
    assert!(holds(&begun, "sentinelwillow"));
    home.ok(&["forget", "mine"]);
    assert!(begun.exists(), "the next slice goes on with it");
    fs::rename(&away, home.root.join("diaries")).unwrap();
    fs::remove_file(a.join("one.txt")).unwrap();
    home.ok(&["folders", "leave-out", name(&a), "nothing.txt"]);
    // Which one is still being made can't be told now: it stays, and the run is as good as ever.
    let note = home.places.run.join("rebuild-stage.json");
    let whole = fs::read(&note).unwrap();
    fs::write(&note, b"{").unwrap();
    home.ok(&["run"]);
    home.ok(&["forget", "mine"]);
    assert!(begun.exists());
    fs::write(&note, whole).unwrap();
    home.ok(&["forget", "mine"]);
    assert!(!begun.exists());
    assert!(!kept(&home, "sentinelwillow"));
    sound(&home, &["sentinelbridge", "sentineldiary"]);
    // Asked for once more it begins anew.
    again(&home);
    sound(&home, &["sentinelbridge", "sentineldiary"]);
}

#[test]
fn another_index_under_the_number_of_the_earlier_one_stays() {
    let (home, a, _) = two();
    let old = again(&home);
    fs::remove_dir_all(&old).unwrap();
    home.ok(&["index", name(&a), name(&old)]);
    home.ok(&["forget", "mine"]);
    assert!(holds(&old, "sentinelwillow"));
    home.ok(&["check", name(&old)]);
    sound(&home, &["sentinelwillow", "sentineldiary"]);
}

#[test]
fn the_index_before_a_new_one_stays_while_the_new_one_lacks_something() {
    let (home, _, b) = two();
    let old = home.index();
    let away = home.root.join("away");
    fs::rename(&b, &away).unwrap();
    fs::write(&b, b"not a folder").unwrap();
    // As a run does whose program writes another form: the new one is in use from the start.
    let mut registry = home.registry();
    registry["indexes"][0]["forms"]["engine"] = (jsr_engine::PERSONAL_ENGINE_FORM - 1).into();
    let registry = serde_json::to_vec(&registry).unwrap();
    fs::write(home.places.data.join("indexes.json"), registry).unwrap();
    home.ok(&["run"]);
    assert_ne!(home.index(), old);
    let output = home.jsr(&["forget", "mine"]);
    assert_eq!(output.status.code(), Some(4), "{output:?}");
    assert!(holds(&old, "sentineldiary"));
    fs::remove_file(&b).unwrap();
    fs::rename(&away, &b).unwrap();
    home.ok(&["run"]);
    home.ok(&["forget", "mine"]);
    assert!(!old.exists());
    sound(&home, &["sentinelwillow", "sentineldiary"]);
}

#[cfg(feature = "planted")]
mod days {
    use super::*;
    use crate::personal_support::success;
    use std::time::{Duration, Instant};

    fn run(home: &Home, later: u32) {
        let args = ["run"];
        let mut command = home.command(&args);
        command.env("JSR_TEST_DAYS_LATER", later.to_string());
        success(command.output().unwrap(), &args);
    }

    #[test]
    fn by_itself_it_goes_a_week_after_the_file() {
        let (home, a, _) = two();
        fs::remove_file(a.join("one.txt")).unwrap();
        run(&home, 1);
        run(&home, 7);
        assert!(kept(&home, "sentinelwillow"));
        run(&home, 9);
        assert!(!kept(&home, "sentinelwillow"));
        sound(&home, &["sentinelbridge", "sentineldiary"]);
    }

    /// What is gone is looked for once a day, and that is no work anybody waited for.
    #[test]
    fn a_look_for_what_is_gone_leaves_nothing_to_do() {
        let (home, a, _) = two();
        fs::remove_file(a.join("one.txt")).unwrap();
        run(&home, 1);
        for later in [3, 5] {
            run(&home, later);
            let journal = journal(&home);
            let last = journal.lines().last().unwrap();
            assert!(last.contains("nothing-to-do"), "{last}");
        }
        assert!(kept(&home, "sentinelwillow"));
    }

    #[test]
    fn a_light_run_forgets_nothing() {
        let (home, a, _) = two();
        fs::remove_file(a.join("one.txt")).unwrap();
        for later in ["1", "20"] {
            let mut command = home.command(&["run", "--light"]);
            command.env("JSR_TEST_DAYS_LATER", later);
            success(command.output().unwrap(), &["run"]);
        }
        assert!(kept(&home, "sentinelwillow"));
        run(&home, 21);
        assert!(!kept(&home, "sentinelwillow"));
    }

    /// Six hundred letters and twenty files on a drive, read, and the index damaged where its files
    /// are written down: it still opens. Then something happens to the drive and it is made again.
    fn made_again(happens: impl FnOnce(&Path)) -> (Home, PathBuf, PathBuf) {
        let home = Home::new();
        // The folders are gone through by name: the damage is met before the drive.
        let (letters, drive) = (home.folder("letters"), home.folder("stick"));
        for n in 0..600 {
            let text = format!("The sentinelwillow {n} beside the river.\n");
            fs::write(letters.join(format!("letter {n}.txt")), text).unwrap();
        }
        for n in 0..20 {
            let text = format!("The sentineldiary of day {n}.\n");
            fs::write(drive.join(format!("day {n}.txt")), text).unwrap();
        }
        home.ok(&["folders", "add", name(&letters)]);
        home.ok(&["folders", "add", name(&drive)]);
        home.ok(&["run"]);
        let old = home.index();
        let rows = (fs::read_dir(&old).unwrap().flatten())
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("run-"))
            .max_by_key(|entry| entry.metadata().unwrap().len());
        let rows = rows.unwrap().path();
        let mut bytes = fs::read(&rows).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle..middle + 4].fill(0xa5);
        fs::write(&rows, bytes).unwrap();
        assert_eq!(home.jsr(&["check", "mine"]).status.code(), Some(2));
        happens(&drive);
        home.ok(&["rebuild"]);
        assert_ne!(home.index(), old);
        (home, old, drive)
    }

    /// The damage left in the old one is no fault of the new one.
    #[test]
    fn a_damaged_index_goes_a_week_after_it_was_made_again() {
        let (home, old, _) = made_again(|_| ());
        run(&home, 3);
        assert!(old.exists());
        run(&home, 8);
        assert!(!old.exists());
        home.ok(&["forget", "mine"]);
        home.ok(&["check", "mine"]);
    }

    #[test]
    fn a_damaged_index_stays_while_only_it_has_the_files_of_a_drive() {
        let elsewhere = |drive: &Path| drive.with_file_name("elsewhere");
        let (home, old, drive) = made_again(|drive| {
            fs::rename(drive, elsewhere(drive)).unwrap();
        });
        run(&home, 8);
        assert!(holds(&old, "sentineldiary"), "nowhere else is it left");
        let output = home.jsr(&["forget", "mine"]);
        assert_eq!(output.status.code(), Some(4), "{output:?}");
        fs::rename(elsewhere(&drive), &drive).unwrap();
        run(&home, 9);
        assert!(!old.exists());
        home.ok(&["check", "mine"]);
        assert!(kept(&home, "sentineldiary"));
    }

    #[cfg(unix)]
    #[test]
    fn a_damaged_index_stays_while_files_it_has_can_not_be_read() {
        use std::os::unix::fs::PermissionsExt;
        let rights = |drive: &Path, mode| {
            for file in fs::read_dir(drive).unwrap().flatten() {
                fs::set_permissions(file.path(), fs::Permissions::from_mode(mode)).unwrap();
            }
        };
        let (home, old, drive) = made_again(|drive| rights(drive, 0));
        run(&home, 8);
        assert!(holds(&old, "sentineldiary"), "nowhere else is it left");
        rights(&drive, 0o644);
        run(&home, 9);
        run(&home, 10);
        assert!(!old.exists());
        assert!(kept(&home, "sentineldiary"));
    }

    #[test]
    fn the_index_before_a_new_one_goes_after_a_week() {
        let (home, _, _) = two();
        let old = again(&home);
        run(&home, 6);
        assert!(holds(&old, "sentinelwillow"));
        run(&home, 8);
        assert!(!old.exists());
        sound(&home, &["sentinelwillow", "sentineldiary"]);
    }

    /// Ended without warning at each step: the index answers, and the next run ends the work.
    #[test]
    fn ended_anywhere_the_next_run_goes_on() {
        for stage in [
            "committed",
            "looks-written",
            "before-end",
            "earlier-index-leaving",
        ] {
            let (home, a, _) = two();
            let old = again(&home);
            fs::remove_file(a.join("one.txt")).unwrap();
            let mut command = home.command(&["forget", "mine"]);
            let output = command.env("JSR_STOP_RUN", stage).output().unwrap();
            assert_eq!(output.status.code(), Some(99), "{stage}: {output:?}");
            sound(&home, &["sentinelbridge", "sentineldiary"]);
            home.ok(&["run"]);
            assert!(!kept(&home, "sentinelwillow") && !old.exists(), "{stage}");
            assert!(!asked(&home), "{stage}");
            sound(&home, &["sentinelbridge", "sentineldiary"]);
        }
    }

    /// Somebody who asks does not wait for hours of reading.
    #[test]
    fn a_run_that_reads_makes_room() {
        let (home, a, _) = two();
        fs::remove_file(a.join("one.txt")).unwrap();
        for n in 0..60 {
            fs::write(a.join(format!("{n}.txt")), format!("letter number {n}")).unwrap();
        }
        let mut reading = home
            .command(&["run"])
            .env("JSR_TEST_WALK_ENTRY_MS", "500")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while fs::read_to_string(home.places.run.join("journal.log"))
            .unwrap()
            .lines()
            .last()
            .is_none_or(|line| !line.starts_with("start"))
        {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
        let start = Instant::now();
        home.ok(&["forget", "mine"]);
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "{:?}",
            start.elapsed()
        );
        assert!(!kept(&home, "sentinelwillow"));
        assert!(reading.wait().unwrap().success());
        home.ok(&["run"]);
        sound(&home, &["sentinelbridge", "sentineldiary"]);
    }
}
