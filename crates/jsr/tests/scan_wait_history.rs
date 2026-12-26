#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use serde_json::{Value, json};
use std::{fs, io::Write};

#[test]
fn a_light_refresh_can_remove_scans_without_verifying_the_language() {
    let home = Home::new();
    let docs = home.folder("notes");
    let other = home.folder("elsewhere");
    fs::write(docs.join("one.png"), include_bytes!("data/scan-memory.png")).unwrap();
    fs::write(
        docs.join("two.png"),
        include_bytes!("data/evidence/orchard.png"),
    )
    .unwrap();
    fs::write(
        docs.join("sundial.txt"),
        "The copper sundial stands before the window.",
    )
    .unwrap();
    home.ok(&["folders", "add", name(&docs)]);
    home.ok(&["run", "--light"]);
    // The full check's published observations are a durable input. Don't
    // require a particular installation of Tesseract or system language packs.
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(home.places.run.join("journal.log"))
        .unwrap();
    let event = "2026-12-10T12:00:00Z run=2";
    writeln!(log, "start {event} version=1 settings=1 kind=full").unwrap();
    writeln!(log,"end {event} reason=done listed=3 read=1 failed=0 peak_mb=1 waiting_pages=2 waiting_language_pages=2 waiting_languages=rus").unwrap();
    drop(log);
    for (moved, remaining) in [(None, 2), (Some("one.png"), 1), (Some("two.png"), 0)] {
        if let Some(file) = moved {
            fs::rename(docs.join(file), other.join(file)).unwrap();
        }
        home.ok(&["run", "--light"]);
        let state = home.json(&["state", "--json"]);
        assert_eq!(state["files"]["listed"], remaining + 1);
        assert_eq!(state["files"]["waiting"]["recognition"], remaining);
        let search = home.jsr(&["search", "mine", "sundial", "--json"]);
        assert!(
            search.status.success()
                && String::from_utf8_lossy(&search.stdout).contains("sundial.txt")
        );
        let meta: Value = serde_json::from_slice(&search.stderr).unwrap();
        assert_eq!(
            meta["waiting_for_languages"],
            json!({"pages":2,"languages":["rus"]})
        );
        let plain = home.jsr(&["search", "mine", "sundial"]);
        assert!(plain.status.success());
        for text in [
            String::from_utf8(plain.stderr).unwrap(),
            home.ok(&["state"]),
        ] {
            assert!(
                text.contains("Last full check: 2 scanned pages waiting for languages: rus"),
                "{text}"
            );
            assert_eq!(
                text.contains("jsr models fetch rus"),
                // Windows has no Tesseract, so none of its languages is offered there.
                remaining == 2 && !cfg!(windows),
                "{text}"
            );
            if remaining == 0 {
                assert!(
                    text.contains("No scanned pages in the current index"),
                    "{text}"
                );
            }
        }
    }
}

#[test]
fn the_old_reader_report_does_not_offer_a_download_for_scans_that_left() {
    let home = Home::new();
    let docs = home.folder("reader-wait");
    let other = home.folder("outside");
    let empty_bin = home.folder("without-optional-tools");
    fs::write(
        docs.join("photo.png"),
        include_bytes!("data/scan-memory.png"),
    )
    .unwrap();
    fs::write(
        docs.join("map.png"),
        include_bytes!("data/evidence/orchard.png"),
    )
    .unwrap();
    fs::write(docs.join("marker.txt"), "Foundry letter number 5.").unwrap();
    home.ok(&["folders", "add", name(&docs)]);
    let run = home
        .command(&["run"])
        .env("PATH", empty_bin)
        .output()
        .unwrap();
    let report = personal_support::success(run, &["run"]);
    assert!(report.contains("jsr models fetch ppocr6-small"), "{report}");
    for (moved, n) in [(None, 2), (Some("photo.png"), 1), (Some("map.png"), 0)] {
        if let Some(f) = moved {
            fs::rename(docs.join(f), other.join(f)).unwrap();
        }
        home.ok(&["run", "--light"]);
        let state = home.json(&["state", "--json"]);
        assert_eq!(state["files"]["waiting"]["recognition"], n);
        let search = home.jsr(&["search", "mine", "foundry", "--json"]);
        assert!(search.status.success());
        assert!(String::from_utf8_lossy(&search.stdout).contains("marker.txt"));
        let meta: Value = serde_json::from_slice(&search.stderr).unwrap();
        assert_eq!(
            meta["waiting_for_reader"],
            json!({"pages":2,"entry":"ppocr6-small"})
        );
        let plain = home.jsr(&["search", "mine", "foundry"]);
        assert!(plain.status.success());
        for text in [
            String::from_utf8(plain.stderr).unwrap(),
            home.ok(&["state"]),
        ] {
            assert!(
                text.contains("Last full check: 2 scanned pages waiting for a reader"),
                "{text}"
            );
            assert_eq!(
                text.contains("jsr models fetch ppocr6-small"),
                n == 2,
                "{text}"
            );
            if n == 0 {
                assert!(
                    text.contains("No pages in the current index are waiting for recognition"),
                    "{text}"
                );
            }
        }
    }
}
