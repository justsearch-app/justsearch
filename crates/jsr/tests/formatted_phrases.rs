#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

#[test]
fn separate_complete_formatted_fragments_have_the_original_straight_quote_hits_and_jumps() {
    let h = Home::new();
    let root = h.folder("Market readings");
    for (p, t) in [
        (
            "Shipment.txt",
            "A jade brush is ready. Dim cellar. Blue thread was wrapped yesterday.",
        ),
        (
            "Second.txt",
            "Blue thread arrived this morning. The jade\nbrush has dry bristles.",
        ),
        (
            "Wrong brush.txt",
            "Blue thread. Jade beads, a spare old brush.",
        ),
        (
            "Wrong thread.txt",
            "Jade brush. Blue silk and a red thread.",
        ),
        (
            "Nearby.txt",
            "Jade stone with a brush. Blue ink, gold thread.",
        ),
    ] {
        fs::write(root.join(p), t).unwrap();
    }
    h.ok(&["folders", "add", name(&root)]);
    h.ok(&["run", "--light"]);
    for mode in ["--words", "--all"] {
        let query =
            |text| h.json(&["search", "mine", text, mode, "--locations", "--json"])["hits"].clone();
        let correct = query("\"jade brush\" \"blue thread\"");
        assert_eq!(correct.as_array().unwrap().len(), 2);
        for styled in [
            "“jade brush” “blue thread”",
            "„jade brush“ „blue thread“",
            "«jade brush»\t«blue thread»",
        ] {
            assert_eq!(query(styled), correct, "{mode}: {styled}");
        }
        let loose = query("jade brush blue thread");
        assert!(loose.as_array().unwrap().len() > 2);
        for ambiguous in [
            "“jade brush”“blue thread”",
            "“jade brush” or “blue thread”",
            "“jade brush” „blue thread“",
        ] {
            assert_ne!(
                query(ambiguous),
                correct,
                "not a sequence of same-style isolated phrase groups: {ambiguous}"
            );
        }
    }
}
