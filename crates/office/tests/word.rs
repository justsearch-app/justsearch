//! A Word file as a document: headings, lists, tables and emphasis as they were written, and
//! nothing of what the search knows of it lost.
use jsr_office::Limits;
use jsr_office::form::{self, BOLD, Form, ITALIC, Left, Shape};
use std::collections::HashSet;
use std::io::{Cursor, Write};

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
const STYLES: &str = r#"<w:style w:type="paragraph" w:styleId="H2"><w:name w:val="heading 2"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style>"#;
const LISTS: &str = r#"<w:abstractNum w:abstractNumId="0">
<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="(%1)"/></w:lvl></w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>"#;

fn file(body: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let rel = |id, kind, to| {
        format!(
            "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{to}\"/>"
        )
    };
    let rels = |inner: String| {
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{inner}</Relationships>"
        )
    };
    for (name, text) in [
        (
            "_rels/.rels",
            rels(rel("a", "officeDocument", "word/document.xml")),
        ),
        (
            "word/_rels/document.xml.rels",
            rels(rel("a", "styles", "styles.xml") + &rel("b", "numbering", "numbering.xml")),
        ),
        (
            "word/styles.xml",
            format!("<w:styles {W}>{STYLES}</w:styles>"),
        ),
        (
            "word/numbering.xml",
            format!("<w:numbering {W}>{LISTS}</w:numbering>"),
        ),
        (
            "word/document.xml",
            format!("<w:document {W}><w:body>{body}</w:body></w:document>"),
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(text.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}
fn read(body: &str) -> Result<Form, Box<dyn std::error::Error>> {
    let form = form::word(Cursor::new(file(body)?), &Limits::default());
    Ok(form.map_err(|e| format!("{e:?}"))?)
}
fn p(inner: &str) -> String {
    format!("<w:p>{inner}</w:p>")
}
fn r(text: &str, look: &str) -> String {
    format!("<w:r><w:rPr>{look}</w:rPr><w:t xml:space=\"preserve\">{text}</w:t></w:r>")
}
fn plain(form: &Form) -> Vec<(&Shape, u8, String)> {
    let words = |b: &form::Block| b.spans.iter().map(|s| s.text.as_str()).collect();
    form.blocks
        .iter()
        .map(|b| (&b.shape, b.level, words(b)))
        .collect()
}

#[test]
fn headings_and_emphasis_look_as_they_were_written() -> Result<(), Box<dyn std::error::Error>> {
    let long = "Ordinary words of a letter that go on for a while. ".repeat(4);
    let body = [
        p(&r("Large by hand", "<w:sz w:val=\"40\"/>")),
        p(&("<w:pPr><w:pStyle w:val=\"H2\"/></w:pPr>".to_owned() + &r("By its style", ""))),
        p(&(r("One ", "")
            + &r("bold", "<w:b/>")
            + &r(" and ", "")
            + &r("leaning", "<w:i/>")
            + &r(" and strong", "<w:rStyle w:val=\"Strong\"/>")
            + &r(" not", "<w:b w:val=\"0\"/>"))),
        p(&r(&long, "")),
    ];
    let form = read(&body.concat())?;
    let shapes: Vec<_> = plain(&form).into_iter().map(|b| b.0.clone()).collect();
    assert_eq!(
        shapes,
        [
            Shape::Heading(1),
            Shape::Heading(2),
            Shape::Paragraph,
            Shape::Paragraph
        ]
    );
    let looks: Vec<_> = form.blocks[2]
        .spans
        .iter()
        .map(|s| (s.text.as_str(), s.style))
        .collect();
    assert_eq!(
        looks,
        [
            ("One ", 0),
            ("bold", BOLD),
            (" and ", 0),
            ("leaning", ITALIC),
            (" and strong", BOLD),
            (" not", 0)
        ]
    );
    Ok(())
}

#[test]
fn a_list_keeps_its_numbers_and_its_depth() -> Result<(), Box<dyn std::error::Error>> {
    let item = |num: u8, depth: u8, text: &str| {
        p(&format!(
            "<w:pPr><w:numPr><w:ilvl w:val=\"{depth}\"/><w:numId w:val=\"{num}\"/></w:numPr></w:pPr>{}",
            r(text, "")
        ))
    };
    let form = read(
        &[
            item(1, 0, "First"),
            item(1, 1, "Within"),
            item(1, 0, "Second"),
            item(2, 0, "Clause"),
        ]
        .concat(),
    )?;
    assert_eq!(
        plain(&form),
        [
            (&Shape::Item(Some(1)), 0, "First".into()),
            (&Shape::Item(None), 1, "Within".into()),
            (&Shape::Item(Some(2)), 0, "Second".into()),
            (&Shape::Paragraph, 0, "(a) Clause".into()),
        ]
    );
    Ok(())
}

#[test]
fn a_table_stays_a_table_and_a_frame_around_text_does_not() -> Result<(), Box<dyn std::error::Error>>
{
    let cell = |inner: &str| format!("<w:tc>{inner}</w:tc>");
    let row = |cells: &str| format!("<w:tr>{cells}</w:tr>");
    let wide = "<w:tc><w:tcPr><w:gridSpan w:val=\"2\"/></w:tcPr>".to_owned()
        + &p(&r("Total 420", ""))
        + "</w:tc>";
    let body = format!(
        "<w:tbl>{}{}{}</w:tbl><w:tbl>{}</w:tbl>",
        row(&(cell(&p(&r("Item", "<w:b/>"))) + &cell(&p(&r("Amount", "<w:b/>"))))),
        row(&(cell(&(p(&r("Rent", "")) + &p(&r("monthly", "")))) + &cell(&p(&r("380", ""))))),
        row(&wide),
        row(&cell(&(p(&r("Framed one", "")) + &p(&r("Framed two", ""))))),
    );
    let form = read(&body)?;
    let Shape::Table { head, rows, .. } = &form.blocks[0].shape else {
        return Err(format!("no table: {:?}", form.blocks).into());
    };
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| c.iter().map(|s| s.text.as_str()).collect())
                .collect()
        })
        .collect();
    assert!(head);
    assert_eq!(
        rows,
        [
            ["Item", "Amount"],
            ["Rent\nmonthly", "380"],
            ["Total 420", ""]
        ]
    );
    assert_eq!(form.blocks[1].shape, Shape::Paragraph);
    Ok(())
}

#[test]
fn words_a_word_file_hides_stand_apart_and_are_named_so() -> Result<(), Box<dyn std::error::Error>>
{
    let form = read(&p(&(r("Seen ", "")
        + &r("hidden", "<w:vanish/>")
        + &r("words", ""))))?;
    assert_eq!(
        plain(&form),
        [
            (&Shape::Paragraph, 0, "Seen words".into()),
            (&Shape::Hidden, 0, "hidden".into())
        ]
    );
    Ok(())
}

#[test]
fn what_the_body_does_not_show_is_left_over_and_a_told_row_is_not() {
    let shown: HashSet<_> = [
        "Rent",
        "Amount in pounds",
        "380",
        "Rent agreement",
        "1First",
        "Lantern for all",
        "zebrafish",
    ]
    .iter()
    .map(|s| form::squeezed(s))
    .collect();
    let text = "Head of the page\n# Rent agreement\nRent, Amount in pounds = 380\nRent, 380\n1. First\n\n[1] A note below\nsecret foot\n[1] A note below\nLantern zebrafish for all\n";
    let hides = ["secret", "zebrafish"].map(|word| {
        let at = text.find(word).unwrap_or(0);
        at..at + word.len()
    });
    let left = |text: &str, hidden, above| Left {
        text: text.into(),
        hidden,
        above,
    };
    assert_eq!(
        form::left_out(&shown, text, &hides),
        [
            left("Head of the page", false, true),
            left("[1] A note below", false, false),
            left("foot", false, false),
            left("secret", true, false)
        ]
    );
}
