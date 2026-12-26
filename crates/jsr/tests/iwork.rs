//! Apple Pages and Numbers files (2013 and later) are read as files of their own: body text and
//! table cells are found and read; an iWork '09 file says why it is not read; one kept in an
//! archive stays found by name, so no archive is read again for it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;
use std::io::Write;

fn varint(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}
fn field(number: u64, value: &[u8]) -> Vec<u8> {
    let mut out = varint(number << 3 | 2);
    out.extend(varint(value.len() as u64));
    out.extend_from_slice(value);
    out
}
fn number(number: u64, value: u64) -> Vec<u8> {
    let mut out = varint(number << 3);
    out.extend(varint(value));
    out
}
/// One object of `kind` as an archive holds it: its info (identifier, type and size), then it.
fn object(kind: u64, body: &[u8]) -> Vec<u8> {
    let mut message = number(1, kind);
    message.extend(number(3, body.len() as u64));
    let mut info = number(1, 1);
    info.extend(field(2, &message));
    let mut out = varint(info.len() as u64);
    out.extend(info);
    out.extend_from_slice(body);
    out
}
/// An `.iwa` archive: one chunk, Snappy with the data as one literal.
fn archive(data: &[u8]) -> Vec<u8> {
    let mut s = varint(data.len() as u64);
    s.push(61 << 2);
    s.extend_from_slice(&((data.len() - 1) as u16).to_le_bytes());
    s.extend_from_slice(data);
    let mut out = vec![0];
    out.extend_from_slice(&(s.len() as u32).to_le_bytes()[..3]);
    out.extend(s);
    out
}
fn zipped(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn pages(text: &str) -> Vec<u8> {
    let doc = object(2001, &field(3, text.as_bytes()));
    zipped(&[("Index/Document.iwa", archive(&doc))])
}

#[test]
fn pages_and_numbers_files_are_read_and_an_older_one_says_why_not() {
    let home = Home::new();
    let root = home.folder("Apple");
    fs::write(
        root.join("Elternbrief.pages"),
        pages("Liebe Eltern,\u{2029}der Wandertag findet am Freitag statt.\u{fffc}"),
    )
    .unwrap();
    let mut list = number(1, 1);
    for (key, s) in [(1u64, "Wocheneinkauf Markthalle"), (2, "64,20")] {
        let mut entry = number(1, key);
        entry.extend(field(3, s.as_bytes()));
        list.extend(field(3, &entry));
    }
    fs::write(
        root.join("Haushaltsbuch.numbers"),
        zipped(&[("Index/Tables/DataList.iwa", archive(&object(6005, &list)))]),
    )
    .unwrap();
    fs::write(
        root.join("Protokoll 2010.pages"),
        zipped(&[("index.xml", b"<sl:document/>".to_vec())]),
    )
    .unwrap();
    fs::write(
        root.join("Sicherung.zip"),
        zipped(&[("Brief.pages", pages("Fahrradkeller im Mai aufraeumen"))]),
    )
    .unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);
    let first = |q: &str| {
        let found = home.json(&["search", ix, q, "--json", "--locations"]);
        found["hits"][0].clone()
    };
    let letter = first("wandertag freitag");
    assert_eq!(letter["path"], "Elternbrief.pages", "{letter}");
    assert_eq!(letter["kind"], "pages");
    let text = home.ok(&["text", ix, "Elternbrief.pages"]);
    assert_eq!(
        text.trim_end(),
        "Liebe Eltern,\nder Wandertag findet am Freitag statt."
    );
    let sheet = first("wocheneinkauf markthalle");
    assert_eq!(sheet["path"], "Haushaltsbuch.numbers", "{sheet}");
    assert_eq!(sheet["kind"], "numbers");
    // An iWork '09 file is found by name and says why it is not read.
    let old = home.jsr(&["text", ix, "Protokoll 2010.pages"]);
    let said = String::from_utf8_lossy(&old.stderr);
    assert!(
        said.contains("only files of 2013 and later are read"),
        "{said}"
    );
    // Inside an archive it is not read: the archive keeps its reading.
    let found = home.json(&["search", ix, "fahrradkeller", "--json", "--locations"]);
    assert_eq!(found["hits"], serde_json::json!([]), "{found}");
}

/// What a presentation of Keynote is told by, and what a secret key can look like.
#[test]
fn a_presentation_is_read_and_a_secret_key_of_the_same_ending_is_not_even_named() {
    let home = Home::new();
    let root = home.folder("Buero");
    let slides = |text: &str| {
        zipped(&[
            (
                "Index/Document.iwa",
                archive(&object(2001, &field(3, text.as_bytes()))),
            ),
            (
                "Index/MasterSlide.iwa",
                archive(&object(2001, &field(3, b"Mustertitel"))),
            ),
        ])
    };
    fs::write(
        root.join("Herbstmesse.key"),
        slides("Umsatz der Herbstmesse"),
    )
    .unwrap();
    fs::write(
        root.join("Altmesse.key"),
        zipped(&[("index.apxl", b"<key:p/>".to_vec())]),
    )
    .unwrap();
    let pem = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n-----END PRIVATE KEY-----\n";
    fs::write(root.join("server.key"), pem).unwrap();
    fs::write(root.join("leer.key"), "").unwrap();
    fs::write(
        root.join("roh.key"),
        [0x30, 0x82, 4, 0xbd, 2, 1, 0, 0x30].repeat(8),
    )
    .unwrap();
    // A ZIP that holds a key is no presentation, whatever it is called.
    fs::write(
        root.join("gepackt.key"),
        zipped(&[("server.pem", pem.into())]),
    )
    .unwrap();
    fs::write(root.join("liesmich.txt"), "Notizen ohne Belang").unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run"]);
    let names = |q: &str| -> Vec<String> {
        let found = home.json(&["search", "mine", q, "--json", "--locations"]);
        let mut hits: Vec<String> = found["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| hit["path"].as_str().unwrap().into())
            .collect();
        hits.sort();
        hits
    };
    assert_eq!(names("umsatz herbstmesse"), ["Herbstmesse.key"]);
    assert_eq!(names("mustertitel"), Vec::<String>::new());
    assert_eq!(names("altmesse"), ["Altmesse.key"]);
    for secret in ["server", "leer", "roh", "gepackt", "private"] {
        assert_eq!(names(secret), Vec::<String>::new(), "{secret}");
    }
    let dump = home.ok(&["list", "mine"]);
    assert!(
        !dump.contains("server") && dump.contains("Herbstmesse.key"),
        "{dump}"
    );
    // Changed into a key under the same name, it goes with the next run.
    fs::write(root.join("Herbstmesse.key"), pem).unwrap();
    home.ok(&["run"]);
    assert_eq!(names("herbstmesse"), Vec::<String>::new());
    // Left out by the person for this folder: presentations as well, at once.
    fs::write(root.join("Fruehjahr.key"), slides("Umsatz im Fruehjahr")).unwrap();
    home.ok(&["run"]);
    assert_eq!(names("fruehjahr"), ["Fruehjahr.key"]);
    // Another choice makes answers look at every listing again: it stays.
    home.ok(&["folders", "leave-out", name(&root), "*.bak"]);
    assert_eq!(names("fruehjahr"), ["Fruehjahr.key"]);
    home.ok(&["folders", "leave-out", name(&root), "*.key"]);
    assert_eq!(names("fruehjahr"), Vec::<String>::new());
}
