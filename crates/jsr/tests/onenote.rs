//! A OneNote section is read as a file of its own: its paragraphs are found and read; one
//! kept in an archive stays found by name, so no archive is read again for it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;
use std::io::Write;

/// A section as OneNote stores it, reduced to what its text needs: the file type GUID, then
/// property sets each holding a number and a paragraph's text (UTF-16 or code page 1252).
fn section(paragraphs: &[&str], ascii: &str) -> Vec<u8> {
    let mut b = vec![
        0xE4, 0x52, 0x5C, 0x7B, 0x8C, 0xD8, 0xA7, 0x4D, 0xAE, 0xB1, 0x53, 0x78, 0xD0, 0x29, 0x96,
        0xD3,
    ];
    b.extend("Calibri Light".encode_utf16().flat_map(u16::to_le_bytes));
    let mut set = |id: u32, text: Vec<u8>| {
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&0x1400_1C01u32.to_le_bytes());
        b.extend_from_slice(&id.to_le_bytes());
        b.extend_from_slice(&9u32.to_le_bytes());
        b.extend_from_slice(&(text.len() as u32).to_le_bytes());
        b.extend(text);
    };
    for p in paragraphs {
        set(
            0x1C00_1C22,
            p.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        );
    }
    set(0x1C00_3498, ascii.chars().map(|c| c as u8).collect());
    b
}

#[test]
fn a_onenote_section_is_read_and_one_in_an_archive_stays_found_by_name() {
    let home = Home::new();
    let root = home.folder("Notizen");
    let haus = section(
        &["Haus", "Wartung der Heizung im Oktober bestellen"],
        "Schl\u{fc}ssel liegt beim Nachbarn",
    );
    fs::write(root.join("Haus.one"), &haus).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(root.join("Sicherung.zip")).unwrap());
    zip.start_file(
        "Sicherung/Garten.one",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(&section(&["Rasen vertikutieren im April"], ""))
        .unwrap();
    zip.finish().unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let found = home.json(&["search", ix, "heizung oktober", "--json", "--locations"]);
    let hit = &found["hits"][0];
    assert_eq!(hit["path"], "Haus.one", "{found}");
    assert_eq!(hit["kind"], "onenote", "{hit}");
    let text = home.ok(&["text", ix, "Haus.one"]);
    assert!(
        text.contains("Wartung der Heizung im Oktober bestellen\nSchlüssel liegt beim Nachbarn"),
        "{text}"
    );
    assert!(!text.contains("Calibri"), "{text}");
    // Inside an archive a section is not read: the archive keeps its reading.
    let found = home.json(&["search", ix, "vertikutieren", "--json", "--locations"]);
    assert_eq!(found["hits"], serde_json::json!([]), "{found}");
}
