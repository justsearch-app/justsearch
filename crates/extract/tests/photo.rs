//! A photo read on its own keeps its day and town; one inside another file does not.
#![allow(clippy::unwrap_used)]
#[path = "../../jsr/tests/photo_support/mod.rs"]
mod photo_support;
use jsr_extract::{Extracted, Kind, Limits, extract_stream};
use photo_support::jpeg;
use std::{
    io::{Cursor, Write},
    time::{Duration, Instant},
};

fn read(bytes: Vec<u8>, kind: Kind) -> Extracted {
    extract_stream(
        Cursor::new(bytes),
        kind,
        &Limits::default(),
        Instant::now() + Duration::from_secs(20),
    )
    .unwrap()
}

#[test]
fn a_photo_keeps_its_day_and_town_but_never_its_position() {
    let photo = read(
        jpeg(Some("2023:10:14 12:33:05"), Some((38.7119, -9.1303))),
        Kind::Picture,
    );
    let kept = photo.photo.unwrap();
    let (day, town) = kept.trim_end().split_once('\n').unwrap();
    assert_eq!(day, "taken 2023-10-14T12:33");
    let mut near = town.split(' ');
    assert_eq!(near.next(), Some("near"));
    assert!(near.next().unwrap().parse::<u32>().is_ok());
    assert!(near.next().unwrap().parse::<u32>().unwrap() < 5);
    assert_eq!(near.next(), None);
    assert_eq!(photo.outcome, "no-text");
    assert_eq!(read(jpeg(None, None), Kind::Picture).photo, None);
}

#[test]
fn a_photo_inside_another_file_adds_nothing_to_its_reading() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("a.jpg", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&jpeg(Some("2023:10:14 12:33:05"), Some((38.7, -9.1))))
        .unwrap();
    let held = read(zip.finish().unwrap().into_inner(), Kind::Zip);
    assert_eq!(held.photo, None);
    assert_eq!(Kind::Picture.embedded(), "picture 1");
}
