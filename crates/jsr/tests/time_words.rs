#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn mail(from: &str, date: &str, body: &str) -> String {
    format!(
        "From: {from}\r\nTo: desk@example.invalid\r\nSubject: Quote\r\nDate: {date}\r\n\
         Content-Type: text/plain; charset=UTF-8\r\n\r\n{body}\r\n"
    )
}

/// Days from 1970-01-01 to a civil date (proleptic Gregorian).
fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// 15 June of `year`, noon UTC.
fn june(year: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs((days(year, 6, 15) * 86_400 + 12 * 3600) as u64)
}

fn changed(path: &Path, at: SystemTime) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

/// "Last year" in a question puts a mail written last year before files
/// holding as many of the other words, by the mail's own date: an old mail
/// copied last year is not lifted, a file holding more words keeps its place.
#[test]
fn a_time_in_words_lifts_mails_by_their_own_date() {
    let today = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        / 86_400;
    let this = (1970..).find(|&y| days(y + 1, 1, 1) > today).unwrap();
    let last = this - 1;
    let h = Home::new();
    let root = h.folder("Papers");
    let file = |path: &str, content: &str| {
        fs::write(root.join(path), content).unwrap();
        root.join(path)
    };
    let written = file(
        "Written.eml",
        &mail(
            "Rowan Hale <rowan@example.invalid>",
            &format!("15 Jun {last} 10:00:00 +0000"),
            "The quote for the boiler.",
        ),
    );
    changed(&written, june(last - 3));
    let copied = file(
        "Copied.eml",
        &mail(
            "Rowan Hale <rowan@example.invalid>",
            &format!("15 Jun {} 10:00:00 +0000", last - 3),
            "The quote for the boiler.",
        ),
    );
    changed(&copied, june(last));
    let notes = file("Notes.txt", "Rowan said last year the boiler is fine.");
    changed(&notes, june(last - 3));
    h.ok(&["folders", "add", name(&root)]);
    h.ok(&["run", "--light"]);
    let paths = |q: &str| {
        let json = h.json(&["search", "mine", q, "--all", "--json"]);
        json["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| hit["path"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let found = paths("mail from rowan last year");
    assert_eq!(found[0], "Written.eml", "{found:?}");
    let at = |name: &str| found.iter().position(|p| p == name).unwrap();
    assert!(at("Notes.txt") < at("Copied.eml"), "{found:?}");
    // A file holding more of the other words keeps its place.
    let found = paths("rowan fine last year");
    assert_eq!(found[0], "Notes.txt", "{found:?}");
}
