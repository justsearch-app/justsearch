//! Spreadsheet exports that explicitly declare semicolons can preserve whole saved rows.
use jsr_extract::{Extracted, Failure, Kind, Limits, extract_stream};
use std::io::Cursor;
use std::time::{Duration, Instant};

fn read(kind: Kind, bytes: &[u8]) -> Result<Extracted, Failure> {
    extract_stream(
        Cursor::new(bytes),
        kind,
        &Limits::default(),
        Instant::now() + Duration::from_secs(8),
    )
}

#[test]
fn declared_export_agrees_with_ordinary_comma_equivalent() -> Result<(), Failure> {
    let source = concat!(
        "\u{feff}sep=;\r\n",
        "\"Owner\";\"Item\";\"Amount\"\r\n",
        "\"Moorfield\";\"Willow; ferry,\r\nblue \"\"ink\"\"\";\"19,40\"\r\n",
        "\"Birk\";\"\";\"4,80\"\r\n",
    );
    let regular = concat!(
        "Owner,Item,Amount\n",
        "Moorfield,\"Willow; ferry,\nblue \"\"ink\"\"\",\"19,40\"\n",
        "Birk,,\"4,80\"\n",
    );
    let parsed = read(Kind::Csv, source.as_bytes())?;
    let control = read(Kind::Csv, regular.as_bytes())?;
    assert_eq!(parsed.text, control.text);
    assert_eq!(parsed.marks, control.marks);
    assert_eq!(parsed.warnings, control.warnings);
    assert_eq!(parsed.outcome, control.outcome);
    Ok(())
}

#[test]
fn valid_comma_interpretation_and_a_literal_declaration_stay_intact() -> Result<(), Failure> {
    let cases: &[(&str, &str)] = &[
        (
            "sep=;\nname;unit,count\nOak;blue,3\n",
            "sep=;\nname;unit\tcount\nOak;blue\t3",
        ),
        (
            "sep=;\n\"name;unit\",\"count\"\n",
            "sep=;\nname;unit\tcount",
        ),
        ("name,count\nsep=;,2\n", "name\tcount\nsep=;\t2"),
        ("sep=;\nplain note\n", "sep=;\nplain note"),
        ("sep=;", "sep=;"),
    ];
    for &(source, expected) in cases {
        assert_eq!(read(Kind::Csv, source.as_bytes())?.text, expected);
    }
    let tab = b"sep=;\nField\tCount\nOak\t4";
    assert_eq!(read(Kind::Tsv, tab)?.text, "sep=;\nField\tCount\nOak\t4");
    Ok(())
}

#[test]
fn corroboration_uses_a_complete_logical_record_and_leaves_tsv_alone() -> Result<(), Failure> {
    // Commas and semicolons *inside* quoted values are not field separators.
    let literal = "sep=;\n\"name;unit\",\"several; semi; values\"\nOak,3";
    assert_eq!(
        read(Kind::Csv, literal.as_bytes())?.text,
        "sep=;\nname;unit\tseveral; semi; values\nOak\t3"
    );
    let multiline = "sep=;\r\"First\r\nlabel\";\"Other\"\rA;B";
    assert_eq!(
        read(Kind::Csv, multiline.as_bytes())?.text,
        "First label\tOther\nA\tB"
    );
    let incomplete_sample = format!("sep=;\n\"one\";\"{}\"\nA;B", "x".repeat(4100));
    assert!(
        read(Kind::Csv, incomplete_sample.as_bytes())?
            .text
            .starts_with("sep=;\n")
    );
    let later = "Heading\n\"line1\nsep=;\",other";
    assert_eq!(
        read(Kind::Csv, later.as_bytes())?.text,
        "Heading\nline1 sep=;\tother"
    );
    let only = "sep=;\n\"Only one; cell\"";
    assert!(
        read(Kind::Csv, only.as_bytes())?
            .text
            .starts_with("sep=;\n")
    );
    assert_eq!(Kind::Tsv.maker(), "tsv 1");
    assert_eq!(Kind::Csv.maker(), "csv 2");
    Ok(())
}

#[test]
fn utf16_declared_csv_uses_the_same_decoder_and_text_budget() -> Result<(), Failure> {
    let source = "sep=;\n\"Ort\";\"Wert\"\nKüche;19,40";
    let regular = "Ort,Wert\nKüche,\"19,40\"";
    let bytes: Vec<u8> = [0xffu8, 0xfe]
        .into_iter()
        .chain(source.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    assert_eq!(
        read(Kind::Csv, &bytes)?.text,
        read(Kind::Csv, regular.as_bytes())?.text
    );
    let limits = Limits {
        max_chars: 12,
        ..Limits::default()
    };
    let capped = |b: &[u8]| {
        extract_stream(
            Cursor::new(b),
            Kind::Csv,
            &limits,
            Instant::now() + Duration::from_secs(8),
        )
        .unwrap()
    };
    let a = capped(&bytes);
    let b = capped(regular.as_bytes());
    assert_eq!(a.text, b.text);
    assert_eq!(a.truncated, b.truncated);
    assert!(a.truncated);
    Ok(())
}

#[test]
fn a_declared_export_keeps_its_rows_inside_a_zip() -> Result<(), Failure> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    z.start_file("Dividends.csv", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"sep=;\n\"Shop\";\"Amount\"\nDune;19,40\n")
        .unwrap();
    let data = z.finish().unwrap().into_inner();
    let saved = read(Kind::Zip, &data)?;
    assert!(
        saved.text.contains("Shop\tAmount\nDune\t19,40"),
        "{:?}",
        saved.text
    );
    assert!(!saved.text.contains("sep=;"), "{:?}", saved.text);
    Ok(())
}

#[test]
fn a_quoted_or_different_preamble_is_not_a_separator_declaration() -> Result<(), Failure> {
    for s in ["\"sep=;\"", "sep=|", "SEP=;", " sep=;", "sep=;;"] {
        let input = format!("{s}\n\"Name\";\"Amount\"\nDune;19,40");
        let text = read(Kind::Csv, input.as_bytes())?.text;
        assert!(text.contains("sep=") || text.contains("SEP="), "{text:?}");
        assert!(!text.contains("Name\tAmount"), "{text:?}");
    }
    Ok(())
}
