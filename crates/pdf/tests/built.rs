//! PDFs built here, byte by byte: plain text, broken cross-reference tables, damage, no PDF.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)

use std::time::Duration;

/// A one-page PDF with the given content stream and a correct cross-reference table.
fn pdf(content: &str, info_title: Option<&str>) -> Vec<u8> {
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len() + 1),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    if let Some(t) = info_title {
        objs.push(format!("<< /Title ({t}) >>"));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
    for off in offsets {
        out.extend(format!("{off:010} 00000 n \n").bytes());
    }
    let info = if info_title.is_some() {
        format!(" /Info {} 0 R", objs.len())
    } else {
        String::new()
    };
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R{info} >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .bytes(),
    );
    out
}

const TWO_LINES: &str = "BT /F1 12 Tf 72 700 Td (Hello World) Tj 0 -14 Td (Second line here) Tj ET";

#[test]
fn text_and_title() {
    let e =
        jsr_pdf::extract_bytes(pdf(TWO_LINES, Some("My Title")), Duration::from_secs(10)).unwrap();
    assert_eq!(e.pages, 1);
    assert_eq!(e.title.as_deref(), Some("My Title"));
    assert!(e.text.starts_with("My Title\n\n"), "{:?}", e.text);
    assert!(e.text.contains("Hello World"), "{:?}", e.text);
    assert!(e.text.contains("Second line here"), "{:?}", e.text);
    assert!(!e.truncated);
}

#[test]
fn no_time_left_reads_nothing_and_says_so() {
    let e = jsr_pdf::extract_bytes(pdf(TWO_LINES, Some("My Title")), Duration::ZERO).unwrap();
    assert!(e.truncated);
    assert_eq!(e.text, "");
    assert!(!e.warnings.is_empty());
}

#[test]
fn a_wrong_cross_reference_table_is_repaired() {
    let mut b = pdf(TWO_LINES, None);
    let s = String::from_utf8_lossy(&b).into_owned();
    let at = s.find("startxref\n").unwrap() + "startxref\n".len();
    b.splice(at..at + 3, b"999".iter().copied());
    let e = jsr_pdf::extract_bytes(b, Duration::from_secs(10)).unwrap();
    assert!(e.text.contains("Hello World"), "{:?}", e.text);
}

#[test]
fn not_a_pdf() {
    assert_eq!(
        jsr_pdf::extract_bytes(b"hello".to_vec(), Duration::from_secs(1)).err(),
        Some(jsr_pdf::Error::NotPdf)
    );
}

fn objects_pdf(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for off in offsets {
        out.extend(format!("{off:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    out
}

fn stream(dict: &str, content: &str) -> String {
    format!(
        "<< {dict} /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

#[test]
fn skipped_forms_are_truncated_even_without_stopping() {
    for nested in [false, true] {
        let content = if nested {
            format!("{TWO_LINES} /F0 Do")
        } else {
            format!("{TWO_LINES}{}", " /F0 Do".repeat(100_001))
        };
        let resources = "/Font << /F1 5 0 R >> /XObject << /F0 6 0 R >>";
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            format!("<< /Type /Page /Parent 2 0 R /Resources << {resources} >> /Contents 4 0 R >>"),
            stream("", &content),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        if nested {
            for i in 0..17 {
                let body = if i == 16 {
                    "BT /F1 12 Tf (lost) Tj ET"
                } else {
                    "/F0 Do"
                };
                objects.push(stream(&format!("/Subtype /Form /Resources << /Font << /F1 5 0 R >> /XObject << /F0 {} 0 R >> >>", 7 + i), body));
            }
        } else {
            objects.push(stream("/Subtype /Form", ""));
        }
        let e = jsr_pdf::extract_bytes(objects_pdf(&objects), Duration::from_secs(60)).unwrap();
        assert!(e.text.contains("Hello World"));
        assert!(e.truncated, "skipped forms must be cut: {:?}", e.warnings);
        let bound = if nested { "form nesting" } else { "form calls" };
        assert!(e.bounds.contains(&(
            format!("pdf-{}", bound.replace(' ', "-")),
            if nested { 16 } else { 100000 }
        )));
        assert_eq!(
            e.marks,
            vec![jsr_record::Mark {
                offset: 0,
                kind: jsr_record::MarkKind::Page(1)
            }]
        );
        assert!(
            e.warnings.iter().any(|s| s.contains(bound)),
            "{:?}",
            e.warnings
        );
    }
}

#[test]
fn content_and_annotation_caps_name_what_was_skipped() {
    for (content, bound) in [
        (
            format!("{} {TWO_LINES}", "0 ".repeat(4097)),
            "content operands",
        ),
        (
            format!("{} {TWO_LINES}", "q ".repeat(257)),
            "graphics state nesting",
        ),
        (
            format!("{} {TWO_LINES}", "/Span BMC ".repeat(1025)),
            "marked content nesting",
        ),
        (
            format!("{}0{} TJ {TWO_LINES}", "[".repeat(66), "]".repeat(66)),
            "object nesting",
        ),
    ] {
        let e = jsr_pdf::extract_bytes(pdf(&content, None), Duration::from_secs(60)).unwrap();
        assert!(e.truncated, "{bound}");
        assert!(
            e.warnings.iter().any(|w| w.contains(bound)),
            "{:?}",
            e.warnings
        );
    }
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /Annots [{}] >>",
            "4 0 R ".repeat(10_001)
        ),
        "<< /Subtype /Text /Contents (annotation) >>".into(),
    ];
    let e = jsr_pdf::extract_bytes(objects_pdf(&objects), Duration::from_secs(60)).unwrap();
    assert!(e.truncated);
    assert!(
        e.warnings
            .iter()
            .any(|w| w.contains("annotations per page"))
    );
}

#[test]
fn cut_or_changed_files_end_without_a_panic() {
    let b = pdf(TWO_LINES, Some("T"));
    for cut in (0..b.len()).step_by(3) {
        let _ = jsr_pdf::extract_bytes(b[..cut].to_vec(), Duration::from_secs(2));
    }
    for k in (0..b.len()).step_by(2) {
        let mut c = b.clone();
        c[k] = c[k].wrapping_add(0x5A);
        let _ = jsr_pdf::extract_bytes(c, Duration::from_secs(2));
    }
}

#[test]
fn font_bound_names_are_canonical_record_names() {
    let font = format!("/Encoding {}def", " ".repeat(200_001));
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .into(),
        stream("", TWO_LINES),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Custom /FontDescriptor 6 0 R >>".into(),
        "<< /Type /FontDescriptor /FontName /Custom /Flags 32 /FontFile 7 0 R >>".into(),
        stream("", &font),
    ];
    let e = jsr_pdf::extract_bytes(objects_pdf(&objects), Duration::from_secs(60)).unwrap();
    assert_eq!(e.bounds, vec![("pdf-type1-encoding-bytes".into(), 200000)]);
    let bounds = format!("{}={}", e.bounds[0].0, e.bounds[0].1);
    let outcome = format!("cut {}", e.bounds[0].0);
    let bytes = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [0; 32],
            kind: "text",
            form: 1,
            given: b"",
            maker: b"pdf 2",
            bounds: bounds.as_bytes(),
        },
        &[
            jsr_record::Part {
                name: "outcome",
                bytes: outcome.as_bytes(),
            },
            jsr_record::Part {
                name: "text",
                bytes: e.text.as_bytes(),
            },
        ],
    )
    .unwrap();
    assert!(
        jsr_record::Record::read(&bytes, bytes.len(), None)
            .unwrap()
            .text()
            .is_ok()
    );
}

#[test]
fn replacement_text_stands_for_the_glyphs_in_its_span() {
    // Glyphs (or a painted path) inside an ActualText span between two ordinary words. The
    // replacement is served as written, once, where its first glyph or its paint stands.
    let span = |actual: &str, inner: &str| {
        format!(
            "BT /F1 14 Tf 1 g 0 Tr 10 195 Td (Before) Tj ET \
             BT /F1 14 Tf 1 g 60 195 Td /Span << /ActualText ({actual}) >> BDC {inner} EMC ET \
             BT /F1 14 Tf 1 g 0 Tr 300 195 Td (After) Tj ET"
        )
    };
    let cases = [
        ("one glyph", span("Cafe", "(C) Tj")),
        ("wording as drawn", span("Cafe", "(Cafe) Tj")),
        ("all hidden alike", span("Cafe", "3 Tr (Ca) Tj (fe) Tj")),
        ("all on the panel", span("Cafe", "(Ca) Tj (fe) Tj")),
        ("mixed states", span("Cafe", "(Ca) Tj 3 Tr (fe) Tj")),
        ("two lines", span("Cafe", "(Ca) Tj 0 -40 Td (fe) Tj")),
        // Two groups far apart on one line, an ordinary word drawn between them.
        (
            "separated",
            span("Cafe", "(Ca) Tj 1 0 0 1 435 195 Tm (fe) Tj").replace(
                "(After) Tj ET",
                "(After) Tj ET BT 1 g 0 Tr 250 160 Td (Between) Tj ET",
            ),
        ),
        (
            "nested",
            span(
                "Cafe",
                "(A) Tj /Span << /ActualText (Inner) >> BDC (B) Tj 0 -40 Td (C) Tj EMC",
            ),
        ),
        ("malformed inside", span("Cafe", "(Ca) Tj --0 Tr (fe) Tj")),
        // A paint between the showings, reversed physical order, colour changes.
        (
            "paint between",
            span(
                "Cafe",
                "(Ca) Tj ET 1 g 0 0 1 1 re f BT /F1 14 Tf 78 195 Td (fe) Tj",
            ),
        ),
        ("reversed order", span("Cafe", "(Ca) Tj -40 0 Td (fe) Tj")),
        (
            "colour then white",
            span("Cafe", "(Ca) Tj 0 0.5 0 rg (fe) Tj"),
        ),
        (
            "white then colour",
            span("Cafe", "0 0.5 0 rg (Ca) Tj 1 g (fe) Tj"),
        ),
        // No drawn glyph: an empty inner replacement, or only a painted path.
        (
            "empty inner",
            span("Cafe", "/Span << /ActualText () >> BDC (Z) Tj EMC"),
        ),
        (
            "painted only",
            span("Cafe", "").replace(
                "BT /F1 14 Tf 1 g 60 195 Td /Span << /ActualText (Cafe) >> BDC  EMC ET",
                "/Span << /ActualText (Cafe) >> BDC 0 g 61 195 12 9 re f EMC",
            ),
        ),
    ];
    for (name, paint) in cases {
        let content = format!("0 g 0 0 540 370 re f 1 g 56 175 124 70 re f {paint}");
        let e = jsr_pdf::extract_bytes(pdf(&content, None), Duration::from_secs(10)).unwrap();
        let want = match name {
            "separated" => "Before Cafe\nAfter\n\nBetween",
            _ => "Before Cafe After",
        };
        assert_eq!(e.text.trim(), want, "{name}");
        assert!(e.replaced, "{name}");
    }
}

#[test]
fn a_replacement_without_a_drawn_glyph_keeps_its_text() {
    // An ActualText span that wraps only a painted path, an image, or an empty inner
    // replacement: its text is served where that stood.
    for inner in [
        "0 g 61 195 12 9 re f",
        "0 g 61 195 m 73 195 l 73 204 l f",
        "q 12 0 0 9 61 195 cm BI /W 1 /H 1 /BPC 8 /CS /G ID x EI Q",
        "BT /F1 14 Tf 61 195 Td /Span << /ActualText () >> BDC (Z) Tj EMC ET",
    ] {
        let content = format!(
            "BT /F1 14 Tf 10 195 Td (Before) Tj ET \
             /Span << /ActualText (Sch\\351ma) >> BDC {inner} EMC \
             BT /F1 14 Tf 300 195 Td (After) Tj ET"
        );
        let top = jsr_pdf::extract_bytes(pdf(&content, None), Duration::from_secs(10)).unwrap();
        assert_eq!(top.text.trim(), "Before Schéma After", "{inner}");
    }
    // Painted in another line than the text before it: read in that line.
    for paint in [
        "61 95 12 9 re f",
        "q 12 0 0 9 61 95 cm BI /W 1 /H 1 /BPC 8 /CS /G ID x EI Q",
    ] {
        let content = format!(
            "BT /F1 14 Tf 10 195 Td (Before) Tj ET \
             BT /F1 14 Tf 10 95 Td (Below) Tj ET \
             /Span << /ActualText (mark) >> BDC {paint} EMC"
        );
        let top = jsr_pdf::extract_bytes(pdf(&content, None), Duration::from_secs(10)).unwrap();
        assert_eq!(top.text.trim(), "Before\n\nBelow mark", "{paint}");
    }
}

#[test]
fn right_to_left_order_stops_at_a_replacement() {
    // A font whose codes 0x51, 0x52 (Q, R) map to Hebrew alef and bet: right-to-left text. Lines mix
    // ordinary left-to-right words, right-to-left glyphs and replacements of either direction.
    // A replacement is written as it is; ordinary text on either side is ordered on its own.
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap \
                1 begincodespacerange <00> <FF> endcodespacerange \
                2 beginbfchar <51> <05D0> <52> <05D1> endbfchar endcmap end end";
    let make = |body: &str| {
        let objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R /H 6 0 R >> >> /Contents 4 0 R >>".to_string(),
            stream("", body),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 7 0 R >>".to_string(),
            stream("", cmap),
        ];
        jsr_pdf::extract_bytes(objects_pdf(&objects), Duration::from_secs(10)).unwrap()
    };
    let word = |t: &str, x: u32| format!("BT /F1 14 Tf 1 0 0 1 {x} 400 Tm ({t}) Tj ET ");
    let hebrew = |x: u32| format!("BT /H 14 Tf 1 0 0 1 {x} 400 Tm (QRR) Tj ET ");
    let replaced = |t: &str, x: u32| {
        format!(
            "BT /F1 14 Tf 1 0 0 1 {x} 400 Tm /Span << /ActualText <FEFF{}> >> BDC (X) Tj EMC ET ",
            t.encode_utf16()
                .map(|u| format!("{u:04X}"))
                .collect::<String>()
        )
    };
    let cases = [
        (
            "rtl replacement between ltr words",
            word("Left", 20) + &replaced("שלום", 70) + &word("Right", 120),
            "Left שלום Right",
        ),
        (
            "ltr replacement after rtl word",
            word("Left", 20) + &hebrew(70) + &replaced("Café", 120) + &word("Right", 170),
            "Left בבא Café Right",
        ),
        (
            "rtl replacement beside rtl word",
            word("Left", 20) + &hebrew(70) + &replaced("שלום", 120) + &word("Right", 170),
            "Left בבא שלום Right",
        ),
        (
            "rtl replacement first",
            replaced("שלום", 20) + &word("Right", 70),
            "שלום Right",
        ),
    ];
    for (name, body, want) in &cases {
        assert_eq!(make(body).text.trim(), *want, "{name}");
    }
    // A line without a replacement is ordered whole.
    let e = make(&(word("Left", 20) + &hebrew(70) + &word("Right", 120)));
    assert_eq!(e.text.trim(), "Left בבא Right");
    assert!(!e.replaced);
}

/// A malformed number in the drawing around a text changes nothing about its words.
#[test]
fn malformed_numbers_around_a_text_keep_its_words() {
    let probe = |extra: &str| format!("BT /F1 14 Tf 1 g {extra} 60 195 Td (Probe ink) Tj ET");
    let padded = format!("{}140", "0".repeat(1024));
    for content in [
        format!("q 1 g 40 175 --140 70 re f Q {}", probe("")),
        format!("q 1 g 40 175 {padded} 70 re f Q {}", probe("")),
        format!("q 1 g 40 175 140a 70 re f Q {}", probe("")),
        format!(
            "q 1 0 0 1 --0 0 cm Q q 1 g 40 175 140 70 re f Q {}",
            probe("")
        ),
        format!("q 1 g 0 0 0 0 re f Q --1 w {}", probe("3 Tr")),
        format!("--1 w {}", probe("1 0 0 1 900 0 Tm")),
        format!("q 1 g +40 175 +140.5 70.25 re f Q {}", probe("")),
    ] {
        let content = format!("0 g 0 0 540 370 re f {content}");
        let e = jsr_pdf::extract_bytes(pdf(&content, None), Duration::from_secs(10)).unwrap();
        assert_eq!(e.text.trim(), "Probe ink", "{content}");
    }
}

/// The accent is a separately painted glyph; operators beside letters and
/// ActualText that says what was written are not accents.
#[test]
fn tex_overprint_joins_the_visible_word_not_math_or_replacement_text() {
    let content = r"BT /F1 12 Tf 52 720 Td (Vollst) Tj [(\250) 350 (andige)] TJ
0 -24 Td [(\250) 350 (Apfel f)] TJ [(\250) 350 (ur die M)] TJ [(\250) 350 (uhle)] TJ
0 -24 Td [(\264) 350 (e) (^) 350 (o) (\140) 350 (a) (\270) 350 (c)] TJ
0 -24 Td (Literal: x^a and \140echo and ^ x and \250 a plus \250a.) Tj
0 -24 Td /Span << /ActualText (verbatim \250a ^x) >> BDC (raw) Tj EMC ET";
    let e = jsr_pdf::extract_bytes(pdf(content, None), Duration::from_secs(10)).unwrap();
    assert!(e.text.contains("Vollständige"), "{:?}", e.text);
    assert!(e.text.contains("Äpfel für die Mühle"), "{:?}", e.text);
    assert!(e.text.contains("éôàç"), "{:?}", e.text);
    assert!(
        e.text
            .contains("Literal: x^a and \u{60}echo and ^ x and ¨ a plus ¨a."),
        "{:?}",
        e.text
    );
    assert!(e.text.contains("verbatim ¨a ^x"), "{:?}", e.text);
}

#[test]
fn caron_circumflex_and_tilde_obey_glyph_geometry_with_fallback_combining_marks() {
    let c = r"BT /F1 12 Tf 52 700 Td [<01> 350 (c) <02> 350 (o) <03> 350 (n) <01> 350 (q)] TJ ET";
    let map = "1 begincodespacerange <00> <ff> endcodespacerange 3 beginbfchar <01> <02c7> <02> <02c6> <03> <02dc> endbfchar";
    let bytes=objects_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".into(),
        stream("",c),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /ToUnicode 6 0 R >>".into(),
        stream("",map),
    ]);
    let e = jsr_pdf::extract_bytes(bytes, Duration::from_secs(5)).unwrap();
    assert_eq!(e.text.trim(), "čôñq\u{30c}");
}

#[test]
fn visibly_cancelled_spacing_inside_printed_words() {
    // At 10 points the ordinary separation in this font is 2.78 points.
    let words = [
        ("-2.78 Tw (state ment) Tj", "statement"),
        ("-2.78 Tw [(state ) -80 (ment)] TJ", "state ment"),
        (
            "(stat) Tj 0.8 Tc (e) Tj 0 Tc -2.78 Tw ( ment) Tj",
            "state ment",
        ),
        ("-1.98 Tw (cedar valley) Tj", "cedar valley"),
        ("-2.78 Tw [(cedar) -80 ( valley)] TJ", "cedar valley"),
        ("3 Tr -2.78 Tw (cedar valley) Tj", "cedar valley"),
        ("7 Tr -2.78 Tw (cedar valley) Tj", "cedar valley"),
        (
            "3 Tr -2.78 Tw (cedar valley) Tj 0 Tr 0 -18 Td (state ment) Tj",
            "cedar valley\nstatement",
        ),
        ("-2.78 Tw (cedar  valley) Tj", "cedar valley"),
        ("0 Tw (cedar valley) Tj", "cedar valley"),
        ("-2.78 Tw (code 2) Tj", "code 2"),
    ];
    for (ops, expected) in words {
        let content = format!("BT /F1 10 Tf 50 750 Td {ops} ET");
        let found = jsr_pdf::extract_bytes(pdf(&content, None), Duration::from_secs(3)).unwrap();
        assert_eq!(found.text.trim(), expected, "printed words: {ops}");
    }
}

#[test]
fn keep_the_authors_word_boundaries_on_raster_backed_or_visually_uncertain_text() {
    // All are ordinary typographic controls: an ink layer on a scanned sheet, markup
    // with an unmodelled transparency state, a clip, and pale comparison text.
    let near = "q 320 0 0 100 0 700 cm BI /W 1 /H 1 /BPC 8 /CS /G ID x EI Q";
    let away = "q 80 0 0 40 400 30 cm BI /W 1 /H 1 /BPC 8 /CS /G ID x EI Q";
    let words = "BT /F1 10 Tf -2.78 Tw 50 750 Td (cedar valley) Tj ET";
    for (page, expected) in [
        (format!("{near} {words}"), "cedar valley"),
        (format!("{words} {near}"), "cedar valley"),
        (
            format!("{words} q 1 g 30 730 180 55 re f Q"),
            "cedar valley",
        ),
        (
            format!("q 0 g 30 730 180 55 re f Q {words}"),
            "cedar valley",
        ),
        (format!("q 1 g 500 20 25 90 re f Q {words}"), "cedarvalley"),
        (
            format!("/OC /OptionalPrintLayer BDC {words} EMC"),
            "cedar valley",
        ),
        (format!("{away} {words}"), "cedarvalley"),
        (format!("q 1 g {words} Q"), "cedar valley"),
        (format!("q /Ink gs {words} Q"), "cedar valley"),
        (format!("q 0 0 100 100 re W n {words} Q"), "cedar valley"),
    ] {
        let found = jsr_pdf::extract_bytes(pdf(&page, None), Duration::from_secs(3)).unwrap();
        assert_eq!(found.text.trim(), expected, "{page}");
    }
}

#[test]
fn selected_form_captions_are_not_the_menu_or_a_printed_page() {
    fn reading(field: &str) -> jsr_pdf::Extracted {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>".to_string(),
            format!("<< /Type /Annot /Subtype /Widget /F 4 /FT /Ch /T (ReturnPoint) {field} >>"),
        ];
        jsr_pdf::extract_bytes(objects_pdf(&objects), Duration::from_secs(3)).unwrap()
    }
    let different = "/Opt [[(B17) (River Landing)] [(C29) (East Sister)]]";
    let same = "/Opt [[(B17) (River Landing)] [(B17) (East Sister)]]";
    for (field, yes, no) in [
        (
            format!("{different} /V (C29)"),
            "East Sister",
            "River Landing",
        ),
        (
            format!("{same} /V (B17) /I [1]"),
            "East Sister",
            "River Landing",
        ),
        (
            format!("{same} /V (B17)"),
            "ReturnPoint: B17",
            "East Sister",
        ),
        (
            format!("{different} /V (B17) /I [1]"),
            "ReturnPoint: B17",
            "East Sister",
        ),
        (
            format!("{different} /Ff 393216 /V (Other dock)"),
            "Other dock",
            "East Sister",
        ),
        (format!("{different} /DV (C29)"), "", "East Sister"),
    ] {
        let e = reading(&field);
        assert!(
            e.text.contains(yes) && !e.text.contains(no),
            "{field}: {:?}",
            e.text
        );
        if e.text.contains("East Sister") {
            assert!(e.text.contains("ReturnPoint: C29") || e.text.contains("ReturnPoint: B17"));
            let at = e.text.find("East Sister").unwrap();
            assert!(
                e.marks
                    .iter()
                    .any(|m| matches!(m.kind, jsr_record::MarkKind::AfterPages) && m.offset <= at)
            );
        }
    }
}

#[test]
fn letter_spaced_words_read_as_words() {
    let read = |content: &str| {
        let e = jsr_pdf::extract_bytes(pdf(content, None), Duration::from_secs(10)).unwrap();
        e.text.trim().to_owned()
    };
    // A title set with character spacing (Word's "expanded" spacing): one word per word.
    assert_eq!(
        read("BT /F1 24 Tf 4 Tc 72 700 Td (DESIGN AND ACCESS) Tj ET"),
        "DESIGN AND ACCESS"
    );
    assert_eq!(
        read("BT /F1 20 Tf 3 Tc 72 700 Td (Training guide) Tj ET"),
        "Training guide"
    );
    // Tracked words placed one by one: the wider gap between them still breaks.
    assert_eq!(
        read("BT /F1 24 Tf 5 Tc 72 700 Td (WEEKLY) Tj 150 0 Td (REPORT) Tj ET"),
        "WEEKLY REPORT"
    );
    // Ordinary text whose word breaks are only gaps keeps them.
    assert_eq!(
        read("BT /F1 12 Tf 72 700 Td [(The)-280(new)-280(plan)-280(is)-280(a)-280(go)] TJ ET"),
        "The new plan is a go"
    );
    // Letters standing in table columns stay apart.
    assert_eq!(
        read(
            "BT /F1 12 Tf 72 700 Td (X) Tj 30 0 Td (Y) Tj 30 0 Td (X) Tj 30 0 Td (Z) Tj 30 0 Td (X) Tj ET"
        ),
        "X Y X Z X"
    );
}

/// A page of a font naming its codes by `/ToUnicode`: each piece is written with `Tj` at its
/// place, a character per code. Letters are 10 wide at size 20, marks and a joined alef 0.
fn placed(pieces: &[(f64, &str)], wrap: impl Fn(usize, String) -> String) -> Vec<u8> {
    let mut chars: Vec<char> = pieces.iter().flat_map(|(_, t)| t.chars()).collect();
    chars.sort_unstable();
    chars.dedup();
    let code = |c: char| 0x21 + chars.iter().position(|&x| x == c).unwrap();
    let mut body = String::new();
    for (i, (x, text)) in pieces.iter().enumerate() {
        let codes: String = text.chars().map(|c| format!("{:02X}", code(c))).collect();
        let show = format!("BT /A 20 Tf 1 0 0 1 {x} 400 Tm <{codes}> Tj ET ");
        body += &wrap(i, show);
    }
    let names: String = chars
        .iter()
        .map(|&c| format!("<{:02X}> <{:04X}> ", code(c), c as u32))
        .collect();
    let widths: String = chars
        .iter()
        .map(|&c| match c {
            '\u{64B}'..='\u{652}' | '\u{5B0}'..='\u{5C7}' => "0 ",
            _ => "500 ",
        })
        .collect();
    let cmap = format!(
        "begincmap 1 begincodespacerange <00> <FF> endcodespacerange \
         {} beginbfchar {names} endbfchar endcmap",
        chars.len()
    );
    objects_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /Resources << /Font << /A 5 0 R >> >> /Contents 4 0 R >>"
            .to_string(),
        stream("", &body),
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Own /FirstChar 33 /LastChar {} \
             /Widths [{widths}] /ToUnicode 6 0 R >>",
            32 + chars.len()
        ),
        stream("", &cmap),
    ])
}

fn read_top(pdf: Vec<u8>) -> String {
    let e = jsr_pdf::extract_bytes(pdf, Duration::from_secs(10)).unwrap();
    e.text.trim().to_owned()
}

#[test]
fn right_to_left_lines_read_as_whole_words() {
    let as_drawn = |pieces: &[(f64, &str)]| read_top(placed(pieces, |_, show| show));
    // Qt: the words from left to right, the letters of each from right to left, every letter
    // placed on its own in its drawn shape, a mark after its letter. كِتاب جديد
    let word = |right: f64, letters: &[&'static str]| -> Vec<(f64, &'static str)> {
        let mut x = right;
        let mark = |l: &str| l.starts_with(['\u{64E}', '\u{650}']);
        letters
            .iter()
            .map(|&l| {
                x -= if mark(l) { 0.0 } else { 10.0 };
                (if mark(l) { x + 3.0 } else { x }, l)
            })
            .collect()
    };
    let book = ["\u{FEDB}", "\u{650}", "\u{FE98}", "\u{FE8E}", "\u{628}"];
    let new = ["\u{FE9F}", "\u{FEAA}", "\u{FEF3}", "\u{FEAA}"];
    let mut line = word(340.0, &new);
    line.push((342.0, " "));
    line.extend(word(394.0, &book));
    assert_eq!(as_drawn(&line), "كِتاب جديد");
    // Without a written space the gap parts the words; letters that do not join stand close.
    line.retain(|(_, t)| *t != " ");
    assert_eq!(as_drawn(&line), "كِتاب جديد");
    // Persian "می‌روم": a final yeh before a letter in the same word is a non-joiner.
    let going = ["\u{FEE3}", "\u{FBFD}", "\u{631}", "\u{648}", "\u{645}"];
    assert_eq!(as_drawn(&word(340.0, &going)), "می\u{200C}روم");
    // LibreOffice: the words from right to left, the letters of each as they stand.
    assert_eq!(
        as_drawn(&[(200.0, "باتك"), (190.0, " "), (150.0, "ديدج")]),
        "كتاب جديد"
    );
    // Word: the whole line as it stands, a mark before its letter. Numbers and Latin words keep
    // their order, brackets face their text, the stop at the left end is the last.
    assert_eq!(
        as_drawn(&[(100.0, ".)باتك( PDF 12,5 ٤٥ دِيدج")]),
        "جديِد ٤٥ PDF 12,5 (كتاب)."
    );
    // A Latin line keeps its order around the words in it.
    assert_eq!(
        as_drawn(&[(100.0, "The word باتك means book.")]),
        "The word كتاب means book."
    );
    // A line that only stretches a word is no letter of it.
    assert_eq!(as_drawn(&[(100.0, "باـــتك")]), "كتاب");
}

#[test]
fn a_right_to_left_replacement_keeps_its_place_in_the_word() {
    // Chrome and LibreOffice write a letter with its mark as replacement text around both,
    // the mark first: the letter reaches further left than the first thing drawn. سَلام
    let actual = |t: &str, show: String| {
        let hex: String = t.encode_utf16().map(|u| format!("{u:04X}")).collect();
        format!("/Span << /ActualText <FEFF{hex}> >> BDC {show} EMC ")
    };
    let pieces = [
        (100.0, "م"),
        (110.0, "ا"),
        (120.0, "ل"),
        (137.0, "\u{64E}س"),
        (140.0, " "),
        (145.0, "د"),
    ];
    let whole = placed(&pieces, |i, show| match i {
        // The letter goes back to 130 after its mark.
        3 => actual(
            "س\u{64E}",
            show.replacen("Tm <", "Tm [<", 1)
                .replacen("> Tj", ">] TJ", 1),
        ),
        _ => show,
    });
    let text = String::from_utf8(whole).unwrap();
    // Two codes in one string: move back by 7 between them (350 thousandths of 20).
    let at = text.find("[<").unwrap() + 4;
    let moved = format!("{}> 350 <{}", &text[..at], &text[at..]);
    let e = jsr_pdf::extract_bytes(moved.into_bytes(), Duration::from_secs(10)).unwrap();
    assert_eq!(e.text.trim(), "د س\u{64E}لام");
    assert!(e.replaced);
}

#[test]
fn a_hamza_drawn_with_its_vowel_is_read_from_where_it_stands() {
    // Qt: glyph 1 alef, 2 noon, 3 and 4 marks the font's Unicode map leaves out. The same mark
    // glyph over an alef is أ, under it إ, over another letter nothing.
    let be = |v: &[i16]| -> Vec<u8> { v.iter().flat_map(|x| x.to_be_bytes()).collect() };
    let outline = |low: i16, high: i16| be(&[1, 0, low, 100, high, 0]);
    let glyf = [
        outline(0, 700),
        outline(0, 300),
        outline(800, 1000),
        outline(-400, -200),
    ];
    let mut head = vec![0u8; 54];
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let loca = be(&[0, 0, 6, 12, 18, 24]);
    let tables: [(&[u8; 4], Vec<u8>); 3] =
        [(b"glyf", glyf.concat()), (b"head", head), (b"loca", loca)];
    let mut font = vec![0, 1, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0];
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        font.extend(*tag);
        font.extend([0; 4]);
        font.extend((at as u32).to_be_bytes());
        font.extend((data.len() as u32).to_be_bytes());
        at += data.len();
    }
    font.extend(tables.iter().flat_map(|(_, d)| d.clone()));
    let hex: String = font.iter().map(|b| format!("{b:02X}")).collect();
    let read = |show: &str| {
        read_top(objects_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << /Font << /A 5 0 R >> >> /Contents 4 0 R >>"
                .to_string(),
            stream("", show),
            "<< /Type /Font /Subtype /Type0 /BaseFont /Own /Encoding /Identity-H \
             /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>"
                .to_string(),
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Own /FontDescriptor 8 0 R \
             /CIDToGIDMap /Identity /W [1 [500 500 0 0]] >>"
                .to_string(),
            stream(
                "",
                "begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange \
                 2 beginbfchar <0001> <0627> <0002> <0646> endbfchar endcmap",
            ),
            "<< /Type /FontDescriptor /FontName /Own /FontFile2 9 0 R >>".to_string(),
            stream("/Filter /ASCIIHexDecode", &format!("{hex}>")),
        ]))
    };
    let at = |x: u32, glyph: u32| format!("BT /A 20 Tf 1 0 0 1 {x} 400 Tm <{glyph:04X}> Tj ET ");
    let (alef, noon) = (at(110, 1), at(100, 2));
    assert_eq!(read(&(alef.clone() + &noon)), "ان");
    assert_eq!(read(&(alef.clone() + &at(112, 3) + &noon)), "أن");
    assert_eq!(read(&(alef.clone() + &at(112, 4) + &noon)), "إن");
    assert_eq!(read(&(alef + &noon + &at(102, 3))), "ان");
}
