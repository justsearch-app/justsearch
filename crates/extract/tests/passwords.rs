#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A document saved with a password says so when it is read on its own, as a PDF does, so
//! the window can say why its words are not found.
use jsr_extract::{Kind, Limits, extract_stream};
use std::io::{Cursor, Write};
use std::time::Instant;

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
/// A compound file holding only `EncryptionInfo` and `EncryptedPackage`, as Office saves a
/// document with a password (the builder of crates/office/tests/repairs.rs, 512-byte sectors).
fn encrypted_office() -> Vec<u8> {
    let size = 512;
    let mut bytes = vec![0; size * 4];
    bytes[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    for (offset, value) in [(26, 3u16), (28, 0xfffe), (30, 9), (32, 6)] {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [
        (40, 0),
        (44, 1),
        (48, 1),
        (56, 4096),
        (60, 0xfffffffe),
        (68, 0xfffffffe),
        (72, 0),
    ] {
        put(&mut bytes, offset, value);
    }
    bytes[76..512].fill(0xff);
    bytes[size..size * 2].fill(0xff);
    put(&mut bytes, 76, 0);
    put(&mut bytes, size, 0xfffffffd);
    put(&mut bytes, size + 4, 2);
    put(&mut bytes, size + 8, 0xfffffffe);
    for (offset, label, kind, child, right) in [
        (size * 2, "Root Entry", 5, 1, 0xffffffff),
        (size * 2 + 128, "EncryptionInfo", 2, 0xffffffff, 4),
        (size * 3, "EncryptedPackage", 2, 0xffffffff, 0xffffffff),
    ] {
        let name: Vec<u8> = label
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        bytes[offset..offset + name.len()].copy_from_slice(&name);
        bytes[offset + 64..offset + 66].copy_from_slice(&(name.len() as u16).to_le_bytes());
        bytes[offset + 66] = kind;
        bytes[offset + 67] = 1;
        put(&mut bytes, offset + 68, 0xffffffff);
        put(&mut bytes, offset + 72, right);
        put(&mut bytes, offset + 76, child);
        put(&mut bytes, offset + 116, 0xfffffffe);
    }
    bytes
}
fn zip(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}
/// An OpenDocument file LibreOffice (7.5 on) saves with a password: one encrypted package.
fn encrypted_opendocument() -> Vec<u8> {
    zip(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("encrypted-package", &[0x5a; 300]),
        (
            "META-INF/manifest.xml",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.4">
 <manifest:file-entry manifest:full-path="encrypted-package" manifest:media-type="application/vnd.oasis.opendocument.text" manifest:size="7136">
  <manifest:encryption-data><manifest:algorithm manifest:algorithm-name="http://www.w3.org/2009/xmlenc11#aes256-gcm" manifest:initialisation-vector="JK/3aQNT5fSC1tGt"/></manifest:encryption-data>
 </manifest:file-entry>
</manifest:manifest>"#,
        ),
    ])
}
fn read(bytes: &[u8], kind: Kind) -> Result<jsr_extract::Extracted, String> {
    let limits = Limits::default();
    extract_stream(
        Cursor::new(bytes.to_vec()),
        kind,
        &limits,
        Instant::now() + limits.time,
    )
    .map_err(|f| f.reason)
}

#[test]
fn a_document_saved_with_a_password_says_so_when_read_on_its_own() {
    let office = encrypted_office();
    for kind in [Kind::Docx, Kind::Xlsx, Kind::Pptx] {
        assert_eq!(
            read(&office, kind).unwrap_err(),
            "encrypted with a password",
            "{kind:?}"
        );
    }
    let open = encrypted_opendocument();
    for kind in [Kind::Odt, Kind::Ods, Kind::Odp] {
        assert_eq!(
            read(&open, kind).unwrap_err(),
            "encrypted with a password",
            "{kind:?}"
        );
    }
    // A broken document without a password is not called protected.
    let broken = read(b"PK\x03\x04 not really a package", Kind::Docx).unwrap_err();
    assert!(broken.starts_with("not a readable docx"), "{broken}");
    let half = zip(&[("mimetype", b"application/vnd.oasis.opendocument.text")]);
    let half = read(&half, Kind::Odt).unwrap_err();
    assert!(half.starts_with("not a readable odt"), "{half}");
    // Inside an archive the reading is as before.
    let archive = zip(&[("Versicherung.docx", &office), ("Brief.odt", &open)]);
    let inside = read(&archive, Kind::Zip).unwrap();
    assert!(
        !inside
            .warnings
            .iter()
            .any(|w| w.contains("encrypted with a password"))
    );
}
