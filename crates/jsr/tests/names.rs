#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, lines, name};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::Stdio,
};

#[test]
fn names_find_unread_places_and_path_clues_on_one_snapshot() {
    let home = Home::new();
    let root = home.folder("Harbour");
    let nested = home.folder("Harbour/Cliffside");
    for ext in ["txt", "md", "psd", "bin", "xyz", "mp4"] {
        fs::write(root.join(format!("Daffodil.{ext}")), "contentonly").unwrap();
    }
    let file = "ProjectFalcon_Q4Invoice_874239.TXT";
    fs::write(nested.join(file), "delivery").unwrap();
    fs::write(nested.join("Falcon.txt.bak"), []).unwrap();
    fs::write(nested.join("Été.tar.gz"), []).unwrap();
    fs::write(root.join("Falcon.xyz"), []).unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let query = |q| home.json(&["names", "mine", q, "--json"]);
    let found = query("daffodil");
    assert_eq!(found["total"], 6);
    let list = lines(&home.ok(&["list", "mine"]));
    for hit in found["hits"].as_array().unwrap() {
        let row = list.iter().find(|row| row["path"] == hit["path"]).unwrap();
        for field in ["folder", "kind", "outcome", "seen"] {
            assert_eq!(hit[field], row[field]);
        }
        assert!(hit.get("version").is_none());
    }
    assert_eq!(query("contentonly")["total"], 0);
    assert_eq!(query("falcon")["hits"][0]["path"], "Falcon.xyz");
    assert_eq!(query("harbour/cliffside/proJ 8742 nVoice .txt")["total"], 1);
    assert_eq!(query("falcon .txt")["total"], 1);
    assert_eq!(query("e\u{301}té .tar.gz")["total"], 1);
    let mut child = home
        .command(&["names", "mine", "-", "-n", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    for (q, count) in [
        ("falcon", 3),
        ("falcon_q4", 1),
        ("fal", 3),
        ("", 0),
        (".xyz", 2),
    ] {
        writeln!(input, "{q}").unwrap();
        let page: serde_json::Value =
            serde_json::from_str(&output.next().unwrap().unwrap()).unwrap();
        assert_eq!(page["total"], count);
        assert_eq!(page["hits"].as_array().unwrap().len(), count.min(1));
        assert_eq!(page["at"], found["at"]);
        if q == "falcon" {
            fs::remove_file(nested.join(file)).unwrap();
            home.ok(&["run", "--light"]);
        }
    }
    drop(input);
    assert!(child.wait().unwrap().success());
    assert_eq!(query("falcon_q4")["total"], 0);
    let stale = home.jsr(&[
        "names",
        "mine",
        "falcon",
        "--from",
        "1",
        "--at",
        found["at"].as_str().unwrap(),
    ]);
    assert_eq!(stale.status.code(), Some(6));
}

#[test]
fn names_match_case_variants_without_changing_original_paths() {
    let home = Home::new();
    let root = home.folder("Clues");
    for file in [
        "Straße.xyz",
        "ΟΔΟΣ.xyz",
        "Δρόμος.bin",
        "Schloßablage_553.bin",
    ] {
        fs::write(root.join(file), []).unwrap();
    }
    home.ok(&["index", name(&root), "ix"]);
    for (q, file) in [
        ("STRASSE", "Straße.xyz"),
        ("STRAẞE", "Straße.xyz"),
        ("οδος", "ΟΔΟΣ.xyz"),
        ("Οδοσ", "ΟΔΟΣ.xyz"),
        ("ΔΡΌΜΟΣ", "Δρόμος.bin"),
        ("schloss", "Schloßablage_553.bin"),
    ] {
        let page = home.json(&["names", "ix", q, "--json"]);
        assert_eq!(page["hits"][0]["path"], file, "{q}");
    }
    assert!(home.ok(&["--help"]).contains("jsr names"));
}
