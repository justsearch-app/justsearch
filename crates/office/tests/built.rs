//! .docx files built here with a zip writer: body, heading style, table, footnote, damage.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn docx(parts: &[(&str, String)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, body) in parts {
        z.start_file(*name, opt).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn sample() -> Vec<u8> {
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
      <Relationship Id="r2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
    </Relationships>"#;
    let doc_rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="s" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
      <Relationship Id="f" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>
    </Relationships>"#;
    let styles = format!(
        r#"<w:styles {W}><w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/></w:style></w:styles>"#
    );
    let notes = format!(
        r#"<w:footnotes {W}><w:footnote w:id="1"><w:p><w:r><w:t>A note.</w:t></w:r></w:p></w:footnote></w:footnotes>"#
    );
    let body = format!(
        r#"<w:document {W}><w:body>
        <w:p><w:pPr><w:pStyle w:val="H1"/></w:pPr><w:r><w:t>Chapter One</w:t></w:r></w:p>
        <w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:r><w:t>world</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>
        <w:p><w:del><w:r><w:delText>removed</w:delText></w:r></w:del></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Age</w:t></w:r></w:p></w:tc></w:tr>
        <w:tr><w:tc><w:p><w:r><w:t>Ada</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>36</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
        </w:body></w:document>"#
    );
    let core = r#"<cp:coreProperties xmlns:cp="x" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>The Title</dc:title><dc:creator>Ada</dc:creator></cp:coreProperties>"#;
    docx(&[
        ("_rels/.rels", rels.into()),
        ("word/_rels/document.xml.rels", doc_rels.into()),
        ("word/document.xml", body),
        ("word/styles.xml", styles),
        ("word/footnotes.xml", notes),
        ("docProps/core.xml", core.into()),
        ("word/embeddings/sheet.xlsx", "PK".into()),
    ])
}

#[test]
fn text_structure_and_properties() {
    let d = jsr_office::read(Cursor::new(sample()), &jsr_office::Limits::default()).unwrap();
    assert_eq!(d.title.as_deref(), Some("The Title"));
    assert_eq!(d.author.as_deref(), Some("Ada"));
    assert_eq!(
        d.text,
        "The Title\n\n# Chapter One\n\nHello world[1]\n\nName = Ada\nAda, Age = 36\n\n[1] A note."
    );
    assert_eq!(d.embedded.len(), 1);
    assert_eq!(d.embedded[0].name, "word/embeddings/sheet.xlsx");
}

#[test]
fn output_cap_marks_truncated() {
    let limits = jsr_office::Limits {
        max_chars: 12,
        ..jsr_office::Limits::default()
    };
    let d = jsr_office::read(Cursor::new(sample()), &limits).unwrap();
    assert!(d.truncated);
    assert_eq!(d.text.chars().count(), 12);
}

#[test]
fn not_a_zip_or_no_document() {
    assert!(matches!(
        jsr_office::read(
            Cursor::new(b"hello".to_vec()),
            &jsr_office::Limits::default()
        ),
        Err(jsr_office::Error::NotDocx(_))
    ));
    let empty = docx(&[("a.txt", "x".into())]);
    assert!(matches!(
        jsr_office::read(Cursor::new(empty), &jsr_office::Limits::default()),
        Err(jsr_office::Error::NotDocx(_))
    ));
}

#[test]
fn cut_or_changed_files_end_without_a_panic() {
    let b = sample();
    for cut in (0..b.len()).step_by(5) {
        let _ = jsr_office::read(
            Cursor::new(b[..cut].to_vec()),
            &jsr_office::Limits::default(),
        );
    }
    for k in (0..b.len()).step_by(3) {
        let mut c = b.clone();
        c[k] ^= 0x41;
        let _ = jsr_office::read(Cursor::new(c), &jsr_office::Limits::default());
    }
}
