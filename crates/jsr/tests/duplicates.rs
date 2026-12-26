#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

#[test]
fn copies_share_a_result_but_keep_their_own_locations() {
    let h = Home::new();
    let root = h.folder("Docs");
    for i in 0..12 {
        let copy = h.folder(&format!("Docs/Backup-{i:02}"));
        fs::write(copy.join("Letter.txt"), "renewal renewal renewal").unwrap();
    }
    fs::write(
        root.join("Final.txt"),
        "renewal confirmed through May at the amended rate of 47 dollars",
    )
    .unwrap();
    h.ok(&["folders", "add", name(&root)]);
    h.ok(&["run", "--light"]);
    let plain = h.ok(&["search", "mine", "renewal", "-n", "2"]);
    assert!(plain.contains("Final.txt"), "{plain}");
    assert!(plain.contains("--locations") && plain.contains("12 locations"));
    let page = h.json(&["search", "mine", "renewal", "--all", "--json", "-n", "1"]);
    assert_eq!(page["total"], 2);
    assert_eq!(page["locations"], 13);
    assert_eq!(page["more"], true);
    let first = &page["hits"][0];
    assert_eq!(first["copies"].as_array().unwrap().len(), 11);
    assert!(first["copies"][0]["version"].is_string());
    let next = h.json(&[
        "search",
        "mine",
        "renewal",
        "--all",
        "--json",
        "--words",
        "--at",
        page["at"].as_str().unwrap(),
        "--from",
        "1",
    ]);
    assert_eq!(next["hits"][0]["path"], "Final.txt");
    let picked = h.json(&["search", "mine", "Backup-07 renewal", "--all", "--json"]);
    assert_eq!(picked["hits"][0]["path"], "Backup-07/Letter.txt");
    assert!(
        picked["hits"][0]["lines"][0]["text"]
            .as_str()
            .unwrap()
            .contains("renewal")
    );
    let flat = h.json(&[
        "search",
        "mine",
        "renewal",
        "--locations",
        "--json",
        "-n",
        "20",
    ]);
    assert_eq!(flat["hits"].as_array().unwrap().len(), 13);
    let scoped = h.json(&[
        "search",
        "mine",
        "renewal",
        "--all",
        "--json",
        "--in",
        name(&root.join("Backup-04")),
    ]);
    assert_eq!(scoped["locations"], 1);
    assert_eq!(scoped["hits"][0]["path"], "Backup-04/Letter.txt");
}

#[test]
fn a_shared_template_leaves_room_for_different_evidence() {
    let h = Home::new();
    let root = h.folder("Forms");
    for i in 0..16 {
        fs::write(root.join(format!("Receipt-{i}.txt")),format!("orchards orchards monthly reconciliation for the county council. The office will send a separate receipt for each completed request. Payment total {i} dollars.")).unwrap();
    }
    fs::write(root.join("Report.txt"),"orchards now have double the flowering trees observed during last year's northern valley survey. A new farm was also included in the sampling area.").unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "orchards", "--all", "--json", "-n", "20"]);
    assert_eq!(page["total"], 17);
    assert_eq!(page["hits"][1]["path"], "Report.txt");
    assert_eq!(page["hits"][2]["similar_to"], 1);
    assert_eq!(
        page["hits"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h["similar_to"] == 1)
            .count(),
        15
    );
    let amount = h.json(&["search", "ix", "orchards 13", "--all", "--json"]);
    assert_eq!(amount["hits"][0]["path"], "Receipt-13.txt");
    let quote = h.json(&["search", "ix", "\"total 13 dollars\"", "--all", "--json"]);
    assert_eq!(quote["hits"][0]["path"], "Receipt-13.txt");
    assert_eq!(quote["total"], 1);
}

#[test]
fn copies_cannot_fill_the_old_candidate_limit() {
    let h = Home::new();
    let root = h.folder("Docs");
    for i in 0..1001 {
        fs::write(root.join(format!("copy-{i:04}.txt")), "festival festival").unwrap();
    }
    fs::write(root.join("signed874239.txt"), "a signed festival permit").unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "festival", "--all", "--json", "-n", "2"]);
    assert_eq!(page["hits"][1]["path"], "signed874239.txt");
    assert_eq!(page["locations"], 1002);
    assert_eq!(page["hits"][0]["copies"].as_array().unwrap().len(), 1000);
}

#[cfg(all(feature = "planted", target_os = "linux", target_arch = "x86_64"))]
#[test]
fn the_meaning_pool_can_surface_another_document_after_a_hundred_copies() {
    let h = Home::new();
    let root = h.folder("Docs");
    for i in 0..110 {
        fs::write(root.join(format!("copy-{i:04}.txt")), "festival festival").unwrap();
    }
    fs::write(root.join("signed.txt"), "a signed festival permit").unwrap();
    let model = h.fixture_model();
    let runner = model.join("jsr-embed");
    fs::write(&runner, include_str!("data/mcp_model.py")).unwrap();
    personal_support::runnable::make_runnable(&runner, 0o700);
    h.ok(&["folders", "add", name(&root)]);
    let execute = |args: &[&str]| {
        let output = h
            .model_command(&model, args)
            .env("ORT_DISABLE_TELEMETRY", "1")
            .output()
            .unwrap();
        personal_support::success(output, args)
    };
    execute(&["run"]);
    let json = execute(&["search", "mine", "celebration", "--all", "--json"]);
    let page: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(page["content"]["mode"], "meaning");
    assert_eq!(page["hits"][1]["path"], "signed.txt");
    assert_eq!(page["meaning_eligible"], 111);
    assert_eq!(page["limited"], true);
}

#[test]
fn copied_passages_do_not_hide_an_independent_report() {
    let h = Home::new();
    let root = h.folder("Notes");
    let words = |prefix: &str, count: usize| {
        (0..count)
            .map(|i| format!("{prefix}w{i}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    for i in 0..100 {
        let start = words(&format!("n{i}"), 24);
        let end = words(&format!("b{i}"), 24);
        fs::write(root.join(format!("copy-{i:03}.txt")),format!("lemonade lemonade {start} Please bring your booking reference and a printed copy of the receipt before the office opens on Monday morning. {end}")).unwrap();
    }
    fs::write(
        root.join("Z-Report.txt"),
        format!("lemonade {}", words("part", 95)),
    )
    .unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "lemonade", "--all", "--json"]);
    assert_eq!(page["hits"][1]["path"], "Z-Report.txt");
    assert_eq!(page["total"], 101);
    let unique = h.json(&["search", "ix", "n79w11 lemonade", "--all", "--json"]);
    assert_eq!(unique["hits"][0]["path"], "copy-079.txt");
}

#[test]
fn a_folder_clue_selects_the_requested_revision_across_groups() {
    let h = Home::new();
    let root = h.folder("Documents");
    let exports = h.folder("Exports");
    let current = h.folder("Documents/A-Current");
    let archive = h.folder("Documents/Z-Archive");
    let backup = h.folder("Documents/Backup");
    let text = "The orchard board meets every Friday morning to discuss the annual harvest.";
    for folder in [&current, &backup] {
        fs::write(
            folder.join("Decision.txt"),
            format!("orchard {text} Approved."),
        )
        .unwrap();
    }
    fs::write(
        archive.join("Decision.txt"),
        format!("{text} Not approved."),
    )
    .unwrap();
    fs::write(
        exports.join("Decision.txt"),
        format!("{text} Approved in May."),
    )
    .unwrap();
    h.ok(&["index", name(&root), name(&exports), "ix"]);
    for q in [
        "Z-Archive orchard",
        "orchard archive",
        "archive orchard .txt",
    ] {
        let page = h.json(&["search", "ix", q, "--all", "--json"]);
        assert_eq!(page["hits"][0]["path"], "Z-Archive/Decision.txt", "{q}");
        assert_eq!(page["total"], 3);
    }
    let page = h.json(&["search", "ix", "exports orchard", "--all", "--json"]);
    assert_eq!(page["hits"][0]["folder"], name(&exports));
}

#[test]
fn the_subject_in_a_folder_does_not_outweigh_an_amount_or_filename() {
    let h = Home::new();
    let docs = h.folder("Docs");
    let committee = h.folder("Docs/Orchard Committee");
    for i in 50..64 {
        fs::write(
            committee.join(format!("Note-{i}.txt")),
            format!("orchard orchard item {i}a"),
        )
        .unwrap();
    }
    fs::write(docs.join("Decision.txt"), "The orchard fee is 13 dollars.").unwrap();
    fs::write(
        docs.join("Pump Retrofit.txt"),
        "The orchard pump retrofit was approved.",
    )
    .unwrap();
    h.ok(&["index", name(&docs), "ix"]);
    for (q, target) in [
        ("orchard 13 dollars", "Decision.txt"),
        ("13 orchard", "Decision.txt"),
        ("orchard retrofit", "Pump Retrofit.txt"),
        ("orchard Pump Retrofit.txt", "Pump Retrofit.txt"),
    ] {
        let page = h.json(&["search", "ix", q, "--all", "--json"]);
        assert_eq!(page["hits"][0]["path"], target, "{q}");
    }
}

#[test]
fn a_sum_and_its_currency_find_the_receipt_however_either_is_written() {
    let h = Home::new();
    let docs = h.folder("Docs");
    for (name, text) in [
        (
            "Shelf 47 loan.txt",
            "Library loan, shelf 47, return by Friday.",
        ),
        (
            "Cycles.txt",
            "Rear wheel repair\nTotal 47.00 EUR paid by card",
        ),
        ("Rent.txt", "The rent rises to 847 euros from April."),
        ("Taxi.txt", "Fare $47.00 including tip"),
        ("Cake.txt", "Birthday cake, total 47.50 EUR"),
        ("Part 47-B12.txt", "Spare part 47-B12, 9.80 EUR"),
        (
            "Roof.txt",
            "Roof repair after the storm\nAmount due: €2,400.00",
        ),
        (
            "Field.txt",
            "Survey of 2400 square metres, about 400 euro an hour",
        ),
    ] {
        fs::write(docs.join(name), text).unwrap();
    }
    h.ok(&["index", name(&docs), "ix"]);
    for (q, target) in [
        ("47 euro", "Cycles.txt"),
        ("€47", "Cycles.txt"),
        ("EUR 47", "Cycles.txt"),
        ("47,00 €", "Cycles.txt"),
        ("$47", "Taxi.txt"),
        ("2400 euro", "Roof.txt"),
        ("shelf 47", "Shelf 47 loan.txt"),
    ] {
        for view in [
            &["--all", "--json"][..],
            &["--all", "--locations", "--json"],
        ] {
            let page = h.json(&[&["search", "ix", q][..], view].concat());
            assert_eq!(page["hits"][0]["path"], target, "{q} {view:?}");
        }
    }
    // A sum no file holds brings no file that only shares one of its numbers.
    let none = h.json(&["search", "ix", "€47.13", "--all", "--json"]);
    let before = h.json(&["search", "ix", "47 13", "--all", "--json"]);
    assert_eq!(none["hits"], before["hits"]);
}

#[test]
fn a_word_inside_another_word_does_not_explain_a_folder_clue() {
    let h = Home::new();
    let docs = h.folder("Archive Cabinet");
    let archive = h.folder("Archive Cabinet/Z-Archive");
    fs::write(
        archive.join("Decision.txt"),
        "The orchard fee was approved in May.",
    )
    .unwrap();
    for i in 0..16 {
        fs::write(
            docs.join(format!("Memo-{i}.txt")),
            format!("orchard orchard March research from architect {i}"),
        )
        .unwrap();
    }
    h.ok(&["index", name(&docs), "ix"]);
    for q in ["arch orchard", "orchard arch", "ARCH orchard .txt"] {
        let page = h.json(&["search", "ix", q, "--all", "--json"]);
        assert_eq!(page["hits"][0]["path"], "Z-Archive/Decision.txt", "{q}");
    }
    let march = h.json(&["search", "ix", "march orchard", "--all", "--json"]);
    assert!(
        march["hits"][0]["path"]
            .as_str()
            .unwrap()
            .starts_with("Memo-")
    );
}
