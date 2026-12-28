//! The default reading (README, "The default reading") through the real program, with a stand-in
//! `tesseract` first on PATH that logs each call: which runs read pages, which pages, with which
//! language, and when nothing is started at all.
#![cfg(target_os = "linux")] // containment, and so the cheap reader, is Linux's alone
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)

use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "personal_support/runnable.rs"]
mod runnable;

struct Tmp(PathBuf);
impl Tmp {
    fn new(tag: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("jsr-default-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p.canonicalize().unwrap())
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A stand-in Tesseract in `<t>/bin`: it logs its arguments to `<t>/log`, lists the
/// `.traineddata` files of `<t>/data` under that folder, and reads every page as `zebrafish`.
/// `mode` `fails` fails `--list-langs`; `unnamed` lists languages without a folder;
/// `stderr-version` names its version on the error stream; `split` writes the listing's header
/// to the error stream and its languages to the output; `slow` waits thirty seconds in a
/// child before listing; `delay` waits one and a half seconds before answering the version probe and
/// `--list-langs`; `version-exit-7` and `list-exit-7` answer the call in full and exit 7.
fn tesseract(t: &Tmp, mode: &str) -> PathBuf {
    let bin = t.0.join("bin");
    let data = t.0.join("data");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&data).unwrap();
    let listing = format!(
        "for f in {}/*.traineddata; do n=${{f##*/}}; echo ${{n%.traineddata}}; done",
        data.display()
    );
    let list = match mode {
        "fails" => "exit 1".to_owned(),
        "split" => format!(
            "echo 'List of available languages in \"{}/\" (0):' >&2\n  {listing}\n  exit 0",
            data.display()
        ),
        "slow" => "/bin/sleep 30; exit 1".to_owned(),
        "delay" => format!(
            "/bin/sleep 1.5; echo 'List of available languages in \"{}/\" (0):'\n  {listing}\n  exit 0",
            data.display()
        ),
        "list-exit-7" => format!(
            "echo 'List of available languages in \"{}/\" (0):'\n  {listing}\n  exit 7",
            data.display()
        ),
        "unnamed" => "echo 'List of available languages (1):'; echo eng; exit 0".to_owned(),
        _ => format!(
            "echo 'List of available languages in \"{}/\" (0):'\n  {listing}\n  exit 0",
            data.display()
        ),
    };
    let version = match mode {
        "stderr-version" => {
            "echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\" >&2"
        }
        "delay" => {
            "/bin/sleep 1.5; echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\""
        }
        "version-exit-7" => {
            "echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\"; exit 7"
        }
        _ => "echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\"",
    };
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> {log}\ncase \"$1\" in\n-) {version}; exit 0;;\n--list-langs)\n  {list};;\nesac\n/bin/cat > /dev/null\nprintf 'level\\tpage_num\\tblock_num\\tpar_num\\tline_num\\tword_num\\tleft\\ttop\\twidth\\theight\\tconf\\ttext\\n5\\t1\\t1\\t1\\t1\\t1\\t10\\t10\\t90\\t20\\t95\\tzebrafish\\n'\n",
        log = t.0.join("log").display()
    );
    let path = bin.join("tesseract");
    fs::write(&path, script).unwrap();
    runnable::make_runnable(&path, 0o755);
    bin
}
fn language_data(t: &Tmp, languages: &[&str]) {
    let data = t.0.join("data");
    fs::create_dir_all(&data).unwrap();
    for l in languages {
        fs::write(
            data.join(format!("{l}.traineddata")),
            format!("data of {l}"),
        )
        .unwrap();
    }
}
/// The stand-in's calls so far.
fn calls(t: &Tmp) -> Vec<String> {
    fs::read_to_string(t.0.join("log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}
/// Its first looks at a page so far, each by its arguments. The further looks at a page read
/// nearly empty or with text left unread have their own tests (second_look.rs).
fn readings(t: &Tmp) -> Vec<String> {
    calls(t)
        .into_iter()
        .filter(|c| c.starts_with("stdin ") && !c.contains("--psm 11"))
        .collect()
}

/// The program with only `path` on PATH and `lang` as LANG (no LC_ALL, no LC_MESSAGES).
fn jsr(path: &Path, lang: &str, args: &[&str]) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .env("PATH", path)
        .env("LANG", lang)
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
fn report(out: &str) -> Value {
    serde_json::from_str(out.lines().find_map(|l| l.strip_prefix("report ")).unwrap()).unwrap()
}
fn place(path: &Path, ix: &Path, file: &str) -> Value {
    jsr(path, "C", &["list", s(ix)])
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|row| row["path"] == file)
        .unwrap()
}
fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}
fn composition(ix: &Path, place: &Value) -> Option<jsr_record::Composition> {
    let index = jsr_engine::Index::open(ix).unwrap();
    let key = unhex(place["record"].as_str()?);
    let bytes = index.reader.record(&key).unwrap().unwrap();
    jsr_record::Record::read(&bytes, bytes.len(), None)
        .unwrap()
        .composition()
        .unwrap()
}
fn found(path: &Path, ix: &Path, word: &str) -> Vec<String> {
    jsr(path, "C", &["search", s(ix), word, "--json"])
        .lines()
        .filter(|l| l.starts_with("{\"path\""))
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap()["path"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}
fn text(path: &Path, ix: &Path, src: &Path, file: &str) -> String {
    jsr(path, "C", &["text", s(ix), s(src), file])
}
fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// A PDF of `pages`, each lines of Helvetica text from the top down; an empty page holds none.
fn lines_pdf(pages: &[&[&str]]) -> Vec<u8> {
    let font = 3 + 2 * pages.len();
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            (0..pages.len())
                .map(|i| format!("{} 0 R", 3 + 2 * i))
                .collect::<Vec<_>>()
                .join(" "),
            pages.len()
        ),
    ];
    for (i, lines) in pages.iter().enumerate() {
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 {font} 0 R >> >> /Contents {} 0 R >>",
            4 + 2 * i
        ));
        let body: String = lines
            .iter()
            .enumerate()
            .map(|(k, l)| format!("BT /F1 8 Tf 10 {} Td ({l}) Tj ET\n", 180 - 12 * k))
            .collect();
        objs.push(format!(
            "<< /Length {} >>\nstream\n{body}\nendstream",
            body.len() + 1
        ));
    }
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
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
const NATIVE: &[&str] = &[
    "Native text of this page holds well over ten",
    "index words for the reader to count here today",
];
/// Files older than the program's two-second window.
fn write_old(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000))
        .unwrap();
}
/// A PDF whose first page is empty (no native word), whose second is native and whose third
/// holds two words.
fn mixed(src: &Path) {
    fs::create_dir_all(src).unwrap();
    write_old(
        &src.join("mixed.pdf"),
        &lines_pdf(&[&[], NATIVE, &["Page three"]]),
    );
}
/// A PDF of an empty page (no native word) and a native one.
fn bare(src: &Path) {
    fs::create_dir_all(src).unwrap();
    write_old(&src.join("bare.pdf"), &lines_pdf(&[&[], NATIVE]));
}
fn picture(src: &Path) {
    let orchard = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/evidence/orchard.png");
    write_old(&src.join("orchard.png"), &fs::read(orchard).unwrap());
}

#[test]
fn the_default_reads_only_pdf_pages_without_native_words() {
    let t = Tmp::new("scope");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    mixed(&src);
    picture(&src);
    write_old(&src.join("native.pdf"), &lines_pdf(&[NATIVE, NATIVE]));
    write_old(&src.join("note.txt"), b"plain text file\n");
    let r = report(&jsr(&bin, "en_US.UTF-8", &["index", s(&src), s(&ix)]));
    // One page read: the empty one; the two-word page, the picture and native pages are not.
    assert_eq!(readings(&t).len(), 1, "{:?}", calls(&t));
    assert_eq!(r["route"]["requested"], "default", "{r}");
    assert_eq!(r["route"]["effective"], "cheap");
    assert_eq!(r["route"]["languages"], "eng");
    assert_eq!(found(&bin, &ix, "zebrafish"), ["mixed.pdf"]);
    let mixed = place(&bin, &ix, "mixed.pdf");
    let sources = composition(&ix, &mixed).unwrap().sources;
    assert!(
        matches!(sources.pages.as_slice(), [(page, jsr_record::PageSource::Pixels(_))] if page == "1"),
        "{sources:?}"
    );
    assert!(sources.cheap);
    // The original reading requested pages 1 and 3. Page 2 is native, and of
    // the requested pages only page 1 has a served recognition.
    let index = jsr_engine::Index::open(&ix).unwrap();
    let fingerprint = unhex(mixed["fingerprint"].as_str().unwrap());
    let reader_key = index
        .reader
        .record_keys(&fingerprint)
        .unwrap()
        .into_iter()
        .find(|key| jsr_record::checksum(key) == sources.reader)
        .unwrap();
    let bytes = index.reader.record(&reader_key).unwrap().unwrap();
    let reader = jsr_record::Record::read(&bytes, bytes.len(), Some(&reader_key)).unwrap();
    let requested = reader
        .parts
        .iter()
        .find(|p| p.name == "to-recognize")
        .unwrap();
    assert_eq!(requested.bytes, b"1\n3\n");
    assert_eq!(mixed["recognition"]["recognized"], 1, "{mixed}");
    assert_eq!(mixed["recognition"]["waiting"], 1, "{mixed}");
    assert_eq!(mixed["recognition"]["failed"], 0, "{mixed}");
    assert_eq!(
        mixed["recognition"]["reasons"]["models/runtime not supplied"], 1,
        "{mixed}"
    );
    let p = place(&bin, &ix, "orchard.png");
    assert_eq!(p["recognition"]["waiting"], 1, "{p}");
    // A settled update reads nothing and serves the same text.
    let before = text(&bin, &ix, &src, "mixed.pdf");
    let again = report(&jsr(&bin, "en_US.UTF-8", &["update", s(&ix)]));
    assert_eq!(readings(&t).len(), 1, "{:?}", calls(&t));
    assert_eq!(text(&bin, &ix, &src, "mixed.pdf"), before);
    assert_eq!(again["recognition"], r["recognition"]);
}

#[test]
fn no_page_without_native_words_starts_no_program() {
    let t = Tmp::new("none");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    fs::create_dir_all(&src).unwrap();
    picture(&src);
    write_old(&src.join("native.pdf"), &lines_pdf(&[NATIVE]));
    write_old(&src.join("note.txt"), b"plain text file\n");
    let r = report(&jsr(&bin, "en_US.UTF-8", &["index", s(&src), s(&ix)]));
    assert_eq!(calls(&t), Vec::<String>::new());
    assert_eq!(r.get("route"), None, "{r}");
}

#[test]
fn explicit_recognition_options_keep_the_earlier_behaviour() {
    let t = Tmp::new("trigger");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let src = t.0.join("src");
    mixed(&src);
    for (n, extra) in [
        &["--route", "heavy"][..],
        &["--models", "/nonexistent/models"][..],
        &["--runtime", "/nonexistent/runtime"][..],
    ]
    .iter()
    .enumerate()
    {
        let ix = t.0.join(format!("ix{n}"));
        let mut args = vec!["index", s(&src), s(&ix)];
        args.extend(*extra);
        let r = report(&jsr(&bin, "en_US.UTF-8", &args));
        assert_eq!(readings(&t), Vec::<String>::new(), "{extra:?}");
        assert_eq!(r.get("route"), None, "{extra:?}: {r}");
        assert_eq!(r["recognition"]["waiting"], 2, "{extra:?}: {r}");
    }
}

#[test]
fn a_served_composition_is_kept_by_the_default() {
    let t = Tmp::new("fallback");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng", "osd", "deu"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    bare(&src);
    jsr(&bin, "en_US.UTF-8", &["index", s(&src), s(&ix)]);
    assert_eq!(readings(&t).len(), 1);
    let served = text(&bin, &ix, &src, "bare.pdf");
    // The locale changes the default's language, not what serves.
    for lang in ["de_DE.UTF-8", "C", "de_DE.UTF-8"] {
        let r = report(&jsr(&bin, lang, &["update", s(&ix)]));
        assert_eq!(readings(&t).len(), 1, "{lang}: {:?}", calls(&t));
        assert_eq!(text(&bin, &ix, &src, "bare.pdf"), served, "{lang}");
        assert_eq!(r.get("route"), None, "{lang}: {r}");
    }
    // A composition asked for explicitly (another reading than the default's) is kept too.
    let ix2 = t.0.join("ix2");
    let data = t.0.join("data");
    jsr(
        &bin,
        "C",
        &[
            "index",
            s(&src),
            s(&ix2),
            "--route",
            "cheap",
            "--tessdata",
            s(&data),
            "--language",
            "deu",
        ],
    );
    let explicit = readings(&t);
    assert_eq!(explicit.len(), 2, "{explicit:?}");
    assert!(explicit[1].contains(" -l deu "), "{explicit:?}");
    let served = text(&bin, &ix2, &src, "bare.pdf");
    jsr(&bin, "en_US.UTF-8", &["update", s(&ix2)]);
    assert_eq!(readings(&t).len(), 2, "{:?}", calls(&t));
    assert_eq!(text(&bin, &ix2, &src, "bare.pdf"), served);
}

#[test]
fn without_a_working_tesseract_pages_wait_as_before() {
    let t = Tmp::new("probe");
    let src = t.0.join("src");
    mixed(&src);
    // No tesseract on PATH at all.
    let empty = t.0.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let none = report(&jsr(
        &empty,
        "en_US.UTF-8",
        &["index", s(&src), s(&t.0.join("ix-none"))],
    ));
    assert_eq!(none.get("route"), None, "{none}");
    assert_eq!(none["recognition"]["waiting"], 2, "{none}");
    assert_eq!(
        none["recognition"]["reasons"]["models/runtime not supplied"], 2,
        "{none}"
    );
    // A program that fails `--list-langs` and one that names no folder: no default, the same
    // waiting pages, nothing read.
    for mode in ["fails", "unnamed"] {
        let t = Tmp::new(&format!("probe-{mode}"));
        let bin = tesseract(&t, mode);
        language_data(&t, &["eng"]);
        let r = report(&jsr(
            &bin,
            "en_US.UTF-8",
            &["index", s(&src), s(&t.0.join("ix"))],
        ));
        assert_eq!(readings(&t), Vec::<String>::new(), "{mode}");
        assert_eq!(r.get("route"), None, "{mode}: {r}");
        assert_eq!(r["recognition"], none["recognition"], "{mode}");
    }
}

#[test]
fn the_default_language_is_the_locale_s_then_eng_when_installed() {
    let src_tmp = Tmp::new("language-src");
    let src = src_tmp.0.join("src");
    bare(&src);
    for (n, (installed, lang, language)) in [
        (&["eng", "osd", "deu"][..], "en_US.UTF-8", "eng"),
        (&["eng", "osd", "deu"][..], "de_DE.UTF-8", "deu+eng"),
        (&["osd", "deu"][..], "de_DE.UTF-8", "deu"),
        (&["eng", "osd", "deu", "fra"][..], "C.UTF-8", "eng"),
    ]
    .into_iter()
    .enumerate()
    {
        let t = Tmp::new(&format!("language-{n}"));
        let bin = tesseract(&t, "lists");
        language_data(&t, installed);
        let ix = t.0.join("ix");
        let r = report(&jsr(&bin, lang, &["index", s(&src), s(&ix)]));
        assert_eq!(r["route"]["languages"], language, "{lang}: {r}");
        let read = readings(&t);
        assert_eq!(read.len(), 1, "{lang}: {read:?}");
        assert!(
            read[0].contains(&format!(" -l {language} ")),
            "{lang}: {read:?}"
        );
        // An unrelated language installed later changes nothing.
        language_data(&t, &["ita"]);
        let again = report(&jsr(&bin, lang, &["update", s(&ix)]));
        assert_eq!(readings(&t).len(), 1, "{lang}");
        assert_eq!(again["recognition"], r["recognition"], "{lang}");
    }
    // Neither eng nor the locale's language installed: no default, nothing read.
    let t = Tmp::new("language-neither");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["osd", "fra"]);
    let r = report(&jsr(
        &bin,
        "de_DE.UTF-8",
        &["index", s(&src), s(&t.0.join("ix"))],
    ));
    assert_eq!(readings(&t), Vec::<String>::new());
    assert_eq!(r.get("route"), None, "{r}");
    assert_eq!(r["recognition"]["waiting"], 1, "{r}");
}

#[test]
fn a_default_reading_moves_and_copies_without_reading_again() {
    // A rename and a copy, once without Tesseract and once under another locale whose default
    // would read in other languages: the reading is taken as it is.
    for op in ["rename", "copy"] {
        for absent in [true, false] {
            let t = Tmp::new(&format!("move-{op}-{absent}"));
            let bin = tesseract(&t, "lists");
            language_data(&t, &["eng", "deu"]);
            let (src, ix) = (t.0.join("src"), t.0.join("ix"));
            mixed(&src);
            jsr(&bin, "en_US.UTF-8", &["index", s(&src), s(&ix)]);
            let read = readings(&t).len();
            let (path, lang) = if absent {
                let empty = t.0.join("empty");
                fs::create_dir_all(&empty).unwrap();
                (empty, "en_US.UTF-8")
            } else {
                (bin.clone(), "de_DE.UTF-8")
            };
            let name = match op {
                "rename" => {
                    fs::rename(src.join("mixed.pdf"), src.join("moved.pdf")).unwrap();
                    jsr(&path, lang, &["update", s(&ix)]);
                    "moved.pdf"
                }
                _ => {
                    fs::copy(src.join("mixed.pdf"), src.join("copy.pdf")).unwrap();
                    write_old(
                        &src.join("copy.pdf"),
                        &fs::read(src.join("mixed.pdf")).unwrap(),
                    );
                    jsr(&path, lang, &["update", s(&ix)]);
                    "copy.pdf"
                }
            };
            let case = format!("{op}, Tesseract absent {absent}");
            assert_eq!(readings(&t).len(), read, "{case}: {:?}", calls(&t));
            assert!(
                found(&bin, &ix, "zebrafish").contains(&name.to_owned()),
                "{case}"
            );
            let row = place(&bin, &ix, name);
            let sources = composition(&ix, &row).unwrap().sources;
            assert!(
                matches!(sources.pages.as_slice(), [(page, jsr_record::PageSource::Pixels(_))] if page == "1"),
                "{case}: {sources:?}"
            );
            assert!(sources.cheap, "{case}");
        }
    }
}

#[test]
fn the_probe_reads_both_streams_and_keeps_its_deadline() {
    let src_tmp = Tmp::new("probe-controls-src");
    let src = src_tmp.0.join("src");
    bare(&src);
    // The version on the error stream; the listing's header on one stream, its list on the other.
    for mode in ["stderr-version", "split"] {
        let t = Tmp::new(&format!("control-{mode}"));
        let bin = tesseract(&t, mode);
        language_data(&t, &["eng"]);
        let r = report(&jsr(
            &bin,
            "en_US.UTF-8",
            &["index", s(&src), s(&t.0.join("ix"))],
        ));
        assert_eq!(readings(&t).len(), 1, "{mode}: {:?}", calls(&t));
        assert_eq!(r["route"]["languages"], "eng", "{mode}: {r}");
    }
    // A program whose child keeps the pipes open: the probe ends at its deadline.
    let t = Tmp::new("control-slow");
    let bin = tesseract(&t, "slow");
    language_data(&t, &["eng"]);
    let start = std::time::Instant::now();
    let r = report(&jsr(
        &bin,
        "en_US.UTF-8",
        &["index", s(&src), s(&t.0.join("ix")), "--bound", "ms=2500"],
    ));
    // The deadline and what else the run takes. Waiting for the child takes thirty seconds.
    assert!(
        start.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(r.get("route"), None, "{r}");
    assert_eq!(r["recognition"]["waiting"], 1, "{r}");
}

#[test]
fn index_and_update_name_the_default_and_its_opt_out() {
    let empty = Tmp::new("help");
    for args in [&["index", "--help"][..], &["update", "--help"][..]] {
        let out = jsr(&empty.0, "C", args);
        assert!(
            out.contains("tesseract on PATH") && out.contains("--route heavy"),
            "{out}"
        );
    }
    for args in [&["index"][..], &["update"][..]] {
        let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(64));
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(
            err.contains("tesseract on PATH") && err.contains("--route heavy"),
            "{err}"
        );
    }
}

#[test]
fn an_option_value_named_help_is_a_value() {
    let t = Tmp::new("help-value");
    let src = t.0.join("docs");
    fs::create_dir_all(&src).unwrap();
    write_old(&src.join("note.txt"), b"plain text file\n");
    let empty = t.0.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
            .current_dir(&t.0)
            .args(args)
            .env("PATH", &empty)
            .output()
            .unwrap();
        assert_eq!(
            o.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    };
    // An index folder named `--help`, and `--help` as a maker.
    for (out, args) in [
        ("--help", &["index", "docs", "./--help"][..]),
        ("out", &["index", "docs", "out", "--maker", "--help"][..]),
    ] {
        let printed = run(args);
        assert!(
            printed.lines().any(|l| l.starts_with("report ")),
            "{args:?}: {printed}"
        );
        assert!(t.0.join(out).join("justsearch-index").exists(), "{args:?}");
    }
}

/// `jsr index <src>` started as `program` in `cwd` with `path` as PATH, by default and with
/// `--route cheap` on the stand-in's data: the two reports.
fn default_and_cheap(program: &Path, cwd: &Path, path: &OsStr, t: &Tmp, src: &Path) -> [Value; 2] {
    let data = t.0.join("data");
    let explicit = [
        "--route",
        "cheap",
        "--tessdata",
        s(&data),
        "--language",
        "eng",
    ];
    [("default", &[][..]), ("cheap", &explicit[..])].map(|(name, options)| {
        let ix = t.0.join(format!("ix-{name}"));
        let o = Command::new(program)
            .current_dir(cwd)
            .args(["index", s(src), s(&ix)])
            .args(options)
            .env("PATH", path)
            .env("LANG", "en_US.UTF-8")
            .env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("TESSDATA_PREFIX")
            .output()
            .unwrap();
        assert_eq!(
            o.status.code(),
            Some(0),
            "{name}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        report(&String::from_utf8(o.stdout).unwrap())
    })
}

#[test]
fn the_default_runs_the_program_the_cheap_route_resolves_or_none() {
    let jsr = Path::new(env!("CARGO_BIN_EXE_jsr"));
    // A control: the stand-in alone. Both read the page with the same maker.
    let t = Tmp::new("same-control");
    let src = t.0.join("src");
    bare(&src);
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let [d, c] = default_and_cheap(jsr, &t.0, bin.as_os_str(), &t, &src);
    assert_eq!(d["recognition"]["recognized"], 1, "{d}");
    assert_eq!(c["recognition"]["recognized"], 1, "{c}");
    assert_eq!(d["route"]["cheap"], c["route"]["cheap"], "{d}\n{c}");
    // Earlier on PATH, a first `tesseract` that does not run or names no version; it is the
    // program `--route cheap` resolves, so neither reads and the later stand-in reads nothing.
    let wrapper = |bin: &Path| {
        let b = bin.join("tesseract");
        format!(
            "#!/bin/sh\n[ \"$1\" = - ] && exit 0\nexec {} \"$@\"\n",
            b.display()
        )
    };
    let link = |t: &Tmp| {
        let l = t.0.join("justsearch-rs-\u{e4}"); // the kernel keeps 15 bytes: half of `ä`
        std::os::unix::fs::symlink(jsr, &l).unwrap();
        l
    };
    // No noexec mount is open to an unprivileged user here (nor a user namespace to make one):
    // a bad ELF header (ENOEXEC) and a missing interpreter (ENOENT) stand in for files the
    // kernel refuses whatever their mode.
    let elf = [&b"\x7fELF"[..], &[0; 60]].concat();
    type Case<'a> = (&'a str, u32, Box<dyn Fn(&Path) -> Vec<u8>>, bool, bool);
    let cases: [Case; 8] = [
        (
            "mode-0644",
            0o644,
            Box::new(|_| b"#!/bin/sh\nexit 1\n".to_vec()),
            false,
            false,
        ),
        (
            "mode-0641",
            0o641,
            Box::new(|_| b"#!/bin/sh\nexit 1\n".to_vec()),
            false,
            false,
        ),
        (
            "mode-0650",
            0o650,
            Box::new(|_| b"#!/bin/sh\nexit 1\n".to_vec()),
            false,
            false,
        ),
        (
            "bad-elf",
            0o755,
            Box::new(move |_| elf.clone()),
            false,
            false,
        ),
        (
            "no-interpreter",
            0o755,
            Box::new(|_| b"#!/nonexistent/interpreter\n".to_vec()),
            false,
            false,
        ),
        (
            "cut-name",
            0o641,
            Box::new(|_| b"#!/bin/sh\nexit 1\n".to_vec()),
            true,
            false,
        ),
        (
            "empty-entry",
            0o644,
            Box::new(|_| b"#!/bin/sh\nexit 1\n".to_vec()),
            false,
            true,
        ),
        (
            "version-less-wrapper",
            0o755,
            Box::new(move |bin| wrapper(bin).into_bytes()),
            false,
            false,
        ),
    ];
    for (name, mode, bytes, cut, empty) in cases {
        let t = Tmp::new(&format!("same-{name}"));
        let src = t.0.join("src");
        bare(&src);
        let bin = tesseract(&t, "lists");
        language_data(&t, &["eng"]);
        let first = t.0.join("first");
        fs::create_dir_all(&first).unwrap();
        fs::write(first.join("tesseract"), bytes(&bin)).unwrap();
        runnable::make_runnable(first.join("tesseract"), mode);
        // An empty entry is the working folder, here the one holding the first file.
        let path = if empty {
            std::env::join_paths([Path::new(""), &bin]).unwrap()
        } else {
            std::env::join_paths([&first, &bin]).unwrap()
        };
        let program = if cut { link(&t) } else { jsr.to_owned() };
        let [d, c] = default_and_cheap(&program, &first, &path, &t, &src);
        assert_eq!(d.get("route"), None, "{name}: {d}");
        assert_eq!(d["recognition"]["recognized"], 0, "{name}: {d}");
        assert_eq!(d["recognition"]["waiting"], 1, "{name}: {d}");
        assert_eq!(c["recognition"]["recognized"], 0, "{name}: {c}");
        assert!(c["route"]["cheap_unavailable"].is_string(), "{name}: {c}");
        assert_eq!(readings(&t), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn one_deadline_holds_for_both_probe_calls() {
    // Each call answers within the deadline, the two calls together do not. (The language
    // data read afterwards is not under it, as for `--route cheap`.)
    let t = Tmp::new("probe-deadline");
    let src = t.0.join("src");
    bare(&src);
    let bin = tesseract(&t, "delay");
    language_data(&t, &["eng"]);
    let r = report(&jsr(
        &bin,
        "en_US.UTF-8",
        &["index", s(&src), s(&t.0.join("ix")), "--bound", "ms=2500"],
    ));
    assert_eq!(r.get("route"), None, "{r}");
    assert_eq!(r["recognition"]["waiting"], 1, "{r}");
    assert_eq!(readings(&t), Vec::<String>::new());
}

#[test]
fn a_probe_call_that_exits_other_than_0_gives_no_default() {
    // A valid answer with exit 7, from the version probe or from `--list-langs`.
    let src_tmp = Tmp::new("exit-7-src");
    let src = src_tmp.0.join("src");
    bare(&src);
    for mode in ["version-exit-7", "list-exit-7"] {
        let t = Tmp::new(mode);
        let bin = tesseract(&t, mode);
        language_data(&t, &["eng"]);
        let r = report(&jsr(
            &bin,
            "en_US.UTF-8",
            &["index", s(&src), s(&t.0.join("ix"))],
        ));
        assert_eq!(r.get("route"), None, "{mode}: {r}");
        assert_eq!(r["recognition"]["waiting"], 1, "{mode}: {r}");
        assert_eq!(readings(&t), Vec::<String>::new(), "{mode}");
    }
}

#[test]
fn a_touched_scan_moves_to_its_new_search_date_without_recognition() {
    let t = Tmp::new("scan-date");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    mixed(&src);
    jsr(&bin, "en_US.UTF-8", &["index", s(&src), s(&ix)]);
    let recent = || {
        jsr(
            &bin,
            "C",
            &[
                "search",
                s(&ix),
                "zebrafish",
                "--json",
                "--changed-from",
                "2023-01-01",
            ],
        )
        .contains("mixed.pdf")
    };
    assert_eq!(found(&bin, &ix, "zebrafish"), ["mixed.pdf"]);
    assert!(!recent());
    fs::File::options()
        .write(true)
        .open(src.join("mixed.pdf"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    jsr(&bin, "en_US.UTF-8", &["update", s(&ix)]);
    assert!(recent());
    assert_eq!(readings(&t).len(), 1);
}

/// A route whose reader cannot be reached names no model. The next run without options serves
/// the default's text again, and the index stays readable.
#[test]
fn a_default_text_serves_again_after_a_route_without_its_reader() {
    let t = Tmp::new("no-route-reader");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    mixed(&src);
    jsr(&bin, "en_US.UTF-8", &["index", s(&src), s(&ix)]);
    let empty = t.0.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let data = t.0.join("data");
    let cheap = ["--route", "cheap", "--language", "eng", "--tessdata"];
    let asked = [&["update", s(&ix)][..], &cheap, &[s(&data)]].concat();
    jsr(&empty, "en_US.UTF-8", &asked);
    for _ in 0..2 {
        jsr(&bin, "en_US.UTF-8", &["update", s(&ix)]);
        jsr(&bin, "en_US.UTF-8", &["check", s(&ix)]);
        assert_eq!(found(&bin, &ix, "zebrafish"), ["mixed.pdf"]);
    }
}

#[test]
fn attached_pages_wait_then_share_only_matching_readings() {
    let t = Tmp::new("attachments");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    fs::create_dir_all(&src).unwrap();
    let mail = |name: &str, data: &[u8]| {
        let header = format!(
            "Subject: Payment\r\nContent-Type: multipart/mixed; boundary=bb\r\n\r\n--bb\r\nContent-Type: text/plain\r\n\r\nWintergreen\r\n--bb\r\nContent-Disposition: attachment; filename={name}\r\nContent-Transfer-Encoding: binary\r\n\r\n"
        );
        [header.as_bytes(), data, b"\r\n--bb--\r\n"].concat()
    };
    let photo = include_bytes!("data/evidence/orchard.png");
    let pdf = lines_pdf(&[NATIVE, &[]]);
    let first = mail("first.png", photo);
    let second = mail("second.pdf", &pdf);
    write_old(&src.join("one.eml"), &first);
    write_old(&src.join("two.eml"), &second);
    write_old(
        &src.join("tiny.eml"),
        &mail(
            "icon.png",
            include_bytes!("../../pictures/tests/data/color.png"),
        ),
    );
    let envelope = b"From reader Sat Jan 1 00:00:00 2000\n";
    write_old(
        &src.join("both.mbox"),
        &[envelope.as_slice(), &first, b"\n", envelope, &second].concat(),
    );
    let r = report(&jsr(
        &bin,
        "C",
        &["index", s(&src), s(&ix), "--route", "heavy"],
    ));
    assert_eq!(r["recognition"]["waiting"], 4, "{r}");
    assert_eq!(found(&bin, &ix, "Wintergreen").len(), 4);
    let data = t.0.join("data");
    let update = || {
        report(&jsr(
            &bin,
            "C",
            &[
                "update",
                s(&ix),
                "--route",
                "cheap",
                "--tessdata",
                s(&data),
                "--language",
                "eng",
            ],
        ))
    };
    assert_eq!(update()["recognition"]["waiting"], 0);
    assert_eq!(readings(&t).len(), 2);
    assert_eq!(found(&bin, &ix, "zebrafish").len(), 3);
    let text = text(&bin, &ix, &src, "both.mbox");
    assert!(
        text.contains("Message 1 · first.png · page 1 (OCR)")
            && text.contains("Message 2 · second.pdf · page 2 (OCR)")
            && text.matches("zebrafish").count() == 2,
        "{text}"
    );
    assert_eq!(update()["readers_run"], 0);
    write_old(&src.join("later.eml"), &mail("renamed.png", photo));
    update();
    assert_eq!(readings(&t).len(), 2);
    assert_eq!(found(&bin, &ix, "zebrafish").len(), 4);
    jsr(&bin, "C", &["check", s(&ix)]);
}

/// The words of a copy take room in the commit though its record was there before.
#[test]
fn copies_of_a_long_scanned_mail_are_committed_as_they_fill_the_batch() {
    let t = Tmp::new("copies");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    fs::create_dir_all(&src).unwrap();
    let mut mail = b"Subject: Long\r\nContent-Type: multipart/mixed; boundary=bb\r\n\r\n--bb\r\nContent-Type: text/plain\r\n\r\n".to_vec();
    mail.extend("wintergreen ".repeat(420_000).as_bytes());
    mail.extend(b"\r\n--bb\r\nContent-Disposition: attachment; filename=a.png\r\nContent-Transfer-Encoding: binary\r\n\r\n");
    mail.extend(include_bytes!("data/evidence/orchard.png"));
    mail.extend(b"\r\n--bb--\r\n");
    for n in 0..7 {
        write_old(&src.join(format!("{n}.eml")), &mail);
    }
    jsr(&bin, "C", &["index", s(&src), s(&ix), "--route", "heavy"]);
    let data = t.0.join("data");
    let told = jsr(
        &bin,
        "C",
        &[
            "update",
            s(&ix),
            "--route",
            "cheap",
            "--tessdata",
            s(&data),
            "--language",
            "eng",
        ],
    );
    assert_eq!(readings(&t).len(), 1);
    // Seven texts of five megabytes against a batch of eight.
    let commits = told.lines().filter(|l| l.starts_with("committed ")).count();
    assert!(commits >= 10, "{commits}: {told}");
    assert_eq!(found(&bin, &ix, "zebrafish").len(), 7);
}

fn attached_photos(images: &[&[u8]]) -> Vec<u8> {
    let mut mail =
        b"Subject: Wintergreen\r\nContent-Type: multipart/mixed; boundary=bb\r\n\r\n".to_vec();
    for image in images {
        mail.extend(b"--bb\r\nContent-Type: image/png\r\nContent-Disposition: attachment; filename=scan.png\r\n\r\n");
        mail.extend(*image);
        mail.extend(b"\r\n");
    }
    mail.extend(b"--bb--\r\n");
    mail
}

fn read_photos(t: &Tmp, bin: &Path) -> Value {
    let ix = t.0.join("ix");
    let data = t.0.join("data");
    report(&jsr(
        bin,
        "C",
        &[
            "update",
            s(&ix),
            "--route",
            "cheap",
            "--tessdata",
            s(&data),
            "--language",
            "eng",
        ],
    ))
}

fn photo_index(tag: &str, images: &[&[u8]]) -> (Tmp, PathBuf, PathBuf, PathBuf) {
    let t = Tmp::new(tag);
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    fs::create_dir_all(&src).unwrap();
    write_old(&src.join("proof.eml"), &attached_photos(images));
    jsr(&bin, "C", &["index", s(&src), s(&ix), "--route", "heavy"]);
    (t, bin, src, ix)
}

#[test]
fn attachment_decode_failure_never_claims_full_coverage() {
    let photo = include_bytes!("data/evidence/orchard.png");
    let (t, bin, src, ix) = photo_index("broken-scan", &[&photo[..40], photo]);
    let r = read_photos(&t, &bin);
    assert_eq!(r["recognition"]["failed"], 1, "{r}");
    assert_eq!(r["recognition"]["recognized"], 1, "{r}");
    let body = text(&bin, &ix, &src, "proof.eml");
    assert!(
        body.contains("Wintergreen") && body.contains("zebrafish"),
        "{body}"
    );
    let p = place(&bin, &ix, "proof.eml");
    assert_eq!(p["outcome"], "cut mail-inner", "{p}");
    jsr(&bin, "C", &["check", s(&ix)]);
}

#[test]
fn attachment_headings_distinguish_repeated_names() {
    let photo = include_bytes!("data/evidence/orchard.png");
    let (t, bin, src, ix) = photo_index("twins", &[photo, photo]);
    read_photos(&t, &bin);
    let body = text(&bin, &ix, &src, "proof.eml");
    assert!(
        body.contains("scan.png · page 1 (OCR)") && body.contains("scan.png (2) · page 1 (OCR)"),
        "{body}"
    );
    assert_eq!(readings(&t).len(), 1);
    jsr(&bin, "C", &["check", s(&ix)]);
}

#[test]
fn refused_attachment_list_gets_one_fresh_reading() {
    use jsr_engine::{
        Bounds, Engine, FolderSource, Options, canonical_folders,
        helper::{self, HelperResult, Readers},
    };
    use std::sync::Arc;
    #[derive(Clone, Copy)]
    enum Reply {
        WrongList,
        Damaged,
        Died,
        TimedOut,
        Unread,
    }
    use Reply::*;
    struct WrongName(Vec<std::ffi::OsString>, Reply);
    impl Readers for WrongName {
        fn read(
            &self,
            _: &[u8],
            file: &mut fs::File,
            kind: &str,
            bounds: &Bounds,
        ) -> jsr_engine::Result<HelperResult> {
            match self.1 {
                Damaged => {
                    return Ok(HelperResult::Answer(helper::Answer::failed(
                        "failed damaged mail",
                    )));
                }
                Died => return Ok(HelperResult::Died),
                TimedOut => return Ok(HelperResult::Timeout),
                Unread => return Ok(HelperResult::Unread("no bytes".into())),
                WrongList => {}
            }
            let HelperResult::Answer(mut answer) = helper::run(file, kind, &self.0, bounds)? else {
                panic!("real reader failed")
            };
            let (_, list) = answer
                .parts
                .iter_mut()
                .find(|(n, _)| n == "field-attachments")
                .unwrap();
            let at = list.windows(8).position(|s| s == b"scan.png").unwrap();
            list[at] = b'X';
            Ok(HelperResult::Answer(helper::Answer::parse(
                kind,
                &answer.wire()?,
                bounds,
            )?))
        }
    }
    for reply in [
        None,
        Some(WrongList),
        Some(Damaged),
        Some(Died),
        Some(TimedOut),
        Some(Unread),
    ] {
        let t = Tmp::new("repair-scan");
        let bin = tesseract(&t, "lists");
        language_data(&t, &["eng"]);
        let (src, ix) = (t.0.join("src"), t.0.join("ix"));
        fs::create_dir_all(&src).unwrap();
        write_old(
            &src.join("proof.eml"),
            &attached_photos(&[include_bytes!("data/evidence/orchard.png")]),
        );
        let roots = canonical_folders(std::slice::from_ref(&src), &ix).unwrap();
        let wrong = |fail| {
            let command = vec![env!("CARGO_BIN_EXE_jsr").into(), "helper".into()];
            let options = Options {
                helper: command.clone(),
                reader_makers: jsr_extract::routing::KINDS
                    .into_iter()
                    .map(|k| (k.name().to_owned(), k.maker()))
                    .collect(),
                route: jsr_scans::Route::Cheap,
                tesseract: Some(bin.join("tesseract")),
                tessdata: Some(t.0.join("data")),
                language: Some("eng".into()),
                ..Default::default()
            };
            let mut engine = Engine::open(&ix, options).unwrap();
            engine.readers = Arc::new(WrongName(command, fail));
            engine
                .run(&roots, &FolderSource, &mut std::io::sink())
                .unwrap();
            engine.readers_run
        };
        assert_eq!(wrong(WrongList), 1);
        assert!(readings(&t).is_empty());
        assert_eq!(found(&bin, &ix, "Wintergreen").len(), 1);
        jsr(&bin, "C", &["check", s(&ix)]);
        if let Some(reply) = reply {
            assert_eq!(wrong(reply), 1);
            assert_eq!(wrong(reply), 0);
            assert!(readings(&t).is_empty());
            assert_eq!(place(&bin, &ix, "proof.eml")["recognition"]["failed"], 1);
        } else {
            let r = read_photos(&t, &bin);
            assert_eq!(r["readers_run"], 1, "{r}");
            assert_eq!(found(&bin, &ix, "zebrafish").len(), 1);
            assert!(text(&bin, &ix, &src, "proof.eml").contains("scan.png · page 1 (OCR)"));
            // A later copy should reuse the correction, never the older key.
            write_old(
                &src.join("copy.eml"),
                &fs::read(src.join("proof.eml")).unwrap(),
            );
            assert_eq!(read_photos(&t, &bin)["readers_run"], 0);
            assert_eq!(found(&bin, &ix, "zebrafish").len(), 2);
            assert_eq!(readings(&t).len(), 1);
        }
        assert_eq!(read_photos(&t, &bin)["readers_run"], 0);
        assert_eq!(
            found(&bin, &ix, "Wintergreen").len(),
            if reply.is_some() { 1 } else { 2 }
        );
        jsr(&bin, "C", &["check", s(&ix)]);
    }
}

#[test]
fn attachment_watchdog_still_allows_the_native_reader_its_own_turn() {
    use jsr_engine::{
        Bounds,
        helper::{self, HelperResult},
    };
    let t = Tmp::new("native-fallback");
    let file = t.0.join("original.eml");
    write_old(
        &file,
        &attached_photos(&[include_bytes!("data/evidence/orchard.png")]),
    );
    let wrapper = t.0.join("helper");
    // Simulate the watchdog firing during the picture pass. A fallback
    // must use the actual guarded reader on the same original descriptor.
    fs::write(&wrapper,format!("#!/bin/sh\ncase \" $* \" in *' native-only '*) exec '{}' \"$@\";; *) exit 124;; esac\n",env!("CARGO_BIN_EXE_jsr"))).unwrap();
    runnable::make_runnable(&wrapper, 0o755);
    let result = helper::run(
        &mut fs::File::open(file).unwrap(),
        "mail",
        &[wrapper.into(), "helper".into()],
        &Bounds::default(),
    )
    .unwrap();
    let HelperResult::Answer(answer) = result else {
        panic!("{result:?}")
    };
    assert_eq!(answer.text().unwrap(), "Wintergreen\nscan.png");
    assert!(answer.outcome().unwrap().starts_with("cut "));
    assert!(answer.string("field-attachments").unwrap().is_none());
}

// Change just the reader identity to exercise a refresh of already served OCR.
// The drawing helper and both openings of the original are real.
#[derive(Clone, Copy)]
enum Refresh {
    Earlier,
    Mismatch,
    Death,
}

fn refresh(t: &Tmp, bin: &Path, reply: Refresh) -> u64 {
    refresh_run(t, bin, reply, false)
}

fn refresh_run(t: &Tmp, bin: &Path, reply: Refresh, personal: bool) -> u64 {
    use jsr_engine::{
        Bounds, Engine, FolderSource, Options, canonical_folders,
        helper::{self, HelperResult, Readers},
    };
    struct Reader(Vec<std::ffi::OsString>, Refresh);
    impl Readers for Reader {
        fn read(
            &self,
            _: &[u8],
            file: &mut fs::File,
            kind: &str,
            bounds: &Bounds,
        ) -> jsr_engine::Result<HelperResult> {
            if matches!(self.1, Refresh::Death) {
                return Ok(HelperResult::Died);
            }
            let mut result = helper::run(file, kind, &self.0, bounds)?;
            if matches!(self.1, Refresh::Mismatch) {
                let HelperResult::Answer(answer) = &mut result else {
                    panic!("expected a mail reading")
                };
                let (_, list) = answer
                    .parts
                    .iter_mut()
                    .find(|(k, _)| k == "field-attachments")
                    .unwrap();
                let pos = list.windows(8).position(|s| s == b"scan.png").unwrap();
                list[pos] = b'X';
                *answer = helper::Answer::parse(kind, &answer.wire()?, bounds)?;
            }
            Ok(result)
        }
    }
    let ix = t.0.join("ix");
    let roots = canonical_folders(&[t.0.join("src")], &ix).unwrap();
    let command = vec![env!("CARGO_BIN_EXE_jsr").into(), "helper".into()];
    let options = Options {
        helper: command.clone(),
        maker: Some(if matches!(reply, Refresh::Earlier) {
            "mail 10".into()
        } else {
            jsr_extract::Kind::Mail.maker()
        }),
        route: jsr_scans::Route::Cheap,
        tesseract: Some(bin.join("tesseract")),
        tessdata: Some(t.0.join("data")),
        language: Some("eng".into()),
        ..Default::default()
    };
    let mut engine = if personal {
        let slice = jsr_engine::Slice::new(
            Default::default(),
            false,
            1,
            std::time::Instant::now(),
            Default::default(),
            || false,
            |_| Ok(()),
        )
        .unwrap();
        Engine::open_personal(&ix, options, slice).unwrap()
    } else {
        Engine::open(&ix, options).unwrap()
    };
    engine.readers = std::sync::Arc::new(Reader(command, reply));
    engine
        .run(&roots, &FolderSource, &mut std::io::sink())
        .unwrap();
    engine.readers_run
}

fn refresh_mail(tag: &str) -> (Tmp, PathBuf, PathBuf, PathBuf) {
    let t = Tmp::new(tag);
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    fs::create_dir_all(&src).unwrap();
    write_old(
        &src.join("proof.eml"),
        &attached_photos(&[include_bytes!("data/evidence/orchard.png")]),
    );
    (t, bin, src, ix)
}

#[test]
fn refused_refresh_keeps_the_served_words() {
    let (t, bin, src, ix) = refresh_mail("earlier-ocr");
    assert_eq!(refresh(&t, &bin, Refresh::Earlier), 1);
    let earlier = text(&bin, &ix, &src, "proof.eml");
    assert!(earlier.contains("zebrafish"));
    for _ in 0..2 {
        assert_eq!(refresh(&t, &bin, Refresh::Mismatch), 1);
        assert_eq!(found(&bin, &ix, "zebrafish").len(), 1);
        assert_eq!(text(&bin, &ix, &src, "proof.eml"), earlier);
        jsr(&bin, "C", &["check", s(&ix)]);
    }
    assert_eq!(read_photos(&t, &bin)["readers_run"], 0);
    let p = place(&bin, &ix, "proof.eml");
    assert_eq!(p["recognition"]["failed"], 1, "{p}");
    assert!(p["outcome"].as_str().unwrap().starts_with("failed "), "{p}");
    assert_eq!(found(&bin, &ix, "zebrafish").len(), 1);
    assert_eq!(found(&bin, &ix, "Wintergreen").len(), 1);
    jsr(&bin, "C", &["check", s(&ix)]);
}

#[test]
fn dead_refresh_is_spent_for_every_path() {
    for move_first in [false, true] {
        let (t, bin, src, ix) = refresh_mail("dead-refresh");
        let first = src.join("proof.eml");
        let moved = src.join("moved.eml");
        let bytes = fs::read(&first).unwrap();
        assert_eq!(refresh(&t, &bin, Refresh::Mismatch), 1);
        if move_first {
            fs::rename(&first, &moved).unwrap();
            write_old(&src.join("sibling.eml"), &bytes);
        }
        assert_eq!(refresh(&t, &bin, Refresh::Death), 1);
        if !move_first {
            fs::rename(&first, &moved).unwrap();
        }
        assert_eq!(refresh(&t, &bin, Refresh::Death), 0);
        write_old(&src.join("copy.eml"), &bytes);
        assert_eq!(refresh(&t, &bin, Refresh::Death), 0);
        assert_eq!(read_photos(&t, &bin)["readers_run"], 0);
        let hits = found(&bin, &ix, "Wintergreen");
        assert_eq!(hits.len(), if move_first { 3 } else { 2 });
        for name in hits {
            let p = place(&bin, &ix, &name);
            assert_eq!(p["recognition"]["failed"], 1, "{p}");
            assert_eq!(p["recognition"]["waiting"], 0, "{p}");
            assert!(p["outcome"].as_str().unwrap().starts_with("failed "), "{p}");
        }
        assert!(readings(&t).is_empty());
        jsr(&bin, "C", &["check", s(&ix)]);
        write_old(&moved, b"Subject: Marigold\r\n\r\nDifferent message");
        assert_eq!(read_photos(&t, &bin)["readers_run"], 1);
        assert_eq!(found(&bin, &ix, "Marigold"), ["moved.eml"]);
        assert!(!found(&bin, &ix, "Wintergreen").contains(&"moved.eml".into()));
        jsr(&bin, "C", &["check", s(&ix)]);
    }
}

#[test]
fn personal_refresh_is_shared_by_simultaneous_copies() {
    let (t, bin, src, ix) = refresh_mail("personal-refresh");
    assert_eq!(refresh_run(&t, &bin, Refresh::Mismatch, true), 1);
    write_old(
        &src.join("second.eml"),
        &fs::read(src.join("proof.eml")).unwrap(),
    );
    assert_eq!(refresh_run(&t, &bin, Refresh::Death, true), 1);
    assert_eq!(refresh_run(&t, &bin, Refresh::Death, true), 0);
    let index = jsr_engine::Index::open_personal(&ix).unwrap();
    assert_eq!(index.search("Wintergreen", 10).unwrap().len(), 2);
    index.check().unwrap();
}

#[test]
fn moved_mail_keeps_ocr_after_a_failed_refresh() {
    for reply in [Refresh::Death, Refresh::Mismatch] {
        let (t, bin, src, ix) = refresh_mail("moved-ocr");
        assert_eq!(refresh(&t, &bin, Refresh::Earlier), 1);
        assert_eq!(refresh(&t, &bin, Refresh::Mismatch), 1);
        assert_eq!(refresh(&t, &bin, reply), 1);
        fs::rename(src.join("proof.eml"), src.join("elsewhere.eml")).unwrap();
        assert_eq!(read_photos(&t, &bin)["readers_run"], 0);
        assert_eq!(found(&bin, &ix, "Wintergreen"), ["elsewhere.eml"]);
        assert_eq!(found(&bin, &ix, "zebrafish"), ["elsewhere.eml"]);
        jsr(&bin, "C", &["check", s(&ix)]);
    }
}

#[test]
fn incomplete_loose_jpeg_keeps_its_recognized_words() {
    let t = Tmp::new("loose-jpeg");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["eng"]);
    let (src, ix) = (t.0.join("src"), t.0.join("ix"));
    fs::create_dir_all(&src).unwrap();
    let photo = include_bytes!("../../pictures/tests/data/turned.jpeg");
    write_old(
        &src.join("proof.jpg"),
        photo.strip_suffix(b"\xff\xd9").unwrap(),
    );
    jsr(&bin, "C", &["index", s(&src), s(&ix), "--route", "heavy"]);
    read_photos(&t, &bin);
    let p = place(&bin, &ix, "proof.jpg");
    assert_eq!(p["recognition"]["recognized"], 1, "{p}");
    assert_eq!(found(&bin, &ix, "zebrafish"), ["proof.jpg"]);
    assert_eq!(p["outcome"], "cut picture-incomplete", "{p}");
    jsr(&bin, "C", &["check", s(&ix)]);
}

#[test]
fn an_offer_counts_only_pages_tesseract_read_without_its_language() {
    let src_tmp = Tmp::new("without-src");
    let src = src_tmp.0.join("src");
    bare(&src);
    for (n, (lang, without_deu, without_eng)) in [("en_US.UTF-8", 1, 0), ("de_DE.UTF-8", 0, 0)]
        .into_iter()
        .enumerate()
    {
        let t = Tmp::new(&format!("without-{n}"));
        let bin = tesseract(&t, "lists");
        language_data(&t, &["eng", "osd", "deu"]);
        let ix = t.0.join("ix");
        jsr(&bin, lang, &["index", s(&src), s(&ix)]);
        let index = jsr_api::SearchIndex::open(&ix).unwrap();
        assert_eq!(index.pages_read_without("deu"), without_deu, "{lang}");
        assert_eq!(index.pages_read_without("eng"), without_eng, "{lang}");
    }
    // Nothing recognised: nothing was read in a wrong language.
    let t = Tmp::new("without-none");
    let bin = tesseract(&t, "lists");
    language_data(&t, &["osd", "fra"]);
    let ix = t.0.join("ix");
    jsr(&bin, "de_DE.UTF-8", &["index", s(&src), s(&ix)]);
    assert_eq!(
        jsr_api::SearchIndex::open(&ix)
            .unwrap()
            .pages_read_without("deu"),
        0
    );
}
