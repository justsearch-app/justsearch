#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::{
    fs,
    io::{Cursor, Write},
};

fn package(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn follow_the_displayed_copy_into_a_nested_member() {
    let h = Home::new();
    let root = h.folder("Docs");
    let body = format!("{}élan opalmarker", "filler\r\n".repeat(55));
    let inner = package(&[
        ("a/note.txt", b"elsewhere"),
        ("b/note.txt", body.as_bytes()),
    ]);
    let zip = package(&[
        ("early.txt", &b"padding\n".repeat(300)),
        ("bundle.zip", &inner),
    ]);
    fs::write(root.join("a.zip"), &zip).unwrap();
    fs::write(root.join("b.zip"), &zip).unwrap();
    h.ok(&["folders", "add", name(&root)]);
    h.ok(&["run", "--light"]);
    let page = h.json(&["search", "mine", "opalmarker", "--all", "--json"]);
    let hit = &page["hits"][0];
    assert_eq!(hit["copies"].as_array().unwrap().len(), 1);
    let source = hit["sources"]
        .as_array()
        .expect("passage sources")
        .iter()
        .find(|s| s["member_line"] == 56)
        .unwrap();
    assert_eq!(
        source["members"],
        serde_json::json!([{"name":"bundle.zip","entry":2},{"name":"b/note.txt","entry":2}])
    );
    assert!(source["line"].as_u64().unwrap() > 350);
    let token = source["jump"].as_str().unwrap();
    assert!(h.ok(&["search", "mine", "opalmarker"]).contains(token));
    let path = hit["path"].as_str().unwrap();
    let jump = ["text", "--jump", token, "mine", name(&root), path];
    fs::write(root.join(path), package(&[("short.txt", b"new")])).unwrap();
    assert_eq!(h.ok(&jump), "élan opalmarker");
    h.ok(&["run", "--light"]);
    let stale = h.jsr(&jump);
    assert!(!stale.status.success() && stale.stdout.is_empty());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("changed"));
}

#[test]
fn spreadsheet_addresses_are_not_positions_in_the_extract() {
    let h = Home::new();
    let root = h.folder("Sheets");
    fs::write(root.join("book.xlsx"),package(&[
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#),
        ("xl/workbook.xml",br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Costs" sheetId="1" r:id="s1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels",br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="s1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml",br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="97"><c r="C97"><v>321</v></c><c r="AB97" t="inlineStr"><is><t>opalmarker</t></is></c></row><row r="102"><c r="F102" t="inlineStr"><is><t>cedarmarker</t></is></c><c t="inlineStr"><is><t>mysterymarker</t></is></c></row></sheetData></worksheet>"#)
    ])).unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "opalmarker", "--locations", "--json"]);
    let sources = page["hits"][0]["sources"].as_array().expect("sheet cells");
    for (cell, value) in [("C97", "321"), ("AB97", "opalmarker")] {
        let s = sources.iter().find(|s| s["cell"] == cell).unwrap();
        assert_eq!(s["sheet"], "Costs");
        let answer = h.json(&[
            "text",
            "--jump",
            s["jump"].as_str().unwrap(),
            "--json",
            "ix",
            "book.xlsx",
        ]);
        assert_eq!(answer["text"], value);
    }
    let regular = h.json(&["search", "ix", "opalmarker", "--json"]);
    assert_eq!(regular["path"], "book.xlsx");
    assert!(regular.get("sources").is_none());
    let unknown = h.json(&["search", "ix", "mysterymarker", "--all", "--json"]);
    let mut found = false;
    for s in unknown["hits"][0]["sources"].as_array().unwrap() {
        let text = h.ok(&[
            "text",
            "--jump",
            s["jump"].as_str().unwrap(),
            "ix",
            "book.xlsx",
        ]);
        if text.contains("mysterymarker") {
            assert!(s["cell"].is_null());
            found = true;
        }
    }
    assert!(found);
}

#[test]
fn the_slide_number_counts_blank_slides() {
    let h = Home::new();
    let root = h.folder("Talk");
    fs::write(root.join("talk.odp"),package(&[
        ("mimetype",b"application/vnd.oasis.opendocument.presentation"),
        ("content.xml",br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:presentation><draw:page/><draw:page/><draw:page><draw:frame><draw:text-box><text:p>opalmarker</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document-content>"#)
    ])).unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "opalmarker", "--all", "--json"]);
    assert_eq!(page["hits"][0]["path"], "talk.odp");
    assert_eq!(page["hits"][0]["sources"][0]["slide"], 3);
}

#[test]
fn an_invalid_continuation_does_not_hide_a_version_change() {
    let h = Home::new();
    let root = h.folder("Continuations");
    let file = root.join("tail.txt");
    fs::write(&file, "opalmarker long line").unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let hit = h.json(&["search", "ix", "opalmarker", "--json"]);
    let version = hit["version"].as_str().unwrap();
    fs::write(&file, "é").unwrap();
    h.ok(&["update", "ix"]);
    for offset in ["1", "8"] {
        let out = h.jsr(&[
            "text",
            "--json",
            "--version",
            version,
            "--from-byte",
            offset,
            "ix",
            "tail.txt",
        ]);
        let error: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(error["error"]["kind"], "gone", "{error}");
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap()
                .contains("changed")
        );
    }
}

#[test]
fn the_passage_opens_at_the_matching_cell_or_page() {
    let h = Home::new();
    let root = h.folder("Notes");
    fs::write(
        root.join("garden.pdf"),
        include_bytes!("data/evidence/garden.pdf"),
    )
    .unwrap();
    fs::write(
        root.join("repeat.fods"),
        include_bytes!("../../extract/tests/data/ods.fods"),
    )
    .unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let search = |q| h.json(&["search", "ix", q, "--all", "--json"]);
    let page = search("juniper");
    let source = page["hits"][0]["sources"]
        .as_array()
        .expect("pages")
        .iter()
        .find(|s| s["line"] == 7)
        .unwrap();
    assert_eq!(source["page"], 1);
    let token = source["jump"].as_str().unwrap();
    assert_eq!(
        h.ok(&["text", "--jump", token, "ix", "garden.pdf"]),
        "Juniper grows slowly."
    );
    let cells = search("link");
    let sources = cells["hits"][0]["sources"]
        .as_array()
        .expect("repeated cells");
    for cell in ["A1", "A2"] {
        assert!(
            sources
                .iter()
                .any(|s| s["sheet"] == "Sheet" && s["cell"] == cell),
            "{sources:?}"
        );
    }
}

#[test]
fn every_member_jump_is_nonempty_and_counts_local_line_endings() {
    let h = Home::new();
    let root = h.folder("Letters");
    for (name, body) in [
        ("lf.zip", "intro\n\nopalmarker\nnext"),
        ("cr.zip", "ä\r\ropalmarker\rnext"),
        ("mixed.zip", "ä\r\r\nopalmarker\rnext"),
        ("crlf.zip", "intro\r\n\r\nopalmarker\r\nnext"),
    ] {
        fs::write(root.join(name), package(&[("note.txt", body.as_bytes())])).unwrap();
    }
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "opalmarker", "--locations", "--json"]);
    let hits = page["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 4);
    for hit in hits {
        let path = hit["path"].as_str().unwrap();
        let mut found = false;
        for s in hit["sources"].as_array().unwrap() {
            let text = h.ok(&["text", "--jump", s["jump"].as_str().unwrap(), "ix", path]);
            assert!(!text.is_empty());
            if text.contains("opalmarker") {
                assert_eq!(text, "opalmarker", "{path}");
                assert_eq!(s["member_line"], 3, "{path}");
                found = true;
            }
        }
        assert!(found, "{path}");
    }
}

#[test]
fn cut_repetitions_do_not_shift_cells_into_covered_columns() {
    let h = Home::new();
    let root = h.folder("Budget");
    let file = include_str!("../../extract/tests/data/ods.fods");
    let (prefix, rest) = file.split_once("<table:table-row").unwrap();
    let (_, suffix) = rest.split_once("</table:table>").unwrap();
    for (name, count) in [
        ("wide.fods", "18446744073709551615"),
        ("unknown.fods", "bad"),
    ] {
        fs::write(root.join(name),format!(r#"{prefix}<table:table-row table:number-rows-repeated="7"/><table:table-row><table:covered-table-cell/><table:table-cell table:number-columns-repeated="{count}"><text:p>opalmarker</text:p></table:table-cell></table:table-row></table:table>{suffix}"#)).unwrap();
    }
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "opalmarker", "--locations", "--json"]);
    let hits = page["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 2);
    for hit in hits {
        let first = hit["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|s| s["cell"].as_str());
        if hit["path"] == "wide.fods" {
            assert_eq!(first, Some("B8"));
        } else {
            assert_eq!(first, None);
        }
    }
}

#[test]
fn the_matching_cell_survives_a_dense_row() {
    let h = Home::new();
    let root = h.folder("Many");
    let file = include_str!("../../extract/tests/data/ods.fods");
    let (prefix, rest) = file.split_once("<table:table-row").unwrap();
    let (_, suffix) = rest.split_once("</table:table>").unwrap();
    fs::write(root.join("wide.fods"), format!(r#"{prefix}<table:table-row><table:table-cell table:number-columns-repeated="249"><text:p>x</text:p></table:table-cell><table:table-cell><text:p>opalmarker</text:p></table:table-cell></table:table-row></table:table>{suffix}"#)).unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let plain = h.ok(&["search", "ix", "opalmarker"]);
    assert!(plain.contains("Sheet!IP1"), "{plain}");
}

#[test]
fn ambiguous_sheets_leave_only_the_verified_stored_passage() {
    let h = Home::new();
    let root = h.folder("Ambiguous");
    let file = include_str!("../../extract/tests/data/ods.fods");
    let (prefix, rest) = file.split_once("<table:table-row").unwrap();
    let (_, suffix) = rest.split_once("</table:table>").unwrap();
    let row = |text| {
        format!(
            "<table:table-row><table:table-cell><text:p>{text}</text:p></table:table-cell></table:table-row></table:table>"
        )
    };
    let body = format!(
        r#"{prefix}{}<table:table table:name="Sheet">{}{suffix}"#,
        row("opalmarker alpha"),
        row("opalmarker beta")
    );
    fs::write(root.join("ambiguous.fods"), body).unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "opalmarker", "--locations", "--json"]);
    let mut found = Vec::new();
    for s in page["hits"][0]["sources"].as_array().unwrap() {
        let text = h.ok(&[
            "text",
            "--jump",
            s["jump"].as_str().unwrap(),
            "ix",
            "ambiguous.fods",
        ]);
        if text.contains("opalmarker") {
            assert!(s["cell"].is_null());
            found.push(text);
        }
    }
    assert_eq!(found, ["opalmarker alpha", "opalmarker beta"]);
}

#[test]
fn embedded_code_refreshes_a_previously_settled_mail_message() {
    let h = Home::new();
    let root = h.folder("Attachments");
    fs::write(root.join("memo.eml"),b"Subject: Update\r\nContent-Type: multipart/mixed; boundary=items\r\n\r\n--items\r\nContent-Type: text/plain\r\n\r\nbodymarker\r\n--items\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=source.js\r\n\r\ncoremarker\r\n--items--\r\n").unwrap();
    // Settled: a file written in the last two seconds is checked once more
    // by a later run, which would add a commit depending on the clock.
    fs::File::options()
        .write(true)
        .open(root.join("memo.eml"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();
    let old = h
        .command(&["index", name(&root), "ix", "--maker", "mail 6-r0e10d449"])
        .env("JSR_PLANT", "code-route-omitted")
        .output()
        .unwrap();
    assert!(old.status.success(), "{old:?}");
    let hit = |q| h.json(&["search", "ix", q, "--json"]);
    let prior = hit("bodymarker");
    h.ok(&["update", "ix"]);
    let body = hit("bodymarker");
    assert_ne!(prior["version"], body["version"]);
    assert_eq!(body["fingerprint"], prior["fingerprint"]);
    assert_eq!(hit("coremarker")["version"], body["version"]);
    h.ok(&["update", "ix"]);
    assert_eq!(body, hit("bodymarker"));
    h.ok(&["check", "ix"]);
}

#[test]
fn dropped_sheet_or_value_does_not_make_an_address_unique() {
    let h = Home::new();
    let root = h.folder("Conflicts");
    let file = include_str!("../../extract/tests/data/ods.fods");
    let (prefix, rest) = file.split_once("<table:table-row").unwrap();
    let (_, suffix) = rest.split_once("</table:table>").unwrap();
    let body = format!(
        r#"{prefix}<table:table-row><table:table-cell><text:p>opalmarker</text:p></table:table-cell></table:table-row></table:table><table:table table:name="Sheet"/>{suffix}"#
    );
    fs::write(root.join("empty.fods"), body).unwrap();

    let data = include_bytes!("../../extract/tests/data/xlsx.xlsx");
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).unwrap();
    let mut files = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut contents = std::io::read_to_string(&mut file).unwrap();
        if name == "xl/worksheets/z.xml" {
            contents=contents.replace("</sheetData>",r#"<row r="3"><c r="A3" t="inlineStr"><is><t>opalmarker</t></is></c></row></sheetData>"#);
        }
        files.push((name, contents));
    }
    let parts: Vec<_> = files
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_bytes()))
        .collect();
    fs::write(root.join("overwritten.xlsx"), package(&parts)).unwrap();
    h.ok(&["index", name(&root), "ix"]);
    let page = h.json(&["search", "ix", "opalmarker", "--locations", "--json"]);
    let hits = page["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 2);
    for hit in hits {
        let sources = hit["sources"].as_array().unwrap();
        assert!(sources.iter().all(|s| s["cell"].is_null()), "{hit}");
        assert!(sources.iter().any(|s| {
            h.ok(&[
                "text",
                "--jump",
                s["jump"].as_str().unwrap(),
                "ix",
                hit["path"].as_str().unwrap(),
            ])
            .contains("opalmarker")
        }));
    }
}
