//! Thai, Lao, Khmer and Myanmar: each letter and mark a word, an unquoted run a phrase
//! (cases U1, U3, U4, U5 and U7), through the real CLI.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("jsr-unspaced-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn jsr<S: AsRef<OsStr>>(args: &[S]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .output()
        .unwrap()
}
fn ok<S: AsRef<OsStr>>(args: &[S]) -> String {
    let o = jsr(args);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    String::from_utf8(o.stdout).unwrap()
}
/// A folder of these files, and an index of it.
fn indexed(t: &Tmp, files: &[(&str, &str)]) -> PathBuf {
    let docs = t.0.join("docs");
    fs::create_dir_all(&docs).unwrap();
    for (name, text) in files {
        fs::write(docs.join(name), text).unwrap();
    }
    let ix = t.0.join("ix");
    ok(&[OsStr::new("index"), docs.as_os_str(), ix.as_os_str()]);
    ix
}
/// The hits (path and cited lines) of a search, and whether the question was cut.
fn search(ix: &Path, question: &str) -> (Vec<(String, Vec<String>)>, bool) {
    let o = jsr(&[
        OsStr::new("search"),
        ix.as_os_str(),
        OsStr::new(question),
        OsStr::new("-n"),
        OsStr::new("100"),
        OsStr::new("--json"),
    ]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let hits = String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let hit: Value = serde_json::from_str(line).unwrap();
            let lines = hit["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["text"].as_str().unwrap().to_owned())
                .collect();
            (hit["path"].as_str().unwrap().to_owned(), lines)
        })
        .collect();
    let metadata: Value = serde_json::from_slice(&o.stderr).unwrap();
    (hits, metadata["question_cut"].as_bool().unwrap())
}
fn paths(hits: &[(String, Vec<String>)]) -> Vec<&str> {
    let mut paths: Vec<_> = hits.iter().map(|(path, _)| path.as_str()).collect();
    paths.sort_unstable();
    paths
}
fn unspaced(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// U1: terms the articles' writers chose (link texts of Wikipedia articles), asked
/// unquoted, find the file holding them, and every hit holds the term (spaces ignored).
#[test]
fn real_terms_find_their_files_unquoted() {
    let t = Tmp::new("terms");
    let files = [
        (
            "th.txt",
            "สมัย ยุคแห่งการอพยพ ของชาวสลาฟ และภาษาอินโด-ยูโรเปียน\n",
        ),
        (
            "lo.txt",
            "ທາງ ລົດໄຟຟ້າມະຫານະຄອນ ສາຍສະເຫຼີມລັດຊະມົງຄົນ ໃກ້ເຂດຄອງເຕີຍ\n",
        ),
        ("km.txt", "នៅខេត្តបាកកាន ក្នុងរដូវវស្សា នៃភាគឦសាន\n"),
        ("my.txt", "ဆွစ်ဇာလန် ဂျီနီဗာမြို့ နိုင်ငံပေါင်းချုပ် အသင်းကြီး\n"),
        // Letters of the terms, in other orders and words.
        (
            "other.txt",
            "ชาวซิทิอาน การยุค ພາສາລາວ ខេត្តវៀតណាម လူဦးရေ ပေါင်း\n",
        ),
    ];
    let ix = indexed(&t, &files);
    let text: BTreeMap<_, _> = files.into_iter().collect();
    for (file, term) in [
        ("th.txt", "ยุคแห่งการอพยพ"),
        ("th.txt", "อินโด-ยูโรเปียน"),
        ("lo.txt", "ເຂດຄອງເຕີຍ"),
        ("lo.txt", "ລົດໄຟຟ້າມະຫານະຄອນ ສາຍສະເຫຼີມລັດຊະມົງຄົນ"),
        ("km.txt", "ខេត្តបាកកាន"),
        ("km.txt", "ភាគឦសាន"),
        ("my.txt", "ဂျီနီဗာမြို့"),
        ("my.txt", "နိုင်ငံပေါင်းချုပ် အသင်းကြီး"),
    ] {
        let (hits, cut) = search(&ix, term);
        assert_eq!(paths(&hits), [file], "{term}");
        assert!(!cut, "{term}");
        for (path, lines) in &hits {
            assert!(unspaced(text[path.as_str()]).contains(&unspaced(term)));
            assert!(
                lines.iter().any(|l| unspaced(l).contains(&unspaced(term))),
                "{term}: {lines:?}"
            );
        }
    }
}

/// U3: the heading of a scanned page, as a native transcription and as Tesseract's `tha` writes
/// it (a space between letters, also before marks), is found with the ordinary spelling, and
/// the cited line covers the term.
#[test]
fn ocr_spacing_and_native_text_find_the_ordinary_spelling() {
    let t = Tmp::new("ocr");
    let heading = "ประกาศกรมพัฒนาพลังงานทดแทนและอนุรักษ์พลังงาน";
    let spaced: String = heading
        .chars()
        .map(String::from)
        .collect::<Vec<_>>()
        .join(" ");
    let ix = indexed(
        &t,
        &[
            ("native.txt", &format!("{heading}\nเรื่อง อื่น\n")),
            ("ocr.txt", &format!("เลขที่ 1\n{spaced}\n")),
            ("near.txt", "อนุรักษ์ พลังลม\n"),
        ],
    );
    let term = "อนุรักษ์พลังงาน";
    let (hits, cut) = search(&ix, term);
    assert!(!cut);
    assert_eq!(paths(&hits), ["native.txt", "ocr.txt"]);
    for (path, lines) in &hits {
        assert!(
            lines.iter().any(|l| unspaced(l).contains(term)),
            "{path}: {lines:?}"
        );
    }
}

/// U4: near misses are not hits; a run is held whole within 32 distinct words or left out.
#[test]
fn near_misses_are_not_hits_and_a_run_is_kept_whole_or_left_out() {
    let t = Tmp::new("near");
    // 33 distinct Thai consonants.
    let letters: Vec<char> = "กขฃคฅฆงจฉชซฌญฎฏฐฑฒณดตถทธนบปผฝพฟภม".chars().collect();
    assert_eq!(letters.len(), 33);
    let run = |n: usize| letters[..n].iter().collect::<String>();
    let ix = indexed(
        &t,
        &[
            ("term.txt", "การอนุรักษ์พลังงาน\n"),
            ("reordered.txt", "การอนุรักษ์พลังานง\n"),
            ("repeated.txt", "การอนุรักษ์พลังงงาน\n"),
            ("mark.txt", "การอนุรักษ์พลิงงาน\n"),
            ("prefix.txt", "การอนุรักษ์พลัง แสง\n"),
            ("all.txt", &format!("{} ยาว\n", run(33))),
            ("first32.txt", &format!("{} ยาว\n", run(32))),
            ("alpha.txt", "alpha\n"),
        ],
    );
    let (hits, cut) = search(&ix, "อนุรักษ์พลังงาน");
    assert_eq!((paths(&hits), cut), (vec!["term.txt"], false));
    for (question, found, cut) in [
        (run(31), vec!["all.txt", "first32.txt"], false),
        (run(32), vec!["all.txt", "first32.txt"], false),
        // 33 distinct words in one run: left out whole, never cut to a prefix.
        (run(33), vec![], true),
        // The run's 31 come first, then a loose word fills the 32nd place.
        (
            format!("{} alpha beta", run(31)),
            vec!["all.txt", "first32.txt"],
            false,
        ),
        // The rest of the question is still searched.
        (format!("alpha {}", run(33)), vec!["alpha.txt"], true),
    ] {
        let (hits, got) = search(&ix, &question);
        assert_eq!((paths(&hits), got), (found, cut), "{question}");
    }
}

/// U5: words of text without these scripts are as before (`jsr tokens` of version 782fdf5d).
#[test]
fn latin_and_han_words_are_unchanged() {
    let input = "Hello, Wörld! e-mail 3.14 _x_ ﬁnd ＡＢＣ STRASSE Straße\n\
                 東京タワーabc 中文字 cafe\u{301} हिन्दी ㌀ 한국어 ١٢٣ x²\n";
    let o = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .arg("tokens")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(input.as_bytes())?;
            child.wait_with_output()
        })
        .unwrap();
    assert_eq!(String::from_utf8(o.stdout).unwrap(), MAIN_TOKENS, "{input}");
}
const MAIN_TOKENS: &str = concat!(
    r#"["hello","wörld","e","mail","3","14","x","find","abc","strasse","straße"]"#,
    "\n",
    r#"["東","京","タ","ワ","ー","abc","中","文","字","café","हिन्दी","ア","パ","ー","ト","한국어","١٢٣","x2"]"#,
    "\n"
);

/// U7: an index made by main (word-piece form 2) is refused as `form` by every opener and
/// left unchanged.
#[test]
fn an_index_of_the_earlier_words_is_refused_unchanged() {
    let t = Tmp::new("upgrade");
    let docs = t.0.join("docs");
    fs::create_dir(&docs).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/second-form-index");
    let files = |dir: &Path| {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (e.file_name(), fs::read(e.path()).unwrap())
            })
            .collect::<BTreeMap<_, _>>()
    };
    let old = t.0.join("old");
    fs::create_dir(&old).unwrap();
    for (name, bytes) in files(&fixture) {
        fs::write(old.join(name), bytes).unwrap();
    }
    // Isolate the word form from the earlier row form (5) of this older fixture: the
    // current row form (6).
    let disk = std::sync::Arc::new(jsr_store::disk::RealDisk::new(&old));
    let mut writer = jsr_store::Writer::open(disk, jsr_store::Options::default()).unwrap();
    writer.put(b"engine-form", &6u32.to_le_bytes()).unwrap();
    writer.commit().unwrap();
    drop(writer);
    let before = files(&old);
    for command in [
        "search", "index", "update", "list", "dump", "check", "forget", "drop",
    ] {
        let mut args = vec![OsStr::new(command)];
        if matches!(command, "index" | "drop") {
            args.push(docs.as_os_str());
        }
        args.push(old.as_os_str());
        if command == "search" {
            args.push(OsStr::new("อนุรักษ์พลังงาน"));
        }
        let o = jsr(&args);
        assert_eq!(o.status.code(), Some(1), "{command}: {o:?}");
        let error = String::from_utf8(o.stderr).unwrap();
        assert!(
            error.contains("form word piece is of another form"),
            "{command}: {error}"
        );
        assert_eq!(files(&old), before, "{command} changed the index");
    }
}
