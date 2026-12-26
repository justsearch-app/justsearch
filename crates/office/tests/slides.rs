//! What a slide looks like: places and colours through layout, master and theme, within limits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)
use jsr_office::Limits;
use jsr_office::{shapes::said, slides::Deck};
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use std::time::{Duration, Instant};

const NS: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

fn links(all: &[(&str, &str, &str)]) -> String {
    let mut out = String::from("<Relationships>");
    for (id, kind, target) in all {
        let mode = if target.contains(':') {
            " TargetMode=\"External\""
        } else {
            ""
        };
        out += &format!(r#"<Relationship Id="{id}" Type="x/{kind}" Target="{target}"{mode}/>"#);
    }
    out + "</Relationships>"
}
fn tree(shapes: &str) -> String {
    format!("<p:cSld><p:spTree>{shapes}</p:spTree></p:cSld>")
}
fn place(x: u32, y: u32, w: u32, h: u32) -> String {
    let [x, y, w, h] = [x, y, w, h].map(|v| v * 12_700);
    format!(r#"<a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>"#)
}
fn shape(ph: &str, place: &str, text: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="1" name="s"/><p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{place}</p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr/><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"#
    )
}
/// Two slides over one layout and one master; the second is skipped in the show.
fn deck(first: &str, more: &[(&str, &str, &str)]) -> Vec<u8> {
    deck_with(first, more, &[])
}
fn deck_with(first: &str, more: &[(&str, &str, &str)], beside: &[(&str, &str)]) -> Vec<u8> {
    let beside: Vec<_> = beside.iter().map(|(n, b)| (*n, b.as_bytes())).collect();
    deck_of(first, more, &beside)
}
fn deck_of(first: &str, more: &[(&str, &str, &str)], beside: &[(&str, &[u8])]) -> Vec<u8> {
    let theme = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="x"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:accent1><a:srgbClr val="102030"/></a:accent1></a:clrScheme><a:fontScheme name="x"><a:majorFont><a:latin typeface="Head Font"/></a:majorFont><a:minorFont><a:latin typeface="Body Font"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>"#;
    let title = r#"<p:ph type="title"/>"#;
    let mut first_links = vec![
        ("l", "slideLayout", "../slideLayouts/a.xml"),
        ("n", "notesSlide", "../notes/a.xml"),
    ];
    first_links.extend(more);
    let parts = [
        (
            "ppt/presentation.xml",
            format!(
                r#"<p:presentation {NS}><p:sldIdLst><p:sldId r:id="one"/><p:sldId r:id="two"/></p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/><p:defaultTextStyle><a:lvl1pPr><a:defRPr u="sng"/></a:lvl1pPr></p:defaultTextStyle></p:presentation>"#
            ),
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            links(&[
                ("one", "slide", "slides/a.xml"),
                ("two", "slide", "slides/b.xml"),
            ]),
        ),
        (
            "ppt/slides/a.xml",
            format!("<p:sld {NS}>{}</p:sld>", tree(first)),
        ),
        ("ppt/slides/_rels/a.xml.rels", links(&first_links)),
        (
            "ppt/slides/b.xml",
            format!(
                r#"<p:sld {NS} show="0">{}</p:sld>"#,
                tree(&shape(title, "", "Skipped"))
            ),
        ),
        (
            "ppt/slides/_rels/b.xml.rels",
            links(&[("l", "slideLayout", "../slideLayouts/a.xml")]),
        ),
        (
            "ppt/notes/a.xml",
            format!(
                "<p:notes {NS}>{}</p:notes>",
                tree(&shape(r#"<p:ph type="body"/>"#, "", "Say it slowly"))
            ),
        ),
        (
            "ppt/slideLayouts/a.xml",
            format!(
                "<p:sldLayout {NS}>{}</p:sldLayout>",
                tree(&shape(title, &place(100, 50, 300, 60), "Click to edit"))
            ),
        ),
        (
            "ppt/slideLayouts/_rels/a.xml.rels",
            links(&[("m", "slideMaster", "../slideMasters/a.xml")]),
        ),
        (
            "ppt/slideMasters/a.xml",
            format!(
                r#"<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:bgPr></p:bg><p:spTree/></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt1" tx2="dk1" accent1="accent1"/><p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4000" b="1"><a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle></p:txStyles></p:sldMaster>"#
            ),
        ),
        (
            "ppt/slideMasters/_rels/a.xml.rels",
            links(&[("t", "theme", "../theme/a.xml")]),
        ),
        ("ppt/theme/a.xml", theme.into()),
        ("ppt/media/own.png", "not a picture".into()),
    ];
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let own = parts.iter().map(|(n, b)| (*n, b.as_bytes()));
    for (name, body) in own.chain(beside.iter().copied()) {
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(body).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn title() -> String {
    shape(r#"<p:ph type="title"/>"#, "", "Tide tables")
}
fn open(bytes: Vec<u8>) -> Deck {
    Deck::open(bytes, Limits::default()).unwrap()
}
fn first(shapes: &str) -> Value {
    open(deck(shapes, &[])).slide(1, None).unwrap()
}

#[test]
fn a_title_takes_its_place_from_the_layout_and_its_look_from_the_master_and_the_theme() {
    let mut deck = open(deck(&title(), &[]));
    assert_eq!((deck.slides(), deck.size()), (2, (720.0, 540.0)));
    let slide = deck.slide(1, None).unwrap();
    assert_eq!(slide["ground"], json!({"color": [16, 32, 48, 1000]}));
    let items = slide["items"].as_array().unwrap();
    assert_eq!(
        items.len(),
        1,
        "the layout's own prompt is not shown: {slide}"
    );
    assert_eq!(items[0]["at"], json!([100.0, 50.0, 300.0, 60.0]));
    let paragraph = &items[0]["text"]["paragraphs"][0];
    assert_eq!(paragraph["align"], "center");
    let run = &paragraph["runs"][0];
    assert_eq!(run["t"], "Tide tables");
    assert_eq!(run["size"], 40.0);
    assert_eq!(run["bold"], true);
    assert_eq!(run["font"], "Head Font");
    assert_eq!(run["color"], json!([255, 255, 255, 1000]));
}

#[test]
fn notes_and_the_slides_a_show_skips_stay_with_their_numbers() {
    let mut deck = open(deck(&title(), &[]));
    let one = deck.slide(1, None).unwrap();
    assert_eq!(
        (&one["hidden"], &one["notes"]),
        (&json!(false), &json!(["Say it slowly"]))
    );
    assert_eq!(said(&one), "Tide tables\nSay it slowly\n");
    let two = deck.slide(2, None).unwrap();
    assert_eq!(
        (&two["hidden"], said(&two)),
        (&json!(true), "Skipped\n".into())
    );
    assert!(deck.slide(0, None).is_err() && deck.slide(3, None).is_err());
}

#[test]
fn what_a_shape_says_that_is_switched_off_comes_beside_the_slide() {
    let off = shape("", &place(10, 10, 20, 20), "Ebb").replacen(
        "<p:cNvPr ",
        r#"<p:cNvPr hidden="1" "#,
        1,
    );
    assert!(off.contains("hidden"), "{off}");
    let group = format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="1" name="g" hidden="1"/></p:nvGrpSpPr><p:grpSpPr/>{}</p:grpSp>"#,
        shape("", &place(10, 10, 20, 20), "Flood")
    );
    let slide = first(&format!(
        "{}{off}{group}",
        shape("", &place(1, 1, 20, 20), "Tide")
    ));
    assert_eq!(slide["items"].as_array().unwrap().len(), 1);
    assert_eq!(slide["unseen"], json!(["Ebb", "Flood"]));
    assert_eq!(said(&slide), "Tide\nSay it slowly\nEbb\nFlood\n");
}

#[test]
fn a_shape_without_a_place_still_says_its_words() {
    let date = shape(r#"<p:ph type="dt" idx="77"/>"#, "", "Neap tide");
    let tide = shape("", &place(1, 1, 20, 20), "Tide");
    let slide = first(&(tide + &date));
    assert_eq!(slide["items"].as_array().unwrap().len(), 1);
    assert_eq!(slide["unseen"], json!(["Neap tide"]));
}

#[test]
fn a_slide_too_long_to_be_drawn_still_has_its_words() {
    // Each of another number: a file that packs too well is refused before.
    let many: String = (0..400_000u32)
        .map(|n| format!("<a:gs pos=\"{}\"/>", n.wrapping_mul(2_654_435_761)))
        .collect();
    let slide = first(&format!(
        "{}<p:sp><p:spPr>{many}</p:spPr></p:sp>",
        shape("", &place(1, 1, 20, 20), "Tide")
    ));
    assert_eq!(slide, json!({"words": ["Tide"]}));
    assert_eq!(said(&slide), "Tide\n");
}

#[test]
fn a_shape_in_a_group_stands_where_the_group_puts_it() {
    let inner = shape("", &place(10, 10, 20, 20), "x");
    let slide = first(&format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="1" name="g"/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="1270000" y="0"/><a:ext cx="2540000" cy="1270000"/><a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="1270000"/></a:xfrm></p:grpSpPr>{inner}</p:grpSp>"#
    ));
    assert_eq!(slide["items"][0]["at"], json!([120.0, 10.0, 40.0, 20.0]));
}

#[test]
fn only_pictures_inside_the_file_are_named() {
    let shown = |id: &str| {
        format!(
            r#"<p:pic><p:nvPicPr><p:cNvPr id="1" name="p"/></p:nvPicPr><p:blipFill><a:blip r:embed="{id}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}</p:spPr></p:pic>"#,
            place(0, 0, 10, 10)
        )
    };
    let bytes = deck(
        &(shown("away") + &shown("up") + &shown("none") + &shown("own")),
        &[
            ("away", "image", "http://127.0.0.1/x.png"),
            ("up", "image", "../../../../etc/hostname"),
            ("own", "image", "../media/own.png"),
        ],
    );
    let mut deck = open(bytes);
    let slide = deck.slide(1, None).unwrap();
    let mut given = 0;
    for item in slide["items"].as_array().unwrap() {
        let Some(n) = item["fill"]["picture"].as_u64() else {
            assert_eq!(item["missing"]["kind"], "picture");
            continue;
        };
        if let Ok(bytes) = deck.picture(n as usize, None) {
            assert_eq!(bytes, b"not a picture");
            given += 1;
        }
    }
    assert_eq!(given, 1, "{slide}");
    assert!(deck.picture(99, None).is_err());
}

#[test]
fn a_crowded_slide_stays_within_its_limit() {
    let one = shape("", &place(0, 0, 10, 10), "x");
    let crowded = first(&one.repeat(4000));
    assert!(crowded["items"].as_array().unwrap().len() <= 3000);
}

#[test]
fn groups_in_groups_end_somewhere() {
    let one = shape("", &place(0, 0, 10, 10), "x");
    let group = format!("<p:grpSp><p:grpSpPr>{}</p:grpSpPr>", place(0, 0, 9, 9));
    let deep = group.repeat(60) + &one + &"</p:grpSp>".repeat(60);
    let deep = first(&deep);
    assert_eq!((&deep["items"], &deep["cut"]), (&json!([]), &json!(true)));
    let deeper = "<p:grpSp>".repeat(5000) + &one + &"</p:grpSp>".repeat(5000);
    assert!(open(deck(&deeper, &[])).slide(1, None).is_err());
}

#[test]
fn a_wordy_slide_stays_within_its_limit() {
    let wordy = first(&shape("", &place(0, 0, 10, 10), &"long ".repeat(200_000)));
    assert!(said(&wordy).len() <= 200_100);
}

#[test]
fn a_shape_beyond_any_measure_is_left_out() {
    let wild = first(&shape(
        "",
        r#"<a:xfrm rot="99999999999"><a:off x="-9e30" y="NaN"/><a:ext cx="1e300" cy="5"/></a:xfrm>"#,
        "x",
    ));
    assert_eq!(wild["items"], json!([]));
}

#[test]
fn a_slide_ends_at_its_time() {
    let one = shape("", &place(0, 0, 10, 10), "x");
    let mut deck = open(deck(&one.repeat(3000), &[]));
    assert!(deck.slide(1, Some(Instant::now())).is_err());
    let soon = Instant::now().checked_add(Duration::from_secs(20));
    assert!(deck.slide(1, soon).is_ok(), "the next one has its own time");
}

#[test]
fn a_damaged_presentation_ends_in_an_answer() {
    let whole = deck(&title(), &[]);
    let mut opened = 0;
    let mut tried = |bytes: Vec<u8>| {
        let Ok(mut deck) = Deck::open(bytes, Limits::default()) else {
            return;
        };
        opened += 1;
        for n in 1..=deck.slides().min(3) {
            let _ = deck.slide(n, None);
        }
        let _ = deck.picture(0, None);
    };
    for i in (0..whole.len()).step_by(37) {
        tried(whole[..i].to_vec());
        let mut other = whole.clone();
        other[i] ^= 0x55;
        tried(other);
    }
    assert!(opened > 0);
}

/// A frame at 10, 20 with a size of 200 to 100 around something of its own kind.
fn framed(inner: &str) -> String {
    let at = place(10, 20, 200, 100).replace("a:xfrm", "p:xfrm");
    format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="g"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>{at}<a:graphic><a:graphicData uri="x">{inner}</a:graphicData></a:graphic></p:graphicFrame>"#
    )
}

#[test]
fn what_is_not_drawn_is_named_at_its_place() {
    let far = format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="5" name="p"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:link="away"/></p:blipFill><p:spPr>{}</p:spPr></p:pic>"#,
        place(1, 2, 30, 40)
    );
    let shapes = framed("<x:thing/>") + &framed("<d:relIds r:dm=\"d\"/>") + &far;
    let data = "<d:dataModel xmlns:a=\"a\"><d:ptLst><d:pt><d:t><a:p><a:r><a:t>Ebb</a:t></a:r></a:p></d:t></d:pt></d:ptLst></d:dataModel>";
    let mut deck = open(deck_with(
        &shapes,
        &[("d", "diagramData", "../diagrams/data1.xml")],
        &[("ppt/diagrams/data1.xml", data)],
    ));
    let slide = deck.slide(1, None).unwrap();
    let told: Vec<_> = slide["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| json!([i["at"], i["missing"]["kind"], i["missing"]["words"]]))
        .collect();
    assert_eq!(
        json!(told),
        json!([
            [[10.0, 20.0, 200.0, 100.0], "object", []],
            [[10.0, 20.0, 200.0, 100.0], "diagram", ["Ebb"]],
            [[1.0, 2.0, 30.0, 40.0], "picture", []]
        ])
    );
    assert_eq!(slide["cut"], false);
    assert!(said(&slide).starts_with("Ebb\n"));
}

const CHART: &str = r#"<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Tides </a:t></a:r><a:r><a:t>by month</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:tx><c:strRef><c:f>A1</c:f><c:strCache><c:pt idx="0"><c:v>High</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strRef><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>May</c:v></c:pt><c:pt idx="1"><c:v>June</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>3</c:v></c:pt><c:pt idx="1"><c:v>5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"#;

fn with_chart(xml: &str) -> Value {
    let mut deck = open(deck_with(
        &framed("<c:chart r:id=\"c\"/>"),
        &[("c", "chart", "../charts/chart1.xml")],
        &[("ppt/charts/chart1.xml", xml)],
    ));
    deck.slide(1, None).unwrap()
}
#[test]
fn a_chart_that_is_not_drawn_has_its_words() {
    let slide = with_chart(&CHART.replace("barChart", "surfaceChart"));
    assert_eq!(
        slide["items"][0]["missing"],
        json!({"kind": "chart", "words": ["Tides by month", "High", "May", "June"]})
    );
}
/// The words of a chart, and its areas of a colour: where each begins, how wide and how high.
fn chart_words(slide: &Value) -> Vec<String> {
    let parts = slide["items"][0]["drawing"]["parts"].as_array().unwrap();
    let word = |p: &Value| p["t"].as_str().map(str::to_owned);
    parts.iter().filter_map(word).collect()
}
fn chart_areas(slide: &Value, color: [u8; 3]) -> Vec<[f64; 4]> {
    let parts = slide["items"][0]["drawing"]["parts"].as_array().unwrap();
    let color = json!([color[0], color[1], color[2], 1000]);
    let area = |p: &&Value| p["fill"] == color;
    let ends = |d: &Value, from: usize| {
        let all = d
            .as_array()
            .unwrap()
            .chunks(3)
            .filter_map(|c| c.get(from)?.as_f64());
        all.fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)))
    };
    parts
        .iter()
        .filter(area)
        .map(|p| {
            let (x, y) = (ends(&p["d"], 1), ends(&p["d"], 2));
            [x.0, y.0, x.1 - x.0, y.1 - y.0]
        })
        .collect()
}
const FIRST: [u8; 3] = [16, 32, 48];

#[test]
fn the_bars_of_a_chart_are_as_high_as_their_values() {
    let axes = r#"<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:majorGridlines/></c:valAx>"#;
    let slide = with_chart(&CHART.replace("</c:barChart>", axes));
    let drawing = &slide["items"][0]["drawing"];
    assert_eq!(drawing["view"], json!([0.0, 0.0, 200.0, 100.0]), "{slide}");
    let bars = chart_areas(&slide, FIRST);
    let [may, june] = &bars[..] else {
        panic!("{slide}")
    };
    assert!((may[3] / june[3] - 0.6).abs() < 0.01, "{bars:?}");
    assert!(
        (may[1] + may[3] - june[1] - june[3]).abs() < 0.02,
        "{bars:?}"
    );
    assert!(may[0] + may[2] < june[0] && may[2] > 5.0);
    let words = chart_words(&slide);
    for word in ["Tides by month", "May", "June", "0", "10"] {
        assert!(words.iter().any(|w| w == word), "{word} {words:?}");
    }
    assert!(said(&slide).contains("May"));
    // Without axes there is nothing to stand between.
    assert!(with_chart(CHART)["items"][0]["missing"].is_object());
}

#[test]
fn the_slices_of_a_chart_say_their_share() {
    let labels =
        r#"<c:varyColors val="0"/><c:dLbls><c:showPercent val="1"/></c:dLbls></c:pieChart>"#;
    let pie = CHART
        .replace("<c:barDir val=\"col\"/>", "")
        .replace("</c:barChart>", labels)
        .replace("<c:barChart>", "<c:pieChart>")
        .replace(
            "</c:chart></c:chartSpace>",
            "<c:legend/></c:chart></c:chartSpace>",
        );
    let slide = with_chart(&pie);
    let words = chart_words(&slide);
    assert!(
        words.contains(&"38%".to_owned()) && words.contains(&"63%".to_owned()),
        "{words:?}"
    );
    assert!(chart_areas(&slide, FIRST).len() >= 2, "{slide}");
}

#[test]
fn a_chart_keeps_its_own_colours_and_what_was_put_on_it() {
    let pie = CHART
        .replace("barChart", "pieChart")
        .replace("<c:barDir val=\"col\"/>", "");
    let theme = r#"<a:themeOverride xmlns:a="a"><a:clrScheme><a:accent1><a:srgbClr val="AA0000"/></a:accent1></a:clrScheme></a:themeOverride>"#;
    let corner =
        |name: &str, x: f64, y: f64| format!("<d:{name}><d:x>{x}</d:x><d:y>{y}</d:y></d:{name}>");
    let note = format!(
        "<c:userShapes xmlns:c=\"c\"><d:relSizeAnchor>{}{}{}</d:relSizeAnchor></c:userShapes>",
        corner("from", 0.5, 0.5),
        corner("to", 0.75, 1.0),
        // Written when the chart was twice as large.
        shape("", &place(200, 100, 100, 100), "Springs").replace("p:", "d:")
    );
    let own = links(&[
        ("t", "themeOverride", "../theme/own.xml"),
        ("u", "chartUserShapes", "../drawings/own.xml"),
    ]);
    let mut deck = open(deck_with(
        &framed("<c:chart r:id=\"c\"/>"),
        &[("c", "chart", "../charts/chart1.xml")],
        &[
            ("ppt/charts/chart1.xml", &pie),
            ("ppt/charts/_rels/chart1.xml.rels", &own),
            ("ppt/theme/own.xml", theme),
            ("ppt/drawings/own.xml", &note),
        ],
    ));
    let slide = deck.slide(1, None).unwrap();
    assert_eq!(chart_areas(&slide, [170, 0, 0]).len(), 1, "{slide}");
    assert_eq!(
        slide["items"][1]["at"],
        json!([110.0, 70.0, 50.0, 50.0]),
        "{slide}"
    );
    assert!(said(&slide).contains("Springs"));
}

#[test]
fn a_long_label_on_end_begins_with_its_beginning_and_stays_in_the_chart() {
    let axes = r#"<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:txPr><a:bodyPr rot="-5400000"/><a:p><a:pPr><a:defRPr sz="1000"/></a:pPr></a:p></c:txPr></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#;
    // Its plot leaves 20 points below for the names.
    let inner = r#"<c:plotArea><c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.2"/><c:y val="0.2"/><c:w val="0.7"/><c:h val="0.6"/></c:manualLayout></c:layout>"#;
    let long = "Autumn and the storms that came before the first frost of the year";
    let slide = with_chart(
        &CHART
            .replace("</c:barChart>", axes)
            .replace("May", long)
            .replace("<c:plotArea>", inner),
    );
    let words = chart_words(&slide);
    let own = words.iter().find(|w| w.starts_with("Au"));
    let own = own.unwrap_or_else(|| panic!("{words:?}"));
    assert!(own.ends_with('…') && own.chars().count() <= 5, "{own}");
}

#[test]
fn a_leaning_label_ends_where_the_legend_below_it_begins() {
    let place = |inner: &str, x: f64, y: f64, w: f64, h: f64| {
        format!(
            r#"<c:layout><c:manualLayout>{inner}<c:xMode val="edge"/><c:yMode val="edge"/><c:x val="{x}"/><c:y val="{y}"/><c:w val="{w}"/><c:h val="{h}"/></c:manualLayout></c:layout>"#
        )
    };
    let axes = r#"<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:txPr><a:bodyPr rot="-5400000"/><a:p><a:pPr><a:defRPr sz="1000"/></a:pPr></a:p></c:txPr></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#;
    let plot = place(r#"<c:layoutTarget val="inner"/>"#, 0.2, 0.05, 0.7, 0.35);
    let label = |x: f64| {
        // The legend stands 20 points below the plot, under this name or under the other one.
        let key = place("", x, 0.62, 0.3, 0.1);
        let key = format!("</c:plotArea><c:legend><c:legendPos val=\"b\"/>{key}</c:legend>");
        let chart = CHART
            .replace("</c:barChart>", axes)
            .replace(
                "May",
                "Autumn and the storms that came before the first frost",
            )
            .replace("<c:plotArea>", &format!("<c:plotArea>{plot}"))
            .replace("</c:plotArea>", &key);
        let words = chart_words(&with_chart(&chart));
        let own = words.iter().find(|w| w.starts_with("Au"));
        own.unwrap_or_else(|| panic!("{words:?}")).clone()
    };
    let (under, beside) = (label(0.225), label(0.6));
    assert!(
        under.ends_with('…') && under.chars().count() <= 5,
        "{under}"
    );
    assert!(beside.chars().count() > 5, "{beside}");
}

#[test]
fn a_legend_moved_below_the_chart_leaves_it_its_whole_width() {
    let axes = r#"<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#;
    // Its place is still told as on the right.
    let wide = |y: f64| {
        let legend = format!(
            r#"</c:plotArea><c:legend><c:legendPos val="r"/><c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.6"/><c:y val="{y}"/></c:manualLayout></c:layout></c:legend>"#
        );
        let chart = CHART
            .replace("</c:barChart>", axes)
            .replace("</c:plotArea>", &legend)
            .replace("<c:v>High</c:v>", "<c:v>Of high water</c:v>");
        let slide = with_chart(&chart);
        let frame = &slide["items"][0]["drawing"]["clips"][0]["d"];
        frame[4].as_f64().unwrap() - frame[1].as_f64().unwrap()
    };
    assert!(wide(0.85) > 150.0, "{}", wide(0.85));
}

/// A word of a chart, with its place.
fn chart_word(slide: &Value, word: &str) -> Value {
    let parts = slide["items"][0]["drawing"]["parts"].as_array().unwrap();
    let own = parts.iter().find(|p| p["t"] == word);
    own.unwrap_or_else(|| panic!("{word}: {parts:?}")).clone()
}

#[test]
fn a_legend_put_at_the_edge_of_a_chart_ends_inside_it() {
    let axes = r#"<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#;
    let legend = r#"</c:plotArea><c:legend><c:legendPos val="r"/><c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.9"/><c:y val="0.4"/></c:manualLayout></c:layout></c:legend>"#;
    let chart = CHART
        .replace("</c:barChart>", axes)
        .replace("</c:plotArea>", legend);
    let word = chart_word(&with_chart(&chart), "Series1");
    // The chart is 200 points wide, and the name about 37.
    assert!(word["x"].as_f64().unwrap() < 162.0, "{word}");
}

#[test]
fn the_last_label_under_a_chart_that_ends_at_it_is_not_cut() {
    let axes = r#"<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:crossBetween val="midCat"/></c:valAx>"#;
    let chart = CHART
        .replace("</c:barChart>", axes)
        .replace("June", "Late summer")
        .replace("barChart", "lineChart");
    let word = chart_word(&with_chart(&chart), "Late summer");
    // It stands with its middle there, and is about 52 points long.
    assert!(word["x"].as_f64().unwrap() < 174.0, "{word}");
}

#[test]
fn a_name_in_a_legend_stays_on_one_line_where_its_frame_is_that_high() {
    let side = |k: &str, v: f64| format!("<c:{k} val=\"{v}\"/>");
    let place = [
        side("xMode", 0.0).replace("\"0\"", "\"edge\""),
        side("yMode", 0.0).replace("\"0\"", "\"edge\""),
        side("x", 0.6),
        side("y", 0.4),
        side("w", 0.25),
        side("h", 0.13),
    ]
    .concat();
    let legend = format!(
        "</c:plotArea><c:legend><c:legendPos val=\"r\"/><c:layout><c:manualLayout>{place}</c:manualLayout></c:layout><c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr sz=\"1000\"/></a:pPr></a:p></c:txPr></c:legend>"
    );
    let axes = r#"<c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#;
    let chart = CHART
        .replace("</c:barChart>", axes)
        .replace("</c:plotArea>", &legend);
    let words = chart_words(&with_chart(&chart.replace(
        "<c:pt idx=\"0\"><c:v>High",
        "<c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>High tide",
    )));
    assert!(words.iter().any(|w| w == "High tide"), "{words:?}");
}

/// The time this thread has worked, whatever else keeps the computer busy.
fn worked() -> Duration {
    let told = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let nanos = told.split(' ').next().and_then(|n| n.parse().ok());
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    nanos.map_or_else(|| START.elapsed(), Duration::from_nanos)
}

#[test]
fn a_chart_with_wild_numbers_ends_in_an_answer() {
    let more = r#"<c:gapWidth val="150"/><c:dLbls><c:showVal val="1"/></c:dLbls><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:tickLblSkip val="1"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:scaling><c:max val="9"/><c:min val="0"/><c:logBase val="10"/></c:scaling><c:majorUnit val="1"/><c:majorGridlines/></c:valAx>"#;
    let base = CHART.replace("</c:barChart>", more);
    let many = "<c:ptCount val=\"4000000000\"/>";
    assert!(
        with_chart(&base.replace("<c:ptCount val=\"2\"/>", many))["items"][0]["missing"]
            .is_object()
    );
    let started = worked();
    let mut drawn = 0;
    for kind in [
        "barChart",
        "lineChart",
        "areaChart",
        "pieChart",
        "doughnutChart",
        "scatterChart",
        "bubbleChart",
    ] {
        let base = base.replace("barChart", kind);
        let places: Vec<_> = base.match_indices("val=\"").map(|(i, _)| i + 5).collect();
        for (n, i) in places.into_iter().enumerate() {
            let end = i + base[i..].find('"').unwrap();
            for wild in ["-1", "0", "1e11", "-1e300", "1e-12", "NaN", "", "max"] {
                let v = base.match_indices("<c:v>").nth(4).unwrap().0 + 5;
                let mut both = [(v..v + 1, ["1e14", "-3", "0"][n % 3]), (i..end, wild)];
                both.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
                let mut other = base.clone();
                for (r, by) in both {
                    other.replace_range(r, by);
                }
                let slide = with_chart(&other);
                drawn += usize::from(slide["items"][0]["drawing"].is_object());
            }
        }
    }
    assert!(drawn > 500, "{drawn}");
    let took = worked() - started;
    assert!(took < Duration::from_secs(40), "{took:?}");
}
/// A picture in a frame of 100 to 100, with more in its `blip` and in its properties.
fn shown(blip: &str, props: &str) -> String {
    format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="6" name="p"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="m">{blip}</a:blip></p:blipFill><p:spPr>{}{props}</p:spPr></p:pic>"#,
        place(0, 0, 100, 100)
    )
}
fn with_drawing(name: &str, bytes: &[u8]) -> Deck {
    let (part, link) = (format!("ppt/media/{name}"), format!("../media/{name}"));
    open(deck_of(
        &shown("", ""),
        &[("m", "image", &link)],
        &[(&part, bytes)],
    ))
}
fn drawing(name: &str, bytes: &[u8]) -> Value {
    let slide = with_drawing(name, bytes).slide(1, None).unwrap();
    slide["items"][0]["drawing"].clone()
}
fn longs(all: &[i32]) -> Vec<u8> {
    all.iter().flat_map(|v| v.to_le_bytes()).collect()
}
/// An enhanced metafile with a frame of 200 to 100, on a device with one point to a unit.
fn emf(orders: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut head = longs(&[1, 108, 0, 0, 199, 99, 0, 0, 200, 100, 0x464D_4520, 0x10000]);
    head.extend(longs(&[0, 0, 10, 0, 0, 0, 1000, 1000, 10, 10]));
    head.resize(108, 0);
    for (kind, body) in orders.iter().chain([&(14, vec![0; 12])]) {
        head.extend(kind.to_le_bytes());
        head.extend(u32::try_from(8 + body.len()).unwrap().to_le_bytes());
        head.extend(body);
    }
    head
}
fn boxed(kind: u32, l: i32, t: i32, r: i32, b: i32) -> (u32, Vec<u8>) {
    (kind, longs(&[l, t, r, b]))
}
fn whole_box(l: i32, t: i32, r: i32, b: i32) -> Value {
    json!([0.0, l, t, 1.0, r, t, 1.0, r, b, 1.0, l, b, 3.0])
}
fn same(a: &Value, b: &Value) -> bool {
    let of = |v: &Value| -> Vec<f64> {
        let all = v.as_array().into_iter().flatten();
        all.filter_map(Value::as_f64).collect()
    };
    of(a) == of(b)
}
/// The start of a group, told in the notes of a drawing.
fn group(corners: [i32; 4]) -> (u32, Vec<u8>) {
    let mut body = longs(&[28, 0]);
    body[4..8].copy_from_slice(b"GDIC");
    body.extend(longs(&[2]));
    body.extend(longs(&corners));
    (70, body)
}
const RED: i32 = 0x0000_00FF;
const BLUE: i32 = 0x00FF_0000;

#[test]
fn an_enhanced_metafile_is_its_areas_and_words_in_its_own_frame() {
    let mut words = longs(&[0, 0, 0, 0, 1, 0, 0, 5, 40, 3, 76, 0, 0, 0, 0, 0, 0]);
    words.extend([b'E', 0, b'b', 0, b'b', 0, 0, 0]);
    let mut font = longs(&[3, -8, 0, 0, 0, 700, 1, 0]);
    font.extend("Head Font\0".encode_utf16().flat_map(u16::to_le_bytes));
    font.resize(92, 0);
    let made = drawing(
        "a.emf",
        &emf(&[
            // Twice as many units as points.
            (17, longs(&[8])),
            (9, longs(&[400, 200])),
            (11, longs(&[200, 100])),
            (39, longs(&[1, 0, RED, 0])),
            (37, longs(&[1])),
            (38, longs(&[2, 0, 4, 0, BLUE])),
            (37, longs(&[2])),
            boxed(43, 20, 10, 60, 30),
            (82, font),
            (37, longs(&[3])),
            (24, longs(&[BLUE])),
            (84, words),
        ]),
    );
    assert_eq!(made["view"], json!([0.0, 0.0, 200.0, 100.0]));
    let [area, label] = &made["parts"].as_array().unwrap()[..] else {
        panic!("{made}")
    };
    assert!(same(&area["d"], &whole_box(10, 5, 30, 15)), "{area}");
    assert_eq!(area["fill"], json!([255, 0, 0, 1000]));
    assert_eq!(
        area["line"],
        json!({"color": [0, 0, 255, 1000], "width": 2.0, "dash": 0})
    );
    assert_eq!(
        json!([label["t"], label["font"], label["bold"], label["italic"]]),
        json!(["Ebb", "Head Font", true, true])
    );
    // Told from the top of the line, it stands on the line of its letters.
    assert_eq!(
        json!([label["x"], label["y"], label["size"]]),
        json!([2.5, 23.64, 4.0])
    );
    assert_eq!(label["color"], json!([0, 0, 255, 1000]));
}

#[test]
fn what_a_metafile_cuts_off_stays_cut_off() {
    let made = drawing(
        "a.emf",
        &emf(&[
            (33, vec![]),
            boxed(30, 0, 0, 100, 100),
            // From here on no later cut may show more than this one.
            (28, vec![]),
            boxed(30, 0, 0, 50, 50),
            boxed(43, 1, 1, 90, 90),
            (75, longs(&[0, 5])),
            boxed(43, 2, 2, 90, 90),
            (34, longs(&[-1])),
            boxed(43, 3, 3, 90, 90),
        ]),
    );
    let clips: Vec<_> = made["parts"].as_array().unwrap().iter().collect();
    let clips: Vec<_> = clips.iter().map(|p| &p["clip"]).collect();
    assert_eq!(json!(clips), json!([1, 0, null]));
    assert_eq!(
        json!([made["clips"][0]["within"], made["clips"][1]["within"]]),
        json!([null, 0])
    );
}

#[test]
fn a_drawing_cut_away_inside_a_metafile_is_not_shown() {
    let red = [(39, longs(&[1, 0, RED, 0])), (37, longs(&[1]))];
    let mut orders = vec![group([-400, 0, -10, 90]), boxed(43, 0, 0, 9, 9)];
    orders.extend(red);
    let mut end = longs(&[8, 0, 3]);
    end[4..8].copy_from_slice(b"GDIC");
    orders.extend([(70, end), boxed(43, 5, 5, 9, 9)]);
    orders.extend([group([0, 0, 190, 90]), boxed(43, 6, 6, 9, 9)]);
    let made = drawing("a.emf", &emf(&orders));
    let parts = made["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2, "{made}");
    // Colours chosen inside it still hold after it.
    assert_eq!(parts[0]["fill"], json!([255, 0, 0, 1000]));
}

/// Old programs show a colour one can see through by turning a place over, taking away what a
/// fine pattern leaves dark, and turning it over again.
#[test]
fn a_veil_in_a_metafile_is_seen_through() {
    let mut over = longs(&[0, 0, 0, 0, 5, 5, 30, 20, 0x005A_0049]);
    over.resize(92, 0);
    // Two rows of one bit each: one light, one dark.
    let mut pattern = longs(&[2, 0, 32, 48, 80, 8, 40, 32, 2]);
    pattern.extend([1, 0, 1, 0]);
    pattern.resize(64, 0);
    pattern.extend([0, 0, 0, 0, 255, 255, 255, 0]);
    pattern.extend([255, 255, 255, 255, 0, 0, 0, 0]);
    let made = drawing(
        "a.emf",
        &emf(&[
            (39, longs(&[1, 0, RED, 0])),
            (37, longs(&[1])),
            (76, over.clone()),
            (20, longs(&[9])),
            (94, pattern),
            (37, longs(&[2])),
            boxed(43, 5, 5, 35, 25),
            (20, longs(&[13])),
            (37, longs(&[1])),
            (76, over),
            boxed(43, 50, 50, 60, 60),
        ]),
    );
    let fills: Vec<_> = made["parts"].as_array().unwrap().iter().collect();
    let fills: Vec<_> = fills.iter().map(|p| &p["fill"]).collect();
    assert_eq!(json!(fills), json!([[255, 0, 0, 502], [255, 0, 0, 1000]]));
}

#[test]
fn words_beside_what_a_metafile_shows_are_left_out() {
    let word = |x: i32, y: i32, c: u8| {
        let mut b = longs(&[0, 0, 0, 0, 1, 0, 0, x, y, 1, 76, 0, 0, 0, 0, 0, 0]);
        b.extend([c, 0, 0, 0]);
        (84, b)
    };
    let words = [(20, 20), (20, 80), (20, 300), (-90, 20), (260, 20)];
    let words: Vec<_> = words
        .iter()
        .zip(b'a'..)
        .map(|((x, y), c)| word(*x, *y, c))
        .collect();
    // The lower half is cut away on the slide, and with it the second word.
    let cut = shown("", "").replace("</p:blipFill>", r#"<a:srcRect b="50000"/></p:blipFill>"#);
    let more = [("m", "image", "../media/a.emf")];
    let mut deck = open(deck_of(&cut, &more, &[("ppt/media/a.emf", &emf(&words))]));
    let slide = deck.slide(1, None).unwrap();
    let parts = slide["items"][0]["drawing"]["parts"].as_array().unwrap();
    let seen: Vec<_> = parts.iter().map(|p| &p["t"]).collect();
    assert_eq!(json!(seen), json!(["a"]), "{slide}");
}

/// Four points of colour, two in a row, kept from the last row to the first.
fn points() -> (Vec<u8>, Vec<u8>) {
    let mut about = longs(&[40, 2, 2]);
    about.extend([1, 0, 24, 0]);
    about.resize(40, 0);
    (about, vec![1, 1, 1, 2, 2, 2, 0, 0, 3, 3, 3, 4, 4, 4, 0, 0])
}

#[test]
fn a_picture_inside_a_metafile_has_a_number_and_its_part() {
    let (about, dots) = points();
    let mut body = longs(&[
        0,
        0,
        0,
        0,
        50,
        90,
        1,
        0,
        1,
        2,
        80,
        40,
        120,
        16,
        0,
        0x00CC_0020,
        -40,
        30,
    ]);
    body.extend(&about);
    body.extend(&dots);
    let bytes = emf(&[(81, body)]);
    let mut deck = with_drawing("a.emf", &bytes);
    let slide = deck.slide(1, None).unwrap();
    let part = &slide["items"][0]["drawing"]["parts"][0];
    assert_eq!(part["at"], json!([10.0, 90.0, 40.0, 30.0]));
    assert_eq!(part["over"], json!([true, false]));
    assert_eq!(part["cut"], json!([0.5, 0.0, 0.5, 1.0]));
    let number = part["picture"].as_u64().unwrap() as usize;
    let mut whole = b"BM".to_vec();
    whole.extend(longs(&[70, 0, 54]));
    whole.extend(about);
    whole.extend(dots);
    assert_eq!(deck.picture(number, None).unwrap(), whole);
    // The same slide again gives the same number.
    let again = deck.slide(1, None).unwrap();
    assert_eq!(again["items"][0]["drawing"]["parts"][0]["picture"], number);
}

/// An old metafile: a head with its size, then orders whose numbers stand back to front.
fn wmf(orders: &[(u16, &[i16])]) -> Vec<u8> {
    let mut out = 0x9AC6_CDD7_u32.to_le_bytes().to_vec();
    out.extend(
        [0_i16, 0, 0, 200, 100, 72, 0, 0, 0]
            .map(i16::to_le_bytes)
            .concat(),
    );
    out.extend(
        [1_i16, 9, 0x300, 0, 0, 8, 0, 0, 0]
            .map(i16::to_le_bytes)
            .concat(),
    );
    for (kind, all) in orders {
        out.extend(u32::try_from(3 + all.len()).unwrap().to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(all.iter().flat_map(|v| v.to_le_bytes()));
    }
    out.extend([3, 0, 0, 0, 0, 0]);
    out
}

#[test]
fn an_old_metafile_that_grows_upwards_stands_upright() {
    let words = [2, i16::from_le_bytes(*b"Eb"), 40, 10];
    let made = drawing(
        "a.WMF",
        &wmf(&[
            (0x020B, &[100, 0]),
            (0x020C, &[-100, 200]),
            (0x02FC, &[0, 255, 0, 0]),
            (0x012D, &[0]),
            (0x041B, &[90, 50, 100, 20]),
            (0x0521, &words),
        ]),
    );
    assert_eq!(made["view"], json!([0.0, 100.0, 200.0, 100.0]), "{made}");
    let [area, label] = &made["parts"].as_array().unwrap()[..] else {
        panic!("{made}")
    };
    // Its top is the frame's top.
    assert!(same(&area["d"], &whole_box(20, 100, 50, 110)), "{area}");
    assert_eq!(area["fill"], json!([255, 0, 0, 1000]));
    assert_eq!(json!([label["t"], label["x"]]), json!(["Eb", 10.0]));
    let y = label["y"].as_f64().unwrap();
    assert!((160.0..175.0).contains(&y), "{label}");
}

#[test]
fn a_metafile_without_end_stays_within_its_limit() {
    let made = drawing("a.emf", &emf(&vec![boxed(43, 0, 0, 9, 9); 30_000]));
    assert_eq!(made["parts"].as_array().map(Vec::len), Some(20_000));
}

#[test]
fn a_damaged_metafile_ends_in_an_answer() {
    let (about, dots) = points();
    let mut body = longs(&[
        0,
        0,
        0,
        0,
        5,
        9,
        0,
        0,
        2,
        2,
        80,
        40,
        120,
        16,
        0,
        0x00CC_0020,
        40,
        30,
    ]);
    body.extend(about);
    body.extend(dots);
    let new = emf(&[
        (59, vec![]),
        boxed(42, 0, 0, 50, 50),
        (60, vec![]),
        (67, longs(&[1])),
        (8, longs(&[0, 0, 0, 0, 1, 3, 3, 0, 0, 9, 9, 0, 9])),
        (81, body),
        (
            118,
            longs(&[0, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 90, 90, -1, -1, 0, 1]),
        ),
    ]);
    let old = wmf(&[
        (0x020C, &[100, 200]),
        (0x0324, &[3, 0, 0, 9, 9, 0, 9]),
        (0x0538, &[1, 3, 0, 0, 9, 9, 0, 9]),
        (0x0A32, &[1, 1, 2, 0, 0x4545, 4, 4]),
    ]);
    let mut shown = 0;
    for (name, whole) in [("a.emf", new), ("a.wmf", old)] {
        for i in 0..whole.len() {
            for bits in [0x00, 0x55, 0x80, 0xFF] {
                let mut other = whole.clone();
                other[i] ^= bits;
                if bits == 0 {
                    other.truncate(i);
                }
                let mut deck = with_drawing(name, &other);
                let slide = deck.slide(1, None).unwrap();
                shown += usize::from(slide["items"][0]["drawing"].is_object());
                for n in 0..3 {
                    let _ = deck.picture(n, None);
                }
            }
        }
    }
    assert!(shown > 100, "{shown}");
}

#[test]
fn a_picture_keeps_its_tone_and_the_shadow_falls_where_it_is_sent() {
    let slide = first(&(shown(
        r#"<a:lum bright="70000" contrast="-70000"/><a:grayscl/>"#,
        r#"<a:effectLst><a:outerShdw blurRad="25400" dist="127000" dir="5400000"><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
    )
    .replace("r:embed=\"m\"", "r:embed=\"l\"")
        + &title()));
    assert_eq!(
        slide["items"][0]["tone"],
        json!([0.7, -0.7, true]),
        "{slide}"
    );
    assert_eq!(
        slide["items"][0]["shadow"],
        json!({"x": 0.0, "y": 10.0, "blur": 2.0, "color": [0, 0, 0, 400]})
    );
    assert_eq!(slide["items"][1]["shadow"], Value::Null);
}

#[test]
fn a_table_has_the_look_of_a_style_only_its_program_knows() {
    let table = |id: &str| {
        let cell = "<a:tc><a:txBody><a:p><a:r><a:t>Ebb</a:t></a:r></a:p></a:txBody></a:tc>";
        let slide = first(&framed(&format!(
            r#"<a:tbl><a:tblPr firstRow="1" bandRow="1"><a:tableStyleId>{id}</a:tableStyleId></a:tblPr><a:tblGrid><a:gridCol w="1270000"/></a:tblGrid><a:tr h="127000">{cell}</a:tr><a:tr h="127000">{cell}</a:tr></a:tbl>"#
        )));
        let rows = &slide["items"][0]["table"]["rows"];
        let cell = |n: usize| rows[n]["cells"][0].clone();
        json!([
            cell(0)["fill"],
            cell(0)["paragraphs"][0]["runs"][0]["bold"],
            cell(1)["fill"].is_null()
        ])
    };
    let named = table("{5c22544a-7ee6-4342-b048-85bdc9fd1c3a}");
    assert_eq!(named, json!([[16, 32, 48, 1000], true, false]));
    assert_eq!(table("{0}"), json!([null, false, true]));
}

/// A box with words, its own properties and what stands beside them.
fn worded(props: &str, run: &str, beside: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="1" name="s"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{props}</p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr>{run}</a:rPr><a:t>Neap</a:t></a:r></a:p></p:txBody>{beside}</p:sp>"#
    )
}

#[test]
fn letters_keep_their_line_and_what_is_painted_behind_them() {
    let look = r#"<a:ln w="25400"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln><a:noFill/><a:highlight><a:srgbClr val="FFFF00"/></a:highlight>"#;
    let slide = first(&worded(&place(0, 0, 100, 50), look, ""));
    let run = &slide["items"][0]["text"]["paragraphs"][0]["runs"][0];
    assert_eq!(
        json!([run["color"], run["edge"], run["mark"]]),
        json!([[0, 0, 0, 0], {"color": [255, 0, 0, 1000], "width": 2.0}, [255, 255, 0, 1000]])
    );
}

#[test]
fn a_title_takes_nothing_from_the_loose_texts_of_a_deck() {
    let slide = first(&(title() + &worded(&place(0, 0, 100, 50), "", "")));
    let under = |i: usize| &slide["items"][i]["text"]["paragraphs"][0]["runs"][0]["under"];
    assert_eq!(json!([under(0), under(1)]), json!([false, true]));
}

/// The words of a turned box of a diagram stand upright in a place that is told apart.
#[test]
fn words_with_a_place_of_their_own_do_not_turn_with_their_shape() {
    let turned = place(0, 0, 20, 100).replace("<a:xfrm", r#"<a:xfrm rot="5400000""#)
        + r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#;
    let own = place(5, 40, 90, 20)
        .replace("<a:xfrm", r#"<p:txXfrm rot="-5400000""#)
        .replace("</a:xfrm", "</p:txXfrm");
    let slide = first(&worded(&turned, "", &own));
    let all: Vec<_> = slide["items"].as_array().unwrap().iter().collect();
    let all: Vec<_> = all
        .iter()
        .map(|i| json!([i["at"], i["turn"], i["text"].is_null()]))
        .collect();
    assert_eq!(
        json!(all),
        json!([
            [[0.0, 0.0, 20.0, 100.0], 90.0, true],
            [[5.0, 40.0, 90.0, 20.0], 0.0, false]
        ])
    );
}

#[test]
fn an_arrow_in_a_circle_is_no_full_box() {
    let of = |name: &str, end: u32, start: u32| {
        let props = place(0, 0, 100, 100)
            + &format!(
                r#"<a:prstGeom prst="{name}"><a:avLst><a:gd name="adj1" fmla="val 10000"/><a:gd name="adj2" fmla="val 600000"/><a:gd name="adj3" fmla="val {end}"/><a:gd name="adj4" fmla="val {start}"/><a:gd name="adj5" fmla="val 10000"/></a:avLst></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#
            );
        let slide = first(&worded(&props, "", ""));
        let d = &slide["items"][0]["paths"][0]["d"];
        let d: Vec<_> = d
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        // Every point, and the four of the head after the outer way.
        let (mut points, mut i) = (Vec::new(), 0);
        while i < d.len() {
            let n = [1, 1, 3, 0][d[i] as usize];
            points.extend((0..n).map(|k| (d[i + 1 + k * 2], d[i + 2 + k * 2])));
            i += 1 + n * 2;
        }
        points
    };
    // From nine o'clock over twelve to three, forty from the middle, ten thick.
    let over = of("circularArrow", 0, 10_800_000);
    assert_eq!(over[0], (5.0, 50.0));
    assert!(over.iter().all(|p| p.1 <= 50.0 + 7.0), "{over:?}");
    assert!(over.iter().any(|p| (p.1 - 5.0).abs() < 0.5), "{over:?}");
    // The other way round it goes below.
    let below = of("leftCircularArrow", 0, 10_800_000);
    assert!(below.iter().all(|p| p.1 >= 50.0 - 7.0), "{below:?}");
}

/// A formula stands there twice: in a way only its program knows, and as a picture.
#[test]
fn what_a_deck_tells_in_two_ways_is_shown_in_one() {
    let two = |needs: &str, other: &str| {
        let slide = first(&format!(
            r#"<mc:AlternateContent xmlns:mc="mc"><mc:Choice Requires="{needs}">{}</mc:Choice>{other}</mc:AlternateContent>"#,
            worded(&place(1, 1, 50, 50), "", "")
        ));
        let all = slide["items"].as_array().unwrap().iter();
        all.map(|i| i["at"][0].clone()).collect::<Vec<_>>()
    };
    let plain = format!(
        "<mc:Fallback>{}</mc:Fallback>",
        worded(&place(2, 2, 50, 50), "", "")
    );
    assert_eq!(two("a14", &plain), [2.0]);
    assert_eq!(two("a14", "<mc:Fallback/>"), [1.0]);
    assert_eq!(two("a14", ""), [1.0]);
}

#[test]
fn a_blend_spreads_from_where_it_is_said_to() {
    let fill = r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:path path="circle"><a:fillToRect l="100000" t="-50000" b="150000"/></a:path></a:gradFill>"#;
    let slide = first(&worded(&(place(0, 0, 100, 50) + fill), "", ""));
    assert_eq!(slide["items"][0]["fill"]["round"], json!([1.0, -0.5]));
}

/// A shape that is a window to the ground of its slide shows the part that lies behind it.
#[test]
fn a_shape_that_shows_the_ground_has_its_part_of_it() {
    let bg = r#"</p:spTree><p:bg><p:bgPr><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="000000"/></a:gs><a:gs pos="100000"><a:srgbClr val="FF0000"/></a:gs></a:gsLst><a:lin ang="5400000"/></a:gradFill></p:bgPr></p:bg><p:spTree>"#;
    let window =
        worded(&place(0, 0, 720, 270), "", "").replacen("<p:sp>", r#"<p:sp useBgFill="1">"#, 1);
    let slide = first(&(window.clone() + bg));
    let fill = &slide["items"][0]["fill"];
    assert_eq!(
        fill["blend"],
        json!([[0.0, [0, 0, 0, 1000]], [100.0, [128, 0, 0, 1000]]])
    );
    // The ground may as well be that of the layout or the master.
    let slide = first(&window);
    assert_eq!(
        slide["items"][0]["fill"],
        json!({"color": [16, 32, 48, 1000]})
    );
}
