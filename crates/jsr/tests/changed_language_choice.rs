#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use serde_json::{Value, json};
use std::{fs, io::Write};

#[test]
fn keep_the_previous_full_report_but_do_not_offer_an_unselected_language() {
    let home = Home::new();
    let shelf = home.folder("Tickets");
    fs::write(shelf.join("note.txt"), "Spring pickup 147.").unwrap();
    // Independently pending: this scanned image has not had a real full reading.
    fs::write(
        shelf.join("label.png"),
        include_bytes!("data/scan-memory.png"),
    )
    .unwrap();
    home.ok(&["folders", "add", name(&shelf)]);
    home.ok(&["settings", "ocr-languages", "eng", "rus", "deu"]);
    home.ok(&["run", "--light"]);
    let settings = home.json(&["state", "--json"])["settings"]["change"]
        .as_u64()
        .unwrap();
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(home.places.run.join("journal.log"))
        .unwrap();
    let event = "2026-12-10T12:00:00Z run=2";
    writeln!(log, "start {event} version=1 settings={settings} kind=full").unwrap();
    writeln!(log,"end {event} reason=done listed=2 read=1 failed=0 peak_mb=1 waiting_pages=1 waiting_language_pages=1 waiting_languages=rus,deu").unwrap();
    drop(log);
    for (choices, russian, german) in [
        (vec!["eng", "rus", "deu"], true, true),
        (vec!["eng", "rus"], true, false),
        (vec!["eng"], false, false),
    ] {
        let mut args = vec!["settings", "ocr-languages"];
        args.extend(choices);
        home.ok(&args);
        let structured = home.jsr(&["search", "mine", "pickup", "--json"]);
        assert!(structured.status.success());
        let meta: Value = serde_json::from_slice(&structured.stderr).unwrap();
        assert_eq!(
            meta["waiting_for_languages"],
            json!({"pages":1,"languages":["rus","deu"]})
        );
        let search = home.jsr(&["search", "mine", "pickup"]);
        assert!(
            search.status.success() && String::from_utf8_lossy(&search.stdout).contains("note.txt")
        );
        for human in [
            String::from_utf8(search.stderr).unwrap(),
            home.ok(&["state"]),
        ] {
            assert!(
                human.contains("Last full check: 1 scanned page waiting for languages: rus, deu"),
                "{human}"
            );
            // Windows has no Tesseract, so none of its languages is offered there.
            let offered = |wanted| wanted && !cfg!(windows);
            assert_eq!(
                human.contains("jsr models fetch rus"),
                offered(russian),
                "{human}"
            );
            assert_eq!(
                human.contains("jsr models fetch deu"),
                offered(german),
                "{human}"
            );
        }
        let state = home.json(&["state", "--json"]);
        assert_eq!(
            state["files"]["waiting"]["recognition"], 1,
            "The new scan still needs its first reading."
        );
    }
    // An interrupted full slice may repeat the previous report with a newer settings stamp.
    let now = home.json(&["state", "--json"])["settings"]["change"]
        .as_u64()
        .unwrap();
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(home.places.run.join("journal.log"))
        .unwrap();
    let next = "2026-12-10T12:01:00Z run=3";
    writeln!(log, "start {next} version=1 settings={now} kind=full").unwrap();
    writeln!(log,"end {next} reason=done listed=2 read=0 failed=0 peak_mb=1 waiting_pages=1 waiting_language_pages=1 waiting_languages=rus,deu").unwrap();
    drop(log);
    let status = home.ok(&["state"]);
    assert!(
        status.contains("rus, deu") && !status.contains("jsr models fetch"),
        "{status}"
    );
}

/// The system's language is read first: with English first Tesseract writes "Uber" for "über".
/// Earlier programs saved their default, English first, without a mark; that list is read as
/// today's default, while a list this program saved, or any other list, is kept as it is.
#[test]
fn the_system_language_is_read_first_also_after_an_earlier_default() {
    let languages = |home: &Home| -> Value {
        let out = home
            .command(&["settings", "--json"])
            .env("LC_ALL", "de_DE.UTF-8")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["ocr_languages"].clone()
    };
    let set = |home: &Home, args: &[&str]| {
        let out = home
            .command(args)
            .env("LC_ALL", "de_DE.UTF-8")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    let home = Home::new();
    let shelf = home.folder("Briefe");
    set(&home, &["folders", "add", name(&shelf)]);
    assert_eq!(languages(&home), json!(["deu", "eng"]));
    let file = home.places.settings.join("settings.json");
    let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["ocr_languages"], json!(["deu", "eng"]));
    // A list this program saved stays, English first included.
    set(&home, &["settings", "ocr-languages", "eng", "deu"]);
    assert_eq!(languages(&home), json!(["eng", "deu"]));
    // The same list written by an earlier program is its default.
    let mut earlier: serde_json::Map<String, Value> =
        serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    earlier.remove("ocr_languages_local_first");
    fs::write(&file, serde_json::to_vec_pretty(&earlier).unwrap()).unwrap();
    assert_eq!(languages(&home), json!(["deu", "eng"]));
    // Any other earlier list is a choice.
    for other in [
        json!(["eng", "fra"]),
        json!(["eng", "deu", "fra"]),
        json!(["eng"]),
    ] {
        earlier.insert("ocr_languages".into(), other.clone());
        fs::write(&file, serde_json::to_vec_pretty(&earlier).unwrap()).unwrap();
        assert_eq!(languages(&home), other);
    }
}
