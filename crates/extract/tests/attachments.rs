use jsr_extract::{Kind, Limits, extract_stream};
use std::io::{Cursor, Write};
use std::time::Instant;

const PHOTO: &[u8] = include_bytes!("../../jsr/tests/data/evidence/orchard.png");

fn zip(parts: &[(&str, &[u8])]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default())?;
        z.write_all(data)?;
    }
    Ok(z.finish()?.into_inner())
}

// Replace the five-byte mini stream of the existing invented message with
// a regular stream, extending its single FAT and updating both size fields.
fn outlook() -> Vec<u8> {
    let mut msg = include_bytes!("data/mail.msg").to_vec();
    let sector = msg.len() / 512 - 1;
    let count = PHOTO.len().div_ceil(512);
    assert!(sector + count <= 128 && PHOTO.len() >= 4096);
    let name: Vec<u8> = "inside.png"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    msg[5696..5716].copy_from_slice(&name);
    msg[3456 + 116..3456 + 120].copy_from_slice(&(sector as u32).to_le_bytes());
    for at in [3456 + 120, 5632 + 48] {
        msg[at..at + 8].copy_from_slice(&(PHOTO.len() as u64).to_le_bytes());
    }
    for i in sector..sector + count {
        let next = if i + 1 == sector + count {
            0xfffffffeu32
        } else {
            (i + 1) as u32
        };
        msg[512 + 4 * i..516 + 4 * i].copy_from_slice(&next.to_le_bytes());
    }
    msg.extend(PHOTO);
    msg.resize((sector + count + 1) * 512, 0);
    msg
}

#[test]
fn top_level_containers_list_document_photos_without_changing_native_text()
-> Result<(), Box<dyn std::error::Error>> {
    let mail=[b"Subject: Probe\r\nContent-Type: image/png\r\nContent-Disposition: attachment; filename=inside.png\r\n\r\n".as_slice(),PHOTO].concat();
    let mailbox = [b"From reader Sat Jan 1 00:00:00 2000\n".as_slice(), &mail].concat();
    let archive = zip(&[
        ("a.eml", &mail),
        (
            "small.png",
            include_bytes!("../../pictures/tests/data/color.png"),
        ),
    ])?;
    for (kind, bytes, expected, version) in [
        (Kind::Mail, mail, "Probe\ninside.png", "13"),
        (Kind::Mbox, mailbox, "Probe\ninside.png", "15"),
        (
            Kind::Zip,
            archive,
            "a.eml\nProbe\ninside.png\nsmall.png",
            "10",
        ),
        (Kind::Msg, outlook(), "Probe\nBody\ninside.png", "7"),
    ] {
        let limits = Limits::default();
        let d = extract_stream(
            Cursor::new(bytes),
            kind,
            &limits,
            Instant::now() + limits.time,
        )
        .map_err(|e| e.reason)?;
        assert_eq!(d.text, expected, "{kind:?}");
        assert_eq!(d.to_recognize, [1], "{kind:?} {:?}", d.warnings);
        assert_eq!(kind.version(), version);
        assert_eq!(d.outcome, "full");
        assert!(d.warnings.is_empty(), "{kind:?} {:?}", d.warnings);
    }
    Ok(())
}

#[test]
fn damaged_picture_header_leaves_a_named_partial_reading() -> Result<(), String> {
    let limits = Limits::default();
    let mail = b"Subject: Receipt\r\nContent-Type: image/jpeg\r\nContent-Disposition: attachment; filename=damaged.jpg\r\n\r\n\xff\xd8garbage";
    let d = extract_stream(
        Cursor::new(mail),
        Kind::Mail,
        &limits,
        Instant::now() + limits.time,
    )
    .map_err(|e| e.reason)?;
    assert_eq!(d.text, "Receipt\ndamaged.jpg");
    assert_eq!(d.outcome, "cut mail-inner");
    assert!(
        d.warnings
            .iter()
            .any(|w| w.contains("damaged.jpg") && w.contains("JPEG"))
    );
    assert!(d.to_recognize.is_empty());
    Ok(())
}

#[test]
fn an_unsupported_mail_image_is_still_skipped() -> Result<(), String> {
    let limits = Limits::default();
    let mail = b"Subject: Receipt\r\nContent-Type: image/gif\r\nContent-Disposition: attachment; filename=icon.gif\r\n\r\nGIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
    let d = extract_stream(
        Cursor::new(mail),
        Kind::Mail,
        &limits,
        Instant::now() + limits.time,
    )
    .map_err(|e| e.reason)?;
    assert_eq!(d.text, "Receipt\nicon.gif");
    assert_eq!(d.outcome, "full");
    assert!(d.to_recognize.is_empty());
    assert!(d.warnings.is_empty());
    Ok(())
}

#[test]
fn jpeg_cut_mid_scan_keeps_the_page_and_reports_damage() -> Result<(), String> {
    // A flat 512x256 JPEG. One-bit codes for zero DC and end of block,
    // two bits per 8x8 block. Include an end marker inside APP1 as in
    // an embedded thumbnail, and harmless padding after the real end.
    let mut image = vec![0xff, 0xd8, 0xff, 0xe1, 0, 6, 0xff, 0xd8, 0xff, 0xd9];
    image.extend([0xff, 0xdb, 0, 67, 0]);
    image.extend([1; 64]);
    image.extend([0xff, 0xc0, 0, 11, 8, 1, 0, 2, 0, 1, 1, 0x11, 0]);
    for table in [0, 16] {
        image.extend([0xff, 0xc4, 0, 20, table, 1]);
        image.extend([0; 16]);
    }
    image.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0]);
    let halfway = image.len() + 256;
    image.extend([0; 512]);
    image.extend([0xff, 0xd9, 0, 0]);
    let limits = Limits::default();
    for (bytes, broken) in [(&image[..], false), (&image[..halfway], true)] {
        let mail = [b"Subject: Violet\r\nContent-Type: image/jpeg\r\nContent-Disposition: attachment; filename=photo.jpg\r\n\r\n".as_slice(),bytes].concat();
        for (kind, input) in [(Kind::Mail, mail.as_slice()), (Kind::Picture, bytes)] {
            let d = extract_stream(
                Cursor::new(input),
                kind,
                &limits,
                Instant::now() + limits.time,
            )
            .map_err(|e| e.reason)?;
            assert_eq!(d.to_recognize, [1]);
            if kind == Kind::Mail {
                assert_eq!(d.text, "Violet\nphoto.jpg");
            }
            let pixels = jsr_pictures::page(bytes, 1, jsr_pictures::Settings::default())
                .map_err(|e| e.to_string())?;
            assert_eq!((pixels.width, pixels.height), (512, 256));
            assert_eq!(
                d.outcome.starts_with("cut "),
                broken,
                "{kind:?} {:?}",
                d.outcome
            );
            assert_eq!(
                d.warnings
                    .iter()
                    .any(|w| w.contains("JPEG") && w.contains("end marker")),
                broken,
                "{:?}",
                d.warnings
            );
        }
    }
    Ok(())
}

#[test]
fn the_drawing_replay_of_a_mailbox_finds_the_pages_its_reading_listed() -> Result<(), String> {
    // Read from its newest mails back, with a sender line in each: the replay must walk the
    // same mails, or recognition waits for ever on "attachment list differs".
    let mut mailbox = Vec::new();
    for i in 1..=30 {
        mailbox.extend_from_slice(
            format!(
                "From a Fri Mar  4 09:12:00 2016\nFrom: P <p@example.net>\nSubject: Note {i}\n\
                 Date: {i} Mar 2016 09:12:00 +0100\nX-Padding: {}\n",
                "x".repeat(200)
            )
            .as_bytes(),
        );
        if i == 28 {
            mailbox.extend_from_slice(b"Content-Type: image/png\nContent-Disposition: attachment; filename=inside.png\n\n");
            mailbox.extend_from_slice(PHOTO);
            mailbox.extend_from_slice(b"\n\n");
        } else {
            mailbox.extend_from_slice(format!("\nbody word{i}\n\n").as_bytes());
        }
    }
    let limits = Limits {
        max_chars: 300,
        ..Limits::default()
    };
    let d = extract_stream(
        Cursor::new(mailbox.clone()),
        Kind::Mbox,
        &limits,
        Instant::now() + limits.time,
    )
    .map_err(|e| e.reason)?;
    assert_eq!(d.to_recognize, [1], "{:?}", d.warnings);
    assert!(d.truncated && !d.text.contains("word1\n"));
    let pages = jsr_extract::attachments(
        &mailbox,
        Kind::Mbox,
        &limits,
        1,
        jsr_record::checksum(d.attachments.as_bytes()),
    )?;
    assert_eq!(pages.len(), 1);
    Ok(())
}

fn letter(name: &str, picture: &[u8]) -> Vec<u8> {
    let head = format!(
        "Subject: {name}\nContent-Type: multipart/mixed; boundary=b\n\n--b\n\nLook\n--b\n\
         Content-Type: image/png; name=\"{name}\"\nContent-Transfer-Encoding: binary\n\n"
    );
    [head.as_bytes(), picture, b"\n--b--\n\n"].concat()
}

/// What a person sees under a mail or in an archive: each picture under its own name, no sign of
/// a letter's design, and of a mailbox only what hangs on the mail that is shown.
#[test]
fn pictures_are_seen_under_their_names_and_only_those_of_the_shown_mail()
-> Result<(), Box<dyn std::error::Error>> {
    let sign = include_bytes!("../../pictures/tests/data/color.png").as_slice();
    assert!(jsr_pictures::sizes(sign)?[0].1 < 64);
    let limits = Limits::default();
    let all = |bytes: &[u8], kind, mail| -> Result<Vec<_>, String> {
        let inside = jsr_extract::pictures_in(bytes, kind, &limits, mail)?;
        let found = inside.pictures;
        assert!(inside.pdfs.is_empty() && inside.locked.is_empty());
        assert!(
            found
                .iter()
                .all(|p| *p.bytes == *PHOTO && p.page == 1 && !p.pdf)
        );
        Ok(found.into_iter().map(|p| p.name).collect())
    };
    let parts: [(&str, &[u8]); 4] = [
        ("trip/boat.png", PHOTO),
        ("logo.png", sign),
        ("list.txt", b"boat"),
        ("home/boat.png", PHOTO),
    ];
    let names = all(&zip(&parts)?, Kind::Zip, None)?;
    assert_eq!(names, ["trip/boat.png", "home/boat.png"]);
    let mut mailbox = Vec::new();
    for name in ["first.png", "second.png", "third.png"] {
        mailbox.extend(b"From a@example.net Mon Jun  2 10:00:00 2025\n");
        mailbox.extend(letter(name, PHOTO));
    }
    assert_eq!(all(&mailbox, Kind::Mbox, Some(2))?, ["second.png"]);
    for none in [None, Some(0), Some(4)] {
        assert!(all(&mailbox, Kind::Mbox, none).is_err());
    }
    Ok(())
}

/// A PDF in a mail or an archive comes out whole, by its place among those that are named; one of
/// another mail never does.
#[test]
fn a_pdf_is_taken_out_by_its_place_and_only_from_the_shown_mail()
-> Result<(), Box<dyn std::error::Error>> {
    let colors = include_bytes!("../../render/tests/data/colors.pdf").as_slice();
    let other = [colors, b"\n%other\n"].concat();
    let limits = Limits::default();
    let parts: [(&str, &[u8]); 5] = [
        ("bills/may.pdf", colors),
        ("boat.png", PHOTO),
        ("broken.pdf", b"nothing"),
        ("list.txt", b"boat"),
        ("june.pdf", &other),
    ];
    let archive = zip(&parts)?;
    let inside = jsr_extract::pictures_in(&archive, Kind::Zip, &limits, None)?;
    assert!(inside.locked.is_empty());
    assert_eq!(inside.pdfs, ["bills/may.pdf", "june.pdf"]);
    let take = |n| jsr_extract::pdf_in(&archive, Kind::Zip, &limits, None, n);
    assert_eq!(take(1)?, colors);
    assert_eq!(take(2)?, other);
    assert!(take(0).is_err() && take(3).is_err());
    let mut mailbox = Vec::new();
    for (name, pdf) in [("may.pdf", colors), ("june.pdf", &other)] {
        mailbox.extend(b"From a@example.net Mon Jun  2 10:00:00 2025\n");
        let part = String::from_utf8(letter(name, b""))?.replace("image/png", "application/pdf");
        let end = part.find("\n--b--").ok_or("end")?;
        let part = part.as_bytes();
        mailbox.extend([&part[..end], pdf, &part[end..]].concat());
    }
    let take = |mail, n| jsr_extract::pdf_in(&mailbox, Kind::Mbox, &limits, Some(mail), n);
    assert_eq!(take(1, 1)?, colors);
    assert_eq!(take(2, 1)?, other);
    assert!(take(1, 2).is_err() && take(3, 1).is_err());
    Ok(())
}

/// What needs a password is named, in an archive and as a PDF that hangs on a mail.
#[test]
fn a_locked_file_is_named_as_locked() -> Result<(), Box<dyn std::error::Error>> {
    let mut archive = zip(&[("free.txt", b"boat"), ("tide.csv", b"boat")])?;
    let heads: Vec<_> = (0..archive.len() - 4)
        .filter(|at| archive[*at..].starts_with(b"PK\x01\x02"))
        .collect();
    archive[heads[1] + 8] |= 1;
    let limits = Limits::default();
    let inside = jsr_extract::pictures_in(&archive, Kind::Zip, &limits, None)?;
    assert_eq!(inside.locked, ["tide.csv"]);
    Ok(())
}
