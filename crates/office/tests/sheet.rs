//! Workbooks as the window shows them: what a sheet says of its looks, and what a hostile one
//! can't ask for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)
use jsr_office::Limits;
use jsr_office::sheet::{MAX_JOINED, MAX_SIZE, MAX_THINGS, MAX_VALUES, Told, read};
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use std::time::Instant;

fn zipped(parts: &[(&str, String)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

const STYLES: &str = r##"<styleSheet><numFmts><numFmt numFmtId="170" formatCode="#,##0.00;[Red]-#,##0.00"/></numFmts>
<fonts><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="14"/><color rgb="FFFFFFFF"/><name val="Arial"/></font><font><sz val="10"/><name val="x&quot;;background:url(y)"/></font></fonts>
<fills><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor theme="4"/></patternFill></fill></fills>
<borders><border/><border><left/><right/><top/><bottom style="medium"><color rgb="FF00AA00"/></bottom></border></borders>
<cellXfs><xf/><xf fontId="1" fillId="2" borderId="1"><alignment horizontal="center" vertical="top" wrapText="1"/></xf><xf numFmtId="170"/><xf numFmtId="14"/><xf fontId="2"/></cellXfs></styleSheet>"##;

/// One visible and one hidden sheet; `data` is what stands in the first.
fn book(head: &str, data: &str, tail: &str) -> Vec<u8> {
    zipped(&[
        ("_rels/.rels", r#"<Relationships><Relationship Id="a" Type="x/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into()),
        ("xl/workbook.xml", r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Kasse" r:id="s1"/><sheet name="Alt" state="hidden" r:id="s2"/></sheets></workbook>"#.into()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="s1" Type="x/worksheet" Target="worksheets/a.xml"/><Relationship Id="s2" Type="x/worksheet" Target="worksheets/b.xml"/><Relationship Id="st" Type="x/styles" Target="styles.xml"/><Relationship Id="ss" Type="x/sharedStrings" Target="shared.xml"/></Relationships>"#.into()),
        ("xl/styles.xml", STYLES.into()),
        ("xl/shared.xml", r#"<sst><si><t>Fähre</t></si><si><r><t>Alt </t></r><r><rPr><b/><sz val="11"/></rPr><t>neu</t></r></si></sst>"#.into()),
        ("xl/worksheets/a.xml", format!("<worksheet>{head}<sheetData>{data}</sheetData>{tail}</worksheet>")),
        ("xl/worksheets/b.xml", "<worksheet><sheetData/></worksheet>".into()),
    ])
}
fn told(bytes: &[u8]) -> Told {
    read(bytes, &Limits::default(), None).unwrap()
}
/// All rows of all pieces: sheet, row, cells.
fn rows(told: &Told) -> Vec<Value> {
    let pieces = told.pieces.iter();
    pieces
        .flat_map(|p| serde_json::from_str::<Vec<Value>>(p).unwrap())
        .collect()
}
fn look(told: &Told, n: &Value) -> Value {
    told.about["looks"][n.as_u64().unwrap() as usize].clone()
}

#[test]
fn a_sheet_says_how_its_cells_look_and_what_stands_in_them() {
    let all = told(&book(
        r#"<sheetPr><tabColor rgb="FF123456"/></sheetPr><sheetViews><sheetView showGridLines="0"><pane xSplit="1" ySplit="2" state="frozen"/></sheetView></sheetViews><cols><col min="2" max="3" width="20" customWidth="1"/><col min="5" max="5" hidden="1"/></cols>"#,
        r#"<row r="1" ht="30" customHeight="1"><c r="A1" t="s" s="1"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>
           <row r="3"><c r="A3" s="2"><v>-1234.5</v></c><c r="B3" s="3"><v>44197</v></c><c r="C3" t="b"><v>1</v></c><c r="D3"><v>7</v></c></row>"#,
        r#"<mergeCells><mergeCell ref="A1:A2"/></mergeCells>"#,
    ));
    let one = &all.about["sheets"][0];
    assert_eq!(
        (&one["name"], &one["tab"], &one["lines"]),
        (&json!("Kasse"), &json!(0x123456), &json!(false))
    );
    assert_eq!(
        (&one["fixed"], &one["joined"]),
        (&json!([2, 1]), &json!([[1, 2, 1, 1]]))
    );
    assert_eq!(one["wide"], json!([[2, 3, 140, 0], [5, 5, 0, 0]]));
    assert_eq!(one["high"], json!([[1, 1, 40, 0]]));
    assert_eq!(
        (&all.about["sheets"][1]["hidden"], &all.about["first"]),
        (&json!(true), &json!(0))
    );
    let rows = rows(&all);
    assert_eq!(rows[0][2][0][3], "Fähre");
    let head = look(&all, &rows[0][2][0][1]);
    assert_eq!(
        (&head["bold"], &head["size"], &head["color"], &head["fill"]),
        (
            &json!(true),
            &json!(140),
            &json!(0xffffff),
            &json!(0x4472c4)
        )
    );
    assert_eq!(
        (&head["across"], &head["down"], &head["wrap"]),
        (&json!(2), &json!(1), &json!(true))
    );
    assert_eq!(head["edges"][3], json!([5, 0x00aa00]));
    // Only the second half of the words is bold.
    let parts = &rows[0][2][1][3];
    assert_eq!(
        (&parts[0][0], &parts[1][0]),
        (&json!("Alt "), &json!("neu"))
    );
    assert_eq!(look(&all, &parts[1][1])["bold"], true);
    // A loss is red because its format says so, and no other cell is.
    let money = &rows[1][2][0];
    assert_eq!((&money[2], &money[3]), (&json!("n"), &json!("-1,234.50")));
    assert_eq!(look(&all, &money[1])["color"], 0xff0000);
    assert_eq!(rows[1][2][1][3], "2021-01-01");
    assert_eq!(
        (&rows[1][2][2][2], &rows[1][2][2][3]),
        (&json!("m"), &json!("TRUE"))
    );
    assert_eq!(
        (&rows[1][2][3][2], &rows[1][2][3][3]),
        (&json!("g"), &json!("7"))
    );
}

#[test]
fn a_font_name_that_could_be_more_than_a_name_is_not_told() {
    let all = told(&book(
        "",
        r#"<row r="1"><c r="A1" s="4"><v>1</v></c><c r="B1" s="1"><v>1</v></c></row>"#,
        "",
    ));
    assert_eq!(all.about["fonts"], json!(["Calibri", "Arial"]));
}

#[test]
fn of_joined_cells_only_the_first_speaks() {
    let all = told(&book(
        "",
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1" s="1"><v>2</v></c><c r="C1"><v>3</v></c></row>"#,
        r#"<mergeCells><mergeCell ref="A1:B1"/></mergeCells>"#,
    ));
    let rows = rows(&all);
    let said: Vec<_> = rows[0][2]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.get(3))
        .collect();
    assert_eq!(said, [Some(&json!("1")), None, Some(&json!("3"))]);
}

#[test]
fn a_workbook_shows_at_most_so_many_values_and_says_so() {
    let row = |r: usize| {
        // Numbers that differ: what packs too well is refused as a whole.
        let cells: String = (0..500)
            .map(|c| format!("<c><v>{}</v></c>", (r * 7919 + c) * 104_729 % 99_991))
            .collect();
        format!(r#"<row r="{r}">{cells}</row>"#)
    };
    let data: String = (1..=MAX_VALUES / 500 + 2).map(row).collect();
    let all = told(&book("", &data, ""));
    let cells: usize = rows(&all)
        .iter()
        .map(|r| r[2].as_array().unwrap().len())
        .sum();
    assert_eq!((cells, &all.about["cut"]), (MAX_VALUES, &json!(true)));
}

#[test]
fn a_usual_size_no_window_could_show_is_the_largest_that_can_be() {
    // Its columns are so many letters wide, and its letters are large.
    let bytes = zipped(&[
        ("_rels/.rels", r#"<Relationships><Relationship Id="a" Type="x/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into()),
        ("xl/workbook.xml", r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Kasse" r:id="s1"/></sheets></workbook>"#.into()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="s1" Type="x/worksheet" Target="worksheets/a.xml"/><Relationship Id="st" Type="x/styles" Target="styles.xml"/></Relationships>"#.into()),
        ("xl/styles.xml", STYLES.replacen(r#"sz val="11""#, r#"sz val="40""#, 1)),
        ("xl/worksheets/a.xml", r#"<worksheet><sheetFormatPr baseColWidth="255" defaultRowHeight="90000"/><sheetData/></worksheet>"#.into()),
    ]);
    let one = &told(&bytes).about["sheets"][0];
    assert_eq!(
        (&one["width"], &one["height"]),
        (&json!(MAX_SIZE), &json!(MAX_SIZE))
    );
}

#[test]
fn signs_that_steer_a_printer_are_not_in_names_or_cells() {
    let all = told(&book(
        "",
        "<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>a\u{1}b\u{7}\nc\td_x001B_e\u{9b}</t></is></c></row>",
        "",
    ));
    assert_eq!(rows(&all)[0][2][0][3], "ab\nc\tde");
    let named = |name: &str| {
        let bytes = zipped(&[
            ("_rels/.rels", r#"<Relationships><Relationship Id="a" Type="x/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into()),
            ("xl/workbook.xml", format!(r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{name}" r:id="s1"/></sheets></workbook>"#)),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="s1" Type="x/worksheet" Target="worksheets/a.xml"/></Relationships>"#.into()),
            ("xl/worksheets/a.xml", "<worksheet><sheetData/></worksheet>".into()),
        ]);
        told(&bytes).about["sheets"][0]["name"].clone()
    };
    assert_eq!(named("Kas&#27;se&#10;Mai"), "Kasse Mai");
}

#[test]
fn many_empty_cells_that_look_the_same_are_one() {
    let row = |r: usize| format!(r#"<row r="{r}">{}</row>"#, r#"<c s="1"/>"#.repeat(200));
    let data: String = (1..=300).map(row).collect();
    let all = told(&book("", &data, ""));
    let rows = rows(&all);
    assert_eq!(rows.len(), 300);
    assert!(rows.iter().all(|r| r[2].as_array().unwrap().len() == 1));
    assert_eq!(rows[0][2][0][2], 200);
}

#[test]
fn a_sheet_ends_in_time_with_what_it_has() {
    let row = |r: usize| format!(r#"<row r="{r}"><c><v>1</v></c></row>"#);
    let bytes = book("", &(1..=60_000).map(row).collect::<String>(), "");
    let late = read(&bytes, &Limits::default(), Some(Instant::now()));
    assert!(late.is_err() || late.is_ok_and(|t| t.about["cut"] == true));
}

const ODS: &str = r##"<office:document-content><office:font-face-decls><style:font-face style:name="F1" svg:font-family="'Liberation Sans'"/></office:font-face-decls><office:automatic-styles>
<style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="2.54cm"/></style:style>
<style:style style:name="ro1" style:family="table-row"><style:table-row-properties style:row-height="0.5in"/></style:style>
<style:style style:name="ta1" style:family="table"><style:table-properties table:display="false"/></style:style>
<number:number-style style:name="N1P0"><number:number/></number:number-style>
<number:number-style style:name="N1"><style:text-properties fo:color="#ff0000"/><style:map style:condition="value()&gt;=0" style:apply-style-name="N1P0"/></number:number-style>
<style:style style:name="base" style:family="table-cell"><style:table-cell-properties fo:background-color="#ffff00" fo:border-bottom="0.06pt solid #00ff00"/><style:text-properties style:font-name="F1" fo:font-size="12pt"/></style:style>
<style:style style:name="ce1" style:family="table-cell" style:parent-style-name="base" style:data-style-name="N1"><style:table-cell-properties style:text-align-source="fix"/><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:font-weight="bold"/></style:style>
<style:style style:name="T1" style:family="text"><style:text-properties fo:font-style="italic"/></style:style></office:automatic-styles>
<office:body><office:spreadsheet>TABLES</office:spreadsheet></office:body></office:document-content>"##;
fn open(tables: &str) -> Vec<u8> {
    zipped(&[
        ("content.xml", ODS.replace("TABLES", tables)),
        ("settings.xml", r#"<s><config:config-item-map-named config:name="Tables"><config:config-item-map-entry config:name="Kasse"><config:config-item config:name="VerticalSplitMode">2</config:config-item><config:config-item config:name="VerticalSplitPosition">3</config:config-item></config:config-item-map-entry></config:config-item-map-named></s>"#.into()),
    ])
}

#[test]
fn an_open_document_sheet_shows_the_words_it_was_saved_with() {
    let all = told(&open(
        r#"<table:table table:name="Alt" table:style-name="ta1"><table:table-row><table:table-cell/></table:table-row></table:table>
        <table:table table:name="Kasse"><table:table-column table:style-name="co1" table:number-columns-repeated="2"/>
        <table:table-row table:style-name="ro1"><table:table-cell table:style-name="ce1" office:value-type="float" office:value="-5" table:number-columns-spanned="2"><office:annotation><text:p>Kim's remark</text:p></office:annotation><text:p>-5,00 €</text:p></table:table-cell><table:covered-table-cell/><table:table-cell office:value-type="string"><text:p>one <text:span text:style-name="T1">two</text:span></text:p><text:p>three<text:s text:c="2"/>four</text:p></table:table-cell></table:table-row>
        <table:table-row table:number-rows-repeated="1048000"><table:table-cell table:number-columns-repeated="16384"/></table:table-row></table:table>"#,
    ));
    let one = &all.about["sheets"][1];
    assert_eq!(
        (&all.about["first"], &one["fixed"]),
        (&json!(1), &json!([3, 0]))
    );
    assert_eq!(one["wide"], json!([[1, 2, 96, 0]]));
    assert_eq!(
        (&one["high"][0], &one["joined"]),
        (&json!([1, 1, 48, 0]), &json!([[1, 1, 1, 2]]))
    );
    let rows = rows(&all);
    assert_eq!(rows.len(), 1);
    let cells = &rows[0][2];
    assert_eq!(
        (&cells[0][2], &cells[0][3]),
        (&json!("n"), &json!("-5,00 €"))
    );
    let look1 = look(&all, &cells[0][1]);
    assert_eq!(
        (
            &look1["fill"],
            &look1["bold"],
            &look1["size"],
            &look1["across"],
            &look1["color"]
        ),
        (
            &json!(0xffff00),
            &json!(true),
            &json!(120),
            &json!(2),
            &json!(0xff0000)
        )
    );
    assert_eq!(all.about["fonts"], json!(["Liberation Sans"]));
    let parts = cells[1][3].as_array().unwrap();
    let said: String = parts.iter().map(|p| p[0].as_str().unwrap()).collect();
    assert_eq!(said, "one two\nthree  four");
    assert_eq!(
        (&parts[1][0], &look(&all, &parts[1][1])["italic"]),
        (&json!("two"), &json!(true))
    );
}

#[test]
fn a_dressed_row_that_comes_again_a_million_times_is_a_few_rows() {
    let all = told(&open(
        r#"<table:table table:name="Kasse"><table:table-row table:number-rows-repeated="1048576"><table:table-cell table:style-name="ce1"/><table:table-cell/><table:table-cell table:style-name="ce1"/></table:table-row></table:table>"#,
    ));
    assert!(rows(&all).len() < 2_000);
}

/// A workbook of one sheet with what its rules and tables need; `more` are further parts.
fn ruled(data: &str, tail: &str, more: &[(&str, &str)]) -> Vec<u8> {
    let fill = |id: u32| {
        format!(
            r#"<dxf><fill><patternFill><bgColor rgb="FF0000{id:02X}"/></patternFill></fill></dxf>"#
        )
    };
    let dxfs: String = (1..=9).map(fill).collect();
    let styles = STYLES.replace(
        "</styleSheet>",
        &format!(
            r#"<dxfs>{dxfs}<dxf><font><b/><color rgb="FF00FF00"/></font></dxf></dxfs></styleSheet>"#
        ),
    );
    let mut parts = vec![
        ("_rels/.rels", r#"<Relationships><Relationship Id="a" Type="x/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_owned()),
        ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets><sheet name="Kasse" r:id="s1"/></sheets></workbook>"#.into()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="s1" Type="x/worksheet" Target="worksheets/a.xml"/><Relationship Id="st" Type="x/styles" Target="styles.xml"/></Relationships>"#.into()),
        ("xl/styles.xml", styles),
        ("xl/worksheets/a.xml", format!(r#"<worksheet xmlns:r="x"><sheetData>{data}</sheetData>{tail}</worksheet>"#)),
    ];
    parts.extend(more.iter().map(|(name, body)| (*name, (*body).to_owned())));
    zipped(&parts)
}
/// One number to a row, in column A.
fn numbers(all: &[f64]) -> String {
    let rows = all.iter().enumerate();
    rows.map(|(i, x)| format!(r#"<row r="{0}"><c r="A{0}"><v>{x}</v></c></row>"#, i + 1))
        .collect()
}
/// The fill of each cell in column A, by row.
fn fills(all: &Told) -> Vec<Value> {
    let rows = rows(all);
    let cells = rows.iter().map(|r| r[2][0][1].clone());
    cells.map(|n| look(all, &n)["fill"].clone()).collect()
}

#[test]
fn rules_colour_the_cells_they_fit_and_the_first_one_decides() {
    let all = told(&ruled(
        &numbers(&[1.0, 2.0, 4.0, 5.0, 6.0]),
        r#"<conditionalFormatting sqref="A1:A5"><cfRule type="cellIs" operator="greaterThan" dxfId="0" priority="3"><formula>3</formula></cfRule><cfRule type="expression" dxfId="1" priority="2" stopIfTrue="1"><formula>$A1=5</formula></cfRule><cfRule type="expression" dxfId="9" priority="4"><formula>MOD(A1,2)=1</formula></cfRule></conditionalFormatting>"#,
        &[],
    ));
    assert_eq!(
        fills(&all),
        [json!(null), json!(null), json!(1), json!(2), json!(1)]
    );
    // Bold where it is odd, but not where an earlier rule said that no later one counts.
    let bold: Vec<_> = rows(&all)
        .iter()
        .map(|r| look(&all, &r[2][0][1])["bold"] == true)
        .collect();
    assert_eq!(bold, [true, false, false, false, false]);
}

#[test]
fn a_rule_that_cant_be_worked_out_colours_nothing() {
    for formula in ["INDIRECT(&quot;A1&quot;)=1", "Grenze&gt;0", "A1="] {
        let tail = format!(
            r#"<conditionalFormatting sqref="A1:A2"><cfRule type="expression" dxfId="0" priority="1"><formula>{formula}</formula></cfRule><cfRule type="cellIs" operator="equal" dxfId="1" priority="2"><formula>2</formula></cfRule></conditionalFormatting>"#
        );
        let all = told(&ruled(&numbers(&[1.0, 2.0]), &tail, &[]));
        assert_eq!(fills(&all), [json!(null), json!(2)], "{formula}");
    }
}

#[test]
fn a_rule_that_asks_for_too_much_colours_no_part_of_its_cells() {
    let many: Vec<f64> = (0..3_000).map(f64::from).collect();
    let all = told(&ruled(
        &numbers(&many),
        r#"<conditionalFormatting sqref="A1:A3000"><cfRule type="expression" dxfId="0" priority="1"><formula>COUNTIF($A$1:$A$3000,A1)=1</formula></cfRule></conditionalFormatting>"#,
        &[],
    ));
    assert!(fills(&all).iter().all(Value::is_null));
}

#[test]
fn colours_of_a_scale_lie_between_its_ends() {
    let tail = |rule: &str| {
        format!(r#"<conditionalFormatting sqref="A1:A5">{rule}</conditionalFormatting>"#)
    };
    let values = numbers(&[0.0, 5.0, 10.0, 10.0, 7.0]);
    let scale = r#"<cfRule type="colorScale" priority="1"><colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FF000000"/><color rgb="FF640000"/></colorScale></cfRule>"#;
    let all = told(&ruled(&values, &tail(scale), &[]));
    assert_eq!(
        fills(&all)[..4],
        [0, 0x32_0000, 0x64_0000, 0x64_0000].map(|n| json!(n))
    );
    let twice = r#"<cfRule type="duplicateValues" dxfId="0" priority="1"/>"#;
    let all = told(&ruled(&values, &tail(twice), &[]));
    assert_eq!(
        fills(&all),
        [json!(null), json!(null), json!(1), json!(1), json!(null)]
    );
    let top = r#"<cfRule type="top10" rank="2" bottom="1" dxfId="0" priority="1"/>"#;
    let all = told(&ruled(&values, &tail(top), &[]));
    assert_eq!(
        fills(&all),
        [json!(1), json!(1), json!(null), json!(null), json!(null)]
    );
}

#[test]
fn a_table_wears_its_stripes_below_what_a_cell_says_of_itself() {
    let data = r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row><row r="3"><c r="A3"><v>3</v></c></row><row r="4"><c r="A4" s="1"><v>4</v></c></row><row r="5"><c r="A5"><v>5</v></c></row>"#;
    let all = told(&ruled(
        data,
        r#"<tableParts count="1"><tablePart r:id="t1"/></tableParts>"#,
        &[
            (
                "xl/worksheets/_rels/a.xml.rels",
                r#"<Relationships><Relationship Id="t1" Type="x/table" Target="../tables/t.xml"/></Relationships>"#,
            ),
            (
                "xl/tables/t.xml",
                r#"<table ref="A1:A4" headerRowCount="1"><tableStyleInfo name="TableStyleMedium2" showRowStripes="1"/></table>"#,
            ),
        ],
    ));
    // Heading, first stripe, second stripe, a cell with a fill of its own, and one below the table.
    let (blue, light) = (json!(0x4472c4), json!(0xdae3f3));
    assert_eq!(
        fills(&all),
        [blue.clone(), light, json!(null), blue, json!(null)]
    );
    let head = look(&all, &rows(&all)[0][2][0][1]);
    assert_eq!(
        (&head["bold"], &head["color"]),
        (&json!(true), &json!(0xffffff))
    );
}

#[test]
fn a_table_as_large_as_a_sheet_can_be_is_dressed_only_in_its_beginning() {
    let mut data = numbers(&[1.0, 2.0]);
    data += r#"<row r="120000"><c r="T120000"><v>1</v></c></row>"#;
    let all = told(&ruled(
        &data,
        r#"<tableParts count="1"><tablePart r:id="t1"/></tableParts>"#,
        &[
            (
                "xl/worksheets/_rels/a.xml.rels",
                r#"<Relationships><Relationship Id="t1" Type="x/table" Target="../tables/t.xml"/></Relationships>"#,
            ),
            (
                "xl/tables/t.xml",
                r#"<table ref="A1:XFD1048576" headerRowCount="1"><tableStyleInfo name="TableStyleDark1"/></table>"#,
            ),
        ],
    ));
    let rows = rows(&all);
    let last = rows.last().unwrap();
    let cell = last[2].as_array().unwrap().last().unwrap();
    assert_eq!((&last[1], &cell[3]), (&json!(120_000), &json!("1")));
    assert_ne!(fills(&all)[0], json!(null));
    assert_eq!(look(&all, &cell[1])["fill"], json!(null));
}

#[test]
fn conditions_of_an_open_document_sheet_count_in_both_places_they_can_stand() {
    let cells = |style: &str| -> String {
        let one = |x| {
            format!(
                r#"<table:table-row><table:table-cell table:style-name="{style}" office:value-type="float" office:value="{x}"><text:p>{x}</text:p></table:table-cell></table:table-row>"#
            )
        };
        [1, 5, 9].map(one).concat()
    };
    let styles = r##"<style:style style:name="Gut_5f_1" style:display-name="Gut_1" style:family="table-cell"><style:table-cell-properties fo:background-color="#000001"/></style:style>
<style:style style:name="Schlecht" style:family="table-cell"><style:table-cell-properties fo:background-color="#000002"/><style:text-properties fo:font-weight="bold"/></style:style>
<style:style style:name="map" style:family="table-cell"><style:map style:condition="cell-content()&gt;4" style:apply-style-name="Gut_5f_1" style:base-cell-address="Kasse.A1"/><style:map style:condition="cell-content()&gt;2" style:apply-style-name="Schlecht" style:base-cell-address="Kasse.A1"/></style:style></office:automatic-styles>"##;
    let beside = r#"<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="Kasse.A1:Kasse.A3"><calcext:condition calcext:apply-style-name="Gut_1" calcext:value="&gt;4" calcext:base-cell-address="Kasse.A1"/><calcext:condition calcext:apply-style-name="Schlecht" calcext:value="&gt;2" calcext:base-cell-address="Kasse.A1"/></calcext:conditional-format></calcext:conditional-formats>"#;
    for (style, tail) in [("map", ""), ("base", beside)] {
        let table = format!(
            r#"<table:table table:name="Kasse">{}{tail}</table:table>"#,
            cells(style)
        );
        let body = ODS
            .replace("TABLES", &table)
            .replace("</office:automatic-styles>", styles);
        let all = told(&zipped(&[("content.xml", body)]));
        let first = if style == "map" {
            json!(null)
        } else {
            json!(0xffff00)
        };
        assert_eq!(fills(&all), [first, json!(1), json!(1)], "{style}");
        // Only the first condition that holds counts: the second one would make it bold.
        assert_eq!(
            look(&all, &rows(&all)[1][2][0][1])["bold"],
            json!(null),
            "{style}"
        );
    }
}

const EMU: &str = r#"<wsDr xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="x">"#;
/// The first sheet with this drawing on it, and what that drawing names.
fn drawn(anchors: &str, more: &[(&str, &str)]) -> Vec<u8> {
    let drawing = format!("{EMU}{anchors}</wsDr>");
    let mut parts = vec![
        (
            "xl/worksheets/_rels/a.xml.rels",
            r#"<Relationships><Relationship Id="d" Type="x/drawing" Target="../drawings/d.xml"/></Relationships>"#,
        ),
        ("xl/drawings/d.xml", &*drawing),
    ];
    parts.extend(more);
    let row = r#"<row r="1" ht="30" customHeight="1"><c r="A1"><v>1</v></c></row>"#;
    ruled(row, r#"<drawing r:id="d"/>"#, &parts)
}
fn corner(name: &str, column: u32, right: u32, row: u32, down: u32) -> String {
    let (right, down) = (right * 12_700, down * 12_700);
    format!(
        "<{name}><col>{column}</col><colOff>{right}</colOff><row>{row}</row><rowOff>{down}</rowOff></{name}>"
    )
}
/// A box with words, which says that it is one point large somewhere else.
fn boxed(words: &str) -> String {
    format!(
        r#"<sp><nvSpPr/><spPr><a:xfrm><a:off x="99" y="99"/><a:ext cx="12700" cy="12700"/></a:xfrm><a:prstGeom prst="rect"/></spPr><txBody><a:bodyPr/><a:p><a:r><a:t>{words}</a:t></a:r></a:p></txBody></sp>"#
    )
}

#[test]
fn things_on_a_sheet_have_the_place_their_cells_give_them() {
    let two = |inner: &str| {
        let (from, to) = (corner("from", 1, 3, 0, 6), corner("to", 3, 0, 2, 0));
        format!("<twoCellAnchor>{from}{to}{inner}<clientData/></twoCellAnchor>")
    };
    let one = format!(
        r#"<oneCellAnchor>{}<ext cx="1270000" cy="635000"/>{}</oneCellAnchor>"#,
        corner("from", 0, 0, 4, 0),
        boxed("zwei")
    );
    let page = format!(
        r#"<absoluteAnchor><pos x="127000" y="0"/><ext cx="254000" cy="254000"/>{}</absoluteAnchor>"#,
        boxed("drei")
    );
    // What only a newer Excel knows stands with a second way to say it for older ones.
    let ways = format!(
        r#"<AlternateContent><Choice Requires="a14">{}</Choice><Fallback>{}</Fallback></AlternateContent>"#,
        two(&boxed("neu")),
        two(&boxed("alt"))
    );
    let mut all = told(&drawn(&(two(&boxed("eins")) + &one + &page + &ways), &[]));
    let sheet = &all.about["sheets"][0];
    assert_eq!(
        sheet["things"],
        json!([
            [1, 1, 8.0, 2, 4.0, 3, 0.0, 4, 0.0],
            [2, 5, 0.0, 1, 0.0, 0, 66.67, 0, 133.33],
            [3, 1, 0.0, 1, 13.33, 0, 26.67, 0, 26.67],
            [4, 1, 8.0, 2, 4.0, 3, 0.0, 4, 0.0]
        ])
    );
    // The sheet reaches as far as they do.
    assert!(sheet["rows"].as_u64().unwrap() >= 7, "{sheet}");
    let (wide, high) = (
        sheet["width"].as_f64().unwrap(),
        sheet["height"].as_f64().unwrap(),
    );
    let thing = all.thing(1, None).unwrap();
    // Two columns less four pixels, and two rows of 40 and of the usual height less eight.
    let close = |a: &Value, b: f64| (a.as_f64().unwrap() - b).abs() < 0.1;
    let (w, h) = ((2.0 * wide - 4.0) * 0.75, (40.0 + high - 8.0) * 0.75);
    assert!(
        close(&thing["size"][0], w) && close(&thing["size"][1], h),
        "{thing}"
    );
    let at = &thing["items"][0]["at"];
    assert!(
        close(&at[0], 0.0) && close(&at[2], w) && close(&at[3], h),
        "{at}"
    );
    let words = |t: &Value| jsr_office::shapes::said(t).trim().to_owned();
    assert_eq!(words(&thing), "eins");
    let last = words(&all.thing(4, None).unwrap());
    assert!(last == "neu" || last == "alt", "{last}");
    assert!(all.thing(0, None).is_err() && all.thing(5, None).is_err());
}

const ON_OPEN: &str = r##"<table:table table:name="Kasse"><table:shapes>
<draw:rect draw:style-name="gr1" svg:x="3in" svg:y="1in" svg:width="1in" svg:height="0.5in"/>
<draw:control draw:control="c1" svg:x="0in" svg:y="0in" svg:width="1in" svg:height="1in"/></table:shapes>
<table:table-column table:style-name="co1" table:number-columns-repeated="2"/><table:table-column/>
<table:table-row table:style-name="ro1"><table:table-cell table:style-name="ce1" office:value-type="string"><text:p>Zelle</text:p></table:table-cell>
<table:table-cell><draw:custom-shape table:end-cell-address="Kasse.C2" table:end-x="0in" table:end-y="6pt" draw:style-name="gr1" draw:text-style-name="P1" svg:x="9pt" svg:y="3pt" svg:width="9in" svg:height="9in"><text:p>Zur <text:span text:style-name="T1">Kasse</text:span></text:p><draw:enhanced-geometry draw:type="ooxml-ellipse"><draw:equation draw:name="f0"/></draw:enhanced-geometry></draw:custom-shape>
<draw:g><draw:line svg:x1="1in" svg:y1="0in" svg:x2="0in" svg:y2="1in"/><draw:frame draw:style-name="gr1" svg:x="1in" svg:y="0in" svg:width="1in" svg:height="1in"><draw:text-box><text:list><text:list-item><text:p>Punkt</text:p></text:list-item></text:list></draw:text-box></draw:frame></draw:g></table:table-cell></table:table-row>
<table:table-row><table:table-cell/></table:table-row></table:table>"##;
fn open_drawn(tables: &str) -> Vec<u8> {
    let styles = r##"<style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#010203" draw:stroke="none" draw:textarea-vertical-align="middle"/><style:text-properties fo:font-size="20pt"/></style:style><style:style style:name="P1" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style></office:automatic-styles>"##;
    let all = ODS.replace("</office:automatic-styles>", styles);
    zipped(&[("content.xml", all.replace("TABLES", tables))])
}

#[test]
fn things_on_an_open_document_sheet_hang_on_their_cell_or_on_the_sheet() {
    let mut all = told(&open_drawn(ON_OPEN));
    let sheet = &all.about["sheets"][0];
    // Columns of 96 pixels, one row of 48, all others 17 high: an inch down is in the fourth row.
    assert_eq!(
        sheet["things"],
        json!([
            [1, 4, 14.0, 4, 11.0, 0, 48.0, 0, 96.0],
            [2, 1, 4.0, 2, 12.0, 2, 8.0, 3, 0.0],
            [3, 1, 0.0, 2, 0.0, 0, 96.0, 0, 192.0]
        ]),
    );
    let words = |t: &Value| jsr_office::shapes::said(t).trim().to_owned();
    let round = all.thing(2, None).unwrap();
    assert_eq!(words(&round), "Zur Kasse");
    let run = &round["items"][0]["text"]["paragraphs"][0];
    assert_eq!(
        (&run["align"], &run["runs"][0]["size"]),
        (&json!("center"), &json!(20.0))
    );
    let text = round.to_string();
    assert!(
        text.contains("[1,2,3,1000]") && text.contains("\"italic\":true"),
        "{text}"
    );
    let group = all.thing(3, None).unwrap();
    assert_eq!(words(&group), "Punkt");
    let places: Vec<_> = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["at"].clone())
        .collect();
    assert_eq!(
        places,
        [
            json!([0.0, 0.0, 72.0, 72.0]),
            json!([72.0, 0.0, 72.0, 72.0])
        ]
    );
    assert_eq!(group["items"][0]["flip"], json!([true, false]));
    // Its words are no words of the cell.
    assert!(
        rows(&all)[0][2]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| !c.to_string().contains("Punkt"))
    );
}

#[test]
fn a_workbook_shows_at_most_so_many_things_on_its_sheets() {
    let one = format!(
        r#"<oneCellAnchor>{}<ext cx="12700" cy="12700"/><sp/></oneCellAnchor>"#,
        corner("from", 0, 0, 0, 0)
    );
    let all = told(&drawn(&one.repeat(MAX_THINGS + 5), &[]));
    let things = all.about["sheets"][0]["things"].as_array().unwrap();
    assert_eq!(things.len(), MAX_THINGS);
}

#[test]
fn a_chart_that_is_a_sheet_of_its_own_is_nothing_but_its_drawing() {
    let mut parts = vec![
        ("_rels/.rels", r#"<Relationships><Relationship Id="a" Type="x/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_owned()),
        ("xl/workbook.xml", r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Bild" r:id="s1"/></sheets></workbook>"#.into()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="s1" Type="x/chartsheet" Target="c.xml"/></Relationships>"#.into()),
        ("xl/c.xml", r#"<chartsheet xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><drawing r:id="d"/></chartsheet>"#.into()),
        ("xl/_rels/c.xml.rels", r#"<Relationships><Relationship Id="d" Type="x/drawing" Target="d.xml"/></Relationships>"#.into()),
    ];
    parts.push((
        "xl/d.xml",
        format!(
            r#"{EMU}<absoluteAnchor><pos x="0" y="0"/><ext cx="0" cy="0"/>{}</absoluteAnchor></wsDr>"#,
            boxed("Kurve")
        ),
    ));
    let mut all = told(&zipped(&parts));
    let sheet = &all.about["sheets"][0];
    assert_eq!(
        (&sheet["bare"], &sheet["lines"]),
        (&json!(true), &json!(false))
    );
    // Some programs write no size for it.
    assert_eq!(all.thing(1, None).unwrap()["size"], json!([720.0, 480.0]));
}

#[test]
fn of_joined_cells_over_each_other_only_the_first_is_one() {
    let merged = |all: &str| {
        let all: String = all
            .split_whitespace()
            .map(|r| format!(r#"<mergeCell ref="{r}"/>"#))
            .collect();
        let all = told(&book(
            "",
            r#"<row r="1"><c r="A1"><v>1</v></c></row>"#,
            &format!("<mergeCells>{all}</mergeCells>"),
        ));
        all.about["sheets"][0]["joined"].clone()
    };
    // In the order of their rows, side by side and one below the other as they are.
    assert_eq!(
        merged("C3:D4 A1:B2 B2:C3 C1:D2 A3:B9 D4:D5 A10:D10"),
        json!([
            [1, 2, 1, 2],
            [1, 2, 3, 4],
            [3, 4, 3, 4],
            [3, 9, 1, 2],
            [10, 10, 1, 4]
        ])
    );
    // As many as fit in the file on one spot are one, and quickly.
    let start = Instant::now();
    let many: String = (0..2 * MAX_JOINED)
        .map(|n| format!("A{}:XFD1048576 ", n * 7_919 % 1_000_000 + 1))
        .collect();
    assert_eq!(merged(&many), json!([[1, 1_048_576, 1, 16_384]]));
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn a_damaged_workbook_ends_in_an_answer() {
    let sheet = r#"<row r="1" s="1" customFormat="1"><c r="A1" t="s" s="1"><v>1</v></c><c r="B1" t="inlineStr"><is><t>x</t></is></c></row><row r="1048576"><c r="XFD1048576" s="2"><v>1e308</v></c></row>"#;
    let open_one = open(
        r#"<table:table table:name="K"><table:table-column table:number-columns-repeated="99999999"/><table:table-row table:number-rows-repeated="4000000000"><table:table-cell office:value-type="float" office:value="-1" table:style-name="ce1" table:number-columns-repeated="4000000000" table:number-rows-spanned="4000000000"/></table:table-row></table:table>"#,
    );
    let (mut opened, mut tried) = (0, 0);
    for whole in [
        book(
            "",
            sheet,
            r#"<mergeCells><mergeCell ref="A1:XFD1048576"/><mergeCell ref="B2:A1"/></mergeCells>"#,
        ),
        open_one,
    ] {
        for i in (0..whole.len()).step_by(41) {
            let mut other = whole.clone();
            other[i] ^= 0x55;
            for bytes in [&whole[..i], &other[..]] {
                tried += 1;
                opened += u32::from(read(bytes, &Limits::default(), None).is_ok());
            }
        }
    }
    assert!(tried > 100 && opened > 5, "{opened} of {tried}");
    // So do rules and tables that make no sense, broken off at every place.
    let rules = r#"<conditionalFormatting sqref="A1:XFD1048576 B9:A1 x"><cfRule type="cellIs" operator="between" dxfId="99" priority="-1"><formula>A1:B2</formula></cfRule><cfRule type="colorScale" priority="1"><colorScale><cfvo type="percentile" val="1e999"/><cfvo type="num" val="x"/><color theme="99"/></colorScale></cfRule><cfRule type="top10" rank="0" percent="1" dxfId="0"/><cfRule type="containsBlanks" dxfId="1" priority="2"/></conditionalFormatting><tableParts><tablePart r:id="t1"/></tableParts>"#;
    let more = [
        (
            "xl/worksheets/_rels/a.xml.rels",
            r#"<Relationships><Relationship Id="t1" Type="x/table" Target="../tables/t.xml"/></Relationships>"#,
        ),
        (
            "xl/tables/t.xml",
            r#"<table ref="B2:XFD1048576" headerRowCount="4000000000" totalsRowCount="4000000000"><tableStyleInfo name="TableStyleDark11" showRowStripes="1" showColumnStripes="1" showFirstColumn="1" showLastColumn="1"/></table>"#,
        ),
    ];
    for i in (0..=rules.len()).step_by(11) {
        let all = told(&ruled(sheet, &rules[..i], &more));
        assert!(all.about["sheets"][0]["name"] == "Kasse");
    }
    // And what lies on the cells.
    let anchor = format!(
        "<twoCellAnchor>{}{}{}</twoCellAnchor>",
        corner("from", 0, 0, 0, 0),
        corner("to", 16_383, 0, 1_048_575, 0),
        boxed("x")
    );
    for i in (0..=anchor.len()).step_by(7) {
        let mut all = told(&drawn(&anchor[..i], &[]));
        let _ = all.thing(1, None);
        assert!(all.about["sheets"][0]["name"] == "Kasse");
    }
    let mut drawn = 0;
    let ends = (0..=ON_OPEN.len()).filter(|i| ON_OPEN.is_char_boundary(*i));
    for i in ends.step_by(5) {
        if let Ok(mut all) = read(&open_drawn(&ON_OPEN[..i]), &Limits::default(), None) {
            drawn += (1..4).filter(|n| all.thing(*n, None).is_ok()).count();
        }
    }
    assert!(drawn > 100, "{drawn}");
    // The sheet itself broken off at every place shows what stands before.
    for i in 0..sheet.len() {
        if sheet.is_char_boundary(i) {
            let all = told(&book("", &sheet[..i], ""));
            assert!(all.about["sheets"][0]["name"] == "Kasse");
        }
    }
}
