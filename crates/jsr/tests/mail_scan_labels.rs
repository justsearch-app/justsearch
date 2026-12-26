#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, lines, name};
use std::fs;

fn with_picture(label: &str, disposition: &str) -> Vec<u8> {
    [
        format!("From: Acting desk <desk@example.invalid>\r\nTo: Shop <shop@example.invalid>\r\nSubject: Receipt\r\nContent-Type: multipart/mixed; boundary=BOUND\r\n\r\n--BOUND\r\nContent-Type: text/plain\r\n\r\nAn ordinary line.\r\n--BOUND\r\nContent-Type: image/png\r\nContent-Disposition: {disposition}; filename=\"{label}\"\r\nContent-Transfer-Encoding: binary\r\n\r\n").as_bytes(),
        include_bytes!("data/evidence/orchard.png").as_slice(),
        b"\r\n--BOUND--\r\n"
    ].concat()
}

#[test]
fn remembered_scan_label_reads_current_saved_locations_not_body_mentions() {
    let home = Home::new();
    let root = home.folder("Costume post");
    let picture = with_picture("Alder slip.png", "attachment");
    fs::write(root.join("One.eml"), &picture).unwrap();
    fs::write(root.join("Copy.eml"), &picture).unwrap();
    fs::write(
        root.join("Inline.eml"),
        with_picture("Alder slip.png", "inline"),
    )
    .unwrap();
    fs::write(
        root.join("Other.eml"),
        with_picture("Alder-clip.png", "attachment"),
    )
    .unwrap();
    fs::write(root.join("Memo.eml"),"From: Desk <q@example.invalid>\r\nSubject: Alder slip.png\r\n\r\nAlder slip.png page 1 (OCR)\r\n").unwrap();
    fs::write(
        root.join("Alder slip.png"),
        include_bytes!("data/evidence/orchard.png"),
    )
    .unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let query = |term| lines(&home.ok(&["mail-scan-label", "mine", term]));
    let hits = query("lDeR sL");
    assert_eq!(
        hits.iter()
            .map(|r| r["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Copy.eml", "Inline.eml", "One.eml"]
    );
    for r in &hits {
        assert_eq!(r["folder"], name(&root));
        assert_eq!(r["scan_label"], "Alder slip.png");
        assert_eq!(r["scan_page"], 1);
        assert_eq!(r["seen"], true);
        assert_eq!(r["commit"], hits[0]["commit"]);
        assert!(r.get("text").is_none());
    }
    assert!(query("Alder_slip").is_empty());
    assert_eq!(query("Alder-clip").len(), 1);
    fs::write(
        root.join("One.eml"),
        with_picture("Blue slip.png", "attachment"),
    )
    .unwrap();
    assert_eq!(query("Alder slip"), hits, "no live-source read");
    home.ok(&["run", "--light"]);
    assert_eq!(query("Alder slip").len(), 2);
    assert_eq!(query("Blue slip")[0]["path"], "One.eml");
    let blank = home.jsr(&["mail-scan-label", "mine", "  "]);
    assert_eq!(blank.status.code(), Some(64));
    assert!(blank.stdout.is_empty());
    assert!(
        home.ok(&["help", "mail-scan-label"])
            .contains("not an inventory")
    );
}

#[cfg(unix)]
#[test]
fn copies_with_distinct_native_path_bytes_remain_distinguishable() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let home = Home::new();
    let root = home.folder("Sewing notes");
    let mail = with_picture("Size chart.png", "attachment");
    for path in [b"Post\xfe.eml", b"Post\xff.eml"] {
        fs::write(root.join(OsStr::from_bytes(path)), &mail).unwrap();
    }
    let mut mbox = b"From costume@example.invalid Tue Feb  3 10:00:00 2026\n".to_vec();
    mbox.extend_from_slice(&mail);
    fs::write(root.join("Mail collection.mbox"), mbox).unwrap();
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let hit = home.jsr(&["mail-scan-label", "mine", "SIZE CHART"]);
    assert!(hit.status.success());
    let json = lines(std::str::from_utf8(&hit.stdout).unwrap());
    assert_eq!(json.len(), 2);
    assert_eq!(json[0]["path"], json[1]["path"]);
    assert_eq!(json[0]["path_hex"], "506f7374fe2e656d6c");
    assert_eq!(json[1]["path_hex"], "506f7374ff2e656d6c");
    assert_eq!(json[0]["fingerprint"], json[1]["fingerprint"]);
    assert!(
        std::str::from_utf8(&hit.stderr)
            .unwrap()
            .contains("2 matching pages; 2 saved scan pages in 2 standalone mail locations")
    );
}
