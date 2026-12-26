#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

#[test]
fn the_human_state_names_only_a_proven_missing_choice_not_an_empty_or_returned_one() {
    let home = Home::new();
    let root = home.folder("ordinary");
    let file = root.join("note.txt");
    fs::write(&file, "quartz seam").unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.report(&["--light"]);
    fs::remove_file(file).unwrap();
    home.report(&["--light"]);
    assert!(!home.ok(&["state"]).contains("no longer there"));
    // The chosen root itself is now gone from the known, still present filesystem.
    fs::remove_dir(&root).unwrap();
    home.report(&["--light"]);
    let displayed = home.ok(&["state"]);
    assert!(displayed.contains("no longer there"), "{displayed}");
    assert!(displayed.contains("moved or renamed") && displayed.contains("deleted"));
    assert_eq!(
        home.json(&["state", "--json"])["folders"][0]["look"],
        "complete"
    );
    // Its reappearance before the next refresh must not be described as a current deletion.
    fs::create_dir(&root).unwrap();
    assert!(!home.ok(&["state"]).contains("no longer there"));
    home.report(&["--light"]);
    fs::remove_dir(&root).unwrap();
    // A stat failure alone does not establish a new completed disappearance.
    assert!(!home.ok(&["state"]).contains("no longer there"));
}

#[test]
#[cfg(all(target_os = "linux", feature = "planted"))]
fn a_lost_volume_publishes_its_state_with_the_first_batch_and_keeps_every_cached_hit() {
    use serde_json::Value;
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
    };
    let home = Home::new();
    let media = home.folder("media");
    let chosen = home.folder("media/lectures");
    let table = home.root.join("mountinfo");
    let backing = "1 0 8:1 / / rw - ext4 /dev/test rw\n";
    let online = format!(
        "{backing}2 1 0:80 / {} rw - tmpfs fixture rw\n",
        name(&media)
    );
    let sys = |args: &[&str]| {
        let output = home
            .command(args)
            .env("JSR_TEST_MOUNTINFO", &table)
            .output()
            .unwrap();
        personal_support::success(output, args)
    };
    fs::write(&table, &online).unwrap();
    for i in 0..196 {
        fs::write(
            chosen.join(format!("slip-{i:03}.txt")),
            format!("ordinary quartz seam {i:03}"),
        )
        .unwrap();
    }
    sys(&["folders", "add", name(&chosen)]);
    sys(&["run", "--light"]);
    let query = || {
        serde_json::from_str::<Value>(&sys(&[
            "search",
            "mine",
            "quartz seam",
            "--words",
            "--all",
            "--json",
        ]))
        .unwrap()
    };
    assert_eq!(query()["total"], 196);
    let away = home.root.join("removed-volume");
    fs::rename(&media, &away).unwrap();
    fs::write(&table, backing).unwrap();
    let mut child = home
        .command(&["run", "--light", "--small"])
        .env("JSR_TEST_MOUNTINFO", &table)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut notice = String::new();
    while !notice.starts_with("committed ") {
        notice.clear();
        assert_ne!(out.read_line(&mut notice).unwrap(), 0);
    }
    child.kill().unwrap();
    let _ = child.wait().unwrap();
    sys(&["check", "mine"]);
    let state: Value = serde_json::from_str(&sys(&["state", "--json"])).unwrap();
    assert_eq!(state["folders"][0]["look"], "not-seen");
    assert_eq!(state["files"]["listed"], 196);
    let q = query();
    assert_eq!(q["total"], 196);
    assert_eq!(q["content"]["not_covered"]["folders_not_seen"], 1);
    assert!(!sys(&["state"]).contains("no longer there"));
    fs::rename(&away, &media).unwrap();
    fs::write(&table, online).unwrap();
    let report = sys(&["run", "--light"]);
    let report: Value = serde_json::from_str(
        report
            .lines()
            .find_map(|s| s.strip_prefix("report "))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(report["readers_run"], 0);
    assert_eq!(query()["total"], 196);
}

/// A large earlier local folder may publish before the walk reaches a later missing drive.
/// Its previous file record must stay readable, but neither folder nor filename may still say seen.
#[test]
#[cfg(all(target_os = "linux", feature = "planted"))]
fn a_busy_earlier_folder_cannot_publish_stale_availability_for_an_away_drive() {
    early_publication(false);
}

#[test]
#[cfg(all(target_os = "linux", feature = "planted"))]
fn removing_an_unrelated_folder_cannot_publish_stale_availability_for_a_retained_drive() {
    early_publication(true);
}

#[cfg(all(target_os = "linux", feature = "planted"))]
fn early_publication(drop_another: bool) {
    use serde_json::Value;
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
    };
    let home = Home::new();
    let local = home.folder("A-town");
    let volume = home.folder("Z-volume");
    let chosen = home.folder("Z-volume/Book box");
    let table = home.root.join("two-mounts");
    let host = "1 0 8:1 / / rw - ext4 /dev/test rw\n";
    let both = format!("{host}2 1 0:80 / {} rw - tmpfs fixture rw\n", name(&volume));
    let sys = |args: &[&str]| {
        let o = home
            .command(args)
            .env("JSR_TEST_MOUNTINFO", &table)
            .output()
            .unwrap();
        personal_support::success(o, args)
    };
    fs::write(&table, both).unwrap();
    fs::write(local.join("Wares ledger.txt"), "Local lime ledger.").unwrap();
    fs::write(
        chosen.join("Wares ledger.txt"),
        "The prussian apron remains at the depot.",
    )
    .unwrap();
    fs::copy(
        chosen.join("Wares ledger.txt"),
        chosen.join("Saved duplicate.txt"),
    )
    .unwrap();
    let leaving = home.folder("Former choice");
    if drop_another {
        for n in 0..96 {
            fs::write(
                leaving.join(format!("Old slip {n:03}.txt")),
                "ordinary plum",
            )
            .unwrap();
        }
        sys(&["folders", "add", name(&leaving)]);
    }
    sys(&["folders", "add", name(&local)]);
    sys(&["folders", "add", name(&chosen)]);
    sys(&["run", "--light"]);
    if drop_another {
        sys(&["folders", "remove", name(&leaving)]);
    }
    fs::rename(&volume, home.root.join("away-tmpfs")).unwrap();
    fs::write(&table, host).unwrap();
    for n in 0..640 {
        fs::write(
            local.join(format!("Receipt {n:04}.txt")),
            format!("Workshop receipt {n:04}."),
        )
        .unwrap();
    }
    let mut child = home
        .command(&["run", "--light", "--small"])
        .env("JSR_TEST_MOUNTINFO", &table)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut msg = String::new();
    while !msg.starts_with("committed ") {
        msg.clear();
        assert_ne!(output.read_line(&mut msg).unwrap(), 0);
    }
    child.kill().unwrap();
    let _ = child.wait().unwrap();
    let state: Value = serde_json::from_str(&sys(&["state", "--json"])).unwrap();
    let away = state["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == name(&chosen))
        .unwrap();
    assert_eq!(
        away["look"], "not-seen",
        "earlier live-folder commits must include already-known unavailable roots"
    );
    let result: Value = serde_json::from_str(&sys(&[
        "search",
        "mine",
        "prussian apron",
        "--words",
        "--all",
        "--json",
    ]))
    .unwrap();
    assert_eq!(result["total"], 1);
    let picked = &result["hits"][0]["representative"];
    assert_eq!(picked["folder"], name(&chosen));
    assert_eq!(picked["seen"], false);
    assert_eq!(picked["folder_seen"], false);
    let copied = &result["hits"][0]["copies"][0];
    assert_eq!(copied["folder"], name(&chosen));
    assert_eq!(copied["seen"], false);
    assert_eq!(result["content"]["not_covered"]["folders_not_seen"], 1);
    let names: Value =
        serde_json::from_str(&sys(&["names", "mine", "Wares ledger", "--json"])).unwrap();
    let rows = names["hits"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let online = row["folder"] == name(&local);
        assert_eq!(row["seen"], online);
        assert_eq!(row["folder_seen"], online);
    }
    sys(&["check", "mine"]);
    fs::rename(home.root.join("away-tmpfs"), &volume).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", feature = "planted"))]
fn a_matching_backing_filesystem_cannot_prove_deletion_on_a_missing_mount() {
    let home = Home::new();
    let media = home.folder("media");
    let chosen = home.folder("media/notes");
    let detached = home.root.join("detached");
    fs::write(chosen.join("note.txt"), "saffron telescope").unwrap();
    home.ok(&["folders", "add", name(&chosen)]);
    let table = home.root.join("mountinfo");
    let backing = "1 0 0:80 / / rw - tmpfs tmpfs rw\n";
    let online = format!("{backing}2 1 0:81 / {} rw - tmpfs tmpfs rw\n", name(&media));
    let run = |mounts: &str| {
        fs::write(&table, mounts).unwrap();
        let args = ["run", "--light"];
        personal_support::success(
            home.command(&args)
                .env("JSR_TEST_MOUNTINFO", &table)
                .output()
                .unwrap(),
            &args,
        )
    };
    let hits =
        || home.json(&["search", "mine", "saffron", "--words", "--all", "--json"])["total"].clone();
    let look = || home.json(&["state", "--json"])["folders"][0]["look"].clone();
    run(&online);
    assert_eq!(hits(), 1);
    fs::rename(&media, &detached).unwrap();
    run(backing);
    assert_eq!(hits(), 1, "disconnected");
    assert_eq!(look(), "not-seen");
    fs::create_dir_all(&chosen).unwrap();
    run(backing);
    assert_eq!(hits(), 1, "empty placeholder");
    assert_eq!(look(), "not-seen");
    fs::remove_dir(&chosen).unwrap();
    fs::remove_dir(&media).unwrap();
    fs::rename(detached, media).unwrap();
    // A remount can have a different transient ID.
    let returned = online.replace("2 1 0:81", "7 1 0:94");
    run(&returned);
    assert_eq!(hits(), 1);
    assert_eq!(look(), "complete");
    fs::rename(chosen, home.root.join("moved")).unwrap();
    run(&returned);
    assert_eq!(hits(), 0, "deleted from the same volume");
    assert_eq!(look(), "complete");
    home.ok(&["check", "mine"]);
}
