//! Tests for bounded CSV/TSV and JSON/JSONL structured readers, routing, encodings, and containers.

use jsr_extract::{Kind, Limits, extract};
use jsr_record::{Mark, MarkKind};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

struct TmpDir(PathBuf);

impl TmpDir {
    fn new(tag: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("jsr-structured-{tag}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        Self(dir)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, std::io::Error> {
        let path = self.0.join(name);
        std::fs::write(&path, bytes)?;
        Ok(path)
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn build_zip(path: &Path, entries: &[(&str, &[u8])]) -> Result<(), Box<dyn std::error::Error>> {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path)?);
    let opts = zip::write::SimpleFileOptions::default();
    for (name, data) in entries {
        z.start_file(*name, opts)?;
        z.write_all(data)?;
    }
    z.finish()?;
    Ok(())
}

#[test]
fn csv_header_mark_is_emitted_on_line_one() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TmpDir::new("csv-mark");
    let path = dir.write("sales.csv", b"region,amount\nEMEA,42.50\n")?;
    let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.kind, Kind::Csv);
    assert_eq!(d.outcome, "full");
    assert_eq!(d.text, "region\tamount\nEMEA\t42.50");
    assert_eq!(
        d.marks,
        vec![Mark {
            offset: 0,
            kind: MarkKind::Heading(2),
        }]
    );
    Ok(())
}

#[test]
fn csv_and_tsv_rfc4180_quoting_multiline_duplicates_and_headerless()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TmpDir::new("tabular");

    // CSV: quoted delimiter, doubled quotes, multiline CRLF/LF/CR, embedded tab folded, duplicate headers
    let csv = concat!(
        "id,name,name,notes\r\n",
        "1,\"Smith, Alice\",\"he said \"\"hi\"\"\",\"line1\r\nline2\nline3\rline4\twith\ttab\"\r\n",
        "2,Bob,Bob,plain\r\n"
    );
    let path = dir.write("quoted.csv", csv.as_bytes())?;
    let d = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "full");
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert_eq!(
        d.text,
        concat!(
            "id\tname\tname\tnotes\n",
            "1\tSmith, Alice\the said \"hi\"\tline1 line2 line3 line4 with tab\n",
            "2\tBob\tBob\tplain"
        )
    );

    // Headerless CSV preserves row 1 verbatim
    let headerless = dir.write("numbers.csv", b"100,200,300\n400,500,600\n")?;
    let d = extract(&headerless, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.text, "100\t200\t300\n400\t500\t600");

    // TSV: quoted tab folded to space, doubled quotes, multiline, Heading(2) mark
    let tsv = "col1\tcol2\tcol2\n\"a\tb\"\t\"x\"\"y\"\t\"m1\nm2\"\n";
    let tsv_path = dir.write("items.tsv", tsv.as_bytes())?;
    let d = extract(&tsv_path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.kind, Kind::Tsv);
    assert_eq!(d.outcome, "full");
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert_eq!(d.text, "col1\tcol2\tcol2\na b\tx\"y\tm1 m2");
    assert_eq!(
        d.marks,
        vec![Mark {
            offset: 0,
            kind: MarkKind::Heading(2),
        }]
    );
    Ok(())
}

#[test]
fn csv_malformed_quotes_warn_and_binary_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TmpDir::new("csv-malformed");

    // Unclosed quote at EOF warns and keeps text
    let unclosed = dir.write("unclosed.csv", b"a,b\n1,\"unterminated cell")?;
    let d = extract(&unclosed, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "full");
    assert_eq!(d.text, "a\tb\n1\tunterminated cell");
    assert!(
        d.warnings
            .iter()
            .any(|w| w.contains("unclosed quoted field")),
        "{:?}",
        d.warnings
    );

    // Stray quote in unquoted field warns
    let stray = dir.write("stray.csv", b"a,b\nfoo\"bar,baz\n")?;
    let d = extract(&stray, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.text, "a\tb\nfoo\"bar\tbaz");
    assert!(!d.warnings.is_empty());

    // Binary NUL content is rejected
    let bin = dir.write("bin.csv", b"a,b\n\x00\x01\x02\n")?;
    let err = extract(&bin, &Limits::default())
        .err()
        .ok_or("expected binary refusal")?;
    assert_eq!(err.kind, Some(Kind::Csv));
    assert_eq!(err.reason, "binary content");
    Ok(())
}

#[test]
fn csv_and_tsv_record_bytes_and_chars_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TmpDir::new("tabular-bounds");

    // Over record-bytes on row 1 -> over csv-record-bytes
    let huge_row = "x".repeat(1_050_000);
    let over = dir.write("over.csv", huge_row.as_bytes())?;
    let d = extract(&over, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "over csv-record-bytes");
    assert!(d.text.is_empty());
    assert!(d.marks.is_empty());
    assert_eq!(d.bounds, vec![("csv-record-bytes".into(), 1_048_576)]);

    // Cut record-bytes on row 2 -> cut tsv-record-bytes
    let cut_tsv = format!("h1\th2\n{}\t2\n", "y".repeat(1_050_000));
    let cut_path = dir.write("cut.tsv", cut_tsv.as_bytes())?;
    let d = extract(&cut_path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "cut tsv-record-bytes");
    assert_eq!(d.text, "h1\th2");
    assert_eq!(d.bounds, vec![("tsv-record-bytes".into(), 1_048_576)]);

    // Chars cut: outcome is "cut chars", no "chars" pushed into bounds
    let small = dir.write("small.csv", b"alpha,beta\n1,2\n3,4\n")?;
    let d = extract(
        &small,
        &Limits {
            max_chars: 12,
            ..Limits::default()
        },
    )
    .map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "cut chars");
    assert!(d.truncated);
    assert!(d.bounds.is_empty(), "{:?}", d.bounds);
    assert_eq!(d.text.chars().count(), 12);
    Ok(())
}

#[test]
fn json_is_read_as_plain_text() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TmpDir::new("json-plain");
    let deep = format!("{}1{}", "[".repeat(500), "]".repeat(500));
    let long = format!("{{\"huge\":\"{}\",\"last\":1}}", "z".repeat(2_000_000));
    for (name, written, read) in [
        // The layout and every key stay as written, also a key used twice.
        (
            "pretty.json",
            "{\n  \"tag\": \"first\",\r\n  \"tag\": \"\"\n}\n",
            "{\n  \"tag\": \"first\",\r\n  \"tag\": \"\"\n}\n",
        ),
        (
            "escapes.json",
            r#"{"who":"M\u00fcller","said":"one\nTwo","smile":"\uD83D\uDE00"}"#,
            "{\"who\":\"Müller\",\"said\":\"one Two\",\"smile\":\"\u{1F600}\"}",
        ),
        (
            "events.jsonl",
            "{\"id\":1,\"m\":\"a\\nb\"}\n\n{broken}\n{\"id\":2}\n",
            "{\"id\":1,\"m\":\"a b\"}\n\n{broken}\n{\"id\":2}\n",
        ),
        ("feed.ndjson", "{\"id\":10}\n", "{\"id\":10}\n"),
        ("cut-off.json", "{\"a\": \"b", "{\"a\": \"b"),
        ("deep.json", &deep, &deep),
        ("long.json", &long, &long),
    ] {
        let p = dir.write(name, written.as_bytes())?;
        let d = extract(&p, &Limits::default()).map_err(|e| e.reason)?;
        assert_eq!(d.kind, Kind::Json, "{name}");
        assert_eq!(d.outcome, "full", "{name}");
        assert!(d.text == read, "{name}: {:.200}", d.text);
        assert!(d.warnings.is_empty() && d.bounds.is_empty(), "{name}");
    }
    let blank = dir.write("blank.jsonl", b"  \n\t\n")?;
    let d = extract(&blank, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "no-text");
    let binary = dir.write("binary.json", b"{\"a\": \"\x00\"}")?;
    assert!(extract(&binary, &Limits::default()).is_err());
    let limits = Limits {
        max_chars: 8,
        ..Limits::default()
    };
    let cut = dir.write("cut.json", br#"{"\u00e4\u00f6":"alpha"}"#)?;
    let d = extract(&cut, &limits).map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "cut chars");
    assert_eq!(d.text, "{\"äö\":\"a");
    Ok(())
}

/// A database is found by its name; its contents are not read, also inside an archive.
#[test]
fn databases_are_not_read() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TmpDir::new("databases");
    for name in ["a.sqlite", "a.sqlite3", "a.db"] {
        assert_eq!(Kind::of(Path::new(name)), None, "{name}");
    }
    let zip_path = dir.0.join("data.zip");
    build_zip(
        &zip_path,
        &[("app.db", b"SQLite format 3\0needle"), ("a.txt", b"beside")],
    )?;
    let d = extract(&zip_path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.outcome, "full");
    assert!(d.text.contains("beside") && !d.text.contains("needle"));
    assert!(
        d.warnings.iter().any(|w| w.contains("app.db: unsupported")),
        "{:?}",
        d.warnings
    );
    Ok(())
}

#[test]
fn structured_routing_encodings_and_nested_containers() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TmpDir::new("routing-enc");

    // UTF-8 with BOM, UTF-16LE with BOM, UTF-16BE with BOM
    let utf8_bom_csv = b"\xEF\xBB\xBFcity,note\nM\xC3\xBCnchen,caf\xC3\xA9\n";
    let p = dir.write("bom8.csv", utf8_bom_csv)?;
    let d = extract(&p, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.text, "city\tnote\nMünchen\tcafé");

    let utf16le_json = {
        let mut v = vec![0xFF, 0xFE];
        for u in "{\"city\":\"München\"}".encode_utf16() {
            v.extend_from_slice(&u.to_le_bytes());
        }
        v
    };
    let p = dir.write("bom16le.json", &utf16le_json)?;
    let d = extract(&p, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.text, "{\"city\":\"München\"}");

    let utf16be_json = {
        let mut v = vec![0xFE, 0xFF];
        for u in "{\"val\":42}".encode_utf16() {
            v.extend_from_slice(&u.to_be_bytes());
        }
        v
    };
    let p = dir.write("bom16be.json", &utf16be_json)?;
    let d = extract(&p, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.text, "{\"val\":42}");

    // Extensionless MIME parts & explicit MIME charsets (iso-8859-1, windows-1252)
    let mut eml = Vec::new();
    eml.extend_from_slice(
        b"Subject: Structured MIME\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n",
    );
    // Extensionless text/csv with charset=iso-8859-1
    eml.extend_from_slice(b"--b\r\nContent-Type: text/csv; charset=iso-8859-1\r\n\r\n");
    eml.extend_from_slice(b"item,city\r\n1,Caf\xe9\r\n");
    // Extensionless text/tab-separated-values
    eml.extend_from_slice(b"--b\r\nContent-Type: text/tab-separated-values\r\n\r\n");
    eml.extend_from_slice(b"k\tv\r\ntsvkey\ttsvval\r\n");
    // Extensionless application/json with charset=windows-1252 (0x80 = Euro sign)
    eml.extend_from_slice(b"--b\r\nContent-Type: application/json; charset=windows-1252\r\n\r\n");
    eml.extend_from_slice(b"{\"price\":\"10\x80\"}\r\n");
    // Extensionless application/jsonl and application/x-ndjson
    eml.extend_from_slice(b"--b\r\nContent-Type: application/jsonl\r\n\r\n");
    eml.extend_from_slice(b"{\"jl\":1}\r\n");
    eml.extend_from_slice(b"--b\r\nContent-Type: application/x-ndjson\r\n\r\n");
    eml.extend_from_slice(b"{\"nd\":2}\r\n");
    // Named attachments inside EML
    eml.extend_from_slice(
        b"--b\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=ledger.csv\r\n\r\naccount,delta\r\n4000,123.45\r\n",
    );
    eml.extend_from_slice(
        b"--b\r\nContent-Type: application/json\r\nContent-Disposition: attachment; filename=payload.json\r\n\r\n{\"code\":\"ZX9\"}\r\n--b--\r\n",
    );

    // Put that EML inside a ZIP archive (nested container: .zip -> .eml -> .csv + .json)
    let zip_path = dir.0.join("bundle.zip");
    build_zip(&zip_path, &[("mail/report.eml", &eml)])?;
    let d = extract(&zip_path, &Limits::default()).map_err(|e| e.reason)?;
    assert_eq!(d.kind, Kind::Zip);
    assert_eq!(d.outcome, "full");
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert!(d.text.contains("mail/report.eml"));
    assert!(d.text.contains("item\tcity\n1\tCafé"), "{}", d.text);
    assert!(d.text.contains("k\tv\ntsvkey\ttsvval"), "{}", d.text);
    assert!(d.text.contains("{\"price\":\"10€\"}"), "{}", d.text);
    assert!(d.text.contains("{\"jl\":1}"), "{}", d.text);
    assert!(d.text.contains("{\"nd\":2}"), "{}", d.text);
    assert!(
        d.text.contains("ledger.csv\naccount\tdelta\n4000\t123.45"),
        "{}",
        d.text
    );
    assert!(
        d.text.contains("payload.json\n{\"code\":\"ZX9\"}"),
        "{}",
        d.text
    );
    Ok(())
}
