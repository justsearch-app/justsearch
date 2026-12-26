//! What Word, Excel and PowerPoint files hide in their default view, reported as evidence
//! (`hidden` lines): files built here with a zip writer, one promise per test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)

use std::io::{Cursor, Write};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#;
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const SML: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const PML: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;

fn package(parts: &[(&str, String)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, body) in parts {
        z.start_file(*name, opt).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn rels(list: &[(&str, &str, &str)]) -> String {
    let body: String = list
        .iter()
        .map(|(id, kind, target)| {
            format!(r#"<Relationship Id="{id}" Type="{RELS}/{kind}" Target="{target}"/>"#)
        })
        .collect();
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
    )
}

/// The text of each hidden range, trimmed, with its tokens.
fn hidden(d: &jsr_office::Document) -> Vec<(String, String)> {
    // The part a reading stores says the same ranges, in form against the text.
    let said = jsr_record::Evidence {
        bare: Vec::new(),
        hidden: d.hidden.clone(),
    };
    if let Some(part) = said.encode(&d.text) {
        let read = jsr_record::Evidence::parse(&part, &d.text);
        assert_eq!(read.unwrap().unwrap().hidden, d.hidden, "{part}");
    } else {
        assert!(d.hidden.is_empty());
    }
    d.hidden
        .iter()
        .map(|h| (d.text[h.start..h.end].trim().to_owned(), h.tokens.clone()))
        .collect()
}
fn hidden_text(d: &jsr_office::Document) -> Vec<String> {
    hidden(d).into_iter().map(|(t, _)| t).collect()
}

fn docx(
    body: &str,
    styles: &str,
    more: &[(&str, String)],
    links: &[(&str, &str, &str)],
) -> jsr_office::Document {
    let mut all = vec![("s", "styles", "styles.xml")];
    all.extend_from_slice(links);
    let mut parts = vec![
        (
            "_rels/.rels",
            rels(&[("r1", "officeDocument", "word/document.xml")]),
        ),
        ("word/_rels/document.xml.rels", rels(&all)),
        (
            "word/document.xml",
            format!("<w:document {W}><w:body>{body}</w:body></w:document>"),
        ),
        (
            "word/styles.xml",
            format!("<w:styles {W}>{styles}</w:styles>"),
        ),
    ];
    parts.extend(more.iter().cloned());
    jsr_office::read(Cursor::new(package(&parts)), &jsr_office::Limits::default()).unwrap()
}
fn p(runs: &str) -> String {
    format!("<w:p>{runs}</w:p>")
}
fn r(text: &str, rpr: &str) -> String {
    format!(r#"<w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

#[test]
fn docx_vanish_resolves_through_styles_and_switches_off() {
    let styles = r#"
      <w:style w:type="paragraph" w:styleId="Quiet"><w:rPr><w:vanish/></w:rPr></w:style>
      <w:style w:type="paragraph" w:styleId="QuieterChild"><w:basedOn w:val="Quiet"/></w:style>
      <w:style w:type="paragraph" w:styleId="LoudChild"><w:basedOn w:val="Quiet"/><w:rPr><w:vanish w:val="0"/></w:rPr></w:style>
      <w:style w:type="character" w:styleId="Gone"><w:rPr><w:vanish/></w:rPr></w:style>"#;
    let body = [
        p(&(r("Seen first.", "") + &r(" Direct hidden.", "<w:vanish/>"))),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="QuieterChild"/></w:pPr>{}{}</w:p>"#,
            r("Paragraph style hidden.", ""),
            r(" Switched back on.", r#"<w:vanish w:val="false"/>"#)
        ),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="LoudChild"/></w:pPr>{}</w:p>"#,
            r("Derived style shows.", "")
        ),
        p(&r("Character style hidden.", r#"<w:rStyle w:val="Gone"/>"#)),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Quiet"/></w:pPr>{}</w:p>"#,
            r("Toggled twice.", r#"<w:rStyle w:val="Gone"/>"#)
        ),
        p(&r(
            "Direct switch wins.",
            r#"<w:rStyle w:val="Gone"/><w:vanish w:val="0"/>"#,
        )),
    ]
    .concat();
    let d = docx(&body, styles, &[], &[]);
    // The default text is unchanged: hidden words are served.
    for w in ["Direct hidden", "Toggled twice", "Switched back on"] {
        assert!(d.text.contains(w), "{}", d.text);
    }
    assert_eq!(
        hidden(&d),
        [
            ("Direct hidden.", "vanish"),
            ("Paragraph style hidden.", "vanish"),
            ("Character style hidden.", "vanish"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
}

#[test]
fn docx_default_paragraph_style_and_document_defaults_apply() {
    let styles = r#"<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="1"/></w:rPr></w:rPrDefault></w:docDefaults>
      <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:rPr><w:vanish/></w:rPr></w:style>
      <w:style w:type="paragraph" w:styleId="Body"><w:rPr><w:sz w:val="24"/></w:rPr></w:style>"#;
    let body = [
        p(&r("Normal is hidden and tiny.", "")),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Body"/></w:pPr>{}</w:p>"#,
            r("Body shows.", "")
        ),
    ]
    .concat();
    let d = docx(&body, styles, &[], &[]);
    assert_eq!(
        hidden(&d),
        vec![(
            "Normal is hidden and tiny.".to_owned(),
            "vanish,tiny".to_owned()
        )]
    );
}

#[test]
fn docx_tiny_needs_every_size_that_applies() {
    let styles = r#"<w:style w:type="character" w:styleId="Small"><w:rPr><w:sz w:val="1"/><w:szCs w:val="1"/></w:rPr></w:style>"#;
    let body = [
        p(&r("Tiny latin.", r#"<w:sz w:val="1"/>"#)),
        p(&r("صغير جدا", r#"<w:sz w:val="1"/>"#)),
        p(&r("صغير كله", r#"<w:sz w:val="1"/><w:szCs w:val="0"/>"#)),
        p(&r("Complex flagged.", r#"<w:cs/><w:sz w:val="1"/>"#)),
        p(&r("Two half points.", r#"<w:sz w:val="2"/>"#)),
        p(&r("Styled tiny.", r#"<w:rStyle w:val="Small"/>"#)),
        p(&r(
            "Direct size wins.",
            r#"<w:rStyle w:val="Small"/><w:sz w:val="22"/>"#,
        )),
    ]
    .concat();
    let d = docx(&body, styles, &[], &[]);
    assert_eq!(
        hidden(&d),
        [
            ("Tiny latin.", "tiny"),
            ("صغير كله", "tiny"),
            ("Styled tiny.", "tiny"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
}

#[test]
fn docx_white_text_only_where_nothing_lies_under_it() {
    let white = r#"<w:color w:val="FFFFFF"/>"#;
    let styles = r#"<w:style w:type="paragraph" w:styleId="Boxed"><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="1F1F1F"/></w:pPr></w:style>
      <w:style w:type="table" w:styleId="Dark"><w:tblPr/><w:tcPr><w:shd w:val="clear" w:fill="000000"/></w:tcPr></w:style>"#;
    let body = [
        p(&r("White on the page.", white)),
        p(&r("Shaded run.", &format!(r#"{white}<w:shd w:val="clear" w:fill="000000"/>"#))),
        p(&r("Highlighted run.", &format!(r#"{white}<w:highlight w:val="black"/>"#))),
        p(&r("Auto colour.", r#"<w:color w:val="auto"/>"#)),
        p(&r("Theme white.", r#"<w:color w:val="FFFFFF" w:themeColor="background1"/>"#)),
        p(&r("Outlined white.", &format!(r#"{white}<w14:textOutline w14:w="9525"/>"#))),
        format!(
            r#"<w:p><w:pPr><w:shd w:val="clear" w:fill="000000"/></w:pPr>{}</w:p>"#,
            r("Shaded paragraph.", white)
        ),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Boxed"/></w:pPr>{}</w:p>"#,
            r("Style shaded paragraph.", white)
        ),
        format!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="Dark"/></w:tblPr><w:tr><w:tc><w:tcPr><w:shd w:val="clear" w:fill="000000"/></w:tcPr>{}</w:tc></w:tr></w:tbl>"#,
            p(&r("White in a dark cell.", white))
        ),
        p(&format!(
            r#"<w:r><w:pict><v:rect fillcolor="black"><v:textbox><w:txbxContent>{}</w:txbxContent></v:textbox></v:rect></w:pict></w:r>"#,
            p(&r("White in a dark box.", white))
        )),
    ]
    .concat();
    let d = docx(&body, styles, &[], &[]);
    assert!(d.text.contains("White in a dark box."), "{}", d.text);
    assert_eq!(
        hidden(&d),
        vec![("White on the page.".to_owned(), "same-colour".to_owned())]
    );
}

#[test]
fn docx_page_background_keeps_white_text() {
    let d = docx(
        &(r#"<w:background w:color="000000"/>"#.to_owned()
            + &p(&r("White on a dark page.", r#"<w:color w:val="FFFFFF"/>"#))
            + &p(&r("Still vanished.", "<w:vanish/>"))),
        "",
        &[],
        &[],
    );
    assert_eq!(hidden_text(&d), ["Still vanished."]);
}

#[test]
fn docx_hidden_ranges_follow_tables_notes_and_headings() {
    let styles =
        r#"<w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/></w:style>"#;
    let notes = format!(
        r#"<w:footnotes {W}><w:footnote w:id="1"><w:p>{}{}</w:p></w:footnote></w:footnotes>"#,
        r("Note seen.", ""),
        r(" Note hidden.", "<w:vanish/>")
    );
    let cell = |t: &str, rpr: &str| format!("<w:tc>{}</w:tc>", p(&r(t, rpr)));
    let body = [
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="H1"/></w:pPr>{}</w:p>"#,
            r("Heading hidden", "<w:vanish/>")
        ),
        format!(
            r#"<w:p>{}<w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#,
            r("Cited", "")
        ),
        format!(
            "<w:tbl><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>",
            cell("Name", ""),
            cell("Secret column", "<w:vanish/>"),
            cell("Ada", ""),
            cell("Hidden    value", "<w:vanish/>"),
        ),
    ]
    .concat();
    let d = docx(
        &body,
        styles,
        &[("word/footnotes.xml", notes)],
        &[("f", "footnotes", "footnotes.xml")],
    );
    let got = hidden_text(&d);
    // The heading sign goes with its wholly hidden heading; table cells are normalised.
    assert_eq!(
        got,
        [
            "# Heading hidden",
            "Secret column",
            "Hidden value",
            "Note hidden."
        ],
        "{}",
        d.text
    );
}

fn xlsx(
    sheets: &[(&str, &str, String)],
    styles: &str,
    more: &[(&str, String)],
) -> jsr_office::Document {
    let mut list = String::new();
    let mut links = vec![(
        "st".to_owned(),
        "styles".to_owned(),
        "styles.xml".to_owned(),
    )];
    let mut parts = vec![
        (
            "_rels/.rels",
            rels(&[("r1", "officeDocument", "xl/workbook.xml")]),
        ),
        (
            "xl/styles.xml",
            format!(r#"<styleSheet xmlns="{SML}">{styles}</styleSheet>"#),
        ),
    ];
    let names: Vec<String> = (1..=sheets.len())
        .map(|i| format!("xl/worksheets/sheet{i}.xml"))
        .collect();
    for (i, (name, state, xml)) in sheets.iter().enumerate() {
        let state = if state.is_empty() {
            String::new()
        } else {
            format!(r#" state="{state}""#)
        };
        list += &format!(
            r#"<sheet name="{name}" sheetId="{}"{state} r:id="s{i}"/>"#,
            i + 1
        );
        links.push((
            format!("s{i}"),
            "worksheet".into(),
            format!("worksheets/sheet{}.xml", i + 1),
        ));
        parts.push((names[i].as_str(), xml.clone()));
    }
    let links: Vec<(&str, &str, &str)> = links
        .iter()
        .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
        .collect();
    parts.push(("xl/_rels/workbook.xml.rels", rels(&links)));
    parts.push((
        "xl/workbook.xml",
        format!(r#"<workbook xmlns="{SML}" xmlns:r="{RELS}"><sheets>{list}</sheets></workbook>"#),
    ));
    parts.extend(more.iter().cloned());
    jsr_office::xlsx::read(Cursor::new(package(&parts)), &jsr_office::Limits::default()).unwrap()
}
fn sheet(cols: &str, rows: &str, tail: &str) -> String {
    format!(
        r#"<worksheet xmlns="{SML}" xmlns:r="{RELS}">{cols}<sheetData>{rows}</sheetData>{tail}</worksheet>"#
    )
}
fn cell(at: &str, text: &str, style: &str) -> String {
    format!(r#"<c r="{at}" t="inlineStr"{style}><is><t>{text}</t></is></c>"#)
}

#[test]
fn xlsx_hidden_sheets_rows_and_columns() {
    let main = sheet(
        r#"<cols><col min="3" max="3" width="9" hidden="1"/><col min="5" max="5" width="0" customWidth="1"/><col min="6" max="6" width="0"/></cols>"#,
        &[
            format!(
                r#"<row r="1">{}{}{}{}{}</row>"#,
                cell("A1", "Seen A", ""),
                cell("C1", "Hidden column", ""),
                cell("D1", "Seen D", ""),
                cell("E1", "Zero width", ""),
                cell("F1", "Width without custom", "")
            ),
            format!(
                r#"<row r="2" hidden="1">{}</row>"#,
                cell("A2", "Hidden row", "")
            ),
            format!(
                r#"<row r="3" ht="0" customHeight="1">{}</row>"#,
                cell("A3", "Zero height", "")
            ),
            format!(
                r#"<row r="4" customHeight="1">{}</row>"#,
                cell("A4", "Custom height without a height", "")
            ),
            format!(
                r#"<row r="5" hidden="1">{}</row>"#,
                cell("B5", "Merged over a shown row", "")
            ),
            format!(r#"<row r="6">{}</row>"#, cell("A6", "Row six", "")),
            format!(
                r#"<row r="7">{}{}</row>"#,
                cell("C7", "First hidden", ""),
                cell("D7", "Then seen", "")
            ),
        ]
        .concat(),
        r#"<mergeCells><mergeCell ref="B5:B6"/></mergeCells>"#,
    );
    let other = |t: &str| {
        sheet(
            "",
            &format!(r#"<row r="1">{}</row>"#, cell("A1", t, "")),
            "",
        )
    };
    let d = xlsx(
        &[
            ("Main", "", main),
            ("Secret", "hidden", other("In a hidden sheet")),
            ("Deep", "veryHidden", other("In a very hidden sheet")),
            ("Shown", "visible", other("In a shown sheet")),
        ],
        "",
        &[],
    );
    assert_eq!(
        hidden(&d),
        [
            ("Hidden column", "hidden-column"),
            ("Zero width", "hidden-column"),
            ("Hidden row", "hidden-row"),
            ("Zero height", "hidden-row"),
            ("First hidden", "hidden-column"),
            // Neighbouring ranges hidden alike are one.
            (
                "Secret\nIn a hidden sheet\nDeep\nIn a very hidden sheet",
                "hidden-sheet",
            ),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned())),
        "{}",
        d.text
    );
    // The tab of a hidden value goes with it.
    let line = |w: &str| {
        let at = d.text.find(w).unwrap();
        let start = d.text[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = d.text[at..].find('\n').map_or(d.text.len(), |i| at + i);
        let mut kept = String::new();
        let mut from = start;
        for h in d.hidden.iter().filter(|h| h.start < end && h.end > start) {
            kept += &d.text[from..h.start.max(from)];
            from = h.end.min(end);
        }
        kept + &d.text[from..end]
    };
    assert_eq!(line("Seen A"), "Seen A\tSeen D\tWidth without custom");
    assert_eq!(line("Then seen"), "Then seen");
}

/// Excel makes no same-colour claim: what colour a cell shows depends on number formats,
/// conditional formats, themes and style defaults, which the reader does not model. The text is
/// kept whatever its font and fill.
fn no_claim(d: &jsr_office::Document) {
    assert!(d.hidden.is_empty(), "{:?}\n{}", d.hidden, d.text);
}

#[test]
fn xlsx_cell_colours_make_no_claim() {
    let styles = r#"<fonts count="5"><font><sz val="11"/></font><font><color rgb="FFFFFFFF"/></font><font><color rgb="FFC00000"/></font><font><color theme="0"/></font><font><color rgb="FFFFFFFF" tint="-0.5"/></font></fonts>
      <fills count="5"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFC00000"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FF404040"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor theme="1"/></patternFill></fill></fills>
      <cellXfs count="7"><xf fontId="0" fillId="0"/><xf fontId="1" fillId="0"/><xf fontId="2" fillId="2"/><xf fontId="1" fillId="3"/><xf fontId="3" fillId="0"/><xf fontId="4" fillId="0"/><xf fontId="2" fillId="4"/></cellXfs>
      <dxfs count="1"><dxf><font><color rgb="FF000000"/></font></dxf></dxfs>"#;
    let rows = |cells: &[(&str, &str)]| {
        cells
            .iter()
            .enumerate()
            .map(|(i, (t, s))| {
                format!(
                    r#"<row r="{}">{}</row>"#,
                    i + 1,
                    cell(&format!("A{}", i + 1), t, &format!(r#" s="{s}""#))
                )
            })
            .collect::<String>()
    };
    let main = sheet(
        "",
        &rows(&[
            ("Plain", "0"),
            ("White on no fill", "1"),
            ("Red on red", "2"),
            ("White on dark grey", "3"),
            ("Theme colour", "4"),
            ("Tinted white", "5"),
            ("Red on a theme fill", "6"),
        ]),
        "",
    );
    let formatted = sheet(
        "",
        &rows(&[("White under a rule", "1")]),
        r#"<conditionalFormatting sqref="Z9"><cfRule type="expression" dxfId="0" priority="1"><formula>TRUE</formula></cfRule></conditionalFormatting>"#,
    );
    let tabled = sheet(
        "",
        &rows(&[("White in a table", "1")]),
        r#"<tableParts count="1"><tablePart r:id="t1"/></tableParts>"#,
    );
    let pictured = sheet(
        "",
        &rows(&[("White on a picture", "1")]),
        r#"<picture r:id="p1"/>"#,
    );
    let d = xlsx(
        &[
            ("Main", "", main),
            ("Formatted", "", formatted),
            ("Tabled", "", tabled),
            ("Pictured", "", pictured),
        ],
        styles,
        &[],
    );
    no_claim(&d);
    for t in ["White on no fill", "Red on red", "White in a table"] {
        assert!(d.text.contains(t), "{}", d.text);
    }
}

#[test]
fn xlsx_rich_text_colours_make_no_claim() {
    let path = |f: &str| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(f)
    };
    let read = |f: &str| jsr_office::xlsx::read_path(&path(f), &jsr_office::Limits::default());
    // White bold cells on no fill. In rich-label.xlsx A3 is a shared string of a black run
    // "WEST" and a white run "EAST"; in white-label.xlsx it is plain "WEST". Both keep it.
    let rich = read("rich-label.xlsx").unwrap();
    assert!(rich.text.contains("WESTEAST\tAmount"), "{}", rich.text);
    no_claim(&rich);
    let white = read("white-label.xlsx").unwrap();
    assert!(white.text.contains("WEST\tAmount"), "{}", white.text);
    no_claim(&white);
    // Inline rich text, white throughout or in part: kept.
    let styles = r#"<fonts count="2"><font><sz val="11"/></font><font><color rgb="FFFFFFFF"/></font></fonts>
      <fills count="1"><fill><patternFill patternType="none"/></fill></fills>
      <cellXfs count="2"><xf fontId="0" fillId="0"/><xf fontId="1" fillId="0"/></cellXfs>"#;
    let white_run = |t: &str| format!(r#"<r><rPr><color rgb="FFFFFFFF"/></rPr><t>{t}</t></r>"#);
    let rows = [
        ("0", white_run("All white ") + &white_run("runs")),
        (
            "1",
            "<r><t>Bare run </t></r>".to_owned() + &white_run("and white"),
        ),
        (
            "1",
            white_run("White and ") + "<r><rPr><b/></rPr><t>bold</t></r>",
        ),
        (
            "1",
            white_run("White and ") + r#"<r><rPr><color theme="1"/></rPr><t>theme</t></r>"#,
        ),
        (
            "1",
            white_run("White and ") + r#"<r><rPr><color rgb="FF000000"/></rPr><t>black</t></r>"#,
        ),
    ]
    .iter()
    .enumerate()
    .map(|(i, (s, runs))| {
        format!(
            r#"<row r="{n}"><c r="A{n}" t="inlineStr" s="{s}"><is>{runs}</is></c></row>"#,
            n = i + 1
        )
    })
    .collect::<String>();
    let d = xlsx(&[("Main", "", sheet("", &rows, ""))], styles, &[]);
    no_claim(&d);
    assert!(d.text.contains("All white runs"), "{}", d.text);
}

#[test]
fn xlsx_comments_and_headers_are_not_in_view() {
    let main = sheet(
        "",
        &format!(r#"<row r="1">{}</row>"#, cell("A1", "Cell text", "")),
        "<headerFooter><oddHeader>&amp;CHeader words</oddHeader><oddFooter>Footer words</oddFooter></headerFooter>",
    );
    let comments = format!(
        r#"<comments xmlns="{SML}"><authors><author>A</author></authors><commentList><comment ref="A1" authorId="0"><text><r><t>Note words</t></r></text></comment></commentList></comments>"#
    );
    let d = xlsx(
        &[("Main", "", main)],
        "",
        &[
            ("xl/comments1.xml", comments),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                rels(&[("c1", "comments", "../comments1.xml")]),
            ),
        ],
    );
    assert_eq!(
        hidden(&d),
        vec![(
            "Note words\nHeader words\nFooter words".to_owned(),
            "not-in-view".to_owned()
        )],
        "{}",
        d.text
    );
}

/// A workbook whose workbook.xml is `body` with `SHEETS` replaced by a list of these sheet
/// entries (name, state), or `ENTRIES` by the entries alone; each sheet holds one cell `In <name>`, and a sheet named with a leading `-` has no
/// worksheet relationship, so the reader skips it. The names of the sheets whose cell lies in a
/// `hidden-sheet` range.
fn sheet_claims(entries: &[(&str, &str)], body: &str) -> Vec<String> {
    let mut list = String::new();
    let mut links = Vec::new();
    let mut parts = vec![(
        "_rels/.rels".to_owned(),
        rels(&[("r1", "officeDocument", "xl/workbook.xml")]),
    )];
    for (i, (name, state)) in entries.iter().enumerate() {
        list += &format!(
            r#"<sheet name="{name}" sheetId="{}" state="{state}" r:id="s{i}"/>"#,
            i + 1
        );
        if !name.starts_with('-') {
            links.push((format!("s{i}"), format!("worksheets/sheet{i}.xml")));
            parts.push((
                format!("xl/worksheets/sheet{i}.xml"),
                sheet(
                    "",
                    &format!(
                        r#"<row r="1">{}</row>"#,
                        cell("A1", &format!("In {name}"), "")
                    ),
                    "",
                ),
            ));
        }
    }
    let links: Vec<(&str, &str, &str)> = links
        .iter()
        .map(|(id, target)| (id.as_str(), "worksheet", target.as_str()))
        .collect();
    parts.push(("xl/_rels/workbook.xml.rels".to_owned(), rels(&links)));
    parts.push((
        "xl/workbook.xml".to_owned(),
        format!(
            r#"<workbook xmlns="{SML}" xmlns:r="{RELS}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:foo="http://example.invalid/foo">{}</workbook>"#,
            body.replace("SHEETS", "<sheets>ENTRIES</sheets>")
                .replace("ENTRIES", &list)
        ),
    ));
    let parts: Vec<(&str, String)> = parts.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    let d = jsr_office::xlsx::read(Cursor::new(package(&parts)), &jsr_office::Limits::default())
        .unwrap();
    hidden(&d);
    entries
        .iter()
        .filter(|(name, _)| {
            d.text.find(&format!("In {name}\n")).is_some_and(|at| {
                d.hidden
                    .iter()
                    .any(|h| h.tokens == "hidden-sheet" && h.start <= at && at < h.end)
            })
        })
        .map(|(name, _)| (*name).to_owned())
        .collect()
}
/// The probe's two sheets S0 and S1 with these states, after this view list
/// (compared with what LibreOffice Calc opens and shows).
fn probe(s0: &str, s1: &str, views: &str) -> Vec<String> {
    sheet_claims(&[("S0", s0), ("S1", s1)], &format!("{views}SHEETS"))
}
const VIEW: &str = "<bookViews><workbookView/></bookViews>";
fn active(tab: &str) -> String {
    format!(r#"<bookViews><workbookView activeTab="{tab}"/></bookViews>"#)
}

/// Without an active tab, or without views, Calc opens and shows the first sheet whatever its
/// state; every other hidden sheet stays hidden (probe r0, r1, r6, r10, r13).
#[test]
fn xlsx_the_first_sheet_shows_without_an_active_tab() {
    assert_eq!(probe("visible", "visible", VIEW), [""; 0]);
    assert_eq!(probe("hidden", "visible", VIEW), [""; 0]);
    assert_eq!(probe("hidden", "hidden", VIEW), ["S1"]);
    assert_eq!(probe("veryHidden", "visible", VIEW), [""; 0]);
    assert_eq!(probe("hidden", "visible", ""), [""; 0]);
    // Sheets are numbered by their place among all entries, those the reader skips included:
    // the first entry, not read, is the one opened.
    let entries = [("-gone", "visible"), ("A", "hidden"), ("B", "hidden")];
    assert_eq!(sheet_claims(&entries, &format!("{VIEW}SHEETS")), ["A", "B"]);
}

/// An active tab of 0 opens the first sheet (probe r2, r11).
#[test]
fn xlsx_active_tab_zero_shows_the_first_sheet() {
    assert_eq!(probe("hidden", "visible", &active("0")), [""; 0]);
    assert_eq!(probe("visible", "hidden", &active("0")), ["S1"]);
}

/// A valid active tab opens its sheet, shown whatever its state; the others hidden stay hidden
/// (probe r3, r4, r5, r7, r12).
#[test]
fn xlsx_the_sheet_at_the_active_tab_shows() {
    assert_eq!(probe("hidden", "visible", &active("1")), ["S0"]);
    assert_eq!(probe("visible", "hidden", &active("1")), [""; 0]);
    assert_eq!(probe("visible", "veryHidden", &active("1")), [""; 0]);
    assert_eq!(probe("hidden", "hidden", &active("1")), ["S0"]);
    assert_eq!(probe("hidden", "veryHidden", &active("1")), ["S0"]);
    // Leading zeros are digits.
    assert_eq!(probe("hidden", "hidden", &active("01")), ["S0"]);
    // Entries the reader skips count: activeTab 2 is the third entry, B.
    let entries = [("-gone", "visible"), ("A", "hidden"), ("B", "hidden")];
    assert_eq!(
        sheet_claims(&entries, &format!("{}SHEETS", active("2"))),
        ["A"]
    );
}

/// An active tab that is not plain digits below the number of sheets, and more than one view,
/// leave the opened sheet unmeasured: no sheet is claimed (probe r8, r9, r14; Calc opens the
/// first there).
#[test]
fn xlsx_an_unusual_active_tab_claims_no_sheet() {
    for tab in [
        "5",
        "2",
        "x",
        "-1",
        "",
        " 1",
        "1.0",
        "+1",
        "99999999999999999999999",
    ] {
        assert_eq!(probe("hidden", "visible", &active(tab)), [""; 0], "{tab}");
        assert_eq!(probe("visible", "hidden", &active(tab)), [""; 0], "{tab}");
    }
    let two =
        r#"<bookViews><workbookView activeTab="0"/><workbookView activeTab="0"/></bookViews>"#;
    assert_eq!(probe("visible", "hidden", two), [""; 0]);
}

/// Markup compatibility alternatives in workbook.xml: one holding sheets or views, at any depth
/// in its Choice or Fallback, claims no sheet; one holding
/// neither, as Excel's saved path, keeps the claims.
#[test]
fn xlsx_only_alternatives_holding_sheets_or_views_claim_no_sheet() {
    let hidden_first = |body: &str| sheet_claims(&[("S0", "hidden"), ("S1", "hidden")], body);
    let path = r#"<mc:AlternateContent><mc:Choice Requires="x15"><x15ac:absPath xmlns:x15ac="http://schemas.microsoft.com/office/spreadsheetml/2010/11/ac" url="C:\Book"/></mc:Choice></mc:AlternateContent>"#;
    assert_eq!(
        hidden_first(&format!("{path}{}SHEETS", active("0"))),
        ["S1"]
    );
    let other = r#"<mc:AlternateContent><mc:Choice Requires="foo"><foo:x/></mc:Choice><mc:Fallback><foo:y/></mc:Fallback></mc:AlternateContent>"#;
    assert_eq!(
        hidden_first(&format!("{}SHEETS{other}", active("0"))),
        ["S1"]
    );
    for body in [
        r#"<mc:AlternateContent><mc:Choice Requires="foo"><bookViews><workbookView activeTab="1"/></bookViews></mc:Choice><mc:Fallback><bookViews><workbookView activeTab="0"/></bookViews></mc:Fallback></mc:AlternateContent>SHEETS"#.to_owned(),
        format!(r#"{}SHEETS<mc:AlternateContent><mc:Choice Requires="foo"><foo:x/></mc:Choice><mc:Fallback><foo:wrap><sheet name="Fake"/></foo:wrap></mc:Fallback></mc:AlternateContent>"#, active("0")),
    ] {
        assert_eq!(hidden_first(&body), [""; 0], "{body}");
    }
}

/// The sheets and the views are read only as the root's `sheets` and `bookViews` and their
/// entries, in the SpreadsheetML namespace, with an unprefixed `activeTab`. A workbook.xml that
/// could be read otherwise claims no sheet: those elements elsewhere or in another namespace, a
/// prefixed `activeTab`, two lists.
#[test]
fn xlsx_a_workbook_read_otherwise_claims_no_sheet() {
    let hidden_first = |body: &str| sheet_claims(&[("S0", "hidden"), ("S1", "hidden")], body);
    for body in [
        format!(r#"{}<extLst><ext uri="{{1}}"><sheets><sheet name="Fake" sheetId="9" r:id="s9"/></sheets></ext></extLst>SHEETS"#, active("0")),
        r#"SHEETS<extLst><ext uri="{1}"><bookViews><workbookView activeTab="1"/></bookViews></ext></extLst>"#.to_owned(),
        format!(r#"{}SHEETS<definedNames><sheet/></definedNames>"#, active("0")),
        r#"<foo:bookViews><foo:workbookView activeTab="0"/></foo:bookViews>SHEETS"#.to_owned(),
        r#"<bookViews><foo:workbookView activeTab="0"/></bookViews>SHEETS"#.to_owned(),
        format!(r#"{}<foo:sheets/>SHEETS"#, active("0")),
        r#"<bookViews><workbookView foo:activeTab="1"/></bookViews>SHEETS"#.to_owned(),
        r#"<bookViews><workbookView foo:activeTab="1" activeTab="0"/></bookViews>SHEETS"#.to_owned(),
        format!(r#"{}<sheets/>SHEETS"#, active("0")),
        format!(r#"{}{}SHEETS"#, active("0"), active("0")),
    ] {
        assert_eq!(hidden_first(&body), [""; 0], "{body}");
    }
    // The plain reading of these entries claims S1.
    assert_eq!(hidden_first(&format!("{}SHEETS", active("0"))), ["S1"]);
    // A foreign sheet entry inside the list.
    assert_eq!(
        sheet_claims(
            &[("S0", "hidden"), ("S1", "hidden")],
            &format!(
                r#"{}<sheets><foo:sheet name="Fake"/>ENTRIES</sheets>"#,
                active("0")
            )
        ),
        [""; 0]
    );
}

const SW: i64 = 12_192_000;
const SH: i64 = 6_858_000;

fn shape(text: &str, x: i64, y: i64, extra: &str) -> String {
    shape_with(text, x, y, 2_000_000, 500_000, extra, "", "")
}
#[allow(clippy::too_many_arguments)]
fn shape_with(
    text: &str,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    cnv: &str,
    xfrm: &str,
    body: &str,
) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="9" name="Box"{cnv}/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm{xfrm}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm></p:spPr><p:txBody><a:bodyPr{body}/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"#
    )
}
fn slide(shapes: &str, attrs: &str) -> String {
    format!(r#"<p:sld {PML}{attrs}><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"#)
}
fn pptx(slides: &[String], more: &[(&str, String)]) -> jsr_office::Document {
    let mut parts = vec![(
        "_rels/.rels".to_owned(),
        rels(&[("r1", "officeDocument", "ppt/presentation.xml")]),
    )];
    let mut ids = String::new();
    let mut links = Vec::new();
    for (i, xml) in slides.iter().enumerate() {
        ids += &format!(r#"<p:sldId id="{}" r:id="s{i}"/>"#, 256 + i);
        links.push((format!("s{i}"), format!("slides/slide{}.xml", i + 1)));
        parts.push((format!("ppt/slides/slide{}.xml", i + 1), xml.clone()));
    }
    let links: Vec<(&str, &str, &str)> = links
        .iter()
        .map(|(a, b)| (a.as_str(), "slide", b.as_str()))
        .collect();
    parts.push(("ppt/_rels/presentation.xml.rels".into(), rels(&links)));
    parts.push((
        "ppt/presentation.xml".into(),
        format!(
            r#"<p:presentation {PML}><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{SW}" cy="{SH}"/></p:presentation>"#
        ),
    ));
    for (name, body) in more {
        parts.push(((*name).to_owned(), body.clone()));
    }
    let parts: Vec<(&str, String)> = parts.iter().map(|(a, b)| (a.as_str(), b.clone())).collect();
    jsr_office::pptx::read(Cursor::new(package(&parts)), &jsr_office::Limits::default()).unwrap()
}

#[test]
fn pptx_hidden_slides_shapes_notes_and_comments() {
    let group = format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="5" name="Group" hidden="1"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/><a:chOff x="0" y="0"/><a:chExt cx="100" cy="100"/></a:xfrm></p:grpSpPr>{}</p:grpSp>"#,
        shape("In a hidden group", 10, 10, "")
    );
    let notes = format!(
        r#"<p:notes {PML}><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:notes>"#,
        shape("Speaker words", 0, 0, "")
    );
    let comments = format!(
        r#"<p:cmLst {PML}><p:cm authorId="0" idx="1"><p:text>Comment words</p:text></p:cm></p:cmLst>"#
    );
    let d = pptx(
        &[
            slide(
                &[
                    shape("Seen shape", 0, 0, ""),
                    shape("Hidden shape", 0, 600_000, r#" hidden="1""#),
                    shape("Shown flag", 0, 1_200_000, r#" hidden="0""#),
                    group,
                ]
                .concat(),
                "",
            ),
            slide(&shape("On a hidden slide", 0, 0, ""), r#" show="0""#),
        ],
        &[
            ("ppt/notesSlides/notesSlide1.xml", notes),
            ("ppt/comments/comment1.xml", comments),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                rels(&[
                    ("n1", "notesSlide", "../notesSlides/notesSlide1.xml"),
                    ("c1", "comments", "../comments/comment1.xml"),
                ]),
            ),
        ],
    );
    assert_eq!(
        hidden(&d),
        [
            ("Hidden shape", "hidden-shape"),
            ("In a hidden group", "hidden-shape"),
            ("Speaker words\nComment words", "not-in-view"),
            ("On a hidden slide", "hidden-slide"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned())),
        "{}",
        d.text
    );
}

/// A group at `at`, 4,000,000 wide and high, whose child space is twice that.
fn group(xfrm: &str, at: (i64, i64), child: &str) -> String {
    let (x, y) = at;
    format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="5" name="Group"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm{xfrm}><a:off x="{x}" y="{y}"/><a:ext cx="4000000" cy="4000000"/><a:chOff x="0" y="0"/><a:chExt cx="8000000" cy="8000000"/></a:xfrm></p:grpSpPr>{child}</p:grpSp>"#
    )
}

#[test]
fn pptx_off_slide_only_where_the_file_decides() {
    let shapes = [
        shape("Right of the slide", SW + 10, 0, ""),
        shape("Left of the slide", -2_000_001, 0, ""),
        shape("Partly on the slide", SW - 10, 0, ""),
        // Turned: abstain, though its box lies outside too.
        shape_with(
            "Turned outside",
            SW + 500_000,
            0,
            2_000_000,
            500_000,
            "",
            r#" rot="2700000""#,
            "",
        ),
        // Turned near the edge: its box reaches into the slide.
        shape_with(
            "Turned near the edge",
            SW + 100_000,
            0,
            200_000,
            6_000_000,
            "",
            r#" rot="5400000""#,
            "",
        ),
        // Below with top-anchored text: its overflow runs on downwards.
        shape("Below the slide", 0, SH + 1, ""),
        // Below, but its text may flow up from the bottom or out from the centre.
        shape_with(
            "Bottom anchored below",
            0,
            SH + 1,
            2_000_000,
            500_000,
            "",
            "",
            r#" anchor="b""#,
        ),
        shape_with(
            "Centred below",
            0,
            SH + 1,
            2_000_000,
            500_000,
            "",
            "",
            r#" anchor="ctr""#,
        ),
        // Above, its text flows up out of the bottom anchor; with a top anchor it may reach down.
        shape_with(
            "Above bottom anchored",
            0,
            -600_000,
            2_000_000,
            500_000,
            "",
            "",
            r#" anchor="b""#,
        ),
        shape("Above top anchored", 0, -600_000, ""),
        // Unwrapped or vertical text may leave its box sideways.
        shape_with(
            "Unwrapped right",
            SW + 10,
            0,
            2_000_000,
            500_000,
            "",
            "",
            r#" wrap="none""#,
        ),
        shape_with(
            "Vertical right",
            SW + 10,
            0,
            2_000_000,
            500_000,
            "",
            "",
            r#" vert="vert""#,
        ),
        // Through its groups: a child space twice as large drawn half as large beyond the edge;
        // the same child mirrored into the slide, and one mirrored out of it.
        group("", (SW, 0), &shape("Grouped outside", 100, 0, "")),
        group(
            r#" flipH="1""#,
            (-2_100_000, 0),
            &shape("Mirrored inside", -600_000, 0, ""),
        ),
        group(
            r#" flipH="1""#,
            (SW - 4_000_000, 0),
            &shape("Mirrored outside", -2_100_000, 0, ""),
        ),
        group(
            r#" rot="60000""#,
            (SW, 0),
            &shape("In a turned group", 100, 0, ""),
        ),
        // A placeholder may lie where its layout says.
        shape("Placeholder outside", SW + 10, 0, "")
            .replace("<p:nvPr/>", r#"<p:nvPr><p:ph idx="1"/></p:nvPr>"#),
    ]
    .concat();
    let d = pptx(&[slide(&shapes, "")], &[]);
    assert_eq!(
        hidden(&d),
        [
            ("Right of the slide", "off-slide"),
            ("Left of the slide", "off-slide"),
            ("Below the slide", "off-slide"),
            ("Above bottom anchored", "off-slide"),
            ("Grouped outside", "off-slide"),
            ("Mirrored outside", "off-slide"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned())),
        "{}",
        d.text
    );
}
