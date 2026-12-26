#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

/// `jsr search --all` searches a word no file holds as its one clear
/// correction, and other spellings of typed words, like the window. It says
/// so: one plain line for a person, a field for a program. Plain search stays literal.
#[test]
fn search_all_says_which_word_it_searched_instead_and_plain_search_stays_literal() {
    let h = Home::new();
    let root = h.folder("Papers");
    fs::write(
        root.join("Insurance.txt"),
        "Car insurance policy for the Honda",
    )
    .unwrap();
    fs::write(root.join("Contrato.txt"), "Contrato en Málaga").unwrap();
    h.ok(&["folders", "add", name(&root)]);
    h.ok(&["run", "--light"]);

    let all = h.jsr(&["search", "mine", "insurace", "--all"]);
    assert!(all.status.success());
    assert!(String::from_utf8_lossy(&all.stdout).contains("Insurance.txt"));
    let said = String::from_utf8_lossy(&all.stderr);
    assert!(
        said.contains("no file holds \"insurace\"; searched \"insurance\" instead"),
        "{said}"
    );
    let json = h.json(&["search", "mine", "insurace", "--all", "--json"]);
    assert_eq!(json["searched_instead"][0]["typed"], "insurace");
    assert_eq!(json["searched_instead"][0]["searched"], "insurance");
    assert_eq!(json["hits"][0]["path"], "Insurance.txt");

    let json = h.json(&["search", "mine", "malaga", "--all", "--json"]);
    assert_eq!(json["other_spellings"], serde_json::json!(["málaga"]));
    assert_eq!(json["hits"][0]["path"], "Contrato.txt");
    assert!(json.get("searched_instead").is_none());
    let said = h.jsr(&["search", "mine", "malaga", "--all"]).stderr;
    assert!(String::from_utf8_lossy(&said).contains("also searched as \"málaga\""));

    // Without --all every word is searched as typed, and nothing is said.
    let plain = h.jsr(&["search", "mine", "insurace"]);
    assert!(!String::from_utf8_lossy(&plain.stdout).contains("Insurance.txt"));
    assert!(!String::from_utf8_lossy(&plain.stderr).contains("instead"));
    let json = h.jsr(&["search", "mine", "insurace", "--json"]);
    assert!(!String::from_utf8_lossy(&json.stdout).contains("searched_instead"));
    assert!(!String::from_utf8_lossy(&json.stdout).contains("Insurance.txt"));
}
