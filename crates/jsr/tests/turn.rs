#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The cheap reader's turn (crates/scans README, "Cheap first reading"): a page photographed
//! sideways or upside down, which the first look reads as many unsure words, is read turned by
//! each quarter, and the turn with clearly more sure words stands.
#![cfg(target_os = "linux")]
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("jsr-turn-{name}-{}", std::process::id()));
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
fn row(line: u32, word: u32, conf: u32, text: &str) -> String {
    format!(
        "5\\t1\\t1\\t1\\t{line}\\t{word}\\t{}\\t{}\\t40\\t20\\t{conf}\\t{text}\\n",
        20 + 50 * word,
        20 + 30 * line
    )
}
/// Text read sideways: twelve unsure words and two sure ones.
fn sideways() -> String {
    let mut s: String = (1..=12).map(|i| row(1 + i / 4, i % 4, 30, "nwT")).collect();
    s += &row(5, 1, 90, "rnrn");
    s += &row(5, 2, 90, "ilIl");
    s
}
/// The page read upright: five sure words.
fn upright() -> String {
    ["Carrefour", "Angoulins", "TOTAL", "PAYER", "26,73"]
        .iter()
        .enumerate()
        .map(|(i, w)| row(1 + i as u32, 1, 93, w))
        .collect()
}
/// Turned, three sure words: more than the first look's two, but not twice as many.
fn little_better() -> String {
    ["Cane", "Tolal", "Paver"]
        .iter()
        .enumerate()
        .map(|(i, w)| row(1 + i as u32, 1, 85, w))
        .collect()
}

/// A stand-in Tesseract that logs its calls and answers by the page's shape: `wide` for the
/// picture as it lies (600 by 300), `tall` for it turned by a quarter, `wide` again upside down.
fn stand_in(t: &Tmp, wide: &str, tall: &str) -> PathBuf {
    let bin = t.0.join("bin");
    let data = t.0.join("data");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("eng.traineddata"), "data of eng").unwrap();
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> {log}\ncase \"$1\" in\n-) echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\"; exit 0;;\n--list-langs) echo 'List of available languages in \"{data}/\" (1):'; echo eng; exit 0;;\nesac\ncase \"$*\" in *'--psm 11'*) sparse=1;; *) sparse=0;; esac\nread magic\nread w h\n/bin/cat > /dev/null\nprintf '{HEAD}'\nif [ $sparse = 1 ]; then exit 0; fi\nif [ \"$w\" -gt \"$h\" ]; then printf '{wide}'; else printf '{tall}'; fi\n",
        log = t.0.join("log").display(),
        data = data.display(),
    );
    let path = bin.join("tesseract");
    fs::write(&path, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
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

/// Indexes the 600 by 300 test picture with the cheap route; its words and the modes asked.
fn read(name: &str, wide: &str, tall: &str) -> (Vec<String>, Vec<String>) {
    let t = Tmp::new(name);
    let bin = stand_in(&t, wide, tall);
    let src = t.0.join("src");
    fs::create_dir_all(&src).unwrap();
    let picture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/second-look.png");
    fs::copy(picture, src.join("IMG_0412.png")).unwrap();
    let ix = t.0.join("ix");
    let tessdata = t.0.join("data");
    jsr(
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
        ],
    );
    let text = jsr(
        &bin,
        &[
            "text",
            ix.to_str().unwrap(),
            src.to_str().unwrap(),
            "IMG_0412.png",
        ],
    );
    let modes = fs::read_to_string(t.0.join("log"))
        .unwrap()
        .lines()
        .filter(|c| c.starts_with("stdin "))
        .map(|c| {
            c.split("--psm ")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    (text.split_whitespace().map(str::to_owned).collect(), modes)
}

#[test]
fn a_page_photographed_sideways_is_read_turned() {
    let (words, modes) = read("sideways", &sideways(), &upright());
    assert_eq!(words, ["Carrefour", "Angoulins", "TOTAL", "PAYER", "26,73"]);
    assert_eq!(modes[..4], ["3", "3", "3", "3"], "{modes:?}");
}

#[test]
fn a_photograph_without_text_is_read_once() {
    let (words, modes) = read("beach", "", &upright());
    assert!(words.is_empty(), "{words:?}");
    assert_eq!(modes, ["3"]);
}

#[test]
fn a_turn_only_a_little_better_leaves_the_first_reading() {
    let (words, modes) = read("little", &sideways(), &little_better());
    assert_eq!(modes[..4], ["3", "3", "3", "3"], "{modes:?}");
    assert!(words.contains(&"rnrn".to_owned()), "{words:?}");
    assert!(!words.contains(&"Tolal".to_owned()), "{words:?}");
}
