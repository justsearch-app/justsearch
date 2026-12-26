//! All values remain stored, including collapsed spreadsheet values. Evidence
//! must identify only a part whose own saved view actually suppresses it.
use jsr_extract::{Kind, Limits, extract_stream};
use jsr_record::Evidence;
use std::{
    io::Cursor,
    time::{Duration, Instant},
};

fn book(tables: &str, styles: &str) -> Result<(String, Evidence, String), String> {
    book_with_settings(tables, styles, "")
}
fn book_with_settings(
    tables: &str,
    styles: &str,
    settings: &str,
) -> Result<(String, Evidence, String), String> {
    let source = format!(
        r#"<office:document
      xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
      xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
      xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
      xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
      xmlns:test="urn:example:colour"
      xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"
      office:mimetype="application/vnd.oasis.opendocument.spreadsheet">
      <office:automatic-styles>{styles}</office:automatic-styles>{settings}
      <office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body>
      </office:document>"#
    );
    let d = extract_stream(
        Cursor::new(source.as_bytes()),
        Kind::Ods,
        &Limits::default(),
        Instant::now() + Duration::from_secs(8),
    )
    .map_err(|why| why.reason)?;
    let e = if let Some(part) = d.evidence.as_deref() {
        Evidence::parse(part, &d.text)
            .map_err(|e| e.to_string())?
            .ok_or("obsolete evidence part")?
    } else {
        Evidence::default()
    };
    Ok((d.text, e, d.locations))
}
fn cell(word: &str, attrs: &str) -> String {
    format!(r#"<table:table-cell {attrs}><text:p>{word}</text:p></table:table-cell>"#)
}
fn row(children: &str, attrs: &str) -> String {
    format!(r#"<table:table-row {attrs}>{children}</table:table-row>"#)
}
fn flags_for<'a>(e: &'a Evidence, text: &str, word: &str) -> Vec<&'a str> {
    text.match_indices(word)
        .map(|(i, _)| {
            e.hidden
                .iter()
                .find(|h| h.start <= i && i + word.len() <= h.end)
                .map_or("", |h| h.tokens.as_str())
        })
        .collect()
}
#[test]
fn marks_only_saved_collapsed_or_hidden_values_at_their_exact_ranges() -> Result<(), String> {
    let styles = r#"<style:style style:name="shown" style:family="table"><style:table-properties table:display="true"/></style:style>
      <style:style style:name="aside" style:family="table"><style:table-properties table:display="false"/></style:style>"#;
    let columns = r#"<table:table-column/><table:table-column table:visibility="collapse" table:number-columns-repeated="2"/><table:table-column test:visibility="collapse"/>"#;
    let part =
        cell("Ordinary", "") + &cell("Cobalt", "") + &cell("Hinges", "") + &cell("Printed", "");
    let nested = row(&part, "")
        + &row(
            &(cell("Secretrow", "") + &cell("Rowcolumn", "")),
            r#"table:visibility="collapse" table:number-rows-repeated="2""#,
        )
        + &row(
            &(cell("JoinAcross", "")
                + &cell("AnchorAcross", r#"table:number-columns-spanned="3""#)),
            "",
        );
    let t = format!(
        r#"<table:table table:name="Workshop" table:style-name="shown">{columns}{nested}</table:table><table:table table:name="Archive" table:style-name="aside">{}</table:table>"#,
        row(&cell("Archivepebble", ""), "")
    );
    let (text, e, loc) = book(&t, styles)?;
    assert_eq!(
        text,
        "Workshop\nOrdinary\tCobalt\tHinges\tPrinted\nSecretrow\tRowcolumn\nSecretrow\tRowcolumn\nJoinAcross\tAnchorAcross\nArchive\nArchivepebble\n"
    );
    assert!(!loc.is_empty());
    assert_eq!(flags_for(&e, &text, "Cobalt"), ["hidden-column"]);
    assert_eq!(flags_for(&e, &text, "Hinges"), ["hidden-column"]);
    assert_eq!(
        flags_for(&e, &text, "Secretrow"),
        ["hidden-row", "hidden-row"]
    );
    assert_eq!(
        flags_for(&e, &text, "Rowcolumn"),
        ["hidden-row,hidden-column", "hidden-row,hidden-column"]
    );
    assert_eq!(flags_for(&e, &text, "Archivepebble"), ["hidden-sheet"]);
    for kept in ["Ordinary", "Printed", "JoinAcross", "AnchorAcross"] {
        assert_eq!(flags_for(&e, &text, kept), [""]);
    }
    Ok(())
}
#[test]
fn ambiguous_columns_and_uncertain_sheet_style_do_not_assert_a_hidden_part() -> Result<(), String> {
    let styles = r#"<style:style style:name="doubt" style:family="table"><style:table-properties table:display="false"/></style:style><style:style style:name="doubt" style:family="table"><style:table-properties table:display="true"/></style:style>"#;
    let c = r#"<table:table-column table:number-columns-repeated="unknown"/><table:table-column table:visibility="collapse"/>"#;
    let t = format!(
        r#"<table:table table:name="Two" table:style-name="doubt">{c}{}</table:table>"#,
        row(&(cell("Visible", "") + &cell("Possibly", "")), "")
    );
    let (text, e, _) = book(&t, styles)?;
    assert!(text.contains("Visible\tPossibly"));
    assert!(e.hidden.is_empty());
    Ok(())
}

#[test]
fn the_only_default_or_a_saved_view_is_never_hidden_on_a_guess() -> Result<(), String> {
    let checked = r#"<style:style style:name="plain" style:family="table"><style:table-properties table:display="true"/></style:style>
      <style:style style:name="collapsed" style:family="table"><style:table-properties table:display="false"/></style:style>"#;
    let sheet = |name: &str, sty: &str, value: &str| {
        format!(
            r#"<table:table table:name="{name}" table:style-name="{sty}">{}</table:table>"#,
            row(&cell(value, ""), "")
        )
    };
    let all = sheet("Front", "collapsed", "Frontval") + &sheet("Back", "collapsed", "Backval");
    let (text, e, _) = book(&all, checked)?;
    assert!(text.contains("Frontval") && text.contains("Backval"));
    assert!(e.hidden.is_empty());
    let saved = r#"<office:settings><config:config-item-set config:name="ooo:view-settings"><config:config-item-map-indexed config:name="Views"><config:config-item-map-entry><config:config-item config:name="ActiveTable" config:type="string">Back</config:config-item></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings>"#;
    let two = sheet("Front", "plain", "Frontval") + &sheet("Back", "collapsed", "Backval");
    let (text, e, _) = book_with_settings(&two, checked, saved)?;
    assert_eq!(flags_for(&e, &text, "Backval"), [""]);
    let (text, e, _) = book(&two, checked)?;
    assert_eq!(flags_for(&e, &text, "Backval"), ["hidden-sheet"]);
    Ok(())
}
#[test]
fn hidden_group_column_headers_and_merged_rows_keep_separate_dimensions() -> Result<(), String> {
    let cols = r#"<table:table-header-columns><table:table-column/></table:table-header-columns><table:table-column-group><table:table-column table:visibility="collapse"/></table:table-column-group>"#;
    let both = row(
        &(cell("Spansrows", r#"table:number-rows-spanned="2""#)
            + &cell(
                "Spansboth",
                r#"table:number-rows-spanned="2" table:number-columns-spanned="2""#,
            )),
        r#"table:visibility="collapse""#,
    );
    let next = row(&(cell("Avisible", "") + &cell("Bcollapsed", "")), "");
    let (text, e, _) = book(
        &format!(
            r#"<table:table table:name="Transport">{cols}<table:table-rows>{both}{next}</table:table-rows></table:table>"#
        ),
        "",
    )?;
    assert_eq!(flags_for(&e, &text, "Spansrows"), [""]);
    assert_eq!(flags_for(&e, &text, "Spansboth"), [""]);
    assert_eq!(flags_for(&e, &text, "Avisible"), [""]);
    assert_eq!(flags_for(&e, &text, "Bcollapsed"), ["hidden-column"]);
    Ok(())
}
