//! Regressions from the independent spreadsheet/presentation reader verification.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Cursor, Write};

fn cell(value: &str, kind: &str, code: &str) -> String {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, xml) in [
        ("xl/workbook.xml", r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet" r:id="s"/></sheets></workbook>"#.into()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="s" Type="x/worksheet" Target="worksheets/a.xml"/><Relationship Id="styles" Type="x/styles" Target="styles.xml"/></Relationships>"#.into()),
        ("xl/styles.xml", format!(r#"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="{code}"/></numFmts><cellXfs><xf numFmtId="164"/></cellXfs></styleSheet>"#)),
        ("xl/worksheets/a.xml", format!(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row><c r="A1" t="{kind}" s="0"><v>{value}</v></c></row></sheetData></worksheet>"#)),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    jsr_office::xlsx::read(
        Cursor::new(zip.finish().unwrap().into_inner()),
        &jsr_office::Limits::default(),
    )
    .unwrap()
    .text
}

#[test]
fn month_names_next_to_hours_or_seconds_are_never_minutes() {
    for (code, expected) in [
        ("hh mmm", "12 Jan"),
        ("mmmm ss", "January 00"),
        ("h mmmmm", "12 J"),
        ("h mm", "12 00"),
        ("mm ss", "00 00"),
    ] {
        assert_eq!(
            cell("36526.5", "n", code),
            format!("Sheet\n{expected}\n"),
            "{code}"
        );
    }
}

#[test]
fn iso_dates_keep_stored_text_when_the_selected_format_is_unsupported() {
    for code in ["0Q", "[&gt;100]0", "yyyy-mm-dd 0Q", "General", "General;0Q"] {
        assert_eq!(
            cell("2000-01-01T12:00:00Z", "d", code),
            "Sheet\n2000-01-01T12:00:00Z\n",
            "{code}"
        );
    }
    assert_eq!(
        cell("2000-01-01T12:00:00Z", "d", "yyyy-mm-dd;0Q"),
        "Sheet\n2000-01-01\n"
    );
    assert_eq!(cell("2000-01-01T12:00:00Z", "d", "0.0"), "Sheet\n36526.5\n");
}

#[test]
fn compound_magic_and_loose_labels_are_not_password_protection() {
    let mut bytes = vec![0; 512];
    bytes[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    for label in ["EncryptionInfo", "EncryptedPackage"] {
        bytes.extend(label.encode_utf16().flat_map(u16::to_le_bytes));
    }
    for read in [jsr_office::xlsx::read, jsr_office::pptx::read] {
        let error = read(Cursor::new(&bytes), &jsr_office::Limits::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("not a zip package"), "{error}");
    }
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn compound(size: usize, difat: bool) -> Vec<u8> {
    let mut bytes = vec![0; size * if difat { 5 } else { 4 }];
    bytes[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    for (offset, value) in [
        (26, if size == 512 { 3u16 } else { 4 }),
        (28, 0xfffe),
        (30, if size == 512 { 9 } else { 12 }),
        (32, 6),
    ] {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [
        (40, if size == 512 { 0 } else { 2 }),
        (44, 1),
        (48, 1),
        (56, 4096),
        (60, 0xfffffffe),
        (68, if difat { 3 } else { 0xfffffffe }),
        (72, u32::from(difat)),
    ] {
        put(&mut bytes, offset, value);
    }
    bytes[76..512].fill(0xff);
    bytes[size..size * 2].fill(0xff);
    if difat {
        bytes[size * 4..size * 5].fill(0xff);
        put(&mut bytes, size * 4, 0);
        put(&mut bytes, size * 5 - 4, 0xfffffffe);
        put(&mut bytes, size + 12, 0xfffffffc);
    } else {
        put(&mut bytes, 76, 0);
    }
    put(&mut bytes, size, 0xfffffffd);
    put(&mut bytes, size + 4, 2);
    put(&mut bytes, size + 8, 0xfffffffe);
    for (offset, label, kind, child, right) in [
        (size * 2, "Root Entry", 5, 1, 0xffffffff),
        (
            size * 2 + 128,
            "EncryptionInfo",
            2,
            0xffffffff,
            (size / 128) as u32,
        ),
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

#[test]
fn encryption_requires_reachable_streams_in_a_bounded_directory() {
    for size in [512, 4096] {
        for difat in [false, true] {
            let bytes = compound(size, difat);
            for read in [jsr_office::xlsx::read, jsr_office::pptx::read] {
                let error = |bytes: &Vec<u8>, limits: &jsr_office::Limits| {
                    read(Cursor::new(bytes.clone()), limits)
                        .unwrap_err()
                        .to_string()
                };
                let limits = jsr_office::Limits::default();
                assert!(error(&bytes, &limits).contains("password-protected"));
                for (offset, value) in [
                    (size * 2 + 76, 0xffffffff), // Detached labels.
                    (size * 2 + 128 + 72, 1),    // Sibling cycle.
                    (size + 8, 1),               // Directory chain cycle.
                    (48, u32::MAX - 10),         // Missing directory sector.
                    (size * 3 + 64, 0x01020000), // Not a stream name.
                    (size * 3 + 64, 0x01010022), // Storage, not a stream.
                ] {
                    let mut damaged = bytes.clone();
                    put(&mut damaged, offset, value);
                    assert!(
                        error(&damaged, &limits).contains("not a zip package"),
                        "{size} {difat} {offset}"
                    );
                }
                for limits in [
                    jsr_office::Limits {
                        max_entries: 1,
                        ..limits.clone()
                    },
                    jsr_office::Limits {
                        max_part_bytes: size as u64,
                        ..limits.clone()
                    },
                    jsr_office::Limits {
                        max_total_bytes: size as u64,
                        ..limits.clone()
                    },
                    jsr_office::Limits {
                        max_input_bytes: 512,
                        ..limits
                    },
                ] {
                    assert!(error(&bytes, &limits).contains("not a zip package"));
                }
            }
        }
    }
}
