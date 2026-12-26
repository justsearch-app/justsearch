//! Literal probes for each new maker; recursive contents and byte-offset headings are included.
use jsr_extract::{Kind, Limits, extract};
use jsr_record::{Mark, MarkKind};
#[test]
fn container_versions_name_their_readings() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    // A top-level mail names its sender on its own line; an embedded one (in the ZIP) does not.
    let sender = "From: Writer <writer@example.test>\n";
    for (kind, version, file, prefix, from, title, author) in [
        (
            Kind::Mail,
            "13",
            "mail.eml",
            "",
            sender,
            Some("Probe"),
            Some("Writer"),
        ),
        (Kind::Mbox, "15", "mbox.mbox", "", sender, None, None),
        (Kind::Zip, "10", "zip.zip", "message.eml\n", "", None, None),
        (
            Kind::Msg,
            "7",
            "mail.msg",
            "",
            "",
            Some("Probe"),
            Some("Writer"),
        ),
    ] {
        assert_eq!(
            kind.version(),
            version,
            "new container version needs a recorded literal probe"
        );
        let d = extract(&root.join(file), &Limits::default()).map_err(|e| e.reason)?;
        assert_eq!(
            d.text,
            format!("{prefix}Probe\n{from}Body\ninside.txt\nWords")
        );
        assert_eq!(d.title.as_deref(), title);
        assert_eq!(d.author.as_deref(), author);
        assert_eq!(d.outcome, "full");
        assert!(d.warnings.is_empty());
        assert!(d.to_recognize.is_empty());
        let mut offsets = vec![prefix.len(), prefix.len() + from.len() + 11];
        if !prefix.is_empty() {
            offsets.insert(0, 0);
        }
        assert_eq!(
            d.marks,
            offsets
                .into_iter()
                .map(|offset| Mark {
                    offset,
                    kind: MarkKind::Heading(1)
                })
                .collect::<Vec<_>>()
        );
        let map = if kind == Kind::Mbox {
            format!("0 {} 0 5 12 40 1 - 0 10 10\n", d.text.len())
        } else {
            String::new()
        };
        assert_eq!(d.messages, map, "{kind:?}");
    }
    Ok(())
}

#[test]
fn an_eml_unix_envelope_requires_a_header_block() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("jsr-mail-envelope-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("envelope.eml");
    for (input, text, title) in [
        (
            "From writer Sat Jan 1 00:00:00 2000\nSubject: Subject\n\nBody",
            "Subject\nBody",
            Some("Subject"),
        ),
        (
            "From body text\nHeaderless body",
            "From body text\nHeaderless body",
            None,
        ),
    ] {
        std::fs::write(&path, input)?;
        let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
        assert_eq!(d.text, text);
        assert_eq!(d.title.as_deref(), title);
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_damaged_inner_container_keeps_its_name_and_later_siblings()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("jsr-mail-damage-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("damage.eml");
    std::fs::write(&path, b"Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=broken.zip\r\n\r\nnot a zip\r\n--b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSibling\r\n--b--")?;
    let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.text, "broken.zip\nSibling");
    assert_eq!(d.outcome, "full");
    assert!(d.warnings.iter().any(|s| s.contains("ZIP")));
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_served_filename_extension_also_wins_over_an_image_content_type()
-> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("jsr-image-type-{}.eml", std::process::id()));
    std::fs::write(&path, b"Content-Type: image/png\r\nContent-Disposition: attachment; filename=body.txt\r\n\r\nVisibleword")?;
    let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    std::fs::remove_file(path)?;
    assert_eq!(d.text, "body.txt\nVisibleword");
    assert!(d.warnings.is_empty());
    Ok(())
}

#[test]
fn a_mailbox_does_not_remove_another_from_line_inside_its_message()
-> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("jsr-from-body-{}.mbox", std::process::id()));
    std::fs::write(
        &path,
        b"From envelope\nFrom body\nSubject: quoted text\n\nBody",
    )?;
    let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    std::fs::remove_file(path)?;
    assert_eq!(d.text, "From body\nSubject: quoted text\n\nBody");
    assert!(d.title.is_none());
    assert!(!d.warnings.is_empty());
    Ok(())
}

#[test]
fn an_unlabeled_plain_body_uses_the_charset_fallback_without_warning()
-> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("jsr-no-charset-{}.eml", std::process::id()));
    for headers in ["Content-Type: text/plain\r\n", "MIME-Version: 1.0\r\n"] {
        for body in ["Café".as_bytes(), b"Caf\xe9"] {
            let input = [headers.as_bytes(), b"\r\n", body].concat();
            std::fs::write(&path, input)?;
            let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
            assert_eq!(d.text, "Café");
            assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        }
    }
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn mail_names_are_capped_and_cleaned_in_heading_lines() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("jsr-attachment-name-{}.eml", std::process::id()));
    let long = "é".repeat(512);
    let input = format!(
        "Content-Type: multipart/mixed; boundary=b\r\n\r\n\
         --b\r\nContent-Type: text/plain\r\n\
         Content-Disposition: attachment; filename=\"{long}é.txt\"\r\n\r\nFirst\r\n\
         --b\r\nContent-Type: text/plain\r\n\
         Content-Disposition: attachment; filename=\"=?UTF-8?B?QQAJAUIudHh0?=\"\r\n\r\nSecond\r\n--b--"
    );
    std::fs::write(&path, input)?;
    let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    std::fs::remove_file(path)?;
    assert_eq!(d.text, format!("{long}\nFirst\nA B.txt\nSecond"));
    assert_eq!(
        d.marks,
        [
            Mark {
                offset: 0,
                kind: MarkKind::Heading(1)
            },
            Mark {
                offset: long.len() + "\nFirst\n".len(),
                kind: MarkKind::Heading(1)
            },
        ]
    );
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    Ok(())
}

#[test]
fn each_mail_of_a_mailbox_names_its_sender_day_and_place() -> Result<(), Box<dyn std::error::Error>>
{
    let path = std::env::temp_dir().join(format!("jsr-mailbox-map-{}.mbox", std::process::id()));
    std::fs::write(
        &path,
        "From a Fri Mar  4 09:12:00 2016\n\
         From: \"Brandt, Jonas\" <jonas@example.net>\n\
         Subject: Workshop pulleys\n\
         Date: Fri, 04 Mar 2016 09:12:00 +0100\n\n\
         The pulley is tagged vervain\n\n\
         From b Mon Aug 21 17:40:00 2017\n\
         From: =?utf-8?q?Ilse_Kowalczyk?= <ilse@example.com>\n\
         Subject: Bobbin\n\
         Date: 21 Aug 17 17:40 GMT\n\n\
         Thread order\n\n\
         From c Sat Jan  1 00:00:00 2000\n\
         Date: someday\n\n\
         Unsigned note\n",
    )?;
    let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    std::fs::remove_file(path)?;
    assert_eq!(
        d.text,
        "Workshop pulleys\nFrom: Brandt, Jonas <jonas@example.net> · 2016-03-04\n\
         The pulley is tagged vervain\n\
         Bobbin\nFrom: Ilse Kowalczyk <ilse@example.com> · 2017-08-21\nThread order\n\
         Unsigned note\n"
    );
    let at = |s: &str| d.text.find(s).unwrap();
    let rows: Vec<Vec<&str>> = d.messages.lines().map(|l| l.split(' ').collect()).collect();
    assert_eq!(rows.len(), 3);
    let field = |row: usize, i: usize| rows[row][i].parse::<usize>().unwrap();
    let text = |row: usize, i: usize| &d.text[field(row, i)..field(row, i + 1)];
    assert_eq!(
        [
            text(0, 2),
            text(0, 4),
            text(1, 2),
            text(1, 4),
            text(2, 2),
            text(2, 4)
        ],
        [
            "Workshop pulleys",
            "Brandt, Jonas <jonas@example.net>",
            "Bobbin",
            "Ilse Kowalczyk <ilse@example.com>",
            "",
            ""
        ]
    );
    assert_eq!(
        [field(0, 0), field(1, 0), field(2, 0), field(2, 1)],
        [0, at("Bobbin"), at("Unsigned"), d.text.len()]
    );
    assert_eq!(field(0, 1), at("vervain") + "vervain".len());
    assert_eq!(
        rows.iter().map(|r| (r[6], r[7])).collect::<Vec<_>>(),
        [("1", "2016-03-04"), ("2", "2017-08-21"), ("3", "-")]
    );
    // Word positions: one unused position between mails, as the engine stores them.
    assert_eq!(
        rows.iter().map(|r| r[8..].join(" ")).collect::<Vec<_>>(),
        ["0 16 16", "17 29 12", "30 32 2"]
    );
    Ok(())
}

#[test]
fn a_mailbox_over_the_text_bound_keeps_its_newest_mails() -> Result<(), Box<dyn std::error::Error>>
{
    let path = std::env::temp_dir().join(format!("jsr-mailbox-newest-{}.mbox", std::process::id()));
    let mut mbox = String::new();
    for i in 1..=30 {
        mbox.push_str(&format!(
            "From a Fri Mar  4 09:12:00 2016\nFrom: P <p@example.net>\nSubject: Note {i}\n\
             Date: {i} Mar 2016 09:12:00 +0100\nX-Padding: {}\n\nbody word{i}\n\n",
            "x".repeat(200)
        ));
    }
    std::fs::write(&path, &mbox)?;
    let limits = Limits {
        max_chars: 300,
        ..Limits::default()
    };
    let d = extract(&path, &limits).map_err(|e| e.reason)?;
    // The newest mails, whole, from the first one that fits; the oldest left out.
    assert!(d.text.trim_end().ends_with("body word30"), "{}", d.text);
    assert!(d.text.starts_with("Note "), "{}", d.text);
    assert!(!d.text.contains("word1\n"), "{}", d.text);
    assert!(d.text.chars().count() <= 300);
    assert!(d.truncated);
    assert!(d.bounds.iter().any(|(n, v)| n == "chars" && *v == 300));
    let numbers: Vec<u64> = d
        .messages
        .lines()
        .map(|l| l.split(' ').nth(6).unwrap().parse().unwrap())
        .collect();
    assert_eq!(numbers.last(), Some(&30));
    assert!(numbers[0] > 1);
    assert!(numbers.windows(2).all(|w| w[1] == w[0] + 1), "{numbers:?}");
    // Room for all their text: read whole, not cut, although the file is larger.
    let roomy = Limits {
        max_chars: mbox.len() - 1,
        ..Limits::default()
    };
    let whole = extract(&path, &roomy).map_err(|e| e.reason)?;
    std::fs::remove_file(path)?;
    assert!(
        !whole.truncated && whole.text.starts_with("Note 1\n"),
        "{}",
        whole.text
    );
    assert_eq!(whole.messages.lines().count(), 30);
    Ok(())
}

#[test]
fn a_mailbox_over_the_text_bound_keeps_its_newest_mails_by_their_own_dates()
-> Result<(), Box<dyn std::error::Error>> {
    let mail = |day: usize, dated: bool| {
        format!(
            "From a Fri Mar  4 09:12:00 2016\nFrom: P <p@example.net>\nSubject: Note {day}\n{}\
             X-Padding: {}\n\nbody word{day}\n\n",
            if dated {
                format!("Date: {day} Mar 2016 09:12:00 +0100\n")
            } else {
                String::new()
            },
            "x".repeat(200)
        )
    };
    let oldest_first: Vec<usize> = (1..=30).collect();
    let newest_first: Vec<usize> = (1..=30).rev().collect();
    // A fixed shuffle: 7 is coprime to 30.
    let shuffled: Vec<usize> = (0..30).map(|i| (i * 7) % 30 + 1).collect();
    let limits = Limits {
        max_chars: 300,
        ..Limits::default()
    };
    let path = std::env::temp_dir().join(format!("jsr-mailbox-dates-{}.mbox", std::process::id()));
    let kept = |order: &[usize], dated: bool| -> Result<Vec<usize>, Box<dyn std::error::Error>> {
        let mbox: String = order.iter().map(|&d| mail(d, dated)).collect();
        std::fs::write(&path, mbox)?;
        let d = extract(&path, &limits).map_err(|e| e.reason)?;
        assert!(d.truncated);
        let mut days: Vec<usize> = d
            .text
            .lines()
            .filter_map(|l| l.strip_prefix("body word"))
            .map(|n| n.parse().unwrap())
            .collect();
        days.sort();
        Ok(days)
    };
    let newest = kept(&oldest_first, true)?;
    assert!(newest.len() > 1 && newest.len() < 30 && newest.last() == Some(&30));
    assert_eq!(newest, ((31 - newest.len())..=30).collect::<Vec<_>>());
    // Whatever their order in the file, the same newest days are kept.
    assert_eq!(kept(&newest_first, true)?, newest);
    assert_eq!(kept(&shuffled, true)?, newest);
    // Without dates the last mails of the file are kept.
    let last_by_place: Vec<usize> = kept(&newest_first, false)?;
    std::fs::remove_file(&path)?;
    let n = last_by_place.len();
    assert!(n > 1 && n < 30);
    assert_eq!(last_by_place, (1..=n).collect::<Vec<_>>());
    Ok(())
}
