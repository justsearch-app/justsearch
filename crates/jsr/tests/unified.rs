#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

#[test]
fn ordinary_search_finds_unread_names_and_promotes_mixed_clues() {
    let h = Home::new();
    let root = h.folder("Library");
    let inbox = h.folder("Library/Cliffside");
    fs::write(inbox.join("Falcon.psd"), []).unwrap();
    fs::write(inbox.join("Falcon.psd.bak"), []).unwrap();
    fs::write(
        inbox.join("ProjectInvoice_874239.txt"),
        "A quiet renewal letter",
    )
    .unwrap();
    fs::write(root.join("Falcon.txt"), "Falcon takes flight").unwrap();
    for i in 0..140 {
        fs::write(root.join(format!("body-{i}.txt")), "falcon renewal renewal").unwrap();
    }
    h.ok(&["folders", "add", name(&root)]);
    h.ok(&["run", "--light"]);
    let plain = h.ok(&["search", "mine", "Cliffside falc .psd"]);
    assert!(plain.contains("Falcon.psd"), "{plain}");
    assert!(!plain.contains(".bak"));
    let results = |q| h.json(&["search", "mine", q, "--all", "--json"]);
    let first = results("falcon");
    let hits = first["hits"].as_array().unwrap();
    assert!(hits[..2].iter().any(|a| a["path"] == "Cliffside/Falcon.psd"
        && a["found_by"] == "name"
        && a.get("version").is_none()));
    let both: Vec<_> = hits.iter().filter(|a| a["path"] == "Falcon.txt").collect();
    assert_eq!(both.len(), 1);
    assert!(both[0]["version"].is_string() && !both[0]["lines"].as_array().unwrap().is_empty());
    assert_eq!(
        results("8742 renewal")["hits"][0]["path"],
        "Cliffside/ProjectInvoice_874239.txt"
    );
    assert_eq!(results("flight")["hits"][0]["path"], "Falcon.txt");
    assert!(
        results("\"Falcon.psd\"")["hits"]
            .as_array()
            .unwrap()
            .iter()
            .all(|h| h["version"].is_string())
    );
    let scoped = h.json(&[
        "search",
        "mine",
        "falcon",
        "--all",
        "--json",
        "--in",
        name(&inbox),
        "--kind",
        "unread-kind",
    ]);
    assert_eq!(scoped["total"], 2);
    assert_eq!(scoped["hits"][0]["path"], "Cliffside/Falcon.psd");
}

#[test]
fn related_alone_says_how_many_files_were_left_out() {
    let h = Home::new();
    let root = h.folder("Letters");
    fs::write(root.join("roof.txt"), "the roof repair in June").unwrap();
    fs::write(root.join("bicycle.txt"), "bicycle repair in town").unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let all = h.json(&["search", "ix", "roof repair quote", "--all", "--json"]);
    assert!(all.get("left_out").is_none());
    // Nothing is read by meaning here, and words alone leave nothing out.
    let related = h.json(&["search", "ix", "roof repair quote", "--related", "--json"]);
    assert_eq!(related["left_out"], 0);
    assert_eq!(related["hits"], all["hits"]);
}

#[test]
fn narrowing_names_keeps_hidden_hits_and_suffix_edits() {
    let h = Home::new();
    let root = h.folder("List");
    for file in ["ample.t", "sample.txt", "lamp.bin", "lamp.xyz", "lamp.xy"] {
        fs::write(root.join(file), []).unwrap();
    }
    h.ok(&["index", name(&root), "ix"]);
    let ix = jsr_api::SearchIndex::open(&h.root.join("ix")).unwrap();
    let names = ix.names().unwrap();
    for (q, total, first) in [
        ("amp", 5, "ample.t"),
        ("ampl", 2, "ample.t"),
        ("ample.t", 2, "ample.t"),
        ("sample", 1, "sample.txt"),
        ("lamp .xy", 1, "lamp.xy"),
        ("lamp .xyz", 1, "lamp.xyz"),
        (".t", 1, "ample.t"),
        (".txt", 1, "sample.txt"),
        ("a", 5, "ample.t"),
    ] {
        let page = names.search(q, 0, 1).unwrap();
        assert_eq!(page.total, total, "{q}");
        assert_eq!(page.hits[0].path, first.as_bytes(), "{q}");
    }
}

#[test]
fn partial_number_beats_repeated_subject_in_other_filenames() {
    let h = Home::new();
    let root = h.folder("Letters");
    for i in 0..125 {
        fs::write(root.join(format!("Renewal-{i}.txt")), "renewal renewal").unwrap();
    }
    fs::write(root.join("Invoice874239.txt"), "a quiet renewal").unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "8742 renewal", "--all", "--json"]);
    assert_eq!(page["hits"][0]["path"], "Invoice874239.txt");

    // The reciprocal source has the subject in its name and the exact number in its
    // text. It is a real competing match, unlike the repeated one-clue renewals.
    let rival = "Renewal register.txt";
    fs::write(root.join(rival), "The clerk recorded reference 8742.").unwrap();
    h.ok(&["update", "ix"]);
    let page = h.json(&["search", "ix", "8742 renewal", "--all", "--json"]);
    let hits = page["hits"].as_array().unwrap();
    assert!(hits.iter().any(|hit| hit["path"] == rival));
    assert_eq!(hits[0]["path"], "Invoice874239.txt");
}

#[test]
fn shared_suffix_does_not_promote_an_incidental_parent() {
    let h = Home::new();
    let root = h.folder("Docs");
    let other = h.folder("Docs/TravelBudget");
    fs::write(other.join("old-notes.txt"), "unrelated").unwrap();
    fs::write(root.join("ExpenseForm.txt"), "TravelBudget TravelBudget").unwrap();
    h.ok(&["index", name(&root), "ix"]);
    for q in ["TravelBudget", "TravelBudget .txt"] {
        let page = h.json(&["search", "ix", q, "--all", "--json"]);
        assert_eq!(page["hits"][0]["path"], "ExpenseForm.txt", "{q}");
        assert_eq!(page["hits"][1]["path"], "TravelBudget/old-notes.txt");
    }
}

#[cfg(all(feature = "planted", target_os = "linux", target_arch = "x86_64"))]
#[test]
fn ready_meaning_keeps_later_word_hits_for_filename_clues() {
    let home = Home::new();
    let docs = home.folder("Letters");
    for i in 0..125 {
        fs::write(
            docs.join(format!("Letter-{i}.txt")),
            format!("renewal renewal subject {i}"),
        )
        .unwrap();
    }
    fs::write(docs.join("ZZInvoice874239.txt"), "a quiet renewal").unwrap();
    let model = home.fixture_model();
    let runner = model.join("jsr-embed");
    fs::write(&runner, include_str!("data/mcp_model.py")).unwrap();
    personal_support::runnable::make_runnable(&runner, 0o700);
    home.ok(&["folders", "add", name(&docs)]);
    let execute = |args: &[&str]| {
        let output = home
            .model_command(&model, args)
            .env("ORT_DISABLE_TELEMETRY", "1")
            .output()
            .unwrap();
        personal_support::success(output, args)
    };
    execute(&["run"]);
    let json = execute(&["search", "mine", "8742 renewal", "--all", "--json"]);
    let page: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(page["content"]["mode"], "both");
    assert_eq!(page["hits"][0]["path"], "ZZInvoice874239.txt");
    assert_eq!(page["word_matches"], 126);
    assert_eq!(page["meaning_eligible"], 126);
    assert_eq!(page["limited"], true);
    assert_eq!(page["total"], 126);
}

#[test]
fn an_explicit_cli_word_exclusion_keeps_other_locations_available() {
    let h = Home::new();
    let root = h.folder("Cabinet");
    let draft_folder = h.folder("Cabinet/Draft");
    for (path, body) in [
        (root.join("Draft slip.txt"), "A velvet spindle."),
        (root.join("Loose slip.txt"), "Velvet spindle draft."),
        (root.join("Drafting.txt"), "A velvet spindle for drafting."),
        (draft_folder.join("Kept.txt"), "A velvet spindle."),
    ] {
        fs::write(path, body).unwrap();
    }
    h.ok(&["folders", "add", name(&root)]);
    h.ok(&["run", "--light"]);
    let paths = |extra: &[&str]| {
        let mut args = vec![
            "search",
            "mine",
            "velvet spindle",
            "--words",
            "--locations",
            "--json",
        ];
        args.extend_from_slice(extra);
        let answer = h.json(&args);
        let mut paths: Vec<String> = answer["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| hit["path"].as_str().unwrap().to_string())
            .collect();
        paths.sort();
        paths
    };
    let ordinary = paths(&[]);
    assert_eq!(ordinary.len(), 4);
    assert_eq!(
        paths(&["--without-word", "DRAFT"]),
        ["Draft/Kept.txt", "Drafting.txt"]
    );
    assert_eq!(
        paths(&[]),
        ordinary,
        "the next search has no implicit exclusion"
    );
    assert!(
        !h.jsr(&["search", "mine", "velvet", "--without-word", "two words"])
            .status
            .success()
    );
    let repeated = h.jsr(&[
        "search",
        "mine",
        "velvet",
        "--without-word",
        "draft",
        "--without-word",
        "other",
    ]);
    assert!(!repeated.status.success());
    assert!(String::from_utf8_lossy(&repeated.stderr).contains("choose one --without-word"));
    assert!(h.ok(&["help", "search"]).contains("--without-word"));
}
