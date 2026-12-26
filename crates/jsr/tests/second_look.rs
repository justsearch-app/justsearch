#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The cheap reader's second look (crates/scans README, "Cheap first reading"): where the first
//! look leaves text-like ink unread, a sparse-text look reads it, and only its words where the
//! first look has none are added, after the first look's lines.
#![cfg(target_os = "linux")]
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("jsr-second-look-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const HEAD: &str = "level\\tpage_num\\tblock_num\\tpar_num\\tline_num\\tword_num\\tleft\\ttop\\twidth\\theight\\tconf\\ttext\\n";
/// The first look: the three words at the left.
const FIRST: &str = "5\\t1\\t1\\t1\\t1\\t1\\t40\\t50\\t100\\t24\\t95\\tcopper\\n5\\t1\\t1\\t1\\t2\\t1\\t40\\t90\\t102\\t24\\t95\\tspindle\\n5\\t1\\t1\\t1\\t3\\t1\\t40\\t128\\t68\\t22\\t95\\tlinen\\n";
/// The second look: the two numbers, a word over the first look's, an unsure one and one far
/// too tall for this page's text.
const SECOND: &str = "5\\t1\\t1\\t1\\t1\\t1\\t40\\t50\\t100\\t24\\t95\\tcoppery\\n5\\t1\\t2\\t1\\t1\\t1\\t441\\t166\\t29\\t20\\t96\\t48\\n5\\t1\\t2\\t1\\t1\\t2\\t482\\t166\\t36\\t20\\t96\\t73\\n5\\t1\\t3\\t1\\t1\\t1\\t300\\t250\\t30\\t20\\t30\\tunsure\\n5\\t1\\t4\\t1\\t1\\t1\\t200\\t20\\t60\\t200\\t95\\ttowering\\n";

/// A first look of one sure word and a short one, as on a slide whose title it took for part
/// of a picture.
const FEW: &str = "5\\t1\\t1\\t1\\t1\\t1\\t40\\t20\\t90\\t24\\t95\\tOrbital\\n5\\t1\\t2\\t1\\t1\\t1\\t160\\t180\\t30\\t12\\t95\\tB-1\\n";
/// The look again: three sure words, an unsure one, one over the first look's and one too
/// short to be sure.
const AGAIN: &str = "5\\t1\\t1\\t1\\t1\\t1\\t40\\t20\\t90\\t24\\t96\\tOrbita1\\n5\\t1\\t2\\t1\\t1\\t1\\t30\\t80\\t80\\t20\\t95\\tCampaign\\n5\\t1\\t2\\t1\\t1\\t2\\t115\\t80\\t80\\t20\\t92\\tOverview\\n5\\t1\\t3\\t1\\t1\\t1\\t60\\t110\\t70\\t20\\t90\\tMission\\n5\\t1\\t4\\t1\\t1\\t1\\t20\\t150\\t30\\t10\\t40\\ttak\\n5\\t1\\t5\\t1\\t1\\t1\\t100\\t180\\t30\\t12\\t95\\tC-8\\n";

/// A stand-in Tesseract that logs its calls and answers by segmentation mode.
fn stand_in(t: &Tmp, first: &str, second: &str, slow_second: bool) -> PathBuf {
    let bin = t.0.join("bin");
    let data = t.0.join("data");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("eng.traineddata"), "data of eng").unwrap();
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> {log}\ncase \"$1\" in\n-) echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\"; exit 0;;\n--list-langs) echo 'List of available languages in \"{data}/\" (1):'; echo eng; exit 0;;\nesac\n/bin/cat > /dev/null\nprintf '{HEAD}'\ncase \"$*\" in\n*'--psm 11'*) {wait}printf '{second}';;\n*) printf '{first}';;\nesac\n",
        log = t.0.join("log").display(),
        data = data.display(),
        wait = if slow_second { "/bin/sleep 30; " } else { "" },
    );
    let path = bin.join("tesseract");
    fs::write(&path, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

fn jsr(bin: &Path, args: &[&str]) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .env("PATH", bin)
        .env("LANG", "C")
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("TESSDATA_PREFIX")
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

/// Indexes one picture with the cheap route; its text, the reader's maker and the modes asked.
fn read(name: &str, picture: &str, bound: &[&str]) -> (String, String, Vec<String>) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(picture);
    let (text, maker, calls) = read_file(
        name,
        ("card.png", &fs::read(data).unwrap()),
        (FIRST, SECOND),
        bound,
    );
    (text, maker, modes(&calls))
}
/// The segmentation mode of each reading call.
fn modes(calls: &[String]) -> Vec<String> {
    calls
        .iter()
        .map(|c| {
            c.split("--psm ")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect()
}
/// Indexes one file with the cheap route and a stand-in answering `looks` (first, sparse); its
/// text, the reader's maker and the reading calls.
fn read_file(
    name: &str,
    (file, bytes): (&str, &[u8]),
    (first, second): (&str, &str),
    bound: &[&str],
) -> (String, String, Vec<String>) {
    let t = Tmp::new(name);
    let bin = stand_in(&t, first, second, !bound.is_empty());
    let src = t.0.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join(file), bytes).unwrap();
    let ix = t.0.join("ix");
    let tessdata = t.0.join("data");
    let out = jsr(
        &bin,
        &[
            "index",
            src.to_str().unwrap(),
            ix.to_str().unwrap(),
            "--route",
            "cheap",
            "--tessdata",
            tessdata.to_str().unwrap(),
            "--language",
            "eng",
        ]
        .iter()
        .chain(bound)
        .copied()
        .collect::<Vec<_>>(),
    );
    let report: Value =
        serde_json::from_str(out.lines().find_map(|l| l.strip_prefix("report ")).unwrap()).unwrap();
    let maker = report["route"]["cheap"].as_str().unwrap().to_owned();
    let text = jsr(
        &bin,
        &["text", ix.to_str().unwrap(), src.to_str().unwrap(), file],
    );
    let calls = fs::read_to_string(t.0.join("log"))
        .unwrap()
        .lines()
        .filter(|c| c.starts_with("stdin "))
        .map(str::to_owned)
        .collect();
    (text, maker, calls)
}

/// A PDF of one page without native text, so the page is drawn and read.
fn empty_pdf() -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
    ];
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
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .bytes(),
    );
    out
}
fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

#[test]
fn numbers_the_first_look_left_unread_are_added_after_its_lines() {
    let (text, maker, modes) = read("unread", "second-look.png", &[]);
    assert_eq!(modes, ["3", "11"], "{text}");
    assert!(maker.starts_with("tesseract 3;"), "{maker}");
    let words: Vec<&str> = text.split_whitespace().collect();
    assert_eq!(words, ["copper", "spindle", "linen", "48", "73"], "{text}");
}

#[test]
fn a_page_read_whole_gets_no_second_look() {
    let (text, _, modes) = read("read", "second-look-read.png", &[]);
    assert_eq!(modes, ["3"], "{text}");
    assert_eq!(
        text.split_whitespace().collect::<Vec<_>>(),
        ["copper", "spindle", "linen"]
    );
}

#[test]
fn a_second_look_past_the_page_time_leaves_the_first_reading() {
    let started = std::time::Instant::now();
    let (text, _, modes) = read("late", "second-look.png", &["--bound", "ms=2000"]);
    assert_eq!(modes, ["3", "11"], "{text}");
    assert_eq!(
        text.split_whitespace().collect::<Vec<_>>(),
        ["copper", "spindle", "linen"]
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn boxes_to_tick_are_no_unread_text() {
    let (text, _, modes) = read("boxes", "second-look-boxes.png", &[]);
    assert_eq!(modes, ["3"], "{text}");
}

#[test]
fn a_pdf_page_read_nearly_empty_is_read_again_sparse_with_a_local_threshold() {
    let (text, maker, calls) = read_file("again", ("slide.pdf", &empty_pdf()), (FEW, AGAIN), &[]);
    assert_eq!(modes(&calls), ["3", "11"], "{text}");
    assert!(calls[1].contains("-c thresholding_method=2"), "{calls:?}");
    assert!(calls[1].contains("--dpi "), "{calls:?}");
    assert!(maker.starts_with("tesseract 3;"), "{maker}");
    assert_eq!(
        words(&text),
        ["Orbital", "B-1", "Campaign", "Overview", "Mission"]
    );
}

#[test]
fn a_picture_read_nearly_empty_is_not_read_again() {
    let picture =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/second-look.png")).unwrap();
    let (text, _, calls) = read_file("picture", ("card.png", &picture), (FEW, AGAIN), &[]);
    assert_eq!(modes(&calls), ["3"], "{text}");
    assert_eq!(words(&text), ["Orbital", "B-1"]);
}

#[test]
fn a_pdf_page_with_three_sure_words_is_read_as_before() {
    let (text, _, calls) = read_file("sure", ("page.pdf", &empty_pdf()), (FIRST, AGAIN), &[]);
    assert_eq!(modes(&calls), ["3"], "{text}");
    assert_eq!(words(&text), ["copper", "spindle", "linen"]);
}

#[test]
fn a_look_again_past_the_page_time_leaves_the_first_reading() {
    let started = std::time::Instant::now();
    let (text, _, calls) = read_file(
        "again-late",
        ("slide.pdf", &empty_pdf()),
        (FEW, AGAIN),
        &["--bound", "ms=2000"],
    );
    assert_eq!(modes(&calls), ["3", "11"], "{text}");
    assert_eq!(words(&text), ["Orbital", "B-1"]);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}
