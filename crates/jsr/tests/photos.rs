//! Photos are found by where and when their camera says they were taken.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
mod photo_support;
use personal_support::{Home, name};
use photo_support::jpeg;
use std::fs;

const LISBON: (f64, f64) = (38.7119, -9.1303);
const HANOVER: (f64, f64) = (52.3667, 9.7110);
const GARDA: (f64, f64) = (45.7640, 10.8090);

struct Shelf(Home);

impl Shelf {
    fn new() -> Self {
        let h = Home::new();
        let root = h.folder("Stuff");
        for (path, taken, position) in [
            ("DCIM/IMG_0001.jpg", "2023:10:14 12:33:05", Some(LISBON)),
            ("DCIM/IMG_0002.jpg", "2023:10:15 09:00:00", Some(LISBON)),
            ("DCIM/IMG_0003.jpg", "2022:07:03 18:00:00", Some(GARDA)),
            ("DCIM/IMG_0004.jpg", "2024:06:02 10:00:00", Some(HANOVER)),
            ("DCIM/IMG_0005.jpg", "2024:06:03 10:00:00", None),
        ] {
            fs::create_dir_all(root.join("DCIM")).unwrap();
            fs::write(root.join(path), jpeg(Some(taken), position)).unwrap();
        }
        fs::write(root.join("DCIM/IMG_0006.jpg"), jpeg(None, None)).unwrap();
        for (path, text) in [
            (
                "Hotel.txt",
                "Booking for the hotel in Lissabon, October 2023.",
            ),
            ("Rechnung.txt", "Rechnung der Stadtwerke Hannover."),
            ("Fotos.txt", "Liste der Fotos von allen."),
        ] {
            fs::write(root.join(path), text).unwrap();
        }
        h.ok(&["folders", "add", name(&root)]);
        h.ok(&["run", "--light"]);
        Self(h)
    }

    fn hits(&self, q: &str) -> Vec<serde_json::Value> {
        self.0
            .json(&["search", "mine", q, "--all", "--json", "-n", "40"])["hits"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn found(&self, q: &str) -> Vec<String> {
        self.hits(q)
            .iter()
            .map(|hit| {
                let path = hit["path"].as_str().unwrap();
                path.trim_start_matches("DCIM/IMG_000").to_owned()
            })
            .collect()
    }
}

#[test]
fn photos_answer_by_place_and_season_newest_first() {
    let shelf = Shelf::new();
    let found = shelf.found("fotos lissabon");
    assert_eq!(found[..2], ["2.jpg", "1.jpg"], "{found:?}");
    let first = &shelf.hits("fotos lissabon")[0];
    assert_eq!(first["taken"], "2023-10-15");
    assert_eq!(first["near"], "Lisbon, Portugal");
    // A paper holding the word and the photos both answer the place alone.
    let found = shelf.found("lissabon");
    assert_eq!(found.len(), 3, "{found:?}");
    for (question, first) in [
        ("bilder vom gardasee", "3.jpg"),
        ("Sommer 2022", "3.jpg"),
        ("hannover fotos 2024", "4.jpg"),
        ("portugal urlaub", "2.jpg"),
        ("fotos vom 14.10.2023", "1.jpg"),
    ] {
        let found = shelf.found(question);
        assert_eq!(
            found.first().map(String::as_str),
            Some(first),
            "{question}: {found:?}"
        );
    }
}

#[test]
fn a_word_no_photo_holds_keeps_photos_out() {
    let shelf = Shelf::new();
    for question in ["rechnung hannover", "hotel lissabon", "\"lissabon\""] {
        let found = shelf.found(question);
        assert!(
            !found.is_empty() && !found.iter().any(|path| path.ends_with(".jpg")),
            "{question}: {found:?}"
        );
    }
}

/// "hannover" alone: the papers a page shows first, then a few photos together.
#[test]
fn photos_nobody_asked_for_follow_the_first_papers() {
    let shelf = Shelf::new();
    for n in 0..12 {
        let path = shelf.0.folder("Stuff").join(format!("Brief {n}.txt"));
        fs::write(path, format!("Brief {n} aus Hannover.")).unwrap();
    }
    for n in 0..4 {
        let path = shelf.0.folder("Stuff").join(format!("DCIM/IMG_001{n}.jpg"));
        let taken = format!("2024:07:0{} 10:00:00", n + 1);
        fs::write(path, jpeg(Some(&taken), Some(HANOVER))).unwrap();
    }
    shelf.0.ok(&["run", "--light"]);
    let found = shelf.found("hannover");
    let papers = found.iter().take_while(|path| path.ends_with(".txt"));
    assert_eq!(papers.count(), 9, "{found:?}");
    let photos = [
        "DCIM/IMG_0013.jpg",
        "DCIM/IMG_0012.jpg",
        "DCIM/IMG_0011.jpg",
    ];
    assert_eq!(found[9..12], photos, "{found:?}");
    assert_eq!(found.len(), 18, "{found:?}");
    assert_eq!(shelf.found("fotos hannover")[..3], photos);
}

/// "easter" is in no paper, but forms of it are: the photos' notes hold it.
#[test]
fn photos_of_a_feast_come_before_papers_of_a_like_word() {
    let shelf = Shelf::new();
    let root = shelf.0.folder("Stuff");
    fs::write(
        root.join("DCIM/IMG_0007.jpg"),
        jpeg(Some("2023:04:09 11:00:00"), None),
    )
    .unwrap();
    for n in 0..3 {
        fs::write(root.join(format!("Route {n}.txt")), "The eastern road.").unwrap();
    }
    shelf.0.ok(&["run", "--light"]);
    let found = shelf.found("photos easter");
    assert_eq!(found[0], "7.jpg", "{found:?}");
    assert!(found.len() > 1, "a like word is still found: {found:?}");
}

#[test]
fn a_mere_year_finds_its_photos_only_where_no_file_holds_it() {
    let shelf = Shelf::new();
    assert_eq!(shelf.found("2022"), ["3.jpg"]);
    assert_eq!(shelf.found("2023"), ["Hotel.txt"]);
}

#[test]
fn a_month_or_a_day_finds_its_photos_behind_the_papers_that_name_it() {
    let shelf = Shelf::new();
    assert_eq!(shelf.found("juni 2024"), ["5.jpg", "4.jpg"]);
    assert_eq!(shelf.found("03.07.2022"), ["3.jpg"]);
    let october = shelf.found("october 2023");
    assert_eq!(october, ["Hotel.txt", "2.jpg", "1.jpg"]);
    // Another word must be held as ever.
    assert!(shelf.found("quittung juni 2024").is_empty());
}

/// Papers that name the month are lifted one and all, but not before its photos.
#[test]
fn photos_of_a_month_follow_the_first_papers_that_name_it() {
    let shelf = Shelf::new();
    for n in 0..30 {
        let path = shelf.0.folder("Stuff").join(format!("Brief {n}.txt"));
        fs::write(path, format!("Brief {n} vom 12. Juni 2024.")).unwrap();
    }
    shelf.0.ok(&["run", "--light"]);
    let found = shelf.found("juni 2024");
    assert_eq!(found.len(), 32, "{found:?}");
    assert_eq!(found[9..11], ["5.jpg", "4.jpg"], "{found:?}");
}

#[test]
fn a_photo_is_dated_by_its_camera_before_its_file() {
    let shelf = Shelf::new();
    // Every file was written today; only the picture without a day is of today.
    assert_eq!(shelf.found("fotos von heute"), ["6.jpg"]);
    let found = shelf.found("fotos juni 2024");
    assert_eq!(found[..2], ["5.jpg", "4.jpg"], "{found:?}");
    assert!(!found.contains(&"6.jpg".to_owned()), "{found:?}");
}

#[test]
fn the_saved_index_names_no_position() {
    let shelf = Shelf::new();
    let mut kept = Vec::new();
    for file in fs::read_dir(shelf.0.index()).unwrap() {
        kept.extend(fs::read(file.unwrap().path()).unwrap_or_default());
    }
    let holds = |part: &str| {
        kept.windows(part.len())
            .any(|bytes| bytes == part.as_bytes())
    };
    assert!(holds("near "), "the town is kept");
    for part in ["52.36", "9.71", "38.71", "523667", "387119", "91303"] {
        assert!(!holds(part), "{part}");
    }
}
