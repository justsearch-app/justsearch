//! What a Word file looks like on paper: its looks through styles, lists and tables, what stands
//! beside the text, and an end to everything a stranger's file may ask for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)
use jsr_office::Limits;
use jsr_office::paper::Paper;
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use std::time::Instant;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

fn file(body: &str, beside: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut links = String::from("<Relationships>");
    for (id, kind, target) in beside.iter().map(|(n, k, _)| (n, k, n)) {
        links += &format!(r#"<Relationship Id="{id}" Type="x/{kind}" Target="{target}"/>"#);
    }
    links += r#"<Relationship Id="far" Type="x/image" Target="http://a.example/x.png" TargetMode="External"/>"#;
    links += "</Relationships>";
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // Not packed, or a file of one letter a million times would be refused for that alone.
    let plain =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut put = |name: &str, text: &str| {
        z.start_file(name, plain).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    };
    put(
        "word/document.xml",
        &format!("<w:document {NS}><w:body>{body}</w:body></w:document>"),
    );
    put("word/_rels/document.xml.rels", &links);
    for (name, _, text) in beside {
        put(&format!("word/{name}"), &text.replace("NS", NS));
    }
    z.finish().unwrap().into_inner()
}
fn p(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}
fn open(body: &str, beside: &[(&str, &str, &str)]) -> Paper {
    Paper::open(file(body, beside), Limits::default()).unwrap()
}
fn blocks(paper: &Paper) -> Vec<Value> {
    let count = paper.head()["pieces"].as_u64().unwrap() as usize;
    let all = (1..=count).flat_map(|n| paper.piece(n).unwrap()["blocks"].as_array().unwrap());
    all.cloned().collect()
}
fn read(body: &str) -> Vec<Value> {
    blocks(&open(body, &[]))
}
/// All words in the order they are told in.
fn words(v: &Value) -> String {
    match v {
        Value::Array(a) => match &a[..] {
            [Value::Number(_), Value::String(t)] => t.clone(),
            _ => a.iter().map(words).collect(),
        },
        Value::Object(o) => o.values().map(words).collect(),
        _ => String::new(),
    }
}
fn run<'a>(paper: &'a Paper, block: &Value) -> &'a Value {
    &paper.head()["runs"][block["r"][0][0].as_u64().unwrap() as usize]
}

#[test]
fn letters_and_paragraphs_look_as_their_style_and_what_it_is_based_on_say() {
    let styles = r#"<w:styles NS><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
      <w:style w:type="paragraph" w:styleId="Base"><w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:b/><w:color w:val="102030"/></w:rPr></w:style>
      <w:style w:type="paragraph" w:styleId="Head"><w:basedOn w:val="Base"/><w:rPr><w:sz w:val="40"/></w:rPr></w:style></w:styles>"#;
    let body = r#"<w:p><w:pPr><w:pStyle w:val="Head"/></w:pPr><w:r><w:t>Tide</w:t></w:r><w:r><w:rPr><w:b w:val="0"/><w:i/></w:rPr><w:t xml:space="preserve"> tables</w:t></w:r></w:p>"#;
    let paper = open(body, &[("styles.xml", "styles", styles)]);
    let first = blocks(&paper)[0].clone();
    let look = run(&paper, &first);
    assert_eq!(
        json!([
            look["font"],
            look["size"],
            look["bold"],
            look["italic"],
            look["color"]
        ]),
        json!(["Calibri", 20.0, true, false, [16, 32, 48, 1000]])
    );
    let other = &paper.head()["runs"][first["r"][1][0].as_u64().unwrap() as usize];
    assert_eq!(
        (&other["bold"], &other["italic"]),
        (&json!(false), &json!(true))
    );
    let para = &paper.head()["paras"][first["p"].as_u64().unwrap() as usize];
    assert_eq!(para["align"], json!(1));
    assert_eq!(words(&first["r"]), "Tide tables");
}

#[test]
fn letters_without_a_colour_are_white_on_a_dark_ground() {
    let at = |fill: &str| {
        let body = format!(
            r#"<w:p><w:pPr><w:shd w:val="clear" w:fill="{fill}"/></w:pPr><w:r><w:t>Low</w:t></w:r></w:p>"#
        );
        let paper = open(&body, &[]);
        run(&paper, &blocks(&paper)[0])["color"].clone()
    };
    assert_eq!(at("101010"), json!([255, 255, 255, 1000]));
    assert_eq!(at("F0F0F0"), Value::Null);
}

#[test]
fn a_list_has_its_signs_and_counts_on() {
    let lists = r#"<w:numbering NS><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="5"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#;
    let item = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="5"/></w:numPr></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
    let paper = open(&item.repeat(2), &[("numbering.xml", "numbering", lists)]);
    let all = blocks(&paper);
    assert_eq!(
        (&all[0]["label"]["t"], &all[1]["label"]["t"]),
        (&json!("1."), &json!("2."))
    );
    let para = &paper.head()["paras"][all[0]["p"].as_u64().unwrap() as usize];
    assert_eq!(
        (&para["left"], &para["first"]),
        (&json!(36.0), &json!(-18.0))
    );
}

#[test]
fn what_is_hidden_or_taken_out_is_not_on_the_page() {
    let body = format!(
        r#"<w:p><w:r><w:t>Shown</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>Hidden</w:t></w:r><w:del><w:r><w:delText>Gone</w:delText><w:t>Gone</w:t></w:r></w:del><w:ins><w:r><w:t xml:space="preserve"> new</w:t></w:r></w:ins></w:p>{}"#,
        p("Next")
    );
    assert_eq!(words(&json!(read(&body))), "Shown newNext");
}

#[test]
fn a_field_shows_its_answer_and_a_page_number_is_counted_on_the_page() {
    let sign = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let field = |asks: &str, says: &str| {
        format!(
            "{}<w:r><w:instrText>{asks}</w:instrText></w:r>{}<w:r><w:t>{says}</w:t></w:r>{}",
            sign("begin"),
            sign("separate"),
            sign("end")
        )
    };
    let body = format!(
        "<w:p>{}{}</w:p>",
        field(" HYPERLINK \"http://a.example\" ", "Harbour"),
        field(" PAGE ", "7")
    );
    let all = read(&body);
    assert_eq!(words(&all[0]), "Harbour");
    assert_eq!(all[0]["r"][1]["field"], json!("page"));
    // A field that is never closed, and more in each other than anyone writes.
    let open = format!("<w:p>{}</w:p>{}", sign("begin").repeat(500), p("after"));
    assert!(read(&open).len() > 1);
}

#[test]
fn a_note_stands_at_the_foot_with_its_number() {
    let notes = r#"<w:footnotes NS><w:footnote w:id="3"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> At low water</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let ends = r#"<w:endnotes NS><w:endnote w:id="2"><w:p><w:r><w:t>At the end</w:t></w:r></w:p></w:endnote></w:endnotes>"#;
    let body = r#"<w:p><w:r><w:t>Tide</w:t><w:footnoteReference w:id="3"/><w:footnoteReference w:id="99"/><w:endnoteReference w:id="2"/></w:r></w:p>"#;
    let paper = open(
        body,
        &[
            ("footnotes.xml", "footnotes", notes),
            ("endnotes.xml", "endnotes", ends),
        ],
    );
    let all = blocks(&paper);
    assert_eq!(words(&all[0]), "Tide12i");
    assert_eq!(all[0]["r"][1], json!({"note": 0}));
    assert_eq!(words(&paper.head()["notes"][0]), "1 At low water");
    assert_eq!(paper.head()["notes"][1], json!([]), "one that is missing");
    assert_eq!(
        (&all[1], &words(&all[2])[..], &all[3]),
        (&json!({"rule": true}), "At the end", &json!({"end": 0}))
    );
}

fn cell(props: &str, inner: &str) -> String {
    format!("<w:tc><w:tcPr>{props}</w:tcPr>{inner}</w:tc>")
}
fn table(rows: &str) -> String {
    format!(
        r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="4000"/></w:tblGrid>{rows}</w:tbl>"#
    )
}

#[test]
fn a_table_has_its_columns_its_joined_cells_and_their_colours() {
    let rows = format!(
        "<w:tr>{}{}</w:tr><w:tr>{}{}</w:tr><w:tr>{}</w:tr>",
        cell(
            r#"<w:vMerge w:val="restart"/><w:shd w:val="clear" w:fill="204060"/>"#,
            &p("A")
        ),
        cell("", &p("B")),
        cell("<w:vMerge/>", &p("")),
        cell("", &p("C")),
        cell(r#"<w:gridSpan w:val="2"/>"#, &p("D"))
    );
    let all = read(&table(&rows));
    let t = &all[0]["t"];
    assert_eq!(t["wide"], json!([100.0, 200.0]));
    let at = |y: usize, x: usize| {
        json!([
            t["rows"][y]["cells"][x]["at"],
            t["rows"][y]["cells"][x]["span"]
        ])
    };
    assert_eq!(
        [at(0, 0), at(0, 1), at(1, 0), at(2, 0)],
        [
            json!([0, [1, 2]]),
            json!([1, [1, 1]]),
            json!([1, [1, 1]]),
            json!([0, [2, 1]])
        ]
    );
    assert_eq!(
        t["rows"][0]["cells"][0]["fill"],
        json!([32, 64, 96, 1000]),
        "its own colour"
    );
}

#[test]
fn a_table_beside_the_text_stands_where_its_file_says() {
    let at = |said: &str| {
        let made = table(&format!("<w:tr>{}</w:tr>", cell("", &p("A"))));
        let props = format!("<w:tblPr><w:tblpPr {said}/>");
        let made = if made.contains("<w:tblPr>") {
            made.replacen("<w:tblPr>", &props, 1)
        } else {
            made.replacen("<w:tbl>", &format!("<w:tbl>{props}</w:tblPr>"), 1)
        };
        let place = read(&made)[0]["float"]["place"].clone();
        ["x", "y"].map(|k| (place[k]["from"].clone(), place[k]["by"].clone()))
    };
    let page = r#"w:vertAnchor="page" w:horzAnchor="margin" w:tblpX="-60" w:tblpY="2760""#;
    assert_eq!(
        at(page),
        [
            (json!("margin"), json!(-3.0)),
            (json!("page"), json!(138.0))
        ]
    );
    let text = r#"w:vertAnchor="text" w:tblpX="20" w:tblpY="20""#;
    assert_eq!(at(text)[1].0, json!("text"));
    assert_eq!(at(r#"w:tblpX="20" w:tblpY="20""#)[1].0, json!("margin"));
}
#[test]
fn tables_in_tables_end_somewhere() {
    let mut deep = p("inmost");
    for _ in 0..30 {
        deep = table(&format!("<w:tr>{}</w:tr>", cell("", &deep)));
    }
    let paper = open(&(p("before") + &deep + &p("after")), &[]);
    let said = words(&json!(blocks(&paper)));
    assert_eq!(
        (&said[..], &paper.head()["cut"]),
        ("beforeafter", &json!(true))
    );
    let deeper =
        "<w:tbl><w:tr><w:tc>".repeat(5000) + &p("x") + &"</w:tc></w:tr></w:tbl>".repeat(5000);
    let shown = open(&(p("before") + &deeper), &[]);
    assert_eq!(words(&json!(blocks(&shown))), "before", "as far as it went");
}

#[test]
fn a_table_beyond_any_measure_ends_within_its_limits() {
    let joined = format!("<w:tr>{}</w:tr>", cell("<w:vMerge/>", ""));
    let one = format!(
        "<w:tr>{}</w:tr>",
        cell(r#"<w:vMerge w:val="restart"/>"#, &p("long"))
    );
    let paper = open(&table(&(one + &joined.repeat(25_000))), &[]);
    let rows = blocks(&paper)[0]["t"]["rows"].as_array().unwrap().len();
    assert!(rows <= 20_000 && paper.head()["cut"] == json!(true));
    assert_eq!(
        blocks(&paper)[0]["t"]["rows"][0]["cells"][0]["span"],
        json!([1, rows])
    );
    // Rows left out at the limit are not counted by the cells that went on into them.
    let start = format!(
        "<w:tr>{}{}</w:tr>",
        cell(r#"<w:vMerge w:val="restart"/>"#, &p("a")),
        cell("", &p("b"))
    );
    let next = format!(
        "<w:tr>{}{}</w:tr>",
        cell("<w:vMerge/>", ""),
        cell("", &p("b").repeat(9))
    );
    let paper = open(&table(&(start + &next.repeat(7_000))), &[]);
    let t = blocks(&paper)[0]["t"].clone();
    let rows = t["rows"].as_array().unwrap().len();
    assert!(rows < 7_000, "{rows}");
    assert_eq!(t["rows"][0]["cells"][0]["span"], json!([1, rows]));
    // Columns by the thousand, and numbers no table has.
    let wide = cell(r#"<w:gridSpan w:val="4000000000"/>"#, "").repeat(3);
    let far = format!(
        r#"<w:tr><w:trPr><w:gridBefore w:val="150"/><w:gridAfter w:val="99999"/></w:trPr>{}</w:tr>"#,
        cell("", &p("x")).repeat(500)
    );
    let t = read(&table(&format!("<w:tr>{wide}</w:tr>{far}")))[0]["t"].clone();
    assert_eq!(t["wide"].as_array().unwrap().len(), 200);
    assert_eq!(t["rows"][1]["cells"].as_array().unwrap().len(), 50);
}

#[test]
fn a_long_text_ends_at_its_limit_and_says_so() {
    let one = open(&p(&"a".repeat(3_500_000)), &[]);
    let said = words(&json!(blocks(&one))).len();
    assert_eq!((said, &one.head()["cut"]), (3_000_000, &json!(true)));
    let many = open(&p("a").repeat(70_000), &[]);
    let all = blocks(&many).len();
    assert!(all <= 60_001 && many.head()["cut"] == json!(true), "{all}");
    let ends = r#"<w:p><w:pPr><w:sectPr/></w:pPr></w:p>"#;
    let cut = open(&ends.repeat(3_000), &[]);
    let sections = cut.head()["sections"].as_array().unwrap().len();
    let named = blocks(&cut).iter().filter(|b| b["end"].is_u64()).count();
    assert_eq!((named, &cut.head()["cut"]), (sections, &json!(true)));
    assert!((2_000..=2_001).contains(&sections));
}

const WHERE: &str = r#"<wp:extent cx="1270000" cy="635000"/>"#;
fn anchored(wrap: &str, inner: &str) -> String {
    format!(
        r#"<w:p><w:r><w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="page"><wp:posOffset>127000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:align>center</wp:align></wp:positionV>{WHERE}{wrap}<a:graphic><a:graphicData>{inner}</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#
    )
}
fn written(inner: &str) -> String {
    format!(
        r#"<wps:wsp><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="101010"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent>{inner}</w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#
    )
}
fn thing(all: &[Value]) -> &Value {
    let mut inner = all[0]["r"].as_array().unwrap().iter();
    inner.find_map(|r| r.get("thing")).unwrap()
}

#[test]
fn the_text_goes_round_a_thing_that_stands_beside_it() {
    let picture = |link: &str| {
        format!(
            r#"<pic:pic><pic:blipFill><a:blip {link}/></pic:blipFill><pic:spPr><a:prstGeom prst="rect"/></pic:spPr></pic:pic>"#
        )
    };
    let body = anchored(
        r#"<wp:wrapSquare wrapText="left"/>"#,
        &picture(r#"r:embed="media/a.png""#),
    );
    let mut paper = open(&body, &[("media/a.png", "image", "points")]);
    let all = blocks(&paper);
    let it = thing(&all);
    assert_eq!(it["size"], json!([100.0, 50.0]));
    let place = &it["place"];
    assert_eq!(
        json!([place["x"], place["y"], place["wrap"], place["side"]]),
        json!([{"from": "page", "to": 0, "by": 10.0}, {"from": "text", "to": 2, "by": 0.0}, 1, 1])
    );
    let number = it["items"][0]["fill"]["picture"].as_u64().unwrap();
    assert_eq!(paper.picture(number as usize, None).unwrap(), b"points");
    assert!(paper.picture(9, None).is_err());
    // What lies outside the file has no number, and its address is told to nobody.
    let far = open(&anchored("", &picture(r#"r:link="far""#)), &[]);
    let told = json!([far.head(), blocks(&far)]).to_string();
    assert!(
        !told.contains("a.example") && !told.contains("\"picture\":"),
        "{told}"
    );
}

#[test]
fn the_words_in_a_shape_stand_in_it_and_are_seen_on_its_colour() {
    let paper = open(&anchored("", &written(&p("Ebb"))), &[]);
    let all = blocks(&paper);
    let block = &thing(&all)["boxes"][0]["blocks"][0];
    assert_eq!(words(block), "Ebb");
    assert_eq!(run(&paper, block)["color"], json!([255, 255, 255, 1000]));
    let mut deep = p("inmost");
    for _ in 0..9 {
        deep = anchored("", &written(&deep));
    }
    assert!(words(&json!(read(&deep))).len() <= 6, "boxes in boxes end");
}

#[test]
fn things_by_the_thousand_end_at_their_limit() {
    let paper = open(&anchored("", &written("")).repeat(6_500), &[]);
    let all = json!(blocks(&paper)).to_string();
    let count = all.matches("\"thing\"").count();
    assert!((1..=6_000).contains(&count), "{count}");
    assert_eq!(paper.head()["cut"], json!(true));
}

#[test]
fn a_sheet_keeps_room_for_words_whatever_it_says() {
    let section = r#"<w:sectPr><w:headerReference w:type="default" r:id="head.xml"/><w:pgSz w:w="NaN" w:h="99999999"/><w:pgMar w:left="90000" w:right="90000" w:top="-1e300" w:gutter="-5"/><w:cols w:num="4000000000" w:space="99999"/><w:pgNumType w:start="-3"/></w:sectPr>"#;
    let head = format!("<w:hdr NS>{}</w:hdr>", p("Head"));
    let paper = open(&(p("x") + section), &[("head.xml", "header", &head)]);
    let s = &paper.head()["sections"][0];
    assert_eq!(s["size"], json!([612.0, 792.0]));
    let of = |k: usize| s["margin"][k].as_f64().unwrap();
    assert!(
        of(1) >= 0.0 && of(3) >= 0.0 && of(1) + of(3) <= 594.1,
        "{s}"
    );
    let columns = s["columns"].as_array().unwrap();
    assert!(columns.len() == 12 && columns.iter().all(|c| c[0].as_f64().unwrap() > 0.0));
    assert_eq!((&s["start"], &s["heads"][0][0]), (&Value::Null, &json!(0)));
    assert_eq!(words(&paper.head()["heads"][0]), "Head");
}

#[test]
fn the_name_of_a_font_is_a_name_and_nothing_else() {
    let body = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="a&quot;;src:url(http://a.example)"/></w:rPr><w:t>x</w:t></w:r></w:p>"#;
    let paper = open(body, &[]);
    let font = run(&paper, &blocks(&paper)[0])["font"].to_string();
    assert!(
        !font.trim_matches('"').contains([';', ':', '(', '/', '"']),
        "{font}"
    );
}

#[test]
fn styles_that_lead_in_a_circle_come_to_an_end() {
    let styles = r#"<w:styles NS><w:style w:type="paragraph" w:styleId="A"><w:basedOn w:val="B"/><w:rPr><w:b/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="B"><w:basedOn w:val="A"/></w:style></w:styles>"#;
    let body = r#"<w:p><w:pPr><w:pStyle w:val="B"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
    let paper = open(body, &[("styles.xml", "styles", styles)]);
    assert_eq!(run(&paper, &blocks(&paper)[0])["bold"], json!(true));
}

#[test]
fn a_file_that_breaks_off_shows_what_was_read_until_then() {
    let body = p("Low water") + "<w:p><w:r><w:t>ne</w:x>";
    let paper = open(&body, &[]);
    assert_eq!(words(&json!(blocks(&paper))), "Low water");
    assert_eq!(paper.head()["cut"], json!(true));
}

#[test]
fn a_damaged_file_ends_in_an_answer() {
    let notes = r#"<w:footnotes NS><w:footnote w:id="3"><w:p/></w:footnote></w:footnotes>"#;
    let body = table(&format!("<w:tr>{}</w:tr>", cell("", &p("a"))))
        + &anchored("<wp:wrapSquare/>", &written(&p("Ebb")))
        + r#"<w:p><w:r><w:footnoteReference w:id="3"/></w:r></w:p>"#;
    let whole = file(&body, &[("footnotes.xml", "footnotes", notes)]);
    let mut opened = 0;
    let mut tried = |bytes: Vec<u8>| {
        if let Ok(mut paper) = Paper::open(bytes, Limits::default()) {
            opened += 1;
            let _ = paper.picture(0, None);
        }
    };
    for i in (0..whole.len()).step_by(11) {
        tried(whole[..i].to_vec());
        let mut other = whole.clone();
        other[i] ^= 0x55;
        tried(other);
    }
    // The same in what is written in it, without the packing around it.
    for i in (0..body.len()).filter(|i| body.is_char_boundary(*i)) {
        tried(file(&body[..i], &[("footnotes.xml", "footnotes", notes)]));
    }
    assert!(opened > 0);
}

#[test]
fn a_file_ends_at_its_time() {
    let late = Limits {
        deadline: Some(Instant::now()),
        ..Limits::default()
    };
    assert!(Paper::open(file(&p("x").repeat(5000), &[]), late).is_err());
}
