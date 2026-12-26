#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, lines, name};
use std::fs;

fn mail(from: &str, body: &str) -> String {
    format!(
        "From: {from}\r\nTo: desk@example.invalid\r\nSubject: Notice\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{body}\r\n"
    )
}

#[test]
fn explicit_saved_from_label_is_not_a_body_mention_or_an_account_identity() {
    let home = Home::new();
    let root = home.folder("Dispatches");
    let file = |path: &str, content: &str| fs::write(root.join(path), content).unwrap();
    let first = mail("Mara Lios <one@example.invalid>", "glass tiles");
    file("One.eml", &first);
    file("Copy.eml", &first);
    file("Two.eml", &mail("Mara Lios <two@example.invalid>", "reply"));
    file(
        "Three.eml",
        &mail(
            "one@example.invalid",
            "the same account uses a different label",
        ),
    );
    file(
        "Quote.eml",
        &mail("Owen <third@example.invalid>", "> Mara Lios: glass tiles"),
    );
    file("Mara Lios.txt", "a text-only mention of Mara Lios");
    file(
        "Archive.mbox",
        &format!("From one@example.invalid Tue Feb  3 10:00:00 2026\n{first}"),
    );
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let run = |s| lines(&home.ok(&["mail-from", "mine", s]));
    let hits = run("ara Li");
    assert_eq!(
        hits.iter()
            .map(|r| r["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Copy.eml", "One.eml", "Two.eml"]
    );
    for r in &hits {
        assert_eq!(r["folder"], name(&root));
        assert_eq!(r["saved_from"], "Mara Lios");
        assert_eq!(r["commit"], hits[0]["commit"]);
        assert_eq!(r["seen"], true);
        assert!(r.get("text").is_none());
    }
    assert_eq!(run("MARA LIOS"), hits);
    assert_eq!(run("ONE@example.invalid")[0]["path"], "Three.eml");
    assert!(run("glass tiles").is_empty());
    assert!(run("Nobody").is_empty());
    let plain = home.ok(&["search", "mine", "glass tiles", "--words", "--json"]);
    file(
        "One.eml",
        &mail("Cedar Desk <one@example.invalid>", "updated note"),
    );
    assert_eq!(
        run("Mara Lios"),
        hits,
        "saved snapshot, not the live headers"
    );
    assert_eq!(
        home.ok(&["search", "mine", "glass tiles", "--words", "--json"]),
        plain
    );
    home.ok(&["run", "--light"]);
    let changed = run("Mara Lios");
    assert_eq!(
        changed
            .iter()
            .map(|r| r["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Copy.eml", "Two.eml"]
    );
    assert_eq!(run("Cedar Desk")[0]["path"], "One.eml");
    assert_eq!(
        home.jsr(&["mail-from", "mine", " "]).status.code(),
        Some(64)
    );
}

#[test]
fn unknown_from_and_help_are_not_false_matches_or_disclosures() {
    let home = Home::new();
    let root = home.folder("Harbour");
    fs::write(
        root.join("No header.eml"),
        "Subject: Oona\r\n\r\nOona mentioned in a note.\r\n",
    )
    .unwrap();
    fs::write(root.join("Printed.txt"), "From: Oona").unwrap();
    fs::write(
        root.join("Has header.eml"),
        mail("Oona Desk <post@example.invalid>", "Only stored label"),
    )
    .unwrap();
    let error = home.jsr(&["mail-from", "mine", "Oona"]);
    assert!(!error.status.success());
    assert!(error.stdout.is_empty());
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let hit = home.jsr(&["mail-from", "mine", "oOnA"]);
    assert!(hit.status.success());
    assert!(
        String::from_utf8_lossy(&hit.stderr)
            .contains("1 saved From labels in 2 standalone mail locations")
    );
    assert_eq!(
        lines(std::str::from_utf8(&hit.stdout).unwrap())[0]["path"],
        "Has header.eml"
    );
    let miss = home.jsr(&["mail-from", "mine", "post@example.invalid"]);
    assert!(miss.status.success());
    assert!(miss.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&miss.stderr).contains("Oona"));
    assert!(home.ok(&["help", "mail-from"]).contains("saved"));
}

#[test]
#[cfg(unix)]
fn from_label_preserves_two_indistinguishable_display_paths() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let home = Home::new();
    let root = home.folder("Letters");
    for name in [b"Post\xfe.eml", b"Post\xff.eml"] {
        fs::write(
            root.join(OsStr::from_bytes(name)),
            mail("Finn <f@example.invalid>", "Stock update"),
        )
        .unwrap();
    }
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let h = lines(&home.ok(&["mail-from", "mine", "Finn"]));
    assert_eq!(h.len(), 2);
    assert_eq!(h[0]["path"], h[1]["path"]);
    assert_eq!(h[0]["path_hex"], "506f7374fe2e656d6c");
    assert_eq!(h[1]["path_hex"], "506f7374ff2e656d6c");
}

#[test]
fn one_saved_label_does_not_claim_all_from_entries_or_the_sender_header() {
    let home = Home::new();
    let root = home.folder("Dispatches");
    fs::write(root.join("Pair.eml"), "From: Nora Hale <nora@example.invalid>, Ivo Linn <ivo@example.invalid>\r\nSender: Circulation Desk <desk@example.invalid>\r\nSubject: A joint notice\r\n\r\nRehearsal at noon.\r\n").unwrap();
    fs::write(
        root.join("Own.eml"),
        mail("Ivo Linn <ivo@example.invalid>", "Another rehearsal"),
    )
    .unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let q = |s| lines(&home.ok(&["mail-from", "mine", s]));
    let i = q("Ivo");
    assert_eq!(i.len(), 1);
    assert_eq!(i[0]["path"], "Own.eml");
    let n = q("Nora");
    assert_eq!(n.len(), 1);
    assert_eq!(n[0]["path"], "Pair.eml");
    assert!(q("Circulation Desk").is_empty());
}

#[test]
fn remembered_display_names_keep_accents_and_share_filename_case_rules() {
    let home = Home::new();
    let root = home.folder("Letters");
    fs::write(
        root.join("One.eml"),
        mail(
            "=?UTF-8?B?QWxtYSBHcm/Dnw==?= <post@example.invalid>",
            "Rehearsal",
        ),
    )
    .unwrap();
    fs::write(
        root.join("Two.eml"),
        mail(
            "=?UTF-8?B?QWxtYSBHcm9zc2tvcGY=?= <post@example.invalid>",
            "Rehearsal",
        ),
    )
    .unwrap();
    fs::write(
        root.join("Three.eml"),
        mail(
            "=?UTF-8?B?w4lsaXNlIE5vw6ts?= <post@example.invalid>",
            "Rehearsal",
        ),
    )
    .unwrap();
    fs::write(
        root.join("Four.eml"),
        mail(
            "=?UTF-8?B?RWxpc2UgTm9lbA==?= <post@example.invalid>",
            "Rehearsal",
        ),
    )
    .unwrap();
    fs::write(
        root.join("Five.eml"),
        mail(
            "=?UTF-8?B?T+KAmUZhcnJlbGw=?= <post@example.invalid>",
            "Rehearsal",
        ),
    )
    .unwrap();

    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let q = |x| {
        lines(&home.ok(&["mail-from", "mine", x]))
            .into_iter()
            .map(|r| r["path"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(q("ALMA GROSS"), ["One.eml", "Two.eml"]);
    assert_eq!(q("E\u{301}LISE NOE\u{308}L"), ["Three.eml"]);
    assert_eq!(q("ELISE NOEL"), ["Four.eml"]);
    assert_eq!(q("O’FARRELL"), ["Five.eml"]);
    assert!(q("O'FARRELL").is_empty());
}

#[test]
fn selected_message_subject_is_not_a_quoted_first_line_or_an_attachment_subject() {
    use jsr_api::{Name, ReadRequest, SearchIndex, read_for_display};
    use jsr_engine::SavedPropertyValue::{Unavailable, Value};

    let home = Home::new();
    let root = home.folder("Subjects");
    let index = home.root.join("subject-index");
    let saved = "Kettle assignment";
    let tail = "The duty slip is ready.";
    let eml = |header: &str, body: &str| {
        format!(
            "From: Hall <desk@example.invalid>\r\n{header}Content-Type: text/plain; charset=UTF-8\r\n\r\n{body}\r\n"
        )
    };
    fs::write(
        root.join("actual.eml"),
        eml(&format!("Subject: {saved}\r\n"), tail),
    )
    .unwrap();
    fs::write(
        root.join("quoted.eml"),
        eml("", &format!("{saved}\r\n{tail}")),
    )
    .unwrap();
    fs::write(
        root.join("forward.eml"),
        format!(
            "From: Hall\r\nMIME-Version: 1.0\r\nContent-Type: message/rfc822\r\n\r\n{}",
            eml(&format!("Subject: {saved}\r\n"), tail)
        ),
    )
    .unwrap();
    fs::write(root.join("plain.txt"), saved).unwrap();
    home.ok(&["index", name(&root), name(&index)]);
    let pinned = SearchIndex::open(&index).unwrap();
    let prop = |file: &str, requested| {
        let q = ReadRequest::new(None, Name::Text(file.into()));
        if requested {
            read_for_display(&pinned, &q, None)
        } else {
            jsr_api::read(&pinned, &q)
        }
        .unwrap()
        .saved_mail_subject
    };
    assert_eq!(prop("actual.eml", true), Some(Value(saved.into())));
    assert_eq!(prop("quoted.eml", true), Some(Unavailable));
    assert_eq!(prop("forward.eml", true), Some(Unavailable));
    assert_eq!(prop("plain.txt", true), None);
    assert_eq!(prop("actual.eml", false), None);
}
