//! HEIC photos (README, "iPhone photos"): a file of its own is a picture to recognize, one
//! inside an archive stays a name, and one cut short says so.
use jsr_extract::{Kind, Limits, extract_file};
use std::io::{Cursor, Seek, Write};

const PHOTO: &[u8] = include_bytes!("../../scans/src/photo-probe.heic");

fn read(bytes: &[u8], kind: Kind) -> Result<jsr_extract::Extracted, String> {
    let named = std::env::temp_dir().join(format!(
        "jsr-iphone-{}-{}-{}",
        std::process::id(),
        kind.name(),
        bytes.len()
    ));
    let mut file = std::fs::File::options()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&named)
        .map_err(|e| e.to_string())?;
    std::fs::remove_file(&named).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.rewind().map_err(|e| e.to_string())?;
    extract_file(file, kind, &Limits::default()).map_err(|e| e.reason)
}

#[test]
fn a_photo_of_its_own_is_one_page_to_recognize() -> Result<(), String> {
    let photo = read(PHOTO, Kind::Picture)?;
    assert!(photo.heif && photo.text.is_empty());
    assert_eq!(photo.outcome, "no-text");
    assert_eq!(photo.to_recognize, [1]);
    Ok(())
}

#[test]
fn a_photo_cut_short_says_so() -> Result<(), String> {
    let photo = read(&PHOTO[..PHOTO.len() - 40], Kind::Picture)?;
    assert_eq!(photo.outcome, "cut picture-incomplete");
    assert!(photo.warnings.iter().any(|w| w.contains("incomplete HEIC")));
    Ok(())
}

/// Container readings are unchanged, so no archive or mail is read again for this.
#[test]
fn a_photo_in_an_archive_stays_a_name() -> Result<(), Box<dyn std::error::Error>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("IMG_0412.HEIC", zip::write::SimpleFileOptions::default())?;
    zip.write_all(PHOTO)?;
    let archive = read(&zip.finish()?.into_inner(), Kind::Zip)?;
    assert!(!archive.heif && archive.to_recognize.is_empty());
    Ok(())
}
