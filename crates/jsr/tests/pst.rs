//! An Outlook data file (.pst) is read as a mailbox: each of its messages is its own mail with
//! sender, subject and day, its attachments and attached messages are read with it, and a file
//! that cannot be read says why. `data/outlook.pst` is written by the reader's own test writer
//! (`jsr_office::pst`, test `the_sample_files_of_the_reading_tests_are_written_by_this_writer`),
//! as is `data/outlook-locked.pst`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use serde_json::json;
use std::fs;

const SAMPLE: &[u8] = include_bytes!("data/outlook.pst");

#[test]
fn an_outlook_data_file_is_read_as_a_mailbox_of_its_messages() {
    let home = Home::new();
    let root = home.folder("Outlook-Dateien");
    fs::write(root.join("Outlook.pst"), SAMPLE).unwrap();
    // Outlook 97–2002 wrote another layout; such a file is found by name and says why.
    let mut old = SAMPLE.to_vec();
    old[10] = 14;
    fs::write(root.join("Archiv 2001.pst"), &old).unwrap();
    // A file its owner locked in Outlook is not read.
    fs::write(
        root.join("Privat.pst"),
        include_bytes!("data/outlook-locked.pst"),
    )
    .unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);

    let found = home.json(&["search", ix, "Fußmatte", "--json", "--locations"]);
    let hit = &found["hits"][0];
    assert_eq!(hit["path"], "Outlook.pst", "{found}");
    assert_eq!(hit["kind"], "pst", "{hit}");
    let source = &hit["sources"][0];
    assert_eq!(
        source["mail"],
        json!({
            "number": 2,
            "subject": "Re: Heizungswartung",
            "from": "Jonas Weber <jonas.weber@example.org>",
            "date": "2023-03-15"
        }),
        "{hit}"
    );
    // Each message is a mail of its own: words of two mails are not one phrase.
    let found = home.json(&[
        "search",
        ix,
        "\"füllwörtern re heizungswartung\"",
        "--json",
        "--locations",
    ]);
    assert_eq!(found["hits"], json!([]), "{found}");
    // An attachment is read with its mail, an attached message with the mail it is in.
    let found = home.json(&["search", ix, "Brennertausch", "--json", "--locations"]);
    assert_eq!(
        found["hits"][0]["sources"][0]["mail"]["number"], 1,
        "{found}"
    );
    let found = home.json(&["search", ix, "48213", "--json", "--locations"]);
    assert_eq!(
        found["hits"][0]["sources"][0]["mail"]["number"], 2,
        "{found}"
    );
    let text = home.ok(&["text", ix, "Outlook.pst"]);
    assert!(
        text.starts_with(
            "Heizungswartung\nFrom: Anna Berger <anna.berger@example.org> · 2023-03-14\n\
             Der Techniker kommt am Donnerstag.\nBitte den Keller aufschließen.\n\
             Angebot Brenner.txt\nAngebot für den Brennertausch: 4.380 Euro."
        ),
        "{text}"
    );
    // The older file is found by its name and says why it was not read.
    let found = home.json(&["names", ix, "Archiv 2001", "--json"]);
    assert_eq!(found["hits"][0]["path"], "Archiv 2001.pst", "{found}");
    // Not even its subjects are read.
    let found = home.json(&["search", ix, "Kontoauszug", "--json", "--locations"]);
    assert_eq!(found["hits"], json!([]), "{found}");
    let list = home.ok(&["list", ix]);
    assert!(
        list.lines()
            .any(|l| l.contains("Privat.pst") && l.contains("encrypted with a password")),
        "{list}"
    );
    assert!(
        list.lines()
            .any(|l| l.contains("Archiv 2001.pst") && l.contains("Outlook 97–2002")),
        "{list}"
    );
}
