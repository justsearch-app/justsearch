//! What a row needs to tell look-alike results apart: the attachment a mail's line stands in,
//! the line that tells a file from its look-alikes, and what follows a line of only asked words.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use serde_json::Value;
use std::fs;

fn hits(home: &Home, ix: &str, question: &str) -> Vec<Value> {
    let found = home.json(&["search", ix, question, "--json", "--locations"]);
    found["hits"].as_array().unwrap().clone()
}

fn hit<'a>(hits: &'a [Value], path: &str) -> &'a Value {
    hits.iter()
        .find(|h| h["path"] == path)
        .unwrap_or_else(|| panic!("{path} not found: {hits:?}"))
}

fn offer(attachment: &str) -> String {
    format!(
        "From: Dachdeckerei Schulte <info@schulte.example>\nTo: mara@example.invalid\nSubject: Ihr Angebot Garagendach\nDate: Tue, 16 Sep 2025 14:05:00 +0200\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"b1\"\n\n--b1\nContent-Type: text/plain; charset=UTF-8\n\nGuten Tag,\nim Anhang unser Angebot.\nDachdeckerei Schulte\n\n--b1\nContent-Type: text/plain; charset=UTF-8; name=\"{attachment}\"\nContent-Disposition: attachment; filename=\"{attachment}\"\n\nDachdeckerei Schulte\nAngebot Nr. 2025-118\nNeueindeckung Garagendach\n--b1--\n"
    )
}

#[test]
fn a_line_in_a_mails_attachment_names_it_and_is_cited_before_the_mails_own() {
    let home = Home::new();
    let root = home.folder("Docs");
    fs::write(
        root.join("Angebot Dach.eml"),
        offer("Angebot_Dach_Schulte.txt"),
    )
    .unwrap();
    let mbox = format!(
        "From - Tue Sep 16 14:05:00 2025\n{}\nFrom - Wed Sep 17 09:00:00 2025\nFrom: Jonas <j@example.invalid>\nSubject: Hallo\nDate: Wed, 17 Sep 2025 09:00:00 +0200\n\nBis bald\n",
        offer("Angebot_Hecke.txt")
    );
    fs::write(root.join("Inbox.mbox"), mbox).unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let found = hits(&home, ix, "dachdeckerei");
    let mail = hit(&found, "Angebot Dach.eml");
    let lines = mail["lines"].as_array().unwrap();
    let sources = mail["sources"].as_array().unwrap();
    let place = |line: &Value| {
        sources
            .iter()
            .find(|s| s["line"] == line["line"])
            .map(|s| s["attachment"].clone())
            .unwrap_or(Value::Null)
    };
    // The attachment's own "Dachdeckerei Schulte" is cited and named; the mail's own lines are not.
    let inside: Vec<_> = lines
        .iter()
        .filter(|l| place(l) == "Angebot_Dach_Schulte.txt")
        .collect();
    assert!(
        inside.iter().any(|l| l["text"] == "Dachdeckerei Schulte"),
        "{mail}"
    );
    for l in lines {
        if l["text"] == "im Anhang unser Angebot."
            || l["text"].as_str().unwrap().starts_with("From:")
        {
            assert_eq!(place(l), Value::Null, "{mail}");
        }
    }
    let boxed = hit(&found, "Inbox.mbox");
    let named: Vec<_> = boxed["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["attachment"] == "Angebot_Hecke.txt")
        .collect();
    assert!(!named.is_empty(), "{boxed}");
    assert!(
        named
            .iter()
            .all(|s| s["mail"]["subject"] == "Ihr Angebot Garagendach")
    );
}

#[test]
fn look_alikes_carry_the_line_that_differs_and_a_bare_line_what_follows_it() {
    let home = Home::new();
    let root = home.folder("Docs");
    let policy = |kind: &str, number: &str| {
        format!(
            "Lindenversicherung AG\nVersicherungsschein\nVertragsnummer {number}\n{kind}\nVersicherungsnehmerin Mara\n"
        )
    };
    fs::write(
        root.join("Schein_1.txt"),
        policy("Hausratversicherung", "HR-55120"),
    )
    .unwrap();
    fs::write(
        root.join("Schein_2.txt"),
        policy("Kfz-Haftpflicht", "KF-90731"),
    )
    .unwrap();
    fs::write(
        root.join("Brief.txt"),
        "Lieber Jonas,\ndie Lindenversicherung zahlt.\n",
    )
    .unwrap();
    fs::write(
        root.join("Rechnung Mai.txt"),
        "Netzwerk Nord GmbH\nRechnung\n\nLeistungsmonat Mai 2025\n\nGesamtbetrag 44,99 EUR\nKundennummer 3301\n",
    )
    .unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let found = hits(&home, ix, "lindenversicherung");
    assert_eq!(hit(&found, "Schein_1.txt")["own"], "Hausratversicherung");
    assert_eq!(hit(&found, "Schein_2.txt")["own"], "Kfz-Haftpflicht");
    assert!(hit(&found, "Brief.txt").get("own").is_none());
    let found = hits(&home, ix, "rechnung");
    let bill: Vec<_> = hit(&found, "Rechnung Mai.txt")["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["text"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        bill.contains(&"Leistungsmonat Mai 2025".to_owned()),
        "{bill:?}"
    );
    assert!(
        bill.contains(&"Gesamtbetrag 44,99 EUR".to_owned()),
        "{bill:?}"
    );
}
