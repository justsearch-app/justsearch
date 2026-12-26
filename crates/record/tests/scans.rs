use jsr_record::{Key, Part, Record, RecordFile, checksum, encode};

fn example(name: &str) -> Result<Vec<u8>, std::io::Error> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(format!("{name}.rec")),
    )
}

fn read(bytes: &[u8]) -> Result<Record<'_>, Box<dyn std::error::Error>> {
    Ok(RecordFile::read(bytes, 4096)?
        .next()
        .ok_or("missing record")??)
}
fn altered(
    r: &Record<'_>,
    name: &str,
    value: Option<&[u8]>,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut parts: Vec<_> = r.parts.iter().copied().filter(|p| p.name != name).collect();
    if let Some(bytes) = value {
        parts.push(Part { name, bytes });
    }
    parts.sort_by_key(|p| p.name);
    Ok(encode(
        &Key {
            fingerprint: r.fingerprint.try_into()?,
            kind: r.kind,
            form: r.form,
            given: r.given,
            maker: r.maker,
            bounds: r.bounds,
        },
        &parts,
    )?)
}

#[test]
fn page_lists_have_one_platform_independent_encoding() -> Result<(), Box<dyn std::error::Error>> {
    for kind in ["text-to-recognize-full", "text-to-recognize-no-text"] {
        let bytes = example(kind)?;
        let r = read(&bytes)?;
        for (list, valid) in [
            ("", true),
            ("1\n2\n10\n", true),
            (
                "999999999999999999999999999999\n1000000000000000000000000000000\n",
                true,
            ),
            ("1", false),
            ("1\r\n", false),
            ("01\n", false),
            ("0\n", false),
            ("1\n1\n", false),
            ("10\n2\n", false),
            ("\n", false),
            ("1\n\n", false),
            ("+1\n", false),
        ] {
            let raw = altered(&r, "to-recognize", Some(list.as_bytes()))?;
            assert_eq!(
                Record::read(&raw, 4096, None)?.validate().is_ok(),
                valid,
                "{kind}: {list:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn geometry_and_text_lines_stay_associated() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = example("recognized-full")?;
    let r = read(&bytes)?;
    assert!(r.validate()?);
    assert!(!r.known()); // Existing engine callers still select only text records.
    assert_eq!(r.text()?, None);
    let line = r
        .parts
        .iter()
        .find(|p| p.name == "lines")
        .ok_or("missing lines")?
        .bytes;
    assert_eq!(
        &line[..32],
        &[
            0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1,
            0, 0, 0
        ]
    );
    for confidence in [
        0.0_f32,
        -0.0,
        1.0,
        -0.1,
        1.1,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ] {
        let mut changed = line.to_vec();
        changed[32..].copy_from_slice(&confidence.to_le_bytes());
        let raw = altered(&r, "lines", Some(&changed))?;
        assert_eq!(
            Record::read(&raw, 4096, None)?.validate().is_ok(),
            confidence.is_finite() && (0.0..=1.0).contains(&confidence)
        );
    }
    for (text, valid) in [
        ("", false),
        ("one", false),
        ("one\r\n", false),
        ("one\ntwo\n", false),
        ("\n", true),
        ("one\n", true),
    ] {
        let raw = altered(&r, "text", Some(text.as_bytes()))?;
        assert_eq!(
            Record::read(&raw, 4096, None)?.validate().is_ok(),
            valid,
            "{text:?}"
        );
    }
    let empty = Record::read(&altered(&r, "text", Some(b""))?, 4096, None)?
        .bytes
        .to_vec();
    let raw = altered(&Record::read(&empty, 4096, None)?, "lines", Some(b""))?;
    assert!(Record::read(&raw, 4096, None)?.validate()?);
    Ok(())
}

#[test]
fn makers_pages_and_unknown_parts_are_kind_specific() -> Result<(), Box<dyn std::error::Error>> {
    for name in ["recognized-full", "drawn-full"] {
        let bytes = example(name)?;
        let r = read(&bytes)?;
        let key = |given, maker, bounds, form| Key {
            fingerprint: checksum(b"example content"),
            kind: r.kind,
            form,
            given,
            maker,
            bounds,
        };
        for (given, valid) in if r.kind == "drawn" {
            vec![
                (&b"0"[..], false),
                (b"01", false),
                (b"1\n", false),
                (b"184467440737095516160", true),
            ]
        } else {
            vec![
                (&b""[..], false),
                (&[0; 31], false),
                (&[0; 32], true),
                (&[0; 33], false),
            ]
        } {
            let raw = encode(&key(given, r.maker, r.bounds, 1), &r.parts)?;
            assert_eq!(Record::read(&raw, 4096, None)?.validate().is_ok(), valid);
        }
        for bounds in [
            b"pixels=01".as_slice(),
            b"pixels=1;time=1",
            b"",
            b"pixels=-1",
            b"pixels=100",
            b"file-bytes=100;memory-bytes=100;pixels=100",
        ] {
            let raw = encode(&key(r.given, r.maker, bounds, 1), &r.parts)?;
            assert_eq!(
                Record::read(&raw, 4096, None)?.validate().is_ok(),
                bounds == r.bounds
            );
        }
        for maker in [b"".as_slice(), b"\xff", b"render ", b"ppocr6-small"] {
            let raw = encode(&key(r.given, maker, r.bounds, 1), &r.parts)?;
            assert!(Record::read(&raw, 4096, None)?.validate().is_err());
        }
        let raw = altered(&r, "z-future", Some(b"\xff\0"))?;
        let changed = Record::read(&raw, 4096, None)?;
        assert!(changed.validate()?);
        assert!(!changed.known_part("z-future"));
        assert!(!changed.known_part("field-title"));
        // Form 2 of `recognized` is the cheap reading (README); a later form stays opaque.
        let raw = encode(
            &key(b"opaque", b"\xff", b"\xff", 3),
            &[Part {
                name: "lines",
                bytes: b"\xff",
            }],
        )?;
        assert!(!Record::read(&raw, 4096, None)?.validate()?);
    }
    Ok(())
}

#[test]
fn stored_scans_examples_match_their_descriptions() -> Result<(), Box<dyn std::error::Error>> {
    for (name, kind, outcome, payload) in [
        ("recognized-full", "recognized", "full", Some("text")),
        ("recognized-no-text", "recognized", "no-text", None),
        ("recognized-died", "recognized", "died", None),
        ("drawn-full", "drawn", "full", Some("pixels")),
        ("drawn-pictures-full", "drawn", "full", Some("pixels")),
        ("drawn-over", "drawn", "over pixels", None),
        ("drawn-failed", "drawn", "failed decode", None),
        ("drawn-died", "drawn", "died", None),
        ("text-to-recognize-full", "text", "full", Some("text")),
        ("text-to-recognize-no-text", "text", "no-text", None),
    ] {
        let bytes = example(name)?;
        let r = read(&bytes)?;
        assert!(r.validate()?, "{name}");
        assert_eq!(
            (r.kind, r.form, r.fingerprint),
            (kind, 1, checksum(b"example content").as_slice())
        );
        let part = |name| r.parts.iter().find(|p| p.name == name).map(|p| p.bytes);
        assert_eq!(part("outcome"), Some(outcome.as_bytes()));
        if let Some(payload) = payload {
            assert!(part(payload).is_some());
        }
        let said = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples")
                .join(format!("{name}.txt")),
        )?;
        assert!(
            said.contains(&format!("outcome {outcome}"))
                || said.contains(&format!("Outcome {outcome}"))
        );
        let raw = encode(
            &Key {
                fingerprint: r.fingerprint.try_into()?,
                kind: r.kind,
                form: r.form,
                given: r.given,
                maker: r.maker,
                bounds: r.bounds,
            },
            &r.parts,
        )?;
        assert_eq!(raw, r.bytes);
    }
    Ok(())
}

/// A `text` record whose maker holds " + " is not in form, with or without a `pixels` bound
/// (an earlier program's composition); a composition is kind `composed`: its `given` the
/// SHA-256 of its `sources`, its bounds `chars` alone, its maker four stages.
#[test]
fn a_text_maker_holding_plus_is_not_in_form() -> Result<(), Box<dyn std::error::Error>> {
    use jsr_record::{Composed, PageSource, Sources};
    let bytes = example("recognized-full")?;
    let recognized = read(&bytes)?;
    let model = std::str::from_utf8(recognized.maker)?;
    let earlier = format!("pdf 3 + render 1 + {model}");
    let parts = [
        Part {
            name: "outcome",
            bytes: b"no-text",
        },
        Part {
            name: "to-recognize",
            bytes: b"1\n",
        },
    ];
    for (maker, bounds, valid) in [
        ("pdf 3", "chars=10;file-bytes=100;memory-bytes=100", true),
        (
            earlier.as_str(),
            "chars=10;file-bytes=100;memory-bytes=100;pixels=100",
            false,
        ),
        (
            earlier.as_str(),
            "chars=10;file-bytes=100;memory-bytes=100",
            false,
        ),
        ("pdf 3 + anything", "chars=10", false),
    ] {
        let bytes = encode(
            &Key {
                fingerprint: [0; 32],
                kind: "text",
                form: 1,
                given: b"",
                maker: maker.as_bytes(),
                bounds: bounds.as_bytes(),
            },
            &parts,
        )?;
        assert_eq!(
            Record::read(&bytes, 4096, None)?.validate().is_ok(),
            valid,
            "{maker} {bounds}"
        );
    }
    for name in [
        "not-in-form-text-composed",
        "not-in-form-text-composed-cut-pixels",
    ] {
        assert!(read(&example(name)?)?.validate().is_err(), "{name}");
    }
    // The kind `composed`.
    let sources = Sources {
        reader: [9; 32],
        pages: vec![
            ("1".into(), PageSource::Pixels([4; 32])),
            ("2".into(), PageSource::OverPixels),
            ("3".into(), PageSource::Died),
            ("4".into(), PageSource::Failed("decode".into())),
        ],
        cheap: false,
    };
    let maker = Composed::new("pdf 3", "render 1", model);
    let composed_parts = std::collections::BTreeMap::from([
        ("outcome".to_string(), b"no-text".to_vec()),
        ("to-recognize".to_string(), b"1\n2\n3\n4\n".to_vec()),
    ]);
    let bytes = maker.encode([0; 32], 10, &sources, &composed_parts)?;
    let r = Record::read(&bytes, 4096, None)?;
    assert!(r.validate()? && r.known());
    let c = r.composition()?.ok_or("composition")?;
    assert_eq!(
        (c.maker, c.chars, c.sources.clone()),
        (maker.clone(), 10, sources.clone())
    );
    assert_eq!(r.bounds, b"chars=10");
    assert_eq!(r.given, checksum(sources.to_string().as_bytes()));
    assert_eq!(
        sources.to_string(),
        format!(
            "reader {}\n1 pixels {}\n2 over pixels\n3 died\n4 failed decode\n",
            "09".repeat(32),
            "04".repeat(32)
        )
    );
    assert_eq!(
        Sources::parse(sources.to_string().as_bytes()),
        Ok(sources.clone())
    );
    // A changed `sources` part, other bounds, a maker without its composing version.
    let changed = altered(&r, "sources", Some(b"reader 00\n"))?;
    assert!(Record::read(&changed, 4096, None)?.validate().is_err());
    for (given, maker_text, bounds) in [
        (r.given, r.maker, &b"chars=10;pixels=5"[..]),
        (r.given, r.maker, b""),
        (&[0u8; 32][..], r.maker, b"chars=10"),
        (r.given, earlier.as_bytes(), b"chars=10"),
    ] {
        let bytes = encode(
            &Key {
                fingerprint: [0; 32],
                kind: "composed",
                form: 1,
                given,
                maker: maker_text,
                bounds,
            },
            &r.parts,
        )?;
        assert!(Record::read(&bytes, 4096, None)?.validate().is_err());
    }
    for text in [
        "",
        "reader 00\n",
        "reader 0909\n",
        "1 died\n",
        &format!("reader {}\n2 died\n1 died\n", "09".repeat(32)),
        &format!("reader {}\n1 died", "09".repeat(32)),
        &format!("reader {}\n01 died\n", "09".repeat(32)),
        &format!("reader {}\n1 failed \n", "09".repeat(32)),
        &format!("reader {}\n1 pixels {}\n", "09".repeat(32), "0A".repeat(32)),
    ] {
        assert!(Sources::parse(text.as_bytes()).is_err(), "{text:?}");
    }
    // Another composing version is not judged and not read.
    let later = Composed {
        compose: "2".into(),
        ..maker
    };
    let bytes = later.encode([0; 32], 10, &sources, &composed_parts)?;
    let r = Record::read(&bytes, 4096, None)?;
    assert!(!r.validate()? && !r.known() && r.composition()?.is_none());
    assert_eq!(r.text()?, None);
    Ok(())
}

#[test]
fn render_dpi_notes_are_versioned_canonical_and_only_full() -> Result<(), Box<dyn std::error::Error>>
{
    let bytes = example("drawn-full")?;
    let r = read(&bytes)?;
    for maker in [
        "render 1",
        "pictures 1",
        "pictures 2",
        "render 2",
        "render 3",
    ] {
        for notes in [
            b"dpi 150".as_slice(),
            b"dpi 299",
            b"dpi 149",
            b"dpi 300",
            b"dpi 0150",
            b"dpi 200\n",
            b"dpi +200",
            b"",
            b"\xff",
        ] {
            for full in [true, false] {
                let parts = if full {
                    vec![
                        Part {
                            name: "notes",
                            bytes: notes,
                        },
                        Part {
                            name: "outcome",
                            bytes: b"full",
                        },
                        *r.parts
                            .iter()
                            .find(|p| p.name == "pixels")
                            .ok_or("missing pixels")?,
                    ]
                } else {
                    vec![
                        Part {
                            name: "notes",
                            bytes: notes,
                        },
                        Part {
                            name: "outcome",
                            bytes: b"over pixels",
                        },
                    ]
                };
                let raw = encode(
                    &Key {
                        fingerprint: r.fingerprint.try_into()?,
                        kind: "drawn",
                        form: 1,
                        given: b"1",
                        maker: maker.as_bytes(),
                        bounds: r.bounds,
                    },
                    &parts,
                )?;
                let candidate = Record::read(&raw, 4096, None)?;
                let defines_dpi = matches!(maker, "render 2" | "render 3");
                assert_eq!(candidate.known_part("notes"), defines_dpi);
                assert_eq!(
                    candidate.validate().is_ok(),
                    !defines_dpi || full && matches!(notes, b"dpi 150" | b"dpi 299"),
                    "{maker}: {notes:?}, full={full}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn typed_page_records_read_the_stored_examples_and_write_their_bytes()
-> Result<(), Box<dyn std::error::Error>> {
    use jsr_record::{Bounds, Drawing, Recognition};
    let pixels = |r: &Record<'_>| -> Result<[u8; 32], Box<dyn std::error::Error>> {
        let hex = r
            .parts
            .iter()
            .find(|p| p.name == "pixels")
            .ok_or("pixels")?;
        let mut out = [0; 32];
        for (o, pair) in out.iter_mut().zip(hex.bytes.chunks(2)) {
            *o = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
        }
        Ok(out)
    };
    let bounds = Bounds::parse("file-bytes=100;memory-bytes=100;pixels=100");
    for (name, maker, expected) in [
        ("drawn-full", "render 1", None),
        ("drawn-pictures-full", "pictures 1", None),
        ("drawn-over", "render 1", Some(Drawing::OverPixels)),
        ("drawn-died", "render 1", Some(Drawing::Died)),
        (
            "drawn-failed",
            "pictures 1",
            Some(Drawing::Failed("decode".into())),
        ),
    ] {
        let bytes = example(name)?;
        let r = read(&bytes)?;
        let drawn = r.drawn()?.ok_or("not a drawn record")?;
        let expected = match expected {
            Some(drawing) => drawing,
            None => Drawing::Full {
                pixels: pixels(&r)?,
                dpi: None,
            },
        };
        assert_eq!(
            (
                drawn.page.as_str(),
                drawn.maker.as_str(),
                &drawn.bounds,
                &drawn.drawing
            ),
            ("2", maker, &bounds, &expected),
            "{name}"
        );
        assert!(r.recognized()?.is_none());
        assert_eq!(drawn.encode(r.fingerprint.try_into()?)?, r.bytes, "{name}");
    }
    for (name, outcome) in [
        ("recognized-full", Recognition::Full),
        ("recognized-no-text", Recognition::NoText),
        ("recognized-died", Recognition::Died),
    ] {
        let bytes = example(name)?;
        let r = read(&bytes)?;
        let recognized = r.recognized()?.ok_or("not a recognized record")?;
        assert_eq!(recognized.outcome, outcome, "{name}");
        assert_eq!(recognized.pixels, r.given, "{name}");
        assert_eq!(recognized.maker.as_bytes(), r.maker, "{name}");
        assert!(r.drawn()?.is_none());
        let part = |n| {
            r.parts
                .iter()
                .find(|p| p.name == n)
                .map_or(&[][..], |p| p.bytes)
        };
        let text = std::str::from_utf8(part("text"))?;
        // The writer writes no notes (the stored full example has one, for people).
        assert_eq!(
            recognized.encode(r.fingerprint.try_into()?, text, part("lines"))?,
            altered(&r, "notes", None)?,
            "{name}"
        );
    }
    // A fitted drawing's dpi is its note, written back as it was read.
    let bytes = example("drawn-full")?;
    let r = read(&bytes)?;
    let fitted = jsr_record::Drawn {
        maker: "render 2".into(),
        drawing: Drawing::Full {
            pixels: pixels(&r)?,
            dpi: Some(200),
        },
        ..r.drawn()?.ok_or("drawn")?
    };
    let raw = fitted.encode(r.fingerprint.try_into()?)?;
    let back = Record::read(&raw, raw.len(), None)?;
    assert_eq!(
        back.parts
            .iter()
            .find(|p| p.name == "notes")
            .map(|p| p.bytes),
        Some(&b"dpi 200"[..])
    );
    assert_eq!(back.drawn()?, Some(fitted));
    for (notes, dpi) in [
        ("", Ok(None)),
        ("dpi 150", Ok(Some(150))),
        ("dpi 299", Ok(Some(299))),
    ] {
        assert_eq!(Drawing::dpi_note(notes).map_err(|e| e.0), dpi);
    }
    for notes in [
        "dpi 149",
        "dpi 300",
        "dpi 0150",
        "dpi +20",
        "dpi 200\n",
        "200",
    ] {
        assert!(Drawing::dpi_note(notes).is_err(), "{notes}");
    }
    // Damage is refused before any view is reached.
    let bytes = example("damaged-recognized")?;
    assert!(read(&bytes).is_err());
    let bytes = example("not-in-form-drawn-page")?;
    assert!(read(&bytes)?.drawn().is_err());
    Ok(())
}

#[test]
fn bounds_parse_and_write_as_stored() -> Result<(), Box<dyn std::error::Error>> {
    use jsr_record::Bounds;
    // Pairs: the last numbered value of a name counts; pieces without '=' are left out.
    let b = Bounds::parse("pixels=5;x;chars=3;pixels=7;pixels=a");
    assert_eq!(b.to_string(), "pixels=5;chars=3;pixels=7;pixels=a");
    assert_eq!(
        (b.number("pixels"), b.number("chars"), b.number("x")),
        (Some(7), Some(3), None)
    );
    assert!(Bounds::parse("chars=3;pixels=7").within(&b));
    assert!(!Bounds::parse("chars=4").within(&b));
    assert!(!Bounds::parse("memory-bytes=1").within(&b));
    assert!(Bounds::parse("chars=x").within(&Bounds::default()));
    assert_eq!(b.only(&["chars"]).to_string(), "chars=3");
    assert_eq!(
        Bounds::parse("z=1;a=2;z=3")
            .with(&Bounds::parse("a=9;m=4"))
            .to_string(),
        "a=9;m=4;z=3"
    );
    Ok(())
}
