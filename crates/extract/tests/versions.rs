//! Recorded probes bind reader output (including structure) to its declared version.
use jsr_extract::{Kind, Limits, extract};
use jsr_record::{Key, Part, Record, encode, marks_text};
#[test]
fn reader_versions_name_their_readings() -> Result<(), Box<dyn std::error::Error>> {
    for (kind, file) in [
        (Kind::Pdf, "pdf.pdf"),
        (Kind::Docx, "docx.docx"),
        (Kind::Xlsx, "xlsx.xlsx"),
        (Kind::Pptx, "pptx.pptx"),
        (Kind::Text, "text.txt"),
        (Kind::Html, "html.html"),
        (Kind::Epub, "epub.epub"),
        (Kind::Odt, "odt.fodt"),
        (Kind::Ods, "ods.fods"),
        (Kind::Odp, "odp.fodp"),
        (Kind::Rtf, "rtf.rtf"),
    ] {
        check_reading(kind, file)?;
    }
    Ok(())
}

#[test]
fn binary_versions_name_their_readings() -> Result<(), Box<dyn std::error::Error>> {
    let failures: Vec<_> = [
        (Kind::Doc, "doc.doc"),
        (Kind::Xls, "xls.xls"),
        (Kind::Ppt, "ppt.ppt"),
    ]
    .into_iter()
    .filter_map(|(kind, file)| check_reading(kind, file).err().map(|e| e.to_string()))
    .collect();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n").into())
    }
}

#[test]
fn office_routes_name_their_readings() -> Result<(), Box<dyn std::error::Error>> {
    for (kind, file) in [
        (Kind::Docx, "embed-ole-doc.docx"),
        (Kind::Docx, "embed-ole-xls.docx"),
        (Kind::Docx, "embed-ole-book.docx"),
        (Kind::Docx, "embed-ole-ppt.docx"),
        (Kind::Docx, "embed-package-docx.docx"),
        (Kind::Docx, "embed-package-xlsx.docx"),
        (Kind::Docx, "embed-package-pptx.docx"),
        (Kind::Docx, "embed-package-encrypted.docx"),
        (Kind::Docx, "embed-native-txt.docx"),
        (Kind::Docx, "embed-native-doc-misnamed.docx"),
        (Kind::Docx, "embed-native-pdf.docx"),
        (Kind::Docx, "embed-contents-pdf.docx"),
        (Kind::Docx, "embed-ooxml-part.docx"),
        (Kind::Docx, "embed-alt-html.docx"),
        (Kind::Docx, "embed-alt-rtf.docx"),
        (Kind::Docx, "embed-alt-text.docx"),
        (Kind::Odt, "embed-odf-doc.odt"),
        (Kind::Odt, "embed-odf-chart.odt"),
        (Kind::Ppt, "embed-blip.ppt"),
    ] {
        check_reading(kind, file)?;
    }
    Ok(())
}

fn check_reading(kind: Kind, file: &str) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let recorded_version = kind.version();
    #[cfg(feature = "planted")]
    let recorded_version = if kind == Kind::Odt
        && std::env::var("JSR_PLANT").as_deref() == Ok("shared-odt-only-version-changed")
    {
        "2"
    } else {
        recorded_version
    };
    #[cfg(feature = "planted")]
    let recorded_version = if kind == Kind::Html
        && std::env::var("JSR_PLANT").as_deref() == Ok("shared-html-only-version-changed")
    {
        "2"
    } else {
        recorded_version
    };
    #[cfg(feature = "planted")]
    let raised_doc =
        kind == Kind::Doc && std::env::var("JSR_PLANT").as_deref() == Ok("cfb-change-one-maker");
    #[cfg(feature = "planted")]
    let recorded_version = if raised_doc { "3" } else { recorded_version };
    let name = file
        .strip_prefix("embed-")
        .and_then(|s| s.rsplit_once('.'))
        .map(|(s, _)| s);
    let expected = std::fs::read(root.join("readings").join(match name {
        Some(name) => format!("{}-{recorded_version}-{name}.rec", kind.name()),
        None => format!("{}-{recorded_version}.rec", kind.name()),
    }))
    .map_err(|e| format!("{} version has no recorded reading: {e}", kind.name()))?;
    let got = extract(&root.join("data").join(file), &Limits::default()).map_err(|e| e.reason)?;
    let mut parts = Vec::new();
    let marks = marks_text(&got.marks);
    let notes = got.warnings.join("\n");
    if let Some(a) = &got.author {
        parts.push(Part {
            name: "field-author",
            bytes: a.as_bytes(),
        });
    }
    if let Some(t) = &got.title {
        parts.push(Part {
            name: "field-title",
            bytes: t.as_bytes(),
        });
    }
    if !marks.is_empty() {
        parts.push(Part {
            name: "marks",
            bytes: marks.as_bytes(),
        });
    }
    parts.push(Part {
        name: "notes",
        bytes: notes.as_bytes(),
    });
    parts.push(Part {
        name: "outcome",
        bytes: got.outcome.as_bytes(),
    });
    if got.outcome == "full" || got.outcome.starts_with("cut ") {
        parts.push(Part {
            name: "text",
            bytes: got.text.as_bytes(),
        });
    }
    let maker = kind.maker();
    let recorded_maker = Record::read(&expected, expected.len(), None)?.maker;
    let pinned_maker = std::str::from_utf8(recorded_maker)?.to_owned();
    // An evidence suffix (`-e<n>`, top-level readings only) names no change of text,
    // outcome, fields or marks: the base reading is the embedded identity.
    let current_base = maker.split("-r").next().unwrap_or(&maker);
    let current_base = current_base.split("-e").next().unwrap_or(current_base);
    // Nor does `-c<n>` of a web page: more pages are read, none reads otherwise.
    let current_base = current_base.split("-c").next().unwrap_or(current_base);
    let probe_base = pinned_maker.split("-r").next().unwrap_or(&pinned_maker);
    // The exact digest is checked against live base makers in the composition tests.
    // A reachable reader bump does not change the host's base reading.
    let maker = if current_base == probe_base {
        &pinned_maker
    } else {
        &maker
    };
    let bytes = encode(
        &Key {
            fingerprint: [0; 32],
            kind: "text",
            form: 1,
            given: b"",
            maker: maker.as_bytes(),
            bounds: b"chars=10485760;file-bytes=104857600;memory-bytes=536870912",
        },
        &parts,
    )?;
    #[cfg(feature = "planted")]
    let expected = if kind == Kind::Html
        && std::env::var("JSR_PLANT").as_deref() == Ok("shared-html-only-version-changed")
    {
        // Simulate updating only HTML's version and oracle. EPUB must still reject the
        // same shared text change. This oracle derives from the old record, not the reader.
        let old = Record::read(&expected, expected.len(), None)?;
        let mut changed = old.text()?.ok_or("HTML probe has no text")?.to_owned();
        changed.push_str(" changed");
        let parts: Vec<_> = old
            .parts
            .iter()
            .map(|p| Part {
                name: p.name,
                bytes: if p.name == "text" {
                    changed.as_bytes()
                } else {
                    p.bytes
                },
            })
            .collect();
        encode(
            &Key {
                fingerprint: [0; 32],
                kind: "text",
                form: 1,
                given: b"",
                maker: b"html 3",
                bounds: old.bounds,
            },
            &parts,
        )?
    } else {
        expected
    };
    #[cfg(feature = "planted")]
    let expected = if kind == Kind::Odt
        && std::env::var("JSR_PLANT").as_deref() == Ok("shared-odt-only-version-changed")
    {
        // The shared walker drops one of the three explicit spaces; only ODT's
        // maker and oracle have been raised. ODS and ODP must independently fail.
        let old = Record::read(&expected, expected.len(), None)?;
        let changed = old
            .text()?
            .ok_or("ODT probe has no text")?
            .replace("   ", "  ");
        let parts: Vec<_> = old
            .parts
            .iter()
            .map(|p| Part {
                name: p.name,
                bytes: if p.name == "text" {
                    changed.as_bytes()
                } else {
                    p.bytes
                },
            })
            .collect();
        encode(
            &Key {
                fingerprint: [0; 32],
                kind: "text",
                form: 1,
                given: b"",
                maker: maker.as_bytes(),
                bounds: old.bounds,
            },
            &parts,
        )?
    } else {
        expected
    };
    #[cfg(feature = "planted")]
    let expected = if raised_doc {
        // This save updates Word's probe only. Excel and PowerPoint still use their unchanged probes.
        let old = Record::read(&expected, expected.len(), None)?;
        let text =
            old.text()?
                .ok_or("Word probe has no text")?
                .replacen("Probe Title", "probe Title", 1);
        let parts: Vec<_> = old
            .parts
            .iter()
            .map(|p| Part {
                name: p.name,
                bytes: match p.name {
                    "field-title" => b"probe Title",
                    "text" => text.as_bytes(),
                    _ => p.bytes,
                },
            })
            .collect();
        encode(
            &Key {
                fingerprint: [0; 32],
                kind: "text",
                form: 1,
                given: b"",
                maker: maker.as_bytes(),
                bounds: old.bounds,
            },
            &parts,
        )?
    } else {
        expected
    };
    let old = Record::read(&expected, expected.len(), None)?;
    old.text()?;
    if bytes != expected {
        return Err(format!(
            "{} version not raised: recorded text/outcome/fields/marks changed",
            kind.name()
        )
        .into());
    }
    Ok(())
}

#[test]
fn legacy_office_aliases_read_supported_content() -> Result<(), Box<dyn std::error::Error>> {
    for (kind, input, expected) in [
        (
            Kind::Doc,
            b" \r\n{\\rtf1 Word probe with literal %PDF-}".as_slice(),
            "Word probe with literal %PDF-",
        ),
        (
            Kind::Xls,
            b"<html><p>Sheet probe with literal %PDF-</p></html>".as_slice(),
            "Sheet probe with literal %PDF-",
        ),
    ] {
        let path =
            std::env::temp_dir().join(format!("jsr-legacy-{}.{}", std::process::id(), kind.name()));
        std::fs::write(&path, input)?;
        let reading = extract(&path, &Limits::default());
        std::fs::remove_file(path)?;
        let reading = reading.map_err(|e| e.reason)?;
        assert_eq!(reading.kind, kind);
        assert_eq!(reading.text, expected);
    }
    Ok(())
}

#[test]
fn ods_version_names_its_reading() -> Result<(), Box<dyn std::error::Error>> {
    check_reading(Kind::Ods, "ods.fods")
}
#[test]
fn odp_version_names_its_reading() -> Result<(), Box<dyn std::error::Error>> {
    check_reading(Kind::Odp, "odp.fodp")
}

#[test]
fn a_silently_skipped_part_and_chars_are_both_named() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("jsr-bound-notes-{}.docx", std::process::id()));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path)?);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("word/document.xml", options)?;
    zip.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>body</w:t></w:r></w:p></w:body></w:document>"#)?;
    // Content types are listed only; their reader used to discard its bound diagnostic.
    zip.start_file("[Content_Types].xml", options)?;
    zip.write_all(&vec![b'x'; 2 * 1024 * 1024])?;
    zip.finish()?;
    let result = extract(
        &path,
        &Limits {
            max_chars: 0,
            ..Limits::default()
        },
    );
    std::fs::remove_file(path)?;
    let got = result.map_err(|e| e.reason)?;
    assert_eq!(got.outcome, "cut chars");
    assert!(got.bounds.contains(&("docx-ratio".into(), 100)));
    assert!(got.warnings.iter().any(|s| s.contains("chars")));
    assert!(got.warnings.iter().any(|s| s.contains("docx-ratio")));
    Ok(())
}

#[test]
fn office_properties_keep_text_after_their_own_bound() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{Read, Write};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    for kind in [Kind::Xlsx, Kind::Pptx] {
        let path = std::env::temp_dir().join(format!(
            "jsr-office-properties-{}.{}",
            std::process::id(),
            kind.name()
        ));
        let mut source = zip::ZipArchive::new(std::fs::File::open(root.join(format!(
            "{}.{}",
            kind.name(),
            kind.name()
        )))?)?;
        let mut target = zip::ZipWriter::new(std::fs::File::create(&path)?);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for i in 0..source.len() {
            let mut entry = source.by_index(i)?;
            target.start_file(entry.name()?, options)?;
            if entry.name()? == "docProps/core.xml" {
                target.write_all(&vec![b'x'; 2 * 1024 * 1024])?;
            } else {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                target.write_all(&bytes)?;
            }
        }
        target.finish()?;
        for chars in [1, 1000] {
            let result = extract(
                &path,
                &Limits {
                    max_chars: chars,
                    ..Limits::default()
                },
            )
            .map_err(|e| e.reason)?;
            assert_eq!(
                result.outcome,
                if chars == 1 {
                    "cut chars".into()
                } else {
                    format!("cut {}-ratio", kind.name())
                }
            );
            assert!(!result.text.is_empty());
            assert!(
                result
                    .bounds
                    .contains(&(format!("{}-ratio", kind.name()), 100))
            );
            assert!(result.warnings.iter().any(|s| s.contains("core.xml")));
            assert!(result.title.is_none() && result.author.is_none());
        }
        std::fs::remove_file(path)?;
    }
    Ok(())
}

#[test]
fn complete_slide_text_at_the_character_bound_keeps_trailing_pages()
-> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!(
        "jsr-office-exact-bound-{}.pptx",
        std::process::id()
    ));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path)?);
    let p = "http://schemas.openxmlformats.org/presentationml/2006/main";
    let a = "http://schemas.openxmlformats.org/drawingml/2006/main";
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let main = format!(
        r#"<p:presentation xmlns:p="{p}" xmlns:r="{r}"><p:sldIdLst><p:sldId r:id="a"/><p:sldId r:id="b"/><p:sldId r:id="c"/></p:sldIdLst></p:presentation>"#
    );
    let links = format!(
        r#"<Relationships><Relationship Id="a" Type="{r}/slide" Target="slides/a.xml"/><Relationship Id="b" Type="{r}/slide" Target="slides/b.xml"/><Relationship Id="c" Type="{r}/slide" Target="slides/c.xml"/></Relationships>"#
    );
    let first = format!(
        r#"<p:sld xmlns:p="{p}" xmlns:a="{a}"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>éTitle</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
    );
    let empty = format!(r#"<p:sld xmlns:p="{p}"/>"#);
    for (name, xml) in [
        ("ppt/presentation.xml", main),
        ("ppt/_rels/presentation.xml.rels", links),
        ("ppt/slides/a.xml", first),
        ("ppt/slides/b.xml", empty.clone()),
        ("ppt/slides/c.xml", empty),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(xml.as_bytes())?;
    }
    zip.finish()?;
    let full = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(full.text, "éTitle\n");
    let exact = extract(
        &path,
        &Limits {
            max_chars: full.text.chars().count(),
            ..Limits::default()
        },
    )
    .map_err(|e| e.reason)?;
    std::fs::remove_file(path)?;
    assert_eq!(exact, full);
    assert_eq!(
        full.marks
            .iter()
            .filter_map(|m| match m.kind {
                jsr_record::MarkKind::Page(n) => Some((m.offset, n)),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![(0, 1), (8, 2), (8, 3)]
    );
    Ok(())
}

#[test]
fn extreme_number_formats_carry_reader_bounds() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{Read, Write};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/xlsx.xlsx");
    for (suffix, code, name, value) in [
        (
            "bytes",
            format!("0.{}", "0".repeat(10000)),
            "xlsx-format-bytes",
            4096,
        ),
        (
            "digits",
            format!("0.{}", "0".repeat(101)),
            "xlsx-format-digits",
            100,
        ),
    ] {
        let path = std::env::temp_dir().join(format!(
            "jsr-office-format-{}-{suffix}.xlsx",
            std::process::id()
        ));
        let mut source = zip::ZipArchive::new(std::fs::File::open(&root)?)?;
        let mut target = zip::ZipWriter::new(std::fs::File::create(&path)?);
        for i in 0..source.len() {
            let mut entry = source.by_index(i)?;
            target.start_file(entry.name()?, zip::write::SimpleFileOptions::default())?;
            if entry.name()? == "xl/styles.xml" {
                write!(
                    target,
                    "<styleSheet><numFmts><numFmt numFmtId=\"164\" formatCode=\"{code}\"/></numFmts><cellXfs><xf numFmtId=\"164\"/></cellXfs></styleSheet>"
                )?;
            } else {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                target.write_all(&bytes)?;
            }
        }
        target.finish()?;
        let result = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
        std::fs::remove_file(path)?;
        assert_eq!(result.outcome, format!("over {name}"));
        assert!(result.bounds.contains(&(name.into(), value)));
    }
    Ok(())
}

/// Evidence travels only with a top-level reading. Its suffix leaves the embedded identity
/// (`Kind::embedded`, which the container makers' closure names) as it was; a PDF revision
/// changes both, unless only a top-level reading changes (revision 10, `EMBEDDED_REVISION`).
#[test]
fn evidence_is_kept_only_by_a_top_level_reading() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    assert_eq!(Kind::Pdf.version(), "4");
    assert_eq!(Kind::Pdf.embedded(), "pdf 4.8");
    assert_eq!(jsr_pdf::EMBEDDED_REVISION, "8");
    assert_eq!(
        Kind::Pdf.maker(),
        format!("pdf 4-e{}.{}", jsr_record::EVIDENCE, jsr_pdf::REVISION)
    );
    // What a top-level reading says beyond its text: an empty PDF page, hidden Word text. The
    // same files inside a container keep neither, and a file with neither has no part.
    let read = |path: &std::path::Path| extract(path, &Limits::default()).map_err(|e| e.reason);
    for file in ["pdf.pdf", "docx.docx", "embed-native-pdf.docx", "zip.zip"] {
        assert_eq!(
            read(&root.join("data").join(file))?.evidence,
            None,
            "{file}"
        );
    }
    let dir = std::env::temp_dir().join(format!("jsr-evidence-levels-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let blank: &[u8] = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
        2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
        3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>\nendobj\n\
        trailer\n<< /Root 1 0 R >>\n";
    let zipped = |members: &[(&str, &[u8])]| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in members {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
            std::io::Write::write_all(&mut zip, bytes)?;
        }
        Ok(zip.finish()?.into_inner())
    };
    let word = zipped(&[
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        (
            "word/document.xml",
            br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>Gone</w:t></w:r></w:p></w:body></w:document>"#,
        ),
    ])?;
    let both = zipped(&[("blank.pdf", blank), ("gone.docx", &word)])?;
    for (name, bytes, want) in [
        ("blank.pdf", blank, Some((vec![1], 0))),
        ("gone.docx", &word, Some((vec![], 1))),
        ("both.zip", &both, None),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        let got = read(&path)?;
        let found = match &got.evidence {
            Some(part) => {
                let stored = if got.outcome == "full" { &got.text } else { "" };
                let e = jsr_record::Evidence::parse(part, stored)?.ok_or("this version")?;
                Some((e.bare, e.hidden.len()))
            }
            None => None,
        };
        assert_eq!(found, want, "{name}: {:?}", got.text);
    }
    std::fs::remove_dir_all(&dir)?;
    // Every host and container maker: the closure of embedded identities changed since the
    // program before evidence (15b847a, `-r95301216`) with the PDF revision (`pdf 4.5`; 4 made
    // it `-r0f393e39`, 5 made it `-rc4d83819`), and with the structured readers (`csv 1`, `tsv 1`,
    // `json 1`, `jsonl 1`, container base versions `mail/mbox/zip 5`, `msg 2` -> `-r4750cd19`),
    // and with the SQLite reader (`sqlite 1`, container base versions `mail/mbox/zip 6`, `msg 3`
    // -> `-r0e10d449`), then code, text and whole-name routes (mail/mbox/zip 7, msg 4,
    // `code 2` -> `-rb82d61e8`), then without the SQLite reader and with JSON and JSON lines
    // read as plain text (`json 2`, mail/mbox/zip 8, msg 5 -> `-re14f927c`), then with PDF
    // revision 6 (`pdf 4.6` -> `-r98771dc1`) and TeX accent revision 7 (`pdf 4.7` ->
    // `-r691e4444`), then XLSX 3 and PPTX 3 (`-r7a0be622`). The 28-reader closure adds
    // five everyday kinds, DOCX 4, PDF 4.8 and the new recursive container versions, then
    // calendar, contact, notebook and web archive 3 (`-rf84c74b2` -> `-rbb621140`), then
    // calendar, contact and notebook 4 (`-rf13d83e7`), then CSV 2 (`-r5d438cfd`).
    for kind in [
        Kind::Docx,
        Kind::Zip,
        Kind::Mail,
        Kind::Msg,
        Kind::Mbox,
        Kind::Doc,
        Kind::Xls,
        Kind::Ppt,
        Kind::Xlsx,
        Kind::Pptx,
        Kind::Odt,
        Kind::Ods,
        Kind::Odp,
    ] {
        // Word, Excel and PowerPoint files' top-level readings name the evidence version, and
        // Excel's the revision of its sheet claims (`.1`: the sheet a viewer opens is not
        // claimed).
        let suffix = match kind {
            Kind::Xlsx => "-e5.1-d2-l2".to_owned(),
            Kind::Zip => "-l1".to_owned(),
            Kind::Xls => "-d2-l2".to_owned(),
            Kind::Ods => "-e5-s1-l2".to_owned(),
            Kind::Pptx | Kind::Docx => "-e5.1".to_owned(),
            _ if kind.evidence() => format!("-e{}", jsr_record::EVIDENCE),
            _ => String::new(),
        };
        assert_eq!(
            kind.maker(),
            format!("{} {}-r5d438cfd{suffix}", kind.name(), kind.version())
        );
    }
    Ok(())
}

/// The caption of a chosen form option is read only in a top-level PDF: the same PDF inside
/// a zip reads as before (`pdf 4.8`), so containers and Office files are not read again.
#[test]
fn a_chosen_form_caption_is_read_only_in_a_top_level_pdf() -> Result<(), Box<dyn std::error::Error>>
{
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /F 4 /FT /Ch /T (ReturnPoint) \
         /Opt [[(B17) (River Landing)] [(C29) (East Sister)]] /V (C29) >>",
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    for (i, o) in objects.iter().enumerate() {
        pdf.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    pdf.extend(b"trailer\n<< /Root 1 0 R >>\n");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("form.pdf", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, &pdf)?;
    let zipped = zip.finish()?.into_inner();
    let dir = std::env::temp_dir().join(format!("jsr-pdf-caption-levels-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let read = |name: &str, bytes: &[u8]| -> Result<String, Box<dyn std::error::Error>> {
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        Ok(extract(&path, &Limits::default())
            .map_err(|e| e.reason)?
            .text)
    };
    let top = read("form.pdf", &pdf)?;
    let inside = read("forms.zip", &zipped)?;
    std::fs::remove_dir_all(&dir)?;
    assert!(
        top.contains("ReturnPoint: C29") && top.contains("↳ ReturnPoint: East Sister"),
        "{top:?}"
    );
    assert!(inside.contains("ReturnPoint: C29"), "{inside:?}");
    assert!(!inside.contains("East Sister"), "{inside:?}");
    Ok(())
}

/// Letter-spaced words are joined only in a top-level PDF: inside a zip the PDF reads as
/// before (`pdf 4.8`), so containers and Office files are not read again.
#[test]
fn letter_spaced_words_are_joined_only_in_a_top_level_pdf() -> Result<(), Box<dyn std::error::Error>>
{
    let content = "BT /F1 24 Tf 4 Tc 72 700 Td (DESIGN AND ACCESS) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_string(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len() + 1
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    for (i, o) in objects.iter().enumerate() {
        pdf.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    pdf.extend(b"trailer\n<< /Root 1 0 R >>\n");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("title.pdf", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, &pdf)?;
    let zipped = zip.finish()?.into_inner();
    let dir = std::env::temp_dir().join(format!("jsr-pdf-tracking-levels-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let read = |name: &str, bytes: &[u8]| -> Result<String, Box<dyn std::error::Error>> {
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        Ok(extract(&path, &Limits::default())
            .map_err(|e| e.reason)?
            .text)
    };
    let top = read("title.pdf", &pdf)?;
    let inside = read("titles.zip", &zipped)?;
    std::fs::remove_dir_all(&dir)?;
    assert!(top.contains("DESIGN AND ACCESS"), "{top:?}");
    assert!(
        inside.contains("D E S I G N A N D A C C E S S"),
        "{inside:?}"
    );
    Ok(())
}

/// A question of a Word form whose answer cell is still empty (a header cell no value below
/// repeats) is kept in a top-level Word file; inside a zip the file reads as before (`docx 4`).
#[test]
fn a_form_question_without_an_answer_is_kept_in_a_top_level_word_file()
-> Result<(), Box<dyn std::error::Error>> {
    let cell = |t: &str| format!("<w:tc><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>");
    let row = |cells: &[&str]| {
        format!(
            "<w:tr>{}</w:tr>",
            cells.iter().map(|c| cell(c)).collect::<String>()
        )
    };
    let body = format!(
        "<w:tbl>{}{}</w:tbl><w:tbl>{}{}</w:tbl>",
        row(&["4. GEOGRAPHY Which towns will the provision cover?"]),
        row(&[""]),
        row(&["Name", "Telephone", "Reason for leaving"]),
        row(&["Orchid Vale", "202-555-0118", ""]),
    );
    let document = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let zipped = |members: &[(&str, &[u8])]| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in members {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
            std::io::Write::write_all(&mut zip, bytes)?;
        }
        Ok(zip.finish()?.into_inner())
    };
    let word = zipped(&[
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        ("word/document.xml", document.as_bytes()),
    ])?;
    let archive = zipped(&[("form.docx", &word)])?;
    let dir = std::env::temp_dir().join(format!("jsr-word-headers-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let read = |name: &str, bytes: &[u8]| -> Result<String, Box<dyn std::error::Error>> {
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        Ok(extract(&path, &Limits::default())
            .map_err(|e| e.reason)?
            .text)
    };
    let top = read("form.docx", &word)?;
    let inside = read("forms.zip", &archive)?;
    std::fs::remove_dir_all(&dir)?;
    assert!(top.contains("4. GEOGRAPHY Which towns"), "{top:?}");
    assert!(top.contains("Reason for leaving"), "{top:?}");
    // Answered columns read as before, once each.
    assert_eq!(top.matches("Telephone").count(), 1, "{top:?}");
    assert!(
        top.contains("Orchid Vale, Telephone = 202-555-0118"),
        "{top:?}"
    );
    assert!(!inside.contains("GEOGRAPHY"), "{inside:?}");
    assert!(
        inside.contains("Orchid Vale, Telephone = 202-555-0118"),
        "{inside:?}"
    );
    Ok(())
}

#[test]
fn workbook_and_deck_titles_precede_the_body() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    for (file, title, first) in [
        ("xlsx.xlsx", "Workbook title", "First"),
        ("pptx.pptx", "Deck title", "Before"),
    ] {
        let d = extract(&root.join(file), &Limits::default()).map_err(|e| e.reason)?;
        assert_eq!(d.title.as_deref(), Some(title));
        assert!(
            d.text.starts_with(&format!("{title}\n{first}\n")),
            "{file}: {}",
            d.text
        );
        assert_eq!(d.marks[0].offset, title.len() + 1);
        let cut = extract(
            &root.join(file),
            &Limits {
                max_chars: 4,
                ..Limits::default()
            },
        )
        .map_err(|e| e.reason)?;
        assert_eq!(cut.text, &title[..4]);
        assert!(cut.outcome.starts_with("cut "));
    }
    Ok(())
}

/// Excel's built-in date formats read as dates only in a workbook read on its own: the same
/// workbook inside a zip reads as before (serial numbers), so containers are not read again.
#[test]
fn built_in_dates_read_as_dates_only_in_a_top_level_workbook()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("jsr-sheet-dates-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for name in ["builtin-dates.xlsx", "builtin-dates.xls"] {
        let workbook = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/data")
                .join(name),
        )?;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        std::io::Write::write_all(&mut zip, &workbook)?;
        let archive = zip.finish()?.into_inner();
        let read = |file: &str, bytes: &[u8]| -> Result<String, Box<dyn std::error::Error>> {
            let path = dir.join(file);
            std::fs::write(&path, bytes)?;
            Ok(extract(&path, &Limits::default())
                .map_err(|e| e.reason)?
                .text)
        };
        let top = read(name, &workbook)?;
        let inside = read("sheets.zip", &archive)?;
        // A date cell, a plain number, a date with time and a time.
        assert!(
            top.contains("liable from\t2018-04-01\t43191\t2018-04-01 18:00\t09:00"),
            "{name}: {top:?}"
        );
        assert!(
            inside.contains("liable from\t43191\t43191\t43191.75\t0.375"),
            "{name}: {inside:?}"
        );
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

/// A header or footer that only numbers the pages ("Page &P", LibreOffice's default) is left
/// out of a workbook read on its own; one with words of its own stays. Inside a zip the
/// workbook reads as before.
#[test]
fn a_footer_that_only_numbers_pages_is_left_out_of_a_top_level_workbook()
-> Result<(), Box<dyn std::error::Error>> {
    let zipped = |members: &[(&str, &[u8])]| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in members {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
            std::io::Write::write_all(&mut zip, bytes)?;
        }
        Ok(zip.finish()?.into_inner())
    };
    let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Miete</t></is></c></row></sheetData><headerFooter><oddHeader>&amp;C&amp;"Times New Roman,Regular"&amp;12&amp;A</oddHeader><oddFooter>&amp;C&amp;"Times New Roman,Regular"&amp;12Page &amp;P</oddFooter><evenHeader>&amp;RKassenbuch &amp;P</evenHeader><evenFooter>&amp;LSeite &amp;P von &amp;N</evenFooter><firstFooter>&amp;CVertraulich</firstFooter></headerFooter></worksheet>"#;
    let book = zipped(&[
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Haushalt" sheetId="1" r:id="s1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="s1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ])?;
    let archive = zipped(&[("book.xlsx", &book)])?;
    let dir = std::env::temp_dir().join(format!("jsr-sheet-footer-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let read = |name: &str, bytes: &[u8]| -> Result<String, Box<dyn std::error::Error>> {
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        Ok(extract(&path, &Limits::default())
            .map_err(|e| e.reason)?
            .text)
    };
    let top = read("book.xlsx", &book)?;
    let inside = read("books.zip", &archive)?;
    std::fs::remove_dir_all(&dir)?;
    let lines = |t: &str| t.lines().map(str::to_owned).collect::<Vec<_>>();
    assert!(!lines(&top).iter().any(|l| l == "Page"), "{top:?}");
    assert!(!top.contains("Seite"), "{top:?}");
    assert!(
        top.contains("Kassenbuch") && top.contains("Vertraulich"),
        "{top:?}"
    );
    assert!(top.contains("Miete"), "{top:?}");
    assert!(lines(&inside).iter().any(|l| l == "Page"), "{inside:?}");
    assert!(inside.contains("Seite  von"), "{inside:?}");
    Ok(())
}

const ODS_NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0""#;

/// Reads a flat spreadsheet on its own and inside a zip.
fn ods_top_and_inside(
    name: &str,
    sheet: &str,
) -> Result<(jsr_extract::Extracted, String), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("jsr-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file(
        format!("{name}.fods"),
        zip::write::SimpleFileOptions::default(),
    )?;
    std::io::Write::write_all(&mut zip, sheet.as_bytes())?;
    let archive = zip.finish()?.into_inner();
    let top_path = dir.join(format!("{name}.fods"));
    std::fs::write(&top_path, sheet)?;
    let zip_path = dir.join(format!("{name}.zip"));
    std::fs::write(&zip_path, archive)?;
    let top = extract(&top_path, &Limits::default()).map_err(|e| e.reason)?;
    let inside = extract(&zip_path, &Limits::default())
        .map_err(|e| e.reason)?
        .text;
    std::fs::remove_dir_all(&dir)?;
    Ok((top, inside))
}

/// A sheet with more rows than the reader once held as XML nodes is read to its last row
/// when read on its own. Inside a zip it reads as before, cut at the node bound.
#[test]
fn a_large_sheet_read_on_its_own_is_read_to_its_last_row() -> Result<(), Box<dyn std::error::Error>>
{
    let rows: String = (1..=140_000)
        .map(|i| format!("<table:table-row><table:table-cell><text:p>Posten {i}</text:p></table:table-cell></table:table-row>"))
        .collect();
    let sheet = format!(
        "<office:document {ODS_NS}><office:body><office:spreadsheet><table:table table:name=\"Inventar\">{rows}</table:table></office:spreadsheet></office:body></office:document>"
    );
    let (top, inside) = ods_top_and_inside("large-sheet", &sheet)?;
    assert!(
        top.text.contains("\nPosten 140000\n"),
        "{}",
        &top.text[top.text.len().saturating_sub(200)..]
    );
    assert!(!top.truncated, "{:?}", top.bounds);
    assert!(inside.contains("\nPosten 1\n"));
    assert!(!inside.contains("Posten 140000"));
    Ok(())
}

/// LibreOffice's default footer ("Page <page number>") is left out of a spreadsheet read on its
/// own; a footer with words of its own stays. Inside a zip the sheet reads as before.
#[test]
fn an_ods_footer_that_only_numbers_pages_is_left_out_of_a_top_level_sheet()
-> Result<(), Box<dyn std::error::Error>> {
    let sheet = format!(
        "<office:document {ODS_NS}><office:master-styles>\
         <style:master-page style:name=\"Default\"><style:header><text:p><text:sheet-name>???</text:sheet-name></text:p></style:header>\
         <style:footer><text:p>Page <text:page-number>1</text:page-number></text:p></style:footer></style:master-page>\
         <style:master-page style:name=\"Report\"><style:footer><style:region-left><text:p>Seite <text:page-number>1</text:page-number> von <text:page-count>2</text:page-count></text:p></style:region-left></style:footer>\
         <style:footer-left><text:p>Kassenbuch <text:page-number>1</text:page-number></text:p></style:footer-left></style:master-page>\
         </office:master-styles><office:body><office:spreadsheet><table:table table:name=\"Haushalt\"><table:table-row><table:table-cell><text:p>Miete</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document>"
    );
    let (top, inside) = ods_top_and_inside("footer-sheet", &sheet)?;
    assert_eq!(top.text, "Haushalt\nMiete\nKassenbuch\n");
    assert!(inside.contains("\nPage\nSeite von\n"), "{inside:?}");
    Ok(())
}

/// A Russian note saved in Windows-1251 and a German one saved as UTF-16 without a mark are
/// read as written when read on their own. Inside a zip they read as before.
#[test]
fn a_cyrillic_or_unmarked_utf16_text_is_read_on_its_own() -> Result<(), Box<dyn std::error::Error>>
{
    let russian = "Уважаемый Иван Петрович, отопление в квартире не работает уже неделю.";
    let cp1251: Vec<u8> = russian
        .chars()
        .map(|c| match c {
            'А'..='я' => (c as u32 - 'А' as u32 + 0xC0) as u8,
            c => c as u8,
        })
        .collect();
    let german = "Grüße aus Köln,\r\nJürgen\r\n";
    let utf16: Vec<u8> = german.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let dir = std::env::temp_dir().join(format!("jsr-text-guess-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for (name, bytes, words) in [
        ("brief.txt", &cp1251, "отопление в квартире"),
        ("gruss.txt", &utf16, "Grüße aus Köln"),
    ] {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        std::io::Write::write_all(&mut zip, bytes)?;
        let archive = zip.finish()?.into_inner();
        let top_path = dir.join(name);
        std::fs::write(&top_path, bytes)?;
        let zip_path = dir.join(format!("{name}.zip"));
        std::fs::write(&zip_path, archive)?;
        let top = extract(&top_path, &Limits::default())
            .map_err(|e| e.reason)?
            .text;
        let inside = extract(&zip_path, &Limits::default())
            .map_err(|e| e.reason)?
            .text;
        assert!(top.contains(words), "{name}: {top:?}");
        assert!(!inside.contains(words), "{name}: {inside:?}");
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

/// An electronic invoice read on its own reads like an invoice (`text 4`); attached or in an
/// archive it reads as before, as its XML (`text 2`), so no container is read again.
#[test]
fn an_invoice_reads_like_one_only_on_its_own() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let xml = std::fs::read(root.join("../office/tests/data/xrechnung-cii.xml"))?;
    let dir = std::env::temp_dir().join(format!("jsr-invoice-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let top_path = dir.join("export.xml");
    std::fs::write(&top_path, &xml)?;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("export.xml", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, &xml)?;
    let zip_path = dir.join("export.zip");
    std::fs::write(&zip_path, zip.finish()?.into_inner())?;
    let top = extract(&top_path, &Limits::default()).map_err(|e| e.reason)?;
    let inside = extract(&zip_path, &Limits::default()).map_err(|e| e.reason)?;
    std::fs::remove_dir_all(&dir)?;
    assert!(
        top.text.contains("\nZu zahlen: 986,31 EUR\n"),
        "{:?}",
        top.text
    );
    assert_eq!(
        top.title.as_deref(),
        Some("Rechnung 2023-11-0042 · Elektro Sommer KG")
    );
    assert!(
        inside.text.contains("<ram:DuePayableAmount>986.31"),
        "{:?}",
        inside.text
    );
    assert!(!inside.text.contains("Zu zahlen"), "{:?}", inside.text);
    assert_eq!(Kind::Text.maker(), "text 4");
    assert_eq!(Kind::Text.embedded(), "text 2");
    assert_eq!(Kind::Code.maker(), "code 3");
    Ok(())
}

/// A PDF inside an archive keeps the reading its maker names: Hebrew words as they stand there.
#[test]
fn right_to_left_lines_are_rearranged_only_in_a_top_level_pdf()
-> Result<(), Box<dyn std::error::Error>> {
    // The letters of one word, written from right to left, each placed on its own.
    let content = "BT /H 20 Tf 1 0 0 1 130 700 Tm (a) Tj 1 0 0 1 119 700 Tm (b) Tj \
        1 0 0 1 108 700 Tm (c) Tj ET";
    let cmap = "begincmap 1 begincodespacerange <00> <FF> endcodespacerange \
        1 beginbfrange <61> <63> <05D0> endbfrange endcmap";
    let stream = |s: &str| format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len() + 1);
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /Resources << /Font << /H 5 0 R >> >> /Contents 4 0 R >>"
            .to_string(),
        stream(content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 6 0 R >>".to_string(),
        stream(cmap),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    for (i, o) in objects.iter().enumerate() {
        pdf.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    pdf.extend(b"trailer\n<< /Root 1 0 R >>\n");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("word.pdf", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, &pdf)?;
    let zipped = zip.finish()?.into_inner();
    let dir = std::env::temp_dir().join(format!("jsr-pdf-rtl-levels-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let read = |name: &str, bytes: &[u8]| -> Result<String, Box<dyn std::error::Error>> {
        let path = dir.join(name);
        std::fs::write(&path, bytes)?;
        Ok(extract(&path, &Limits::default())
            .map_err(|e| e.reason)?
            .text)
    };
    let top = read("word.pdf", &pdf)?;
    let inside = read("words.zip", &zipped)?;
    std::fs::remove_dir_all(&dir)?;
    assert!(top.contains("אבג"), "{top:?}");
    assert!(!inside.contains("אבג"), "{inside:?}");
    Ok(())
}
