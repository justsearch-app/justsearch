#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! HEIC photos (crates/scans README, "iPhone photos"): without a program of the system that
//! reads them they are found by name and tried once; a run that finds such a program reads them.
#![cfg(target_os = "linux")]
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, UNIX_EPOCH},
};

const PHOTO: &[u8] = include_bytes!("../../scans/src/photo-probe.heic");
const NO_READER: &str = "this computer has no program that can read HEIC photos";

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("jsr-photos-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("src")).unwrap();
        fs::create_dir_all(p.join("bin")).unwrap();
        fs::create_dir_all(p.join("data")).unwrap();
        fs::write(p.join("data/eng.traineddata"), "data of eng").unwrap();
        // A stand-in Tesseract that logs each page and finds five sure words on it.
        let row = |i: usize, w: &str| {
            format!(
                "5\\t1\\t1\\t1\\t{i}\\t1\\t20\\t{}\\t40\\t20\\t93\\t{w}\\n",
                30 * i
            )
        };
        let words = ["Marigold", "Bakery", "TOTAL", "PAID", "26,73"];
        let rows: String = words
            .iter()
            .enumerate()
            .map(|(i, w)| row(i + 1, w))
            .collect();
        let script = format!(
            "#!/bin/sh\ncase \"$1\" in\n-) echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\"; exit 0;;\n--list-langs) echo 'List of available languages in \"{data}/\" (1):'; echo eng; exit 0;;\nesac\necho page >> {log}\n/bin/cat > /dev/null\nprintf 'level\\tpage_num\\tblock_num\\tpar_num\\tline_num\\tword_num\\tleft\\ttop\\twidth\\theight\\tconf\\ttext\\n{rows}'\n",
            log = p.join("log").display(),
            data = p.join("data").display(),
        );
        let path = p.join("bin/tesseract");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        Self(p)
    }
    /// A file written long ago: one written just before a run is confirmed by the next one,
    /// which then writes once.
    fn old(&self, name: &str, bytes: &[u8]) {
        let mut file = fs::File::create(self.0.join("src").join(name)).unwrap();
        file.write_all(bytes).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
            .unwrap();
    }
    fn at(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().into()
    }
    /// Runs jsr; `hidden` takes the sealing program away, and with it every photo reader.
    fn jsr(&self, hidden: bool, args: &[&str]) -> String {
        let jsr = env!("CARGO_BIN_EXE_jsr");
        let mut command = Command::new(if hidden { "/usr/bin/bwrap" } else { jsr });
        if hidden {
            command.args(["--dev-bind", "/", "/", "--ro-bind", "/dev/null"]);
            command.args(["/usr/bin/bwrap", "--", jsr]);
        }
        let o = command
            .args(args)
            .env("PATH", self.0.join("bin"))
            .env("LANG", "C")
            .env("HOME", self.0.join("home"))
            .env("XDG_CONFIG_HOME", self.0.join("home/config"))
            .env("XDG_DATA_HOME", self.0.join("home/data"))
            .env("XDG_STATE_HOME", self.0.join("home/state"))
            .env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("TESSDATA_PREFIX")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {err}");
        String::from_utf8(o.stdout).unwrap()
    }
    fn index(&self, hidden: bool) -> String {
        let (src, ix, data) = (self.at("src"), self.at("ix"), self.at("data"));
        let args = ["index", &src, &ix, "--route", "cheap", "--tessdata", &data];
        self.jsr(hidden, &[&args[..], &["--language", "eng"]].concat())
    }
    fn text(&self, name: &str) -> String {
        self.jsr(false, &["text", &self.at("ix"), &self.at("src"), name])
    }
    fn search(&self, words: &str) -> String {
        self.jsr(false, &["search", &self.at("ix"), words])
    }
    fn pages_read(&self) -> usize {
        fs::read_to_string(self.0.join("log")).map_or(0, |log| log.lines().count())
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sealed_off() -> bool {
    Path::new("/usr/bin/bwrap").is_file()
}

/// On a computer without `bwrap` or a HEVC decoder only the first half can be shown.
#[test]
fn a_photo_without_a_reader_is_tried_once_and_read_when_one_appears() {
    let t = Tmp::new("later");
    t.old("IMG_0412.HEIC", PHOTO);
    let hidden = sealed_off();
    let first = t.index(hidden);
    let none = first.contains(NO_READER);
    assert_eq!(none, hidden || !jsr_scans::photo::available(), "{first}");
    if none {
        assert!(first.contains("\"waiting\":0,\"failed\":1"), "{first}");
        // Nothing is written, read or tried again.
        let again = t.index(hidden);
        assert!(!again.contains("committed"), "{again}");
        assert!(again.contains("\"readers_run\":0"), "{again}");
        assert_eq!(t.pages_read(), 0);
        assert_eq!(t.search("marigold").trim(), "");
    }
    if !jsr_scans::photo::available() {
        return;
    }
    let read = t.index(false);
    assert!(read.contains("\"recognized\":1"), "{read}");
    assert!(t.text("IMG_0412.HEIC").starts_with("Marigold\nBakery\n"));
    assert!(t.search("marigold").contains("IMG_0412.HEIC"));
    let pages = t.pages_read();
    assert!(pages > 0);
    // Without the program again, nothing read is lost, and a copy needs no program.
    t.old("copy.heic", PHOTO);
    let gone = t.index(hidden);
    assert!(gone.contains("\"recognized\":2"), "{gone}");
    assert!(t.search("marigold").contains("copy.heic"));
    assert_eq!(t.pages_read(), pages);
}

/// The ordinary run, with nothing else to do, looks again once a program is there.
#[test]
fn a_run_reads_the_photos_that_had_no_program() {
    let t = Tmp::new("run");
    t.old("IMG_0412.HEIC", PHOTO);
    t.jsr(false, &["--installed", "folders", "add", &t.at("src")]);
    let run = |hidden| t.jsr(hidden, &["--installed", "run"]);
    let hidden = sealed_off();
    run(hidden);
    let quiet = run(hidden);
    assert!(!quiet.contains("committed"), "{quiet}");
    if !hidden || !jsr_scans::photo::available() {
        return;
    }
    let read = run(false);
    assert!(read.contains("\"recognized\":1"), "{read}");
    let found = t.jsr(false, &["--installed", "search", "mine", "marigold"]);
    assert!(found.contains("IMG_0412.HEIC"), "{found}");
    let quiet = run(false);
    assert!(!quiet.contains("committed"), "{quiet}");
}

/// A photo cut short, one that is no photo, and one in a coding the program lacks: each is
/// named once, and none keeps the others from being read.
#[test]
fn broken_photos_are_named_and_not_tried_again() {
    let t = Tmp::new("broken");
    t.old("cut.heic", &PHOTO[..PHOTO.len() - 40]);
    t.old("stub.heic", b"\0\0\0\x18ftypheic\0\0\0\0mif1heic");
    t.old("whole.heic", PHOTO);
    let first = t.index(false);
    assert!(first.contains("\"cut picture-incomplete\":1"), "{first}");
    assert!(
        first.contains("\"failed invalid HEIF container\":1"),
        "{first}"
    );
    if jsr_scans::photo::available() {
        assert!(t.search("marigold").contains("whole.heic"));
    }
    let again = t.index(false);
    assert!(!again.contains("committed"), "{again}");
}
