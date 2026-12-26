//! Chart caches are text owned by the drawing's sheet or slide; embedded books are ignored.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::io::{Cursor, Write};
fn package(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
const CHART: &str = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Chart title</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:ser><c:tx><c:strRef><c:f>Unread formula</c:f><c:strCache><c:pt idx="0"><c:v>Series name</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strRef><c:strCache><c:pt idx="0"><c:v>Cat é</c:v></c:pt><c:pt idx="1"><c:v>Cat β</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:formatCode>#,##0.00</c:formatCode><c:pt idx="0"><c:v>1234.5</c:v></c:pt><c:pt idx="1"><c:v>12.5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart><c:catAx><c:title><c:tx><c:rich><a:p><a:r><a:t>Axis title</a:t></a:r></a:p></c:rich></c:tx></c:title></c:catAx></c:plotArea></c:chart></c:chartSpace>"#;
const LINKS: &str = r#"<Relationships><Relationship Id="chart" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="/elsewhere/chart.xml"/><Relationship Id="bad" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="/elsewhere/bad.xml"/></Relationships>"#;
const DRAWING: &str = r#"<d xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><graphicFrame><c:chart r:id="chart"/></graphicFrame><sp><p><t>Shape after chart</t></p></sp><graphicFrame><c:chart r:id="chart"/></graphicFrame><graphicFrame><c:chart r:id="bad"/></graphicFrame></d>"#;
fn packages(chart: &str) -> [(&'static str, Vec<u8>); 2] {
    let p = r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId r:id="s"/></p:sldIdLst></p:presentation>"#;
    let slide = DRAWING
        .replacen(
            "<d ",
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
            1,
        )
        .replace("</d>", "</p:sld>");
    let pptx = package(&[
        ("ppt/presentation.xml", p),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships><Relationship Id="s" Type="x/slide" Target="slides/one.xml"/></Relationships>"#,
        ),
        ("ppt/slides/one.xml", &slide),
        ("ppt/slides/_rels/one.xml.rels", LINKS),
        ("elsewhere/chart.xml", chart),
        ("elsewhere/bad.xml", "<broken"),
    ]);
    let book = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet" r:id="s"/></sheets></workbook>"#;
    let xlsx = package(&[
        ("xl/workbook.xml", book),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="s" Type="x/worksheet" Target="worksheets/one.xml"/></Relationships>"#,
        ),
        (
            "xl/worksheets/one.xml",
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>"#,
        ),
        (
            "xl/worksheets/_rels/one.xml.rels",
            r#"<Relationships><Relationship Id="d" Type="x/drawing" Target="/drawing.xml"/></Relationships>"#,
        ),
        ("drawing.xml", DRAWING),
        ("_rels/drawing.xml.rels", LINKS),
        ("elsewhere/chart.xml", chart),
        ("elsewhere/bad.xml", "<broken"),
    ]);
    [("xlsx", xlsx), ("pptx", pptx)]
}
#[test]
fn chart_caches_follow_shapes_and_stay_in_the_slide_or_sheet() {
    for (kind, bytes) in packages(CHART) {
        let l = jsr_office::Limits::default();
        let d = if kind == "xlsx" {
            jsr_office::xlsx::read(Cursor::new(bytes), &l)
        } else {
            jsr_office::pptx::read(Cursor::new(bytes), &l)
        }
        .unwrap();
        assert_eq!(
            d.text,
            format!(
                "{}Shape after chart\nChart title\nAxis title\nSeries name\nCat é\nCat β\n1,234.50\n12.50\n",
                if kind == "xlsx" { "Sheet\n" } else { "" }
            )
        );
        assert_eq!(d.warnings.len(), 1);
        assert!(d.warnings[0].contains("elsewhere/bad.xml"));
        if kind == "pptx" {
            assert_eq!(d.marks[0].kind, jsr_record::MarkKind::Page(1));
        }
    }
}

#[test]
fn chart_format_bounds_keep_shape_text_and_both_reached_bounds() {
    for (code, name, value) in [
        (format!("0.{}", "0".repeat(5000)), "format-bytes", 4096),
        (format!("0.{}", "0".repeat(101)), "format-digits", 100),
    ] {
        let chart = CHART.replace("#,##0.00", &code);
        for (kind, bytes) in packages(&chart) {
            for max_chars in [1, 1000] {
                let l = jsr_office::Limits {
                    max_chars,
                    ..jsr_office::Limits::default()
                };
                let d = if kind == "xlsx" {
                    jsr_office::xlsx::read(Cursor::new(&bytes), &l)
                } else {
                    jsr_office::pptx::read(Cursor::new(&bytes), &l)
                }
                .unwrap();
                assert!(d.truncated);
                assert!(d.bounds.contains(&(format!("{kind}-{name}"), value)));
                assert_eq!(d.chars_cut, max_chars == 1);
                assert!(d.text.starts_with('S'));
                if max_chars == 1000 {
                    assert!(d.text.contains("Shape after chart"));
                }
            }
        }
    }
}
