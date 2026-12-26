//! Missing small cases from the external helper and bound checks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_engine::{Bounds, Engine, FolderSource, Index, Options};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};
struct Tree(PathBuf);
impl Tree {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("jsr-engine-port-{}-{tag}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p.canonicalize().unwrap())
    }
    fn file(&self) -> PathBuf {
        let f = self.0.join("f");
        fs::create_dir(&f).unwrap();
        let p = f.join("a.txt");
        fs::write(&p, "alpha generated").unwrap();
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1600000000))
            .unwrap();
        f
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn options(mode: &str, value: &str) -> Options {
    Options {
        now: Some(1600000010000000000),
        helper: vec![
            "python3".into(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts_helper.py").into(),
            mode.into(),
            value.into(),
        ],
        ..Options::default()
    }
}
fn run(e: &mut Engine, f: &Path) -> String {
    e.run(&[f.to_path_buf()], &FolderSource, &mut Vec::new())
        .unwrap()
}
fn listing(ix: &Path) -> String {
    let mut out = Vec::new();
    Index::open(ix).unwrap().list(&mut out).unwrap();
    String::from_utf8(out).unwrap()
}
fn dump(ix: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    Index::open(ix).unwrap().dump(&mut out).unwrap();
    out
}
#[test]
fn d12_each_record_bound_raised_alone_or_while_another_is_lowered() {
    // Stored identity includes exactly these three resource bounds; time, depth and entries
    // govern the attempt/walk and do not change the lasting content key.
    for status in ["cut chars", "over memory-bytes", "died"] {
        for raised in 0..3 {
            for lowered in [None, Some((raised + 1) % 3)] {
                let tag = format!("matrix-{}-{raised}-{lowered:?}", status.replace(' ', "-"));
                let t = Tree::new(&tag);
                let f = t.file();
                let ix = t.0.join("ix");
                let mut o = if status == "died" {
                    options("death", "")
                } else {
                    options("outcome", status)
                };
                o.bounds = Bounds {
                    chars: 100,
                    file_bytes: 10000,
                    memory_bytes: 536870912,
                    ..Bounds::default()
                };
                let mut e = Engine::open(&ix, o).unwrap();
                run(&mut e, &f);
                if status == "died" {
                    run(&mut e, &f);
                }
                assert!(listing(&ix).contains(&format!("\"outcome\":\"{status}\"")));
                let same = run(&mut e, &f);
                assert_eq!(e.readers_run, 0, "same bounds: {same}");
                let change = |b: &mut Bounds, k, up| match k {
                    0 => b.chars = if up { 200 } else { 50 },
                    1 => b.file_bytes = if up { 20000 } else { 9000 },
                    _ => b.memory_bytes = if up { 600000000 } else { 400000000 },
                };
                change(&mut e.options.bounds, raised, true);
                if let Some(k) = lowered {
                    change(&mut e.options.bounds, k, false);
                }
                let report = run(&mut e, &f);
                assert_eq!(
                    e.readers_run, 1,
                    "{status}, raised {raised}, lowered {lowered:?}: {report}"
                );
            }
        }
    }
}
#[test]
fn d15_extra_lasting_field_names_survive_the_helper_and_index() {
    let t = Tree::new("fields");
    let f = t.file();
    let ix = t.0.join("ix");
    let mut e = Engine::open(&ix, options("parts", "first")).unwrap();
    run(&mut e, &f);
    assert!(listing(&ix).contains("\"outcome\":\"full\""));
    let d = String::from_utf8(dump(&ix)).unwrap();
    assert!(d.contains("\"name\":\"field-subject\",\"bytes\":13"), "{d}");
    Index::open(&ix).unwrap().check().unwrap();
}
#[test]
fn d17_dump_distinguishes_different_parts_and_equals_identical_parts() {
    let t = Tree::new("dump-parts");
    let f = t.file();
    let mut values = Vec::new();
    for (n, notes) in ["first", "second", "first"].iter().enumerate() {
        let ix = t.0.join(format!("ix{n}"));
        let mut e = Engine::open(&ix, options("parts", notes)).unwrap();
        run(&mut e, &f);
        values.push(dump(&ix));
    }
    assert_eq!(values[0], values[2]);
    assert_ne!(values[0], values[1]);
}
