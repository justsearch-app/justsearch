#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A mailbox is read as its mails: no phrase spans two of them, the sender can be found, and
//! every cited line names its mail.
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use serde_json::Value;
use std::fs;
use std::io::Write;

fn mail(from: &str, subject: &str, date: &str, body: &str) -> String {
    format!(
        "From: {from}\nTo: desk@example.invalid\nSubject: {subject}\nDate: {date}\nContent-Type: text/plain; charset=UTF-8\n\n{body}\n"
    )
}
fn mailbox(mails: &[String]) -> String {
    mails
        .iter()
        .map(|m| format!("From sender@example.invalid Tue Feb  3 10:00:00 2026\n{m}\n"))
        .collect()
}

fn paths(found: &Value) -> Vec<String> {
    let mut paths: Vec<String> = found["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["path"].as_str().unwrap().to_owned())
        .collect();
    paths.sort();
    paths
}

#[test]
fn a_phrase_never_spans_two_mails_and_each_cited_line_names_its_mail() {
    let home = Home::new();
    let root = home.folder("Mail");
    let file = |path: &str, content: &str| fs::write(root.join(path), content).unwrap();
    let pulleys = mail(
        "Jonas Brandt <jonas@example.invalid>",
        "Workshop pulleys",
        "Fri, 04 Mar 2016 09:12:00 +0100",
        "Hello Mara,\nthe old crate is in the shed.\nThe pulley is tagged vervain",
    );
    let bobbin = mail(
        "Ilse Kowalczyk <ilse@example.invalid>",
        "Bobbin",
        "Mon, 21 Aug 2017 17:40:00 +0100",
        "The thread order for the loom arrives on Friday.",
    );
    let genuine = mail(
        "Jonas Brandt <jonas@example.invalid>",
        "Re: Workshop pulleys",
        "Thu, 09 Jan 2020 08:05:00 +0100",
        "The workshop used a vervain\nbobbin last week.",
    );
    let delivery = mail(
        "Depot <depot@example.invalid>",
        "Delivery",
        "Tue, 10 Mar 2020 10:00:00 +0100",
        "Your parcel is on its way.",
    );
    // A: the two words meet only across the boundary of two mails.
    file("A.mbox", &mailbox(&[pulleys.clone(), bobbin.clone()]));
    // B: the phrase inside one mail, across a line break, then another mail.
    file("B.mbox", &mailbox(&[genuine.clone(), delivery.clone()]));
    file("D.eml", &pulleys);
    file("E.eml", &bobbin);
    file("F.eml", &genuine);
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    for mode in [&[][..], &["--words"][..]] {
        let quoted = |q: &str| {
            let mut args = vec!["search", "mine", q, "--json", "--locations"];
            args.extend(mode);
            home.json(&args)
        };
        assert_eq!(
            paths(&quoted("\"vervain bobbin\"")),
            ["B.mbox", "F.eml"],
            "{mode:?}"
        );
        assert_eq!(
            paths(&quoted("\"tagged vervain\"")),
            ["A.mbox", "D.eml"],
            "{mode:?}"
        );
    }
    // The sender is part of the text: found, and named with subject and day.
    let found = home.json(&["search", "mine", "Kowalczyk", "--json", "--locations"]);
    assert_eq!(paths(&found), ["A.mbox", "E.eml"]);
    let hit = found["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["path"] == "A.mbox")
        .unwrap();
    let line = hit["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["text"].as_str().unwrap().contains("Kowalczyk"))
        .unwrap();
    assert_eq!(
        line["text"],
        "From: Ilse Kowalczyk <ilse@example.invalid> · 2017-08-21"
    );
    let source = hit["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["line"] == line["line"])
        .unwrap();
    assert_eq!(
        source["mail"],
        serde_json::json!({
            "number": 2,
            "subject": "Bobbin",
            "from": "Ilse Kowalczyk <ilse@example.invalid>",
            "date": "2017-08-21"
        })
    );
    // Every cited line belongs to the matching mail: no neighbouring mail as context.
    let found = home.json(&[
        "search",
        "mine",
        "\"vervain bobbin\"",
        "--json",
        "--locations",
    ]);
    let hit = &found["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["path"] == "B.mbox")
        .unwrap();
    let sources = hit["sources"].as_array().unwrap();
    assert!(!sources.is_empty());
    for s in sources {
        assert_eq!(s["mail"]["subject"], "Re: Workshop pulleys", "{s}");
        assert_eq!(s["mail"]["number"], 1);
    }
}

#[test]
fn a_mailbox_counts_as_its_best_mail_and_cites_it_first() {
    let home = Home::new();
    let root = home.folder("Mail");
    let file = |path: &str, content: &str| fs::write(root.join(path), content).unwrap();
    let filler = "We met at the market and talked about the weather, the trains and the garden.";
    let mut mails = Vec::new();
    for i in 1..=40 {
        // The three words of the question stand together in mail 23 only; elsewhere
        // they are scattered, one to a mail, many times over.
        let body = match i {
            23 => format!("{filler}\nThe harbour lantern receipt is in the blue folder."),
            _ if i % 3 == 0 => format!("{filler}\nThe harbour was calm. {filler}"),
            _ if i % 3 == 1 => format!("{filler}\nA lantern hung by the door. {filler}"),
            _ => format!("{filler}\nKeep the receipt, and the anchor and beacon. {filler}"),
        };
        mails.push(mail(
            &format!("Person {i} <p{i}@example.invalid>"),
            &format!("Note {i}"),
            "Tue, 03 Feb 2015 10:00:00 +0100",
            &body,
        ));
    }
    file("Box.mbox", &mailbox(&mails));
    file("first.txt", "harbour lantern");
    file("second.txt", "anchor beacon");
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let order = |q: &str| -> Vec<String> {
        home.json(&["search", "mine", q, "--json", "--locations"])["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["path"].as_str().unwrap().to_owned())
            .collect()
    };
    // All three words together in one mail beat two of them in a short file.
    assert_eq!(order("harbour lantern receipt")[0], "Box.mbox");
    // Words only scattered over many mails do not beat a file holding them together.
    assert_eq!(order("anchor beacon")[0], "second.txt");
    assert_eq!(order("harbour lantern")[0], "first.txt");
    let found = home.json(&[
        "search",
        "mine",
        "harbour lantern receipt",
        "--json",
        "--locations",
    ]);
    let hit = &found["hits"][0];
    let first = &hit["sources"][0]["mail"];
    assert_eq!(first["subject"], "Note 23", "{hit}");
    // Other mails come after, one line each, not all lines from one mail.
    let mails: std::collections::BTreeSet<_> = hit["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["mail"]["number"].as_u64().unwrap())
        .collect();
    assert!(mails.len() >= 2, "{hit}");
}

#[test]
fn a_mailbox_of_many_short_mails_is_read_to_its_last_mail() {
    // Twenty thousand short notes: well inside the text bound, but their message map is
    // longer than a mebibyte.
    let home = Home::new();
    let root = home.folder("Mail");
    let mails: Vec<String> = (1..=20_000)
        .map(|i| {
            mail(
                &format!("P{} <p{}@example.invalid>", i % 7, i % 7),
                &format!("N{i}"),
                "Tue, 03 Feb 2015 10:00:00 +0100",
                &format!("ok tok{i}"),
            )
        })
        .collect();
    fs::write(root.join("Box.mbox"), mailbox(&mails)).unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let found = home.json(&["search", "mine", "tok20000", "--json", "--locations"]);
    assert_eq!(paths(&found), ["Box.mbox"], "{found}");
    assert_eq!(
        found["hits"][0]["sources"][0]["mail"]["number"], 20_000,
        "{found}"
    );
}

#[test]
fn a_mailbox_over_the_text_bound_is_searchable_in_its_newest_mails_and_says_from_when() {
    let home = Home::new();
    let root = home.folder("Mail");
    let mails: Vec<String> = (1..=30)
        .map(|i| {
            mail(
                "P <p@example.invalid>",
                &format!("Note {i}"),
                &format!("{i} Mar 2016 09:12:00 +0100"),
                &format!("{}\nbody tok{i}", "padding ".repeat(30)),
            )
        })
        .collect();
    fs::write(root.join("Box.mbox"), mailbox(&mails)).unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix, "--bound", "chars=2000"]);
    let found = |q: &str| {
        home.ok(&["search", ix, q, "--json"])
            .lines()
            .filter(|l| l.starts_with("{\"path\""))
            .count()
    };
    assert_eq!(found("tok30"), 1, "the newest mail is searchable");
    assert_eq!(found("tok1"), 0, "the oldest was left out");
    let shown = home.jsr(&["text", ix, "Box.mbox"]);
    let said = String::from_utf8_lossy(&shown.stderr);
    let count: u32 = said
        .split("mails: ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{said}"));
    assert!(count > 1 && count < 30, "{said}");
    let first = 31 - count;
    assert!(
        said.contains(&format!(
            "read, the newest, from 2016-03-{first:02} on; older mails"
        )),
        "{said}"
    );
    assert!(String::from_utf8_lossy(&shown.stdout).starts_with(&format!("Note {first}\n")));
}

/// Thunderbird keeps each folder as a mailbox without an extension, beside its `.msf`.
fn thunderbird(mails: &[(&str, &str, &str)]) -> String {
    mails
        .iter()
        .map(|(status, date, body)| {
            format!(
                "From - Tue Feb  3 10:00:00 2026\nX-Mozilla-Status: {status}\n{}\n",
                mail("P <p@example.invalid>", "Note", date, body)
            )
        })
        .collect()
}

#[test]
fn a_thunderbird_folder_is_read_as_a_mailbox_beyond_the_file_bound_without_its_deleted_mails() {
    use jsr_engine::{Engine, Options, Place, Summary};
    let home = Home::new();
    let root = home.folder("Mail");
    let local = root.join("Local Folders");
    fs::create_dir_all(&local).unwrap();
    let padding = "ordinary words of a letter ".repeat(40);
    let mut mails = vec![
        ("0001", "1 Mar 2016 09:00:00 +0100", "harbourlantern kept"),
        (
            "0009",
            "2 Mar 2016 09:00:00 +0100",
            "vanishedwalnut deleted",
        ),
    ];
    mails.extend((0..1200).map(|_| ("0001", "3 Mar 2016 09:00:00 +0100", padding.as_str())));
    let inbox = thunderbird(&mails);
    // Larger than a note without an extension, and than this index's file bound.
    assert!(inbox.len() > 1 << 20);
    fs::write(local.join("Inbox"), &inbox).unwrap();
    fs::write(
        local.join("Inbox.msf"),
        "// <!-- <mdb:mork:z v=\"1.4\"/> -->",
    )
    .unwrap();
    // Not a mailbox, though its first line begins as one.
    // A small folder, too, is read as mails, not as a note without an extension.
    let sent = thunderbird(&[
        ("0001", "1 Mar 2016 09:00:00 +0100", "sentdahlia"),
        ("0009", "2 Mar 2016 09:00:00 +0100", "sentthistle"),
    ]);
    fs::write(local.join("Sent"), sent).unwrap();
    let notes = format!(
        "From here on the notes are kept in order.\n{}",
        "x".repeat(1 << 20)
    );
    fs::write(local.join("Notes"), notes).unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix, "--bound", "file-bytes=65536"]);
    let found = |q: &str| {
        home.ok(&["search", ix, q, "--json"])
            .lines()
            .filter(|l| l.starts_with("{\"path\""))
            .count()
    };
    assert_eq!(found("harbourlantern"), 1);
    assert_eq!(found("vanishedwalnut"), 0, "a mail deleted in Thunderbird");
    let place = |path: &[u8]| {
        let engine = Engine::open(&index, Options::default()).unwrap();
        let mut key = vec![b'p'];
        key.extend_from_slice(&1u64.to_be_bytes());
        key.push(0);
        key.extend_from_slice(path);
        Place::decode(&engine.writer.reader().get(&key).unwrap().unwrap()).unwrap()
    };
    assert_eq!(place(b"Local Folders\0Inbox").kind, "mbox");
    assert_eq!(place(b"Local Folders\0Sent").kind, "mbox");
    assert_eq!((found("sentdahlia"), found("sentthistle")), (1, 0));
    // Paths read directly are told by their first bytes as well.
    let mut read = home
        .command(&["read"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let path = local.join("Sent");
    writeln!(read.stdin.take().unwrap(), "{}", path.display()).unwrap();
    let said = String::from_utf8(read.wait_with_output().unwrap().stdout).unwrap();
    let said: Value = serde_json::from_str(said.trim()).unwrap();
    assert!(
        said["maker"].as_str().unwrap().starts_with("mbox "),
        "{said}"
    );
    assert!(
        said["content"].as_str().unwrap().contains("sentdahlia"),
        "{said}"
    );
    // Only its name finds the other file; its first bytes were looked at once.
    let other = place(b"Local Folders\0Notes");
    assert_eq!(
        (other.kind.as_str(), other.attempt.as_str()),
        ("unread-kind", "looked: not a mailbox")
    );
    // A folder an earlier program listed as found by name only is looked at once, unchanged.
    let archive = thunderbird(&[("0001", "4 Mar 2016 09:00:00 +0100", "archivedquince")]);
    let archive = format!("{archive}{}", thunderbird(&mails[2..]));
    fs::write(local.join("Archiv 2015-2020"), &archive).unwrap();
    {
        let engine = Engine::open(&index, Options::default()).unwrap();
        let mut writer = engine.writer;
        let mut key = vec![b'p'];
        key.extend_from_slice(&1u64.to_be_bytes());
        key.push(0);
        key.extend_from_slice(b"Local Folders\0Archiv 2015-2020");
        let mut earlier = other.clone();
        let meta = fs::metadata(local.join("Archiv 2015-2020")).unwrap();
        earlier.size = meta.len();
        earlier.mtime = meta
            .modified()
            .unwrap()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i128;
        earlier.attempt.clear();
        writer.put(&key, &earlier.encode()).unwrap();
        let mut summary =
            Summary::decode(&writer.reader().get(b"summary").unwrap().unwrap()).unwrap();
        summary.places += 1;
        *summary.outcomes.entry("unread-kind".into()).or_default() += 1;
        writer.put(b"summary", &summary.encode()).unwrap();
        writer.commit().unwrap();
    }
    home.ok(&["update", ix]);
    assert_eq!(found("archivedquince"), 1);
}

#[test]
fn a_large_thunderbird_folder_that_changed_is_read_again_a_day_after_its_last_reading() {
    use jsr_engine::{Engine, Options};
    let home = Home::new();
    let root = home.folder("Mail");
    let padding = "ordinary words of a letter ".repeat(40);
    let mut mails = vec![("0001", "1 Mar 2016 09:00:00 +0100", "harbourlantern")];
    mails.extend((0..100).map(|_| ("0001", "2 Mar 2016 09:00:00 +0100", padding.as_str())));
    let inbox = root.join("Inbox");
    fs::write(&inbox, thunderbird(&mails)).unwrap();
    home.ok(&["folders", "add", name(&root)]);
    // Larger than the bound other files are read under.
    let run = || home.report(&["--bound", "file-bytes=65536"]);
    let found = |q: &str| {
        home.ok(&["search", "mine", q, "--json"])
            .lines()
            .filter(|l| l.starts_with("{\"path\""))
            .count()
    };
    run();
    assert_eq!(found("harbourlantern"), 1);
    // A mail arrives: the earlier reading serves, the folder is not read again yet.
    let arrived = thunderbird(&[("0000", "5 Mar 2016 09:00:00 +0100", "freshparcel")]);
    fs::OpenOptions::new()
        .append(true)
        .open(&inbox)
        .unwrap()
        .write_all(arrived.as_bytes())
        .unwrap();
    let report = run();
    assert_eq!(report["fingerprinted"], 0, "{report}");
    assert_eq!((found("harbourlantern"), found("freshparcel")), (1, 0));
    // A day after its last reading it is read again.
    {
        let engine = Engine::open(&home.index(), Options::default()).unwrap();
        let mut writer = engine.writer;
        let mut place = vec![b'p'];
        place.extend_from_slice(&1u64.to_be_bytes());
        place.push(0);
        place.extend_from_slice(b"Inbox");
        let mut order_key = vec![b'S'];
        order_key.extend_from_slice(&place[1..]);
        let order = writer.reader().get(&order_key).unwrap().unwrap();
        let mut age = vec![b'T'];
        age.extend_from_slice(&order);
        age.extend_from_slice(&place);
        let at = writer.reader().get(&age).unwrap().unwrap();
        let day_before = u64::from_be_bytes(at.as_slice().try_into().unwrap()) - 25 * 3600 * 1000;
        writer.put(&age, &day_before.to_be_bytes()).unwrap();
        writer.commit().unwrap();
    }
    let report = run();
    assert_eq!(report["fingerprinted"], 1, "{report}");
    assert_eq!(found("freshparcel"), 1);
}

#[test]
fn the_word_mail_counts_a_thunderbird_folder_as_mail() {
    let home = Home::new();
    let root = home.folder("Docs");
    let padding = "ordinary words of a letter ".repeat(40);
    let mut mails = vec![(
        "0001",
        "1 Mar 2016 09:00:00 +0100",
        "the garden hose prices",
    )];
    mails.extend((0..20).map(|_| ("0001", "2 Mar 2016 09:00:00 +0100", padding.as_str())));
    fs::write(root.join("Inbox"), thunderbird(&mails)).unwrap();
    fs::write(root.join("notes.txt"), "garden hose garden hose").unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let order = |q: &str| -> Vec<String> {
        let found: Value =
            serde_json::from_str(&home.ok(&["search", ix, q, "--all", "--json"])).unwrap();
        found["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["path"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(order("garden hose"), ["notes.txt", "Inbox"]);
    assert_eq!(order("mail garden hose"), ["Inbox", "notes.txt"]);
}

/// Thunderbird's format with each mail's own sender, subject and day.
fn thunderbird_mails(mails: &[(String, String, String, String)]) -> String {
    mails
        .iter()
        .map(|(from, subject, date, body)| {
            format!(
                "From - Tue Feb  3 10:00:00 2026\nX-Mozilla-Status: 0001\n{}\n",
                mail(from, subject, date, body)
            )
        })
        .collect()
}

#[test]
fn a_mailbox_row_shows_the_mail_holding_the_most_words_then_in_its_subject_then_the_newest() {
    let home = Home::new();
    let root = home.folder("Mail");
    let local = root.join("Local Folders");
    fs::create_dir_all(&local).unwrap();
    let line = |from: &str, subject: &str, date: String, body: &str| {
        (from.to_owned(), subject.to_owned(), date, body.to_owned())
    };
    // Three hundred earlier mails from Tante Ilse in 2023: more than a mailbox's kept
    // citations, each as strong as the one asked for, but without its birthday, which
    // stands far down in that one's text.
    let mut mails: Vec<_> = (0..300)
        .map(|i| {
            line(
                "Tante Ilse <tante@example.invalid>",
                &format!("Note {i}"),
                format!("{} Mar 2023 09:00:00 +0100", 1 + i % 28),
                "Greetings from the garden.",
            )
        })
        .collect();
    let padding = "We talked about the weather, the trains and the market. ".repeat(6);
    mails.push(line(
        "Tante Ilse <tante@example.invalid>",
        "Einladung",
        "30 Aug 2023 15:00:00 +0100".to_owned(),
        &format!("{padding}\nKomm zum Geburtstag am neunten, es gibt Pflaumenkuchen."),
    ));
    // Monthly bills in file order, except the newest, which stands before the last.
    let bill = |month: &str, year: u32| {
        line(
            "Stadtwerke Lindenau <bill@example.invalid>",
            "Your invoice",
            format!("3 {month} {year} 07:30:00 +0100"),
            "Electricity and water.",
        )
    };
    for year in 2019..2025 {
        for month in ["Jan", "Apr", "Jul", "Oct"] {
            mails.push(bill(month, year));
        }
    }
    mails.push(bill("Feb", 2025));
    mails.push(bill("Dec", 2024));
    // The same two words, newer still, only in passing in a friend's mail.
    mails.push(line(
        "Jonas Brandt <jonas@example.invalid>",
        "Weekend",
        "9 Mar 2025 10:00:00 +0100".to_owned(),
        "Did the stadtwerke invoice arrive?",
    ));
    fs::write(local.join("Inbox"), thunderbird_mails(&mails)).unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let shown = |q: &str| -> Value {
        let found: Value =
            serde_json::from_str(&home.ok(&["search", ix, q, "--all", "--json"])).unwrap();
        found["hits"][0]["sources"][0]["mail"].clone()
    };
    // All four words in a mail late in the folder beat three in many earlier mails.
    assert_eq!(shown("tante ilse geburtstag 2023")["subject"], "Einladung");
    // Among equal mails the newest by its day, not the first in the file; a mail naming
    // the words only in passing does not beat one from that sender with that subject.
    let bill = shown("stadtwerke invoice");
    assert_eq!(bill["date"], "2025-02-03", "{bill}");
    assert_eq!(bill["subject"], "Your invoice", "{bill}");
}

#[test]
fn a_thunderbird_folder_counts_as_its_best_mail() {
    let home = Home::new();
    let root = home.folder("Mail");
    let local = root.join("Local Folders");
    fs::create_dir_all(&local).unwrap();
    let filler = "We met at the market and talked about the weather, the trains and the garden.";
    let mails: Vec<_> = (1..=40)
        .map(|i| {
            // The three words stand together in mail 23 only; elsewhere scattered.
            let body = match i {
                23 => format!("{filler}\nThe harbour lantern receipt is in the blue folder."),
                _ if i % 3 == 0 => format!("{filler}\nThe harbour was calm. {filler}"),
                _ if i % 3 == 1 => format!("{filler}\nA lantern hung by the door. {filler}"),
                _ => format!("{filler}\nKeep the receipt, and the anchor and beacon. {filler}"),
            };
            (
                format!("Person {i} <p{i}@example.invalid>"),
                format!("Note {i}"),
                "Tue, 03 Feb 2015 10:00:00 +0100".to_owned(),
                body,
            )
        })
        .collect();
    fs::write(local.join("Inbox"), thunderbird_mails(&mails)).unwrap();
    fs::write(root.join("first.txt"), "harbour lantern").unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let first = |q: &str| -> String {
        let found: Value =
            serde_json::from_str(&home.ok(&["search", ix, q, "--all", "--json"])).unwrap();
        found["hits"][0]["path"].as_str().unwrap().to_owned()
    };
    // All three words together in one mail beat two of them in a short file, as for a
    // `.mbox` file (a_mailbox_counts_as_its_best_mail_and_cites_it_first).
    assert_eq!(first("harbour lantern receipt"), "Local Folders/Inbox");
    assert_eq!(first("harbour lantern"), "first.txt");
}

#[test]
fn a_month_asked_is_held_by_a_mail_of_that_day_and_a_written_one_keeps_its_worth() {
    let home = Home::new();
    let root = home.folder("Mail");
    let local = root.join("Local Folders");
    fs::create_dir_all(&local).unwrap();
    let line = |from: &str, subject: &str, date: String, body: &str| {
        (from.to_owned(), subject.to_owned(), date, body.to_owned())
    };
    let mut mails = Vec::new();
    // Monthly bills that never write their month; the day says it.
    for year in [2021, 2022] {
        for month in ["Jan", "Mar", "May", "Jul", "Oct", "Dec"] {
            mails.push(line(
                "Kabelnetz Nord <kn@example.invalid>",
                "Your bill is ready",
                format!("3 {month} {year} 07:30:00 +0100"),
                "Your current bill is in the customer portal. Amount 39.99 EUR.",
            ));
        }
    }
    // A school letter that writes another month without its year.
    mails.push(line(
        "School <school@example.invalid>",
        "Letter to parents",
        "8 Feb 2022 13:00:00 +0100".to_owned(),
        "Dear parents, the dates until May are attached.",
    ));
    mails.push(line(
        "School <school@example.invalid>",
        "Letter to parents",
        "8 Nov 2022 13:00:00 +0100".to_owned(),
        "Dear parents, the dates until February are attached.",
    ));
    // May is also a name: her mail holds the word, another one is only written in May.
    mails.push(line(
        "May Collins <may@example.invalid>",
        "Recipe",
        "20 Jan 2021 12:00:00 +0100".to_owned(),
        "Here is the recipe for the lemon cake. Love, May",
    ));
    mails.push(line(
        "Peter <peter@example.invalid>",
        "Recipe",
        "20 May 2022 12:00:00 +0100".to_owned(),
        "The recipe is on the back of the card.",
    ));
    // "march" as a verb in one mail's text, and another mail only written in March.
    mails.push(line(
        "Jonas <jonas@example.invalid>",
        "Bypass",
        "2 Jul 2022 09:00:00 +0100".to_owned(),
        "We will march against the new road on Saturday.",
    ));
    mails.push(line(
        "Kai <kai@example.invalid>",
        "Weekend",
        "9 Mar 2023 09:00:00 +0100".to_owned(),
        "The road was closed on Saturday.",
    ));
    fs::write(local.join("Inbox"), thunderbird_mails(&mails)).unwrap();
    // A short file holding three of the four words.
    fs::write(
        root.join("notes.txt"),
        "kabelnetz bill 2022 kabelnetz bill 2022 kabelnetz bill 2022",
    )
    .unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let found = |q: &str| -> Value {
        serde_json::from_str(&home.ok(&["search", ix, q, "--all", "--json"])).unwrap()
    };
    let shown = |q: &str| {
        found(q)["hits"]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["path"] == "Local Folders/Inbox")
            .map(|h| h["sources"][0]["mail"].clone())
            .unwrap()
    };
    assert_eq!(shown("kabelnetz bill october 2022")["date"], "2022-10-03");
    assert_eq!(shown("kabelnetz bill mai 2021")["date"], "2021-05-03");
    // The mailbox's best mail holds all four words by its day: it comes before the file.
    let all = found("kabelnetz bill october 2022");
    let inbox = all["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["path"] == "Local Folders/Inbox")
        .unwrap();
    assert_eq!(inbox["ranks"]["words"], 1, "{all}");
    // "February 2022" is the letter of that month, not one writing "February" in another.
    assert_eq!(shown("letter february 2022")["date"], "2022-02-08");
    // A mail holding "May" as a word keeps it.
    assert_eq!(
        shown("may recipe")["from"],
        "May Collins <may@example.invalid>"
    );
    assert_eq!(shown("march road saturday")["subject"], "Bypass");
}

#[test]
fn a_mailbox_without_empty_lines_between_its_mails_names_the_mail_holding_the_words() {
    let home = Home::new();
    let root = home.folder("Mail");
    // As some programs write a mailbox: each envelope straight after the last mail's line.
    let mails = [
        (
            "Mama <mama@example.invalid>",
            "Kontoauszug",
            "Mon, 07 Dec 2026 22:33:48 +0100",
            "Mon Dec 07 22:33:48 2026",
            "Hallo Anna, bis morgen",
        ),
        (
            "Praxis Weiss <praxis@example.invalid>",
            "Ihre Laborwerte",
            "Tue, 08 Dec 2026 11:05:00 +0100",
            "Tue Dec 08 11:05:00 2026",
            "Ihre Laborwerte sind da. Vitamin D ist niedrig.",
        ),
        (
            "Kita Sonnenhof <kita@example.invalid>",
            "Abschlag",
            "Tue, 08 Dec 2026 15:54:26 +0100",
            "Tue Dec 08 15:54:26 2026",
            "Der Abschlag ist faellig.",
        ),
    ];
    let text: String = mails
        .iter()
        .map(|(from, subject, date, envelope, body)| {
            format!(
                "From - {envelope}\nX-Mozilla-Status: 0001\n{}",
                mail(from, subject, date, body)
            )
        })
        .collect();
    fs::write(root.join("Anna.mbox"), &text).unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let found = home.json(&["search", "mine", "laborwerte", "--json", "--locations"]);
    let hit = &found["hits"][0];
    let mail = &hit["sources"][0]["mail"];
    assert_eq!(mail["subject"], "Ihre Laborwerte", "{hit}");
    assert_eq!(mail["number"], 2, "{hit}");
    assert!(
        mail["from"].as_str().unwrap().contains("Praxis Weiss"),
        "{hit}"
    );
    // No mail's lines run on into the next one's envelope and header.
    let found = home.json(&["search", "mine", "morgen", "--json", "--locations"]);
    let lines = found["hits"][0]["lines"].to_string();
    assert!(
        !lines.contains("X-Mozilla-Status") && !lines.contains("Laborwerte"),
        "{lines}"
    );
}
