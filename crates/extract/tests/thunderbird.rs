#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Thunderbird keeps each mail folder as a mailbox without an extension ("Inbox", "Sent"),
//! often far larger than the file bound, with deleted mails left in it until it is compacted.
use jsr_extract::{Kind, Limits, MailFile, extract, extract_stream, routing};
use std::io::{Cursor, Write};
use std::time::Instant;

fn mail(n: usize, day: usize, status: &str, words: &str) -> String {
    format!(
        "From - Fri Mar  4 09:12:00 2016\nX-Mozilla-Status: {status}\nX-Mozilla-Status2: 00000000\n\
         From: Person {n} <p{n}@example.net>\nSubject: Note {n}\nDate: {day} Mar 2016 09:12:00 +0100\n\
         Content-Type: text/plain; charset=UTF-8\n\n{words}\n\n"
    )
}

fn read(bytes: &[u8], limits: &Limits) -> jsr_extract::Extracted {
    extract_stream(
        Cursor::new(bytes.to_vec()),
        Kind::Mbox,
        limits,
        Instant::now() + limits.time,
    )
    .unwrap()
}

#[test]
fn a_mailbox_read_on_its_own_leaves_out_mails_thunderbird_deleted() {
    let inbox = [
        mail(1, 1, "0001", "harbour lantern"),
        mail(2, 2, "0009", "vanished walnut"),
        mail(3, 3, "0000", "orchard kettle"),
    ]
    .concat();
    let d = read(inbox.as_bytes(), &Limits::default());
    assert!(d.text.contains("harbour lantern") && d.text.contains("orchard kettle"));
    assert!(!d.text.contains("vanished"), "{}", d.text);
    // Each kept mail keeps its own place in the mailbox in the message map.
    let places: Vec<&str> = d
        .messages
        .lines()
        .filter_map(|l| l.split(' ').nth(6))
        .collect();
    assert_eq!(places, ["1", "3"], "{}", d.messages);
    // A mailbox held in an archive is read as before, every mail in it.
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    z.start_file("Inbox.mbox", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(inbox.as_bytes()).unwrap();
    let archive = z.finish().unwrap().into_inner();
    let limits = Limits::default();
    let inside = extract_stream(
        Cursor::new(archive),
        Kind::Zip,
        &limits,
        Instant::now() + limits.time,
    )
    .unwrap();
    assert!(inside.text.contains("vanished walnut"), "{}", inside.text);
}

#[test]
fn a_mailbox_larger_than_the_file_bound_is_read_from_its_file() {
    let mut inbox = String::new();
    for n in 1..=40 {
        inbox.push_str(&mail(
            n,
            n % 28 + 1,
            "0001",
            &format!("word{n} {}", "x ".repeat(60)),
        ));
    }
    // One mail alone is larger than the file bound: it is left out, the others are read.
    inbox.push_str(&mail(41, 1, "0001", &"huge ".repeat(2000)));
    let limits = Limits {
        max_input_bytes: 4096,
        ..Limits::default()
    };
    assert!(inbox.len() as u64 > 4 * limits.max_input_bytes);
    let d = read(inbox.as_bytes(), &limits);
    assert!(d.text.contains("word1 ") && d.text.contains("word40 "));
    assert!(!d.text.contains("huge"));
    assert_eq!(d.outcome, "cut file-bytes");
    // Over the text bound it keeps its newest mails, chosen by their own dates.
    let limits = Limits {
        max_input_bytes: 4096,
        max_chars: 600,
        ..Limits::default()
    };
    let d = read(inbox.as_bytes(), &limits);
    assert!(d.newest_mails && d.truncated);
    assert!(
        d.text.contains("word27 ") && !d.text.contains("word28 "),
        "{}",
        d.text
    );
    // A mailbox above 4 GiB is still found by name only.
    assert_eq!(routing::MAILBOX_BYTES, 4 << 30);
}

#[test]
fn a_file_without_an_extension_is_a_mailbox_only_when_it_begins_as_one() {
    let inbox = mail(1, 1, "0001", "harbour lantern");
    assert!(routing::mailbox_head(inbox.as_bytes()));
    let not = [
        "From here on the notes are kept in order.\nSecond line: of a note\n",
        "From a\nSubject: only one field\n",
        "From a\nWords: here\nMore: words\n",
        "Subject: no first line\nFrom: a\nDate: 1 Mar 2016\n",
    ];
    for text in not {
        assert!(!routing::mailbox_head(text.as_bytes()), "{text}");
    }
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("thunderbird");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("Inbox");
    std::fs::write(&path, &inbox).unwrap();
    let d = extract(&path, &Limits::default()).unwrap();
    assert_eq!(d.kind, Kind::Mbox);
    assert!(d.text.contains("Note 1\nFrom: Person 1"), "{}", d.text);
    let note = folder.join("Notes");
    std::fs::write(&note, not[0]).unwrap();
    assert_eq!(
        extract(&note, &Limits::default()).unwrap().kind,
        Kind::Unlabelled
    );
}

#[test]
fn one_mail_of_a_mailbox_is_given_as_it_was_sent_and_known_again_by_what_it_says() {
    let quoting = "Anna wrote:\n\n>From here on: Subject: none\nX: y";
    let inbox = [
        mail(1, 1, "0001", "harbour lantern"),
        mail(2, 2, "0009", "vanished walnut"),
        mail(3, 3, "0000", quoting),
        mail(4, 3, "0000", "orchard kettle"),
    ]
    .concat();
    let mut file = Cursor::new(inbox.as_bytes());
    let mails = MailFile::open(&mut file, || true).unwrap();
    let mut given = |n, max| mails.mail(&mut file, n, max).unwrap();
    let third = String::from_utf8(given(3, 1 << 20).unwrap()).unwrap();
    assert!(third.starts_with("X-Mozilla-Status: 0000\n"), "{third}");
    assert!(
        third.ends_with("\n\nFrom here on: Subject: none\nX: y"),
        "{third}"
    );
    assert!(!third.contains("lantern") && !third.contains("kettle"));
    // Deleted, larger than allowed, or no such one.
    for (number, max) in [(2, 1 << 20), (3, 10), (0, 1 << 20), (5, 1 << 20)] {
        assert_eq!(given(number, max), None, "{number}");
    }
    let day = |day| mails.on(Some(day)).collect::<Vec<_>>();
    assert_eq!(day("2016-03-03"), [3, 4]);
    assert!(day("2016-03-02").is_empty());
    // The same words as in the reading of the whole mailbox.
    let limits = Limits::default();
    let whole = read(inbox.as_bytes(), &limits);
    let of = |line: &str| {
        let mut parts = line.split(' ').map(|n| n.parse::<usize>());
        let mut next = || parts.next().unwrap().unwrap();
        let range = next()..next();
        whole.text[range].trim().to_owned()
    };
    let known: Vec<_> = whole.messages.lines().map(of).collect();
    let alone = [1, 3, 4].map(|n| mails.reading(&mut file, n, &limits).unwrap());
    assert_eq!(alone.as_slice(), known);
    assert!(MailFile::open(Cursor::new(b"Subject: x\n"), || true).is_err());
}
