//! End-to-end tests for structured readers (CSV/TSV/JSON/JSONL), member/header citations,
//! and upgrade parity from a main-style index via `jsr update`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use jsr_engine::{
    Bounds, Engine, FolderSource, Options, Place, Summary, canonical_folders,
    helper::{Answer, HelperResult, Readers},
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "jsr-cli-structured-{tag}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn jsr(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn jsr_stdin(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn build_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (name, data) in entries {
        z.start_file(*name, opts).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
}

#[test]
fn zip_search_cites_adjacent_fields_in_all_competing_rows() {
    let t = Tmp::new("wide-zip-citations");
    let docs = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir(&docs).unwrap();
    let wide = "column,".repeat(150);
    for count in [3, 5] {
        let members: Vec<_> = (0..count)
            .map(|i| {
                (
                    format!("member-{i}-{}.csv", "x".repeat(300)),
                    format!(
                        "{wide}id,custodian,{wide}tail\n{wide}XQ9907,Custodian-{i},{wide}last\n"
                    ),
                )
            })
            .collect();
        let entries: Vec<_> = members
            .iter()
            .map(|(name, body)| (name.as_str(), body.as_bytes()))
            .collect();
        build_zip(&docs.join(format!("rows-{count}.zip")), &entries);
    }

    let (code, _, err) = jsr(&["index", s(&docs), s(&ix)]);
    assert_eq!(code, 0, "{err}");
    let (code, out, err) = jsr(&["search", s(&ix), "XQ9907", "--json"]);
    assert_eq!(code, 0, "{err}");
    let hits: Vec<Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(hits.len(), 2, "{out}");
    for count in [3, 5] {
        let hit = hits
            .iter()
            .find(|hit| hit["path"] == format!("rows-{count}.zip"))
            .unwrap();
        let cited = hit["lines"].as_array().unwrap();
        for i in 0..count {
            let expected = format!("XQ9907\tCustodian-{i}\t");
            assert!(
                cited
                    .iter()
                    .any(|line| line["text"].as_str().unwrap().contains(&expected)),
                "{hit}"
            );
        }
    }
}

/// Patch the extract crate's minimal Outlook `.msg` fixture so its attachment is `inside.csv`
/// with a two-column CSV payload (<= 64 bytes, fitting in its existing mini-stream sector).
fn build_msg_with_csv(csv_body: &[u8]) -> Vec<u8> {
    assert!(csv_body.len() <= 64);
    let mut bytes =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../extract/tests/data/mail.msg"))
            .unwrap();
    let old_name: Vec<u8> = "inside.txt"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let new_name: Vec<u8> = "inside.csv"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let name_pos = bytes
        .windows(old_name.len())
        .position(|w| w == old_name.as_slice())
        .unwrap();
    bytes[name_pos..name_pos + new_name.len()].copy_from_slice(&new_name);

    let data_pos = bytes.windows(5).position(|w| w == b"Words").unwrap();
    bytes[data_pos..data_pos + 64].fill(0);
    bytes[data_pos..data_pos + csv_body.len()].copy_from_slice(csv_body);

    // Update stream size in the __substg1.0_37010102 CFB directory entry (at offset 3456 + 120).
    let dir_name: Vec<u8> = "__substg1.0_37010102"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let entry_pos = bytes
        .windows(dir_name.len())
        .position(|w| w == dir_name.as_slice())
        .unwrap();
    bytes[entry_pos + 120..entry_pos + 128].copy_from_slice(&(csv_body.len() as u64).to_le_bytes());
    // Also update PR_ATTACH_DATA_BIN (0x37010102) length in attachment __properties_version1.0.
    let prop_hdr: [u8; 8] = [0x02, 0x01, 0x01, 0x37, 0x06, 0x00, 0x00, 0x00];
    let prop_pos = bytes
        .windows(prop_hdr.len())
        .position(|w| w == prop_hdr)
        .unwrap();
    bytes[prop_pos + 8..prop_pos + 16].copy_from_slice(&(csv_body.len() as u64).to_le_bytes());
    bytes
}

fn search_json(ix: &Path, query: &str) -> Vec<(String, Value)> {
    let (code, out, err) = jsr(&["search", s(ix), query, "--json"]);
    assert_eq!(
        code, 0,
        "search failed for {query}: stdout={out} stderr={err}"
    );
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| (l.to_owned(), serde_json::from_str::<Value>(l).unwrap()))
        .filter(|(_, v)| v.get("path").is_some())
        .collect()
}

fn verify_hit_invariants(raw_line: &str, hit: &Value, stored_texts: &BTreeMap<String, String>) {
    assert!(
        raw_line.len() < 4096,
        "hit exceeded 4096 bytes ({}): {raw_line}",
        raw_line.len() + 1
    );
    let path = hit["path"].as_str().unwrap();
    let text = stored_texts.get(path).unwrap();
    let doc_lines: Vec<&str> = text.split('\n').collect();
    for cited in hit["lines"].as_array().unwrap() {
        let line_no = cited["line"].as_u64().unwrap() as usize;
        let cited_text = cited["text"].as_str().unwrap();
        let actual = doc_lines
            .get(line_no - 1)
            .expect("cited line number in range");
        let actual = actual.strip_suffix('\r').unwrap_or(actual);
        if let Some(off) = cited.get("offset").and_then(Value::as_u64) {
            let off = off as usize;
            assert_eq!(
                &actual[off..off + cited_text.len()],
                cited_text,
                "offset mismatch in {path} line {line_no}"
            );
        } else {
            assert_eq!(
                actual, cited_text,
                "whole-line mismatch in {path} line {line_no}"
            );
        }
    }
}

fn read_stored_texts(ix: &Path) -> BTreeMap<String, String> {
    let (code, out, err) = jsr(&["text", s(ix)]);
    assert_eq!(code, 0, "text failed: {err}");
    let mut map = BTreeMap::new();
    for line in out.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(line).unwrap();
        let Some(path) = v.get("path").and_then(Value::as_str) else {
            continue;
        };
        if let Some(text) = v.get("text").and_then(Value::as_str) {
            map.insert(path.to_owned(), text.to_owned());
        }
    }
    map
}

#[test]
fn standalone_and_container_structured_search_and_citations() {
    let t = Tmp::new("citations");
    let docs = t.0.join("docs");
    let ix = t.0.join("ix");
    fs::create_dir_all(&docs).unwrap();

    // Standalone CSV & TSV (match far from line 1 header)
    let mut csv = String::from("invoice_id,customer,total_eur\n");
    for i in 1..=25 {
        csv.push_str(&format!("INV-{i:03},Customer{i},{i}0.00\n"));
    }
    csv.push_str("INV-999,ZebraCsvCorp,999.50\n");
    csv.push_str("INV-1000,TrailingCorp,10.00\n");
    fs::write(docs.join("ledger.csv"), &csv).unwrap();

    let mut tsv = String::from("metric_id\tservice\tlatency_ms\n");
    for i in 1..=25 {
        tsv.push_str(&format!("M-{i:03}\tsvc{i}\t{i}\n"));
    }
    tsv.push_str("M-999\tZebraTsvService\t42\n");
    fs::write(docs.join("metrics.tsv"), &tsv).unwrap();

    // Standalone JSON, JSONL, NDJSON
    fs::write(
        docs.join("events.json"),
        br#"{"meta":{"env":"prod"},"records":[{"id":1,"tag":"ZebraJsonTag","amount":12.50},{"id":2,"tag":"other","amount":1.00}]}"#,
    )
    .unwrap();
    fs::write(
        docs.join("stream.jsonl"),
        "{\"id\":1,\"msg\":\"first\"}\n{\"id\":2,\"msg\":\"ZebraJsonlMsg\"}\n",
    )
    .unwrap();
    fs::write(
        docs.join("feed.ndjson"),
        "{\"id\":10,\"msg\":\"ZebraNdjsonMsg\"}\n",
    )
    .unwrap();

    // ZIP containing CSV and JSON
    let mut zip_csv = String::from("sku,warehouse,qty\n");
    for i in 1..=15 {
        zip_csv.push_str(&format!("SKU-{i},WH-{i},{i}\n"));
    }
    zip_csv.push_str("SKU-777,ZipCsvWarehouse,88\n");
    build_zip(
        &docs.join("archive.zip"),
        &[
            ("sub/table.csv", zip_csv.as_bytes()),
            ("sub/info.json", br#"{"owner":"ZipJsonOwner","count":7}"#),
        ],
    );

    // EML containing CSV and JSON attachments
    let mut eml_csv = String::from("acct,owner,balance\n");
    for i in 1..=12 {
        eml_csv.push_str(&format!("A{i},User{i},{i}00\n"));
    }
    eml_csv.push_str("A99,EmlCsvOwner,555\n");
    let eml = format!(
        "Subject: Monthly Pack\r\nFrom: Finance <fin@example.com>\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n\
         --b\r\nContent-Type: text/plain\r\n\r\nSee attached.\r\n\
         --b\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=attach.csv\r\n\r\n{eml_csv}\r\n\
         --b\r\nContent-Type: application/json\r\nContent-Disposition: attachment; filename=attach.json\r\n\r\n{{\"note\":\"EmlJsonToken\"}}\r\n\
         --b--\r\n"
    );
    fs::write(docs.join("letter.eml"), &eml).unwrap();

    // MBOX containing TSV attachment
    let mut mbox_tsv = String::from("code\tlabel\n");
    for i in 1..=12 {
        mbox_tsv.push_str(&format!("C{i}\tItem{i}\n"));
    }
    mbox_tsv.push_str("C99\tMboxTsvNeedle\n");
    let mbox = format!(
        "From sender@example.com Sat Jan 1 00:00:00 2000\nSubject: Boxed Table\nContent-Type: multipart/mixed; boundary=mb\n\n\
         --mb\nContent-Type: text/tab-separated-values\nContent-Disposition: attachment; filename=mbox_table.tsv\n\n{mbox_tsv}\n\
         --mb--\n"
    );
    fs::write(docs.join("mailbox.mbox"), &mbox).unwrap();

    // MSG containing CSV attachment
    let msg = build_msg_with_csv(b"colA,colB\n1,r1\n2,r2\n3,r3\n4,MsgCsvNeedle\n");
    fs::write(docs.join("outlook.msg"), &msg).unwrap();

    // Check `jsr read` (and `--through-helper`) on each structured kind
    for (file, expected_needle, expect_header_mark) in [
        ("ledger.csv", "ZebraCsvCorp", true),
        ("metrics.tsv", "ZebraTsvService", true),
        ("events.json", "\"tag\":\"ZebraJsonTag\"", false),
        ("stream.jsonl", "\"msg\":\"ZebraJsonlMsg\"", false),
        ("feed.ndjson", "\"msg\":\"ZebraNdjsonMsg\"", false),
    ] {
        let input = format!("{}\n", s(&docs.join(file)));
        for args in [&["read"][..], &["read", "--through-helper"][..]] {
            let (code, out, err) = jsr_stdin(args, &input);
            assert_eq!(code, 0, "read {file} ({args:?}) failed: {err}");
            let v: Value = serde_json::from_str(out.trim()).unwrap();
            assert_eq!(v["outcome"].as_str(), Some("full"), "{file} ({args:?})");
            assert_eq!(
                v["status"].as_str(),
                Some("SUCCESS_FULL"),
                "{file} ({args:?})"
            );
            assert!(
                v["content"].as_str().unwrap().contains(expected_needle),
                "{file} ({args:?}) missing {expected_needle:?}"
            );
            if expect_header_mark {
                assert!(
                    v["marks"].as_str().unwrap().contains("0 heading 2"),
                    "{file} ({args:?}) missing h2 header mark: {:?}",
                    v["marks"]
                );
            }
        }
    }

    // Index & check
    let (code, out, err) = jsr(&["index", s(&docs), s(&ix)]);
    assert_eq!(code, 0, "index failed: stdout={out} stderr={err}");
    let (code, out, err) = jsr(&["check", s(&ix)]);
    assert_eq!(code, 0, "check failed: stdout={out} stderr={err}");

    let stored_texts = read_stored_texts(&ix);
    let check_case = |query: &str, expected_path: &str, must_cite: &[&str]| {
        let hits = search_json(&ix, query);
        assert_eq!(hits.len(), 1, "query={query} hits={hits:?}");
        let (raw, hit) = &hits[0];
        assert_eq!(hit["path"].as_str(), Some(expected_path));
        verify_hit_invariants(raw, hit, &stored_texts);
        let cited_texts: Vec<&str> = hit["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["text"].as_str().unwrap())
            .collect();
        for want in must_cite {
            assert!(
                cited_texts.iter().any(|t| t.contains(want)),
                "query={query}: missing {want:?} in {cited_texts:?}"
            );
        }
    };

    check_case(
        "ZebraCsvCorp",
        "ledger.csv",
        &["invoice_id\tcustomer\ttotal_eur", "ZebraCsvCorp"],
    );
    check_case(
        "ZebraTsvService",
        "metrics.tsv",
        &["metric_id\tservice\tlatency_ms", "ZebraTsvService"],
    );
    check_case("ZebraJsonTag", "events.json", &["\"tag\":\"ZebraJsonTag\""]);
    check_case(
        "ZebraJsonlMsg",
        "stream.jsonl",
        &["\"msg\":\"ZebraJsonlMsg\""],
    );
    check_case(
        "ZebraNdjsonMsg",
        "feed.ndjson",
        &["\"msg\":\"ZebraNdjsonMsg\""],
    );
    check_case(
        "ZipCsvWarehouse",
        "archive.zip",
        &["sub/table.csv", "sku\twarehouse\tqty", "ZipCsvWarehouse"],
    );
    check_case(
        "ZipJsonOwner",
        "archive.zip",
        &["sub/info.json", "\"owner\":\"ZipJsonOwner\""],
    );
    check_case(
        "EmlCsvOwner",
        "letter.eml",
        &["attach.csv", "acct\towner\tbalance", "EmlCsvOwner"],
    );
    check_case(
        "EmlJsonToken",
        "letter.eml",
        &["attach.json", "\"note\":\"EmlJsonToken\""],
    );
    check_case(
        "MboxTsvNeedle",
        "mailbox.mbox",
        &["mbox_table.tsv", "code\tlabel", "MboxTsvNeedle"],
    );
    check_case(
        "MsgCsvNeedle",
        "outlook.msg",
        &["inside.csv", "colA\tcolB", "MsgCsvNeedle"],
    );
}

struct MainEraContainers;

impl Readers for MainEraContainers {
    fn read(
        &self,
        _path: &[u8],
        _file: &mut fs::File,
        kind: &str,
        _bounds: &Bounds,
    ) -> jsr_engine::Result<HelperResult> {
        // Simulate an earlier version's container output where .csv/.json attachments were unsupported.
        let text = match kind {
            "zip" => "inner.csv\ninner.json",
            "mail" => "Old Mail\nmail.csv",
            "mbox" => "Old Box\nbox.tsv",
            "msg" => "Probe\nBody\ninside.csv",
            _ => "",
        };
        Ok(HelperResult::Answer(Answer {
            parts: vec![
                ("outcome".into(), b"full".to_vec()),
                ("text".into(), text.as_bytes().to_vec()),
            ],
        }))
    }
}

#[test]
fn upgrade_from_main_style_index_matches_fresh_index() {
    let t = Tmp::new("upgrade");
    let docs = t.0.join("docs");
    let old_ix = t.0.join("old-ix");
    let fresh_ix = t.0.join("fresh-ix");
    fs::create_dir_all(&docs).unwrap();

    // 1. Write enclosing containers first so we can index them with main-era makers.
    build_zip(
        &docs.join("pack.zip"),
        &[
            ("inner.csv", b"k,v\n1,UpgradeZipCsv\n"),
            ("inner.json", br#"{"token":"UpgradeZipJson"}"#),
        ],
    );
    fs::write(
        docs.join("mail.eml"),
        "Subject: Old Mail\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n\
         --b\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=mail.csv\r\n\r\nh1,h2\r\n1,UpgradeEmlCsv\r\n--b--\r\n",
    )
    .unwrap();
    fs::write(
        docs.join("box.mbox"),
        "From a@b Sat Jan 1 00:00:00 2000\nSubject: Old Box\nContent-Type: multipart/mixed; boundary=b\n\n\
         --b\nContent-Type: text/tab-separated-values\nContent-Disposition: attachment; filename=box.tsv\n\nc1\tc2\n1\tUpgradeMboxTsv\n--b--\n",
    )
    .unwrap();
    fs::write(
        docs.join("out.msg"),
        build_msg_with_csv(b"a,b\n1,UpgradeMsgCsv\n"),
    )
    .unwrap();

    // Build main-style index of containers using old container makers.
    let mut main_makers: BTreeMap<String, String> = jsr_extract::routing::KINDS
        .into_iter()
        .map(|k| (k.name().to_owned(), k.maker()))
        .collect();
    main_makers.insert("zip".into(), "zip 4-rc4d83819".into());
    main_makers.insert("mail".into(), "mail 4-rc4d83819".into());
    main_makers.insert("mbox".into(), "mbox 4-rc4d83819".into());
    main_makers.insert("msg".into(), "msg 1-rc4d83819".into());

    let roots = canonical_folders(std::slice::from_ref(&docs), &old_ix).unwrap();
    {
        let options = Options {
            reader_makers: main_makers,
            ..Options::default()
        };
        let mut engine = Engine::open(&old_ix, options).unwrap();
        engine.readers = Arc::new(MainEraContainers);
        engine
            .run(&roots, &FolderSource, &mut std::io::sink())
            .unwrap();

        // Now add standalone .csv/.tsv/.json/.jsonl files on disk and record them in old_ix
        // as an earlier version's `unread-kind` places with their exact on-disk size and mtime.
        let standalone = [
            ("data.csv", "col1,col2\n1,UpgradeStandaloneCsv\n"),
            ("data.tsv", "col1\tcol2\n1\tUpgradeStandaloneTsv\n"),
            ("data.json", "{\"k\":\"UpgradeStandaloneJson\"}"),
            ("data.jsonl", "{\"k\":\"UpgradeStandaloneJsonl\"}\n"),
        ];
        let mut summary =
            Summary::decode(&engine.writer.reader().get(b"summary").unwrap().unwrap()).unwrap();
        for (name, body) in standalone {
            let file_path = docs.join(name);
            fs::write(&file_path, body).unwrap();
            let meta = fs::metadata(&file_path).unwrap();
            let mtime = meta
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as i128;
            let place = Place {
                reader_record: Vec::new(),
                recognition: Default::default(),
                size: meta.len(),
                mtime,
                kind: "unread-kind".into(),
                outcome: "unread-kind".into(),
                seen: true,
                again: false,
                tries: 0,
                deaths: 0,
                attempt: String::new(),
                attempted_fingerprint: Vec::new(),
                served: None,
                waiting_since: 0,
            };
            let mut key = vec![b'p'];
            key.extend_from_slice(&1u64.to_be_bytes());
            key.push(0);
            key.extend_from_slice(name.as_bytes());
            engine.writer.put(&key, &place.encode()).unwrap();
            summary.places += 1;
            *summary.outcomes.entry("unread-kind".into()).or_insert(0) += 1;
        }
        engine.writer.put(b"summary", &summary.encode()).unwrap();
        engine.writer.commit().unwrap();
    }

    // Confirm old_ix is valid and cannot find any structured payloads before upgrade.
    let (code, _, err) = jsr(&["check", s(&old_ix)]);
    assert_eq!(code, 0, "pre-upgrade check failed: {err}");
    for q in [
        "UpgradeStandaloneCsv",
        "UpgradeStandaloneTsv",
        "UpgradeStandaloneJson",
        "UpgradeStandaloneJsonl",
        "UpgradeZipCsv",
        "UpgradeZipJson",
        "UpgradeEmlCsv",
        "UpgradeMboxTsv",
        "UpgradeMsgCsv",
    ] {
        assert!(
            search_json(&old_ix, q).is_empty(),
            "pre-upgrade index unexpectedly matched {q}"
        );
    }

    // Upgrade via real `jsr update`, and build a fresh index of the exact same folder.
    let (code, out, err) = jsr(&["update", s(&old_ix)]);
    assert_eq!(code, 0, "update failed: stdout={out} stderr={err}");
    let (code, out, err) = jsr(&["index", s(&docs), s(&fresh_ix)]);
    assert_eq!(code, 0, "fresh index failed: stdout={out} stderr={err}");
    assert_eq!(jsr(&["check", s(&old_ix)]).0, 0);
    assert_eq!(jsr(&["check", s(&fresh_ix)]).0, 0);

    // Search results (modulo commit number) must match identically on every file.
    let normalize = |mut hits: Vec<(String, Value)>| -> Vec<Value> {
        for (_, v) in &mut hits {
            if let Some(obj) = v.as_object_mut() {
                obj.remove("commit");
            }
        }
        hits.into_iter().map(|(_, v)| v).collect()
    };
    for q in [
        "UpgradeStandaloneCsv",
        "UpgradeStandaloneTsv",
        "UpgradeStandaloneJson",
        "UpgradeStandaloneJsonl",
        "UpgradeZipCsv",
        "UpgradeZipJson",
        "UpgradeEmlCsv",
        "UpgradeMboxTsv",
        "UpgradeMsgCsv",
    ] {
        let up = normalize(search_json(&old_ix, q));
        let fr = normalize(search_json(&fresh_ix, q));
        assert_eq!(up.len(), 1, "missing hit for {q}");
        assert_eq!(up, fr, "upgraded vs fresh search mismatch for {q}");
    }

    // Served text per path must match identically between upgraded and fresh indexes.
    assert_eq!(read_stored_texts(&old_ix), read_stored_texts(&fresh_ix));
}
