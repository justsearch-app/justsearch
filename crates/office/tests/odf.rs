//! Regression cases supplementing the independently authored real-interface suite.
use jsr_office::{Limits, odp, ods, odt};
use std::io::{Cursor, Write};
const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/""#;
fn flat(kind: &str, body: &str) -> String {
    format!(
        "<office:document {NS}><office:body><office:{kind}>{body}</office:{kind}></office:body></office:document>"
    )
}
#[test]
fn zip_trailers_and_annotation_authors_do_not_own_metadata()
-> Result<(), Box<dyn std::error::Error>> {
    let xml = flat(
        "text",
        "<text:p>Body</text:p><office:annotation><dc:creator>Comment author</dc:creator><text:p>Comment</text:p></office:annotation>",
    );
    let flat_result = odt::read(Cursor::new(xml.as_bytes()), &Limits::default())?;
    assert_eq!(flat_result.text, "Body\nComment\n");
    assert_eq!(flat_result.author, None);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("content.xml", zip::write::SimpleFileOptions::default())?;
    zip.write_all(
        xml.replace("office:document", "office:document-content")
            .as_bytes(),
    )?;
    let mut bytes = zip.finish()?.into_inner();
    bytes.extend_from_slice(b"\r\n\r\n");
    let packaged = odt::read(Cursor::new(bytes), &Limits::default())?;
    assert_eq!(packaged, flat_result);
    Ok(())
}
#[test]
fn comments_discovered_in_deferred_shapes_stay_on_their_sheet()
-> Result<(), Box<dyn std::error::Error>> {
    let xml = flat(
        "spreadsheet",
        "<table:table table:name=\"First\"><draw:frame><draw:text-box><text:p>Shape<office:annotation><text:p>Nested comment</text:p></office:annotation></text:p></draw:text-box></draw:frame></table:table><table:table table:name=\"Next\"/>",
    );
    let got = ods::read(Cursor::new(xml.as_bytes()), &Limits::default())?;
    assert_eq!(got.text, "First\nShape\nNested comment\nNext\n");
    Ok(())
}
#[test]
fn empty_pages_stop_at_a_carried_page_bound_before_mark_amplification()
-> Result<(), Box<dyn std::error::Error>> {
    let xml = flat(
        "presentation",
        &format!(
            "{}<draw:page><text:p>Tail</text:p></draw:page>",
            "<draw:page/>".repeat(20_000)
        ),
    );
    let got = odp::read(Cursor::new(xml.as_bytes()), &Limits::default())?;
    assert_eq!(got.bounds, vec![("odp-pages".into(), 20_000)]);
    assert!(got.text.is_empty() && got.marks.is_empty() && got.truncated);
    Ok(())
}

fn forms(kind: &str, body: &str) -> Result<Vec<jsr_office::Document>, Box<dyn std::error::Error>> {
    forms_with_masters(kind, body, "")
}

fn forms_with_masters(
    kind: &str,
    body: &str,
    masters: &str,
) -> Result<Vec<jsr_office::Document>, Box<dyn std::error::Error>> {
    let xml = flat(kind, body).replacen("<office:body>", &format!("{masters}<office:body>"), 1).replace(
        "<office:document ",
        "<office:document xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:alien=\"urn:foreign\" ",
    );
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("content.xml", zip::write::SimpleFileOptions::default())?;
    zip.write_all(
        (xml.trim_end_matches("</office:document>").replacen(
            "<office:document ",
            "<office:document-content ",
            1,
        ) + "</office:document-content>")
            .as_bytes(),
    )?;
    let read = match kind {
        "text" => odt::read,
        "spreadsheet" => ods::read,
        _ => odp::read,
    };
    Ok(vec![
        read(Cursor::new(xml.into_bytes()), &Limits::default())?,
        read(Cursor::new(zip.finish()?.into_inner()), &Limits::default())?,
    ])
}

#[test]
fn foreign_title_class_keeps_paragraph_text_without_heading()
-> Result<(), Box<dyn std::error::Error>> {
    for got in forms(
        "presentation",
        r#"<draw:page><alien:frame presentation:class="title"><text:p>Label<alien:span presentation:class="title"> inline</alien:span></text:p></alien:frame><draw:frame presentation:class="title"><draw:text-box><text:p>Title</text:p></draw:text-box></draw:frame></draw:page>"#,
    )? {
        assert_eq!(got.text, "Label inline\nTitle\n");
        assert_eq!(
            got.marks,
            vec![
                jsr_record::Mark {
                    offset: 0,
                    kind: jsr_record::MarkKind::Page(1)
                },
                jsr_record::Mark {
                    offset: 13,
                    kind: jsr_record::MarkKind::Heading(1)
                },
            ]
        );
    }
    Ok(())
}

#[test]
fn foreign_notes_class_does_not_select_a_notes_frame() -> Result<(), Box<dyn std::error::Error>> {
    for got in forms(
        "presentation",
        r#"<draw:page><draw:frame><text:p>Body</text:p></draw:frame><presentation:notes><alien:frame presentation:class="notes"><text:p>Foreign</text:p></alien:frame><draw:frame presentation:class="notes"><draw:text-box><text:p>Real</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>"#,
    )? {
        assert_eq!(got.text, "Body\nReal\n");
    }
    Ok(())
}

fn embedded_masters(kind: &str) -> Result<(), Box<dyn std::error::Error>> {
    let master = r#"<office:master-styles><style:master-page><style:header><text:p>Header</text:p></style:header><style:footer><text:p>Footer</text:p></style:footer></style:master-page></office:master-styles>"#;
    let nested = format!(
        "<draw:object><office:document>{master}<office:body><office:text><text:p>Embedded</text:p></office:text></office:body></office:document></draw:object>"
    );
    let body = if kind == "text" {
        format!("<text:p>Body{nested}</text:p>")
    } else {
        format!(
            "<table:table table:name=\"Sheet\"><table:table-row><table:table-cell><text:p>Body</text:p></table:table-cell></table:table-row><draw:frame>{nested}</draw:frame></table:table>"
        )
    };
    // The outer document's masters are a positive control; the package has no styles.xml.
    for got in forms_with_masters(kind, &body, master)? {
        assert_eq!(
            got.text,
            if kind == "text" {
                "Header\nBody\nFooter\n"
            } else {
                "Sheet\nBody\nHeader\nFooter\n"
            }
        );
    }
    Ok(())
}

#[test]
fn embedded_text_master_pages_stay_unread() -> Result<(), Box<dyn std::error::Error>> {
    embedded_masters("text")
}

#[test]
fn embedded_sheet_master_pages_stay_unread() -> Result<(), Box<dyn std::error::Error>> {
    embedded_masters("spreadsheet")
}

#[test]
fn shape_note_bodies_follow_each_sheets_text_in_citation_order()
-> Result<(), Box<dyn std::error::Error>> {
    let note = |citation: &str, body: &str| {
        format!(
            "<text:note><text:note-citation>{citation}</text:note-citation><text:note-body><text:p>{body}</text:p></text:note-body></text:note>"
        )
    };
    let sheet = format!(
        "<table:table table:name=\"First\"><table:table-row table:number-rows-repeated=\"2\"><table:table-cell><text:p>Cell{}</text:p><draw:frame><draw:text-box><text:p>Shape{}</text:p></draw:text-box></draw:frame></table:table-cell></table:table-row><draw:frame><draw:text-box><text:p>Tail{}</text:p></draw:text-box></draw:frame></table:table><table:table table:name=\"Next\"/>",
        note("1", "CellNote"),
        note("2", "ShapeNote"),
        note("3", "TailNote")
    );
    for got in forms("spreadsheet", &sheet)? {
        assert_eq!(
            got.text,
            "First\nCell1\nCell1\nShape2\nTail3\nCellNote\nShapeNote\nTailNote\nNext\n"
        );
    }
    let slide = format!(
        "<draw:page><draw:g><draw:frame><text:p>Shape{}</text:p></draw:frame><draw:frame><text:p>Tail{}</text:p></draw:frame></draw:g></draw:page><draw:page><text:p>Next</text:p></draw:page>",
        note("1", "ShapeNote"),
        note("2", "TailNote")
    );
    for got in forms("presentation", &slide)? {
        assert_eq!(got.text, "Shape1\nTail2\nShapeNote\nTailNote\nNext\n");
    }
    Ok(())
}
