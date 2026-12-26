use jsr_record::{Key, Part, Record, RecordFile, checksum, encode, file};

#[test]
fn outer_form_and_unknown_parts() -> Result<(), Box<dyn std::error::Error>> {
    let key = Key {
        fingerprint: [7; 32],
        kind: "text",
        form: 1,
        given: b"",
        maker: b"test 1",
        bounds: b"chars=10",
    };
    let raw = encode(
        &key,
        &[
            Part {
                name: "outcome",
                bytes: b"full",
            },
            Part {
                name: "text",
                bytes: b"hello",
            },
            Part {
                name: "unknown",
                bytes: b"opaque",
            },
        ],
    )?;
    let r = Record::read(&raw, 4096, None)?;
    assert_eq!(r.text()?, Some("hello"));
    assert_eq!(Record::read(&raw, 4096, Some(r.key))?.bytes, raw);
    assert!(Record::read(&raw, 4096, Some(b"other")).is_err());
    assert!(Record::read(&raw, 1, None).is_err());
    for i in 0..raw.len() {
        let mut broken = raw.clone();
        broken[i] ^= 1;
        assert!(Record::read(&broken, 4096, None).is_err());
        assert!(Record::read(&raw[..i], 4096, None).is_err());
    }
    let bytes = file([raw.as_slice(), raw.as_slice()]);
    assert_eq!(RecordFile::read(&bytes, 4096)?.count(), 2);
    Ok(())
}

#[test]
fn stored_examples() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut count = 0;
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|x| x == "rec") {
            let bytes = std::fs::read(&path)?;
            let result = RecordFile::read(&bytes, 1024 * 1024)?.collect::<Result<Vec<_>, _>>();
            if path
                .file_stem()
                .is_some_and(|x| x.to_string_lossy().starts_with("damaged-"))
            {
                assert!(result.is_err(), "{}", path.display());
            } else {
                let records = result?;
                assert_eq!(records.len(), 1);
                if path
                    .file_stem()
                    .is_some_and(|x| x.to_string_lossy().starts_with("not-in-form-"))
                {
                    assert!(records[0].validate().is_err(), "{}", path.display());
                } else {
                    records[0].validate()?;
                }
                if records[0].kind == "vectors" {
                    check_vector_example(&path, &records[0])?;
                }
            }
            count += 1;
        }
    }
    assert_eq!(count, 56);
    Ok(())
}

fn check_vector_example(
    path: &std::path::Path,
    record: &Record<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let description = std::fs::read_to_string(path.with_extension("txt"))?;
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or("example name")?;
    assert!(!record.known(), "{name}");
    assert_eq!(record.text()?, None, "{name}");
    if name.starts_with("not-in-form-") {
        assert_eq!(record.form, 1, "{name}");
        let error = record.vectors().err().ok_or("accepted invalid vectors")?;
        assert_eq!(
            description.lines().next(),
            Some(format!("Not in form. {error}.").as_str()),
            "{name}"
        );
        assert_eq!(record.validate(), Err(error), "{name}");
        return Ok(());
    }
    if name == "vectors-form-2" {
        assert_eq!(record.form, 2);
        assert!(description.starts_with("Unknown form 2."));
        assert!(!record.validate()?);
        assert!(record.vectors()?.is_none());
        assert!(!record.known_part("notes"));
        return Ok(());
    }
    let (passages, maker, notes) = match name {
        "vectors-one" => (vec![0], "bekko-a8m", None),
        "vectors-full" => (
            (0..64).collect(),
            "bekko-a8m",
            Some("Runtime µ, CPU, 2 threads."),
        ),
        "vectors-repeat" => (vec![0, 1, 0], "bekko-a8m", Some("")),
        "vectors-unknown-maker" => (vec![0], "future-model-9", None),
        _ => return Err(format!("unexpected vector example {name}").into()),
    };
    let vectors = record.vectors()?.ok_or("expected form-1 vectors")?;
    assert!(record.validate()?, "{name}");
    let passage_word = if passages.len() == 1 {
        "passage"
    } else {
        "passages"
    };
    assert!(description.starts_with(&format!(
        "In form. {} {passage_word}, 3 numbers per vector.",
        passages.len()
    )));
    assert_eq!(vectors.numbers, 3, "{name}");
    assert_eq!(vectors.maker.split(';').next(), Some(maker), "{name}");
    assert!(description.contains(maker), "{name}");
    assert_eq!(vectors.notes, notes, "{name}");
    let hashes: Vec<_> = passages
        .iter()
        .map(|i| checksum(format!("passage {i}").as_bytes()))
        .collect();
    assert_eq!(vectors.sources, hashes, "{name}");
    assert_eq!(
        vectors.tokens,
        passages.iter().map(|i| i + 2).collect::<Vec<_>>(),
        "{name}"
    );
    let values: Vec<_> = passages
        .iter()
        .flat_map(|i| {
            if i % 2 == 0 {
                [1.0_f32, -0.0, 0.0]
            } else {
                [0.0, 0.0, -1.0]
            }
        })
        .map(f32::to_bits)
        .collect();
    assert_eq!(
        vectors
            .vectors
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        values,
        "{name}"
    );
    let fingerprint = checksum(b"example file content");
    assert_eq!(record.fingerprint, fingerprint, "{name}");
    assert_eq!(vectors.encode(fingerprint)?, record.bytes, "{name}");
    Ok(())
}

/// Every stored example that hands out a record, with what the description beside it names:
/// kind, form, outcome, text, and parts the reader skips. The description is read too, so
/// that this table and the words beside the example cannot drift apart.
#[test]
fn the_examples_hold_what_their_descriptions_say() -> Result<(), Box<dyn std::error::Error>> {
    type Example = (
        &'static str,
        &'static str,
        Option<&'static str>,
        &'static [(&'static str, &'static [u8])],
    );
    let examples: [Example; 8] = [
        ("full", "full", Some("hello"), &[]),
        ("cut", "cut chars", Some("hello"), &[]),
        ("over", "over chars", None, &[]),
        ("died", "died", None, &[]),
        ("failed", "failed unreadable", None, &[]),
        ("no-text", "no-text", None, &[]),
        (
            "unknown-part",
            "full",
            Some("hello"),
            &[("unknown", b"123")],
        ),
        ("unknown-kind", "", None, &[]),
    ];
    let fingerprint: Vec<u8> = (0..32).collect();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    for (name, outcome, text, skipped) in examples {
        let bytes = std::fs::read(dir.join(format!("{name}.rec")))?;
        let said = std::fs::read_to_string(dir.join(format!("{name}.txt")))?;
        let records = RecordFile::read(&bytes, 1024 * 1024)?.collect::<Result<Vec<_>, _>>()?;
        assert_eq!(records.len(), 1, "{name}");
        let r = &records[0];
        // The key: the same in every example, as each description says in its own words.
        assert_eq!(r.fingerprint, fingerprint, "{name}");
        assert_eq!(
            (r.form, r.given, r.maker, r.bounds),
            (1, &b""[..], &b"example 1"[..], &b"chars=10"[..]),
            "{name}"
        );
        assert!(
            said.contains("example 1") || said.contains("same example key"),
            "{said}"
        );
        assert!(
            said.contains("chars=10") || said.contains("same example key"),
            "{said}"
        );
        // The whole record is the file after its 8-byte header, byte for byte.
        assert_eq!(r.bytes, &bytes[8..], "{name}");
        if name == "unknown-kind" {
            assert_eq!(r.kind, "unknown");
            assert!(
                said.contains("unknown kind unknown, form 1") && said.contains("do not use"),
                "{said}"
            );
            assert!(!r.known());
            assert_eq!(r.text()?, None);
            continue;
        }
        assert_eq!(r.kind, "text", "{name}");
        assert!(r.known(), "{name}");
        let part = |wanted: &str| r.parts.iter().find(|p| p.name == wanted).map(|p| p.bytes);
        assert_eq!(part("outcome"), Some(outcome.as_bytes()), "{name}");
        assert_eq!(r.text()?, text, "{name}");
        assert_eq!(part("text"), text.map(str::as_bytes), "{name}");
        match (name, text) {
            ("unknown-part", _) => assert!(said.contains("full, text hello"), "{said}"),
            (_, Some(text)) => assert!(
                said.contains(&format!("outcome {outcome}; text {text}.")),
                "{said}"
            ),
            (_, None) => assert!(
                said.contains(&format!("outcome {outcome}; no text.")),
                "{said}"
            ),
        }
        // Parts the text form does not know are skipped by a reader and still there.
        let others: Vec<_> = r
            .parts
            .iter()
            .filter(|p| !matches!(p.name, "outcome" | "text"))
            .map(|p| (p.name, p.bytes))
            .collect();
        assert_eq!(others, skipped, "{name}");
        for (part, content) in skipped {
            assert!(!jsr_record::known_part(part), "{name}");
            let hex: String = content.iter().map(|b| format!("{b:02x}")).collect();
            assert!(
                said.contains(&format!("skip unknown part {part} containing {hex}")),
                "{said}"
            );
        }
    }
    Ok(())
}

#[test]
fn marks_validate_bytes_order_and_the_new_examples() -> Result<(), Box<dyn std::error::Error>> {
    let key = Key {
        fingerprint: [0; 32],
        kind: "text",
        form: 1,
        given: b"",
        maker: b"test 1",
        bounds: b"chars=10",
    };
    for (marks, valid) in [
        ("0 page 1\n2 heading 2\n3 after-pages\n", true),
        ("0 future opaque\n2 heading 1\n", true),
        ("1 page 1\n", false),
        ("4 page 1\n", false),
        ("2 page 2\n0 page 1\n", false),
        ("0 heading 7\n", false),
        ("0 page 0\n", false),
        ("0 page 1 extra\n", false),
        ("junk\n", false),
    ] {
        let bytes = encode(
            &key,
            &[
                Part {
                    name: "marks",
                    bytes: marks.as_bytes(),
                },
                Part {
                    name: "outcome",
                    bytes: b"full",
                },
                Part {
                    name: "text",
                    bytes: "éx".as_bytes(),
                },
            ],
        )?;
        let r = Record::read(&bytes, 4096, None)?;
        assert_eq!(r.text().is_ok(), valid, "{marks:?}");
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    for (name, text, outcome, count) in [
        ("marks", "écho\n\ntail", "full", 2),
        ("cut-gap", "before\n\nafter", "cut pdf-form-nesting", 1),
    ] {
        let bytes = std::fs::read(dir.join(format!("{name}.rec")))?;
        let r = RecordFile::read(&bytes, 4096)?
            .next()
            .ok_or("no example")??;
        assert_eq!(r.text()?, Some(text));
        let part = |name| {
            r.parts
                .iter()
                .find(|p| p.name == name)
                .map(|p| p.bytes)
                .ok_or("missing part")
        };
        assert_eq!(part("outcome")?, outcome.as_bytes());
        assert_eq!(
            jsr_record::parse_marks(std::str::from_utf8(part("marks")?)?, text)?.len(),
            count
        );
        let said = std::fs::read_to_string(dir.join(format!("{name}.txt")))?;
        assert!(said.contains(outcome) && said.contains("byte 0"));
        if name == "cut-gap" {
            assert_eq!(r.bounds, b"chars=20;pdf-form-nesting=16");
            assert!(text.chars().count() <= 20);
            assert!(
                said.contains("chars=20") && said.contains("gap") && !part("notes")?.is_empty()
            );
        }
    }
    Ok(())
}

#[test]
fn reader_bounds_belong_to_maker() -> Result<(), Box<dyn std::error::Error>> {
    for reader in ["xlsx", "pptx"] {
        for prefix in [
            reader,
            "pdf",
            "docx",
            "unknown",
            if reader == "xlsx" { "pptx" } else { "xlsx" },
        ] {
            let maker = format!("{reader} 1");
            let bounds = format!("chars=10;{prefix}-ratio=100");
            let outcome = format!("cut {prefix}-ratio");
            let bytes = jsr_record::encode(
                &jsr_record::Key {
                    fingerprint: [0; 32],
                    kind: "text",
                    form: 1,
                    given: b"",
                    maker: maker.as_bytes(),
                    bounds: bounds.as_bytes(),
                },
                &[
                    jsr_record::Part {
                        name: "outcome",
                        bytes: outcome.as_bytes(),
                    },
                    jsr_record::Part {
                        name: "text",
                        bytes: b"body",
                    },
                ],
            )?;
            assert_eq!(
                jsr_record::Record::read(&bytes, bytes.len(), None)?
                    .text()
                    .is_ok(),
                prefix == reader
            );
        }
    }
    Ok(())
}
