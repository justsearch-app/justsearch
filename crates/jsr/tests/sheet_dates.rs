//! A date a spreadsheet shows is found and read as that date.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

#[test]
fn a_date_cell_in_a_built_in_format_is_found_by_the_date_and_read_as_it() {
    let home = Home::new();
    let root = home.folder("Rates");
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../extract/tests/data");
    fs::copy(data.join("builtin-dates.xlsx"), root.join("Rates.xlsx")).unwrap();
    fs::copy(data.join("builtin-dates.xls"), root.join("Old rates.xls")).unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    for question in ["1. April 2018", "april 2018", "2018-04-01"] {
        let found = home.ok(&["search", ix, question, "--json"]);
        for file in ["Rates.xlsx", "Old rates.xls"] {
            assert!(
                found.contains(&format!("\"path\":\"{file}\"")),
                "{question}: {found}"
            );
        }
    }
    let found = home.ok(&["search", ix, "liable", "--json"]);
    assert!(
        found.contains("2018-04-01"),
        "the excerpt shows the date: {found}"
    );
    for file in ["Rates.xlsx", "Old rates.xls"] {
        let read = home.ok(&["text", ix, file]);
        assert!(
            read.contains("liable from\t2018-04-01\t43191\t2018-04-01 18:00\t09:00"),
            "{file}: {read}"
        );
    }
}
