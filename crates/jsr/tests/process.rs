//! Commit visibility at a real, controlled helper-process boundary.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_engine::{Engine, FolderSource, Index, Options};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, UNIX_EPOCH},
};
struct Tree(PathBuf);
impl Tree {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("jsr-process-{}-{tag}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p.canonicalize().unwrap())
    }
    fn file(&self, path: &str, text: &str) {
        let p = self.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1600000000))
            .unwrap();
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn jsr(args: &[&std::ffi::OsStr]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .output()
        .unwrap()
}
fn search(ix: &std::path::Path, query: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .arg("search")
        .arg(ix)
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{query}").unwrap();
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success(), "{o:?}");
    String::from_utf8(o.stdout).unwrap()
}

fn options() -> Options {
    Options {
        reader_makers: [
            jsr_extract::Kind::Pdf,
            jsr_extract::Kind::Docx,
            jsr_extract::Kind::Text,
        ]
        .into_iter()
        .map(|k| (k.name().into(), k.maker()))
        .collect(),
        now: Some(1600000010000000000),
        commit_every: 1,
        ..Options::default()
    }
}
// Both FIFO descriptors are opened by the test, so a helper exiting early cannot strand
// the release write. The channel deadline is a watchdog with the engine error as evidence.
fn held(t: &Tree, mut options: Options, inspect: impl FnOnce()) {
    let ready = t.0.join("ready");
    let release = t.0.join("release");
    let o = Command::new("python3")
        .args([
            "-c",
            "import os,sys;os.mkfifo(sys.argv[1]);os.mkfifo(sys.argv[2])",
        ])
        .arg(&ready)
        .arg(&release)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
    let mut rf = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(ready)
        .unwrap();
    let mut wf = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&release)
        .unwrap();
    options.helper = vec![
        "python3".into(),
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/gate_helper.py").into(),
        t.0.join("ready").into_os_string(),
        release.into_os_string(),
    ];
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut b = [0];
        let r = rf.read_exact(&mut b);
        let _ = tx.send(r);
    });
    let ix = t.0.join("ix");
    let f = t.0.join("f");
    let run = thread::spawn(move || {
        let mut e = Engine::open(&ix, options)?;
        let mut out = Vec::new();
        e.run(&[f], &FolderSource, &mut out).map(|r| (r, out))
    });
    let notice = rx.recv_timeout(Duration::from_secs(30));
    if notice.is_err() {
        let _ = wf.write_all(b"G");
        if run.is_finished() {
            panic!(
                "helper never reached gate: {notice:?}; engine: {:?}",
                run.join()
            );
        }
        panic!("helper never reached gate (watchdog): {notice:?}");
    }
    notice.unwrap().unwrap();
    let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(inspect));
    wf.write_all(b"G").unwrap();
    let r = run.join().unwrap();
    assert!(r.is_ok(), "{r:?}");
    if let Err(e) = check {
        std::panic::resume_unwind(e)
    }
}
#[test]
fn b10_search_from_another_process_counts_waiting_in_one_commit() {
    let t = Tree::new("waiting");
    t.file("f/a.txt", "alpha waiting");
    let ix = t.0.join("ix");
    held(&t, options(), || {
        let answer = search(&ix, "alpha");
        assert!(answer.contains("\"waiting\":1"), "{answer}");
        assert!(answer.contains("\"hits\":[]"), "{answer}");
        let index = Index::open(&ix).unwrap();
        let mut list = Vec::new();
        index.list(&mut list).unwrap();
        assert!(
            String::from_utf8(list)
                .unwrap()
                .contains("\"outcome\":\"waiting\"")
        );
        assert!(
            answer.contains(&format!("\"commit\":{}", index.reader.commit_number())),
            "{answer}"
        );
    });
    assert!(search(&ix, "alpha").contains("a.txt"));
}
#[test]
fn b11_reader_version_keeps_old_answers_until_replacement() {
    let t = Tree::new("version");
    t.file("f/a.txt", "alpha old answer");
    t.file("f/b.pdf", "not a PDF");
    let ix = t.0.join("ix");
    let first = jsr(&["index".as_ref(), t.0.join("f").as_os_str(), ix.as_os_str()]);
    assert!(first.status.success(), "{first:?}");
    let old = Index::open(&ix).unwrap().search("alpha", 10).unwrap()[0]
        .record
        .clone();
    let before = Index::open(&ix).unwrap().search("b", 10).unwrap()[0]
        .record
        .clone();
    let mut o = options();
    o.maker_for.insert("text".into(), "text v2".into());
    held(&t, o.clone(), || {
        let a = search(&ix, "alpha");
        assert!(a.contains("a.txt"), "{a}");
        assert!(a.contains(&old), "{a}");
    });
    let after = Index::open(&ix).unwrap();
    assert_ne!(after.search("alpha", 10).unwrap()[0].record, old);
    assert_eq!(after.search("b", 10).unwrap()[0].record, before);
    o.helper = vec![env!("CARGO_BIN_EXE_jsr").into(), "helper".into()];
    let mut e = Engine::open(&ix, o).unwrap();
    e.run(&[t.0.join("f")], &FolderSource, &mut Vec::new())
        .unwrap();
    assert_eq!(e.readers_run, 0);
}
#[test]
fn d9_unreadable_real_helper_is_retried_without_a_record() {
    let t = Tree::new("unread");
    t.file("f/a.txt", "kappa same content");
    let ix = t.0.join("ix");
    let flag = t.0.join("flag");
    fs::write(&flag, b"x").unwrap();
    let script = t.0.join("helper.py");
    fs::write(
        &script,
        r#"import os,sys
if os.path.exists(sys.argv[1]):
 fd=os.open(sys.argv[2],os.O_RDONLY);os.dup2(fd,0);os.close(fd)
os.execv(sys.argv[3],[sys.argv[3],'helper',*sys.argv[4:]])
"#,
    )
    .unwrap();
    let mut o = options();
    o.helper = vec![
        "python3".into(),
        script.into_os_string(),
        flag.clone().into_os_string(),
        t.0.clone().into_os_string(),
        env!("CARGO_BIN_EXE_jsr").into(),
    ];
    let mut e = Engine::open(&ix, o).unwrap();
    for _ in 0..2 {
        let r = e
            .run(&[t.0.join("f")], &FolderSource, &mut Vec::new())
            .unwrap();
        assert_eq!(e.readers_run, 1, "{r}");
        let index = Index::open(&ix).unwrap();
        let mut listing = Vec::new();
        index.list(&mut listing).unwrap();
        let listing = String::from_utf8(listing).unwrap();
        assert!(listing.contains("unopened reading"), "{listing}");
        assert_eq!(index.summary.held_records, 0);
        assert!(index.reader.record_keys(&[]).unwrap().is_empty());
    }
    fs::remove_file(flag).unwrap();
    t.file("f/b.txt", "kappa same content");
    e.run(&[t.0.join("f")], &FolderSource, &mut Vec::new())
        .unwrap();
    assert_eq!(e.readers_run, 1);
    assert_eq!(
        Index::open(&ix).unwrap().search("kappa", 10).unwrap().len(),
        2
    );
}

#[test]
fn d7_a_real_cli_run_leaves_no_upkeep_due() {
    let t = Tree::new("upkeep");
    for i in 0..6 {
        t.file(&format!("f/{i}.txt"), &format!("alpha unique{i}"));
    }
    let ix = t.0.join("ix");
    let o = jsr(&["index".as_ref(), t.0.join("f").as_os_str(), ix.as_os_str()]);
    assert!(o.status.success(), "{o:?}");
    let mut e = Engine::open(&ix, Options::default()).unwrap();
    assert!(!e.upkeep().unwrap(), "the CLI left upkeep due");
}
