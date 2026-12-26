//! Charts of OpenDocument sheets: drawn from the table each brings along, by what draws those of Excel.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)
use jsr_office::Limits;
use jsr_office::sheet::read;
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use std::time::Instant;

const SHEET: &str = r#"<office:document-content><office:body><office:spreadsheet><table:table table:name="Hafen"><table:shapes><draw:frame svg:x="0in" svg:y="0in" svg:width="4in" svg:height="3in"><draw:object xlink:href="./Object 1"/></draw:frame></table:shapes><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#;
const STYLES: &str = r##"<style:style style:name="axis"><style:chart-properties chart:display-label="true"/><style:text-properties fo:font-size="9pt"/></style:style>
<style:style style:name="gone"><style:chart-properties chart:display-label="true" chart:visible="false"/></style:style>
<style:style style:name="plot"><style:chart-properties chart:series-source="columns"/></style:style>
<style:style style:name="red"><style:graphic-properties draw:fill="solid" draw:fill-color="#aa0000"/></style:style>
<style:style style:name="blue"><style:graphic-properties draw:fill="solid" draw:fill-color="#0000aa"/></style:style>
<style:style style:name="round"><style:chart-properties chart:reverse-direction="true"/></style:style>"##;
const SERIES: &str = r#"<chart:series chart:style-name="red" chart:values-cell-range-address="local-table.$B$2:.$B$3" chart:label-cell-address="local-table.$B$1"/>"#;
const TABLE: &str = r#"<table:table table:name="local-table"><table:table-header-columns><table:table-column/></table:table-header-columns><table:table-header-rows><table:table-row><table:table-cell/><table:table-cell office:value-type="string"><text:p>Flut</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-rows><table:table-row><table:table-cell><text:p>Mai</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="3"><text:p>3</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:p>Juni</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="5"><text:p>5</text:p></table:table-cell></table:table-row></table:table-rows></table:table>"#;

/// Two bars, of three and of five.
fn bars() -> String {
    format!(
        r#"<office:document-content><office:automatic-styles>{STYLES}</office:automatic-styles><office:body><office:chart><chart:chart svg:width="4in" svg:height="3in" chart:class="chart:bar"><chart:title><text:p>Fluten im Hafen</text:p></chart:title><chart:legend chart:legend-position="bottom"/><chart:plot-area chart:style-name="plot" chart:data-source-has-labels="both"><chart:axis chart:dimension="x" chart:name="primary-x" chart:style-name="axis"><chart:categories table:cell-range-address="local-table.$A$2:.$A$3"/></chart:axis><chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="axis"/>{SERIES}</chart:plot-area>{TABLE}</chart:chart></office:chart></office:body></office:document-content>"#
    )
}
fn book(chart: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [("content.xml", SHEET), ("Object 1/content.xml", chart)] {
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn drawn(chart: &str) -> Value {
    let mut all = read(&book(chart), &Limits::default(), None).unwrap();
    all.thing(1, None).unwrap()
}
/// Its words in their order, and how wide and how high its red areas are.
fn seen(chart: &str) -> (Vec<String>, Vec<[f64; 2]>) {
    let slide = drawn(chart);
    let parts = slide["items"][0]["drawing"]["parts"].as_array();
    let parts = parts.unwrap_or_else(|| panic!("{slide}"));
    let words = parts.iter().filter_map(|p| p["t"].as_str());
    let red = parts
        .iter()
        .filter(|p| p["fill"] == json!([170, 0, 0, 1000]));
    let long = |d: &Value, from: usize| {
        let at = d.as_array().unwrap().chunks(3);
        let at = at.filter_map(|c| c.get(from)?.as_f64());
        let ends = at.fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        ends.1 - ends.0
    };
    let areas = red.map(|p| [long(&p["d"], 1), long(&p["d"], 2)]);
    (words.map(str::to_owned).collect(), areas.collect())
}

#[test]
fn an_open_document_chart_is_drawn_from_the_table_it_brings_along() {
    let (words, areas) = seen(&bars());
    let all = [
        "Fluten im Hafen",
        "Mai",
        "Juni",
        "0",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "Flut",
    ];
    assert_eq!(words, all);
    // Two bars as high as their values, and the sign in the legend.
    let [may, june, sign] = &areas[..] else {
        panic!("{areas:?}")
    };
    assert!((may[1] / june[1] - 0.6).abs() < 0.01, "{areas:?}");
    assert!((may[0] - june[0]).abs() < 0.02 && sign[0] < 10.0);
}

#[test]
fn a_chart_whose_series_stand_in_rows_is_the_same_chart() {
    let table = r#"<table:table table:name="local-table"><table:table-header-columns><table:table-column/></table:table-header-columns><table:table-header-rows><table:table-row><table:table-cell/><table:table-cell><text:p>Mai</text:p></table:table-cell><table:table-cell><text:p>Juni</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-rows><table:table-row><table:table-cell><text:p>Flut</text:p></table:table-cell><table:table-cell office:value="3"/><table:table-cell office:value="5"/></table:table-row></table:table-rows></table:table>"#;
    let lying = bars()
        .replace(TABLE, table)
        .replace("source=\"columns\"", "source=\"rows\"")
        .replace("$B$2:.$B$3", "$B$2:.$C$2")
        .replace("$B$1", "$A$2");
    assert_eq!(seen(&lying), seen(&bars()));
}

#[test]
fn an_axis_the_chart_hides_has_no_labels() {
    let y = r#"chart:name="primary-y" chart:style-name=""#;
    let (words, areas) = seen(&bars().replace(&format!("{y}axis"), &format!("{y}gone")));
    assert_eq!(words, ["Fluten im Hafen", "Mai", "Juni", "Flut"]);
    assert_eq!(areas.len(), 3);
}

#[test]
fn the_slices_of_a_pie_follow_each_other_the_way_its_axis_says() {
    // Where the middle of the first slice, the red one, lies: left or right of the pie's.
    let side = |chart: &str| {
        let slide = drawn(chart);
        let parts = slide["items"][0]["drawing"]["parts"].as_array().unwrap();
        let across = |p: &Value| {
            let all = p["d"].as_array().unwrap().chunks(3);
            let all: Vec<_> = all.filter_map(|c| c.get(1)?.as_f64()).collect();
            all.iter().sum::<f64>() / all.len() as f64
        };
        let fill = |c: Value| parts.iter().find(|p| p["fill"] == c).map(across).unwrap();
        fill(json!([170, 0, 0, 1000])) < fill(json!([0, 0, 170, 1000]))
    };
    let points = r#"local-table.$B$1"><chart:data-point chart:style-name="red"/><chart:data-point chart:style-name="blue"/></chart:series>"#;
    let pie = bars()
        .replace("chart:bar", "chart:circle")
        .replace("local-table.$B$1\"/>", points);
    assert!(side(&pie), "to the left, as LibreOffice makes it");
    let y = r#"chart:name="primary-y" chart:style-name=""#;
    let other = pie.replace(&format!("{y}axis"), &format!("{y}round"));
    assert!(!side(&other), "to the right, as Excel does");
}

#[test]
fn a_chart_of_a_kind_that_is_not_drawn_is_named_at_its_place() {
    let quiet = |chart: &str| drawn(chart)["items"][0]["missing"]["kind"] == "chart";
    for kind in ["radar", "stock", "surface", "gantt", ""] {
        let other = bars().replace("chart:bar", &format!("chart:{kind}"));
        assert!(quiet(&other), "{kind}");
    }
    // An object of another program, or none.
    assert!(quiet("<math><mi>x</mi></math>") && quiet("") && quiet("<broken"));
    assert!(!quiet(&bars()));
}

#[test]
fn a_damaged_or_wild_chart_ends_in_an_answer() {
    let chart = bars();
    let start = Instant::now();
    for i in (0..=chart.len()).step_by(17) {
        if chart.is_char_boundary(i) {
            let one = &drawn(&chart[..i])["items"][0];
            assert!(one["drawing"].is_object() || one["missing"].is_object());
        }
    }
    let words = |s: &str| jsr_office::shapes::said(&drawn(s));
    for (from, to) in [
        ("office:value=\"3\"", "office:value=\"1e308\""),
        ("office:value=\"3\"", "office:value=\"NaN\""),
        ("4in", "1e300in"),
        ("4in", "-4in"),
        ("9pt", "1e9pt"),
        ("$B$2:.$B$3", "$B$3:.$B$2"),
        ("$B$2:.$B$3", "$ZZZZ$2:.$B$99999999999999999999"),
        ("$B$2:.$B$3", "$B$0:.$B$0"),
        (
            "<table:table-cell>",
            "<table:table-cell table:number-columns-repeated=\"4000000000\">",
        ),
        (
            SERIES,
            "<chart:series chart:values-cell-range-address=\"local-table.B2:.B3\"><chart:data-point chart:repeated=\"4000000000\"/></chart:series>",
        ),
    ] {
        assert!(words(&chart.replace(from, to)).len() < 100_000, "{to}");
    }
    assert!(start.elapsed().as_secs() < 20);
}
