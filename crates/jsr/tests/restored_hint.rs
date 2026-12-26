#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each integration-test binary uses only its own subset of these shared fixtures.
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::{
    fs,
    path::Path,
    thread::sleep,
    time::{Duration, UNIX_EPOCH},
};

fn note(path: &Path, word: &str) {
    fs::write(path, word).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(123_456))
        .unwrap();
}
#[test]
fn a_restored_original_updates_without_a_full_shelf_reread() {
    let home = Home::new();
    let books = home.folder("books");
    // Make the normal oldest-first turn fall on a different file.
    for i in 0..12 {
        note(&books.join(format!("book-{i}.txt")), "unchanged");
    }
    let file = books.join("zz-letter.txt");
    note(&file, "black");
    home.ok(&["folders", "add", name(&books)]);
    home.report(&["--light"]);
    assert_eq!(home.ok(&["text", "mine", "zz-letter.txt"]), "black");
    // The last hash is stored to milliseconds. Equal clocks are intentionally not hints.
    sleep(Duration::from_millis(25));
    note(&file, "green");
    let checked = home.report(&["--light"]);
    assert_eq!(home.ok(&["text", "mine", "zz-letter.txt"]), "green");
    assert_eq!(checked["readers_run"], 1);
    assert_eq!(checked["rechecked"], 2);
    let quiet = home.report(&["--light"]);
    assert_eq!(quiet["readers_run"], 0);
    assert_eq!(quiet["rechecked"], 1);
}
