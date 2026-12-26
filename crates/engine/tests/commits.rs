//! Resume from every published commit of first and changed-folder runs. The store publishes
//! commits whole; files no commit names are left for its normal recovery to clean up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_engine::{Engine, Folder, Index, Options, Result, Source, SourceEvent, SourceFile};
use jsr_store::{
    disk::{Disk, Entry, Hold, Stats},
    memory::MemoryDisk,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
struct Data(Vec<(String, String, i128)>);
impl Source for Data {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        let mut v: Vec<_> = self.0.clone();
        v.sort();
        Ok(Box::new(v.into_iter().map(|(path, text, mtime)| {
            Ok(SourceEvent::File(SourceFile {
                path: path.into_bytes(),
                size: text.len() as u64,
                mtime,
            }))
        })))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<jsr_engine::Input> {
        let (_, text, _) = self
            .0
            .iter()
            .find(|(n, _, _)| n.as_bytes() == path)
            .ok_or(std::io::ErrorKind::NotFound)?;
        Ok(jsr_engine::Input::Generated(text.clone().into_bytes()))
    }
}
/// Copy immediately after a commit list gets its name, before any later disk operation.
struct Snap {
    inner: Arc<MemoryDisk>,
    snaps: Mutex<Vec<(String, MemoryDisk)>>,
}
impl Snap {
    fn keep(&self, what: String) {
        self.snaps
            .lock()
            .unwrap()
            .push((what, self.inner.fork().unwrap()));
    }
}
impl Disk for Snap {
    fn prepare(&self) -> jsr_store::Result<()> {
        self.inner.prepare()
    }
    fn list(&self) -> jsr_store::Result<Vec<Entry>> {
        self.inner.list()
    }
    fn length(&self, n: &str) -> jsr_store::Result<u64> {
        self.inner.length(n)
    }
    fn read(&self, n: &str, o: u64, l: usize) -> jsr_store::Result<Vec<u8>> {
        self.inner.read(n, o, l)
    }
    fn create(&self, n: &str, b: &[u8]) -> jsr_store::Result<()> {
        self.inner.create(n, b)
    }
    fn create_held(&self, n: &str, b: &[u8]) -> jsr_store::Result<Box<dyn Hold>> {
        self.inner.create_held(n, b)
    }
    fn append(&self, n: &str, b: &[u8]) -> jsr_store::Result<()> {
        self.inner.append(n, b)
    }
    fn link(&self, s: &str, n: &str) -> jsr_store::Result<()> {
        self.inner.link(s, n)?;
        if n.starts_with("commit-") {
            self.keep(format!("at {n}"));
        }
        Ok(())
    }
    fn flush(&self, n: &str) -> jsr_store::Result<()> {
        self.inner.flush(n)
    }
    fn flush_dir(&self) -> jsr_store::Result<()> {
        self.inner.flush_dir()
    }
    fn remove(&self, n: &str) -> jsr_store::Result<()> {
        self.inner.remove(n)
    }
    fn lock(&self, n: &str, s: bool) -> jsr_store::Result<Option<Box<dyn Hold>>> {
        self.inner.lock(n, s)
    }
    fn stats(&self) -> jsr_store::Result<Stats> {
        self.inner.stats()
    }
}
fn options() -> Options {
    Options {
        now: Some(10_000_000_000),
        small: true,
        commit_every: 3,
        walk_batch: 4,
        ..Options::default()
    }
}
const WORDS: [&str; 12] = [
    "alpha", "bravo", "cedar", "delta", "ember", "fjord", "grove", "haven", "ivory", "jolly",
    "karma", "lemon",
];
fn text(i: usize, version: usize) -> String {
    let mut t = format!("unique{i}v{version}");
    for k in 0..(5 + i % 7) {
        t.push(' ');
        t.push_str(WORDS[(i * 5 + k * 3 + version) % WORDS.len()]);
    }
    t
}
/// Three states of one folder: the first, a changed one (edits, removals, additions, moves,
/// copies), and a third that differs from both.
fn folder(state: usize) -> Data {
    let mut f = Vec::new();
    for i in 0..18usize {
        let dir = ["a", "a/b", "c", "d/e/f"][i % 4];
        let mut path = format!("{dir}/file{i:02}.txt");
        let mut version = 0;
        let mut mtime = 100 + i as i128;
        if state >= 1 {
            match i % 9 {
                1 => {
                    version = 1;
                    mtime += 1000;
                } // edited
                2 => continue,                               // removed
                3 => path = format!("moved/file{i:02}.txt"), // moved, same content
                _ => {}
            }
        }
        if state >= 2 && i % 5 == 0 {
            version = 2;
            mtime += 2000;
        }
        f.push((path, text(i, version), mtime));
    }
    if state >= 1 {
        for i in 20..24usize {
            f.push((format!("new/file{i}.txt"), text(i, 0), 500 + i as i128));
        }
        f.push(("copy/of04.txt".into(), text(4, 0), 900));
        f.push(("copy/of08.txt".into(), text(8, 0), 901));
    }
    if state >= 2 {
        f.retain(|(p, _, _)| p != "new/file21.txt");
        f.push(("late/one.txt".into(), "late arrival cedar".into(), 3000));
    }
    Data(f)
}
fn run(disk: Arc<dyn Disk>, data: &Data) -> std::result::Result<(), String> {
    let mut e = Engine::on_disk(disk, options()).map_err(|e| format!("open: {e}"))?;
    e.run(&[PathBuf::from("root")], data, &mut std::io::sink())
        .map_err(|e| format!("run: {e}"))?;
    Ok(())
}
/// Compare live places and their exact stored records, as well as words and search answers.
/// Retained records no place names may differ between histories by design.
#[derive(Debug, Eq, PartialEq)]
struct Observed {
    listing: Vec<u8>,
    records: Vec<(Vec<u8>, Vec<u8>)>,
    dump: Vec<u8>,
    answers: Vec<String>,
}
fn observe(d: &Arc<MemoryDisk>) -> Result<Observed> {
    let index = Index::reader(jsr_store::Reader::open(d.clone(), options().store())?)?;
    index.check()?;
    let mut listing = Vec::new();
    index.list(&mut listing)?;
    let mut records = Vec::new();
    for (key, row) in index.reader.range(Some(b"p"), Some(b"q"), usize::MAX)? {
        let place = jsr_engine::Place::decode(&row)?;
        let served = place.served.expect("every generated file has a reading");
        records.push((
            key,
            index
                .reader
                .record(&served.record)?
                .expect("served record exists"),
        ));
    }
    let mut dump = Vec::new();
    index.dump(&mut dump)?;
    let mut answers = Vec::new();
    for q in [
        "alpha",
        "cedar lemon",
        "unique4v0",
        "unique1v1",
        "late",
        "\"ivory lemon\"",
        "absentword",
    ] {
        let mut answer = format!("Q {q}:");
        for mut hit in index.search(q, 50)? {
            // The commit number is history, not the answer's content.
            hit.commit = 0;
            answer.push_str(&hit.json());
        }
        answers.push(answer);
    }
    Ok(Observed {
        listing,
        records,
        dump,
        answers,
    })
}
fn fresh(data: &Data) -> Observed {
    let d = Arc::new(MemoryDisk::new());
    run(d.clone(), data).unwrap();
    observe(&d).unwrap()
}
#[test]
fn every_commit_is_a_kill_point() {
    let folders = [folder(0), folder(1), folder(2)];
    let want = folders.each_ref().map(fresh);
    assert_ne!(want[0], want[1]);
    assert_ne!(want[1], want[2]);
    let (mut points, mut resumes, mut failures) = (0, 0, Vec::new());
    for phase in 0..2 {
        let base = Arc::new(MemoryDisk::new());
        if phase == 1 {
            run(base.clone(), &folders[0]).unwrap();
        }
        let snap = Arc::new(Snap {
            inner: base.clone(),
            snaps: Mutex::new(Vec::new()),
        });
        run(snap.clone(), &folders[phase]).unwrap();
        // In particular, an early-commit fault must be invisible without interruption.
        assert_eq!(
            observe(&base).unwrap(),
            want[phase],
            "uninterrupted phase {phase}"
        );
        let snaps = std::mem::take(&mut *snap.snaps.lock().unwrap());
        assert!(!snaps.is_empty(), "phase {phase} must publish commits");
        points += snaps.len();
        for (what, state) in snaps {
            // Resume both with unchanged inputs and with changes made while stopped.
            for target in [phase, 2] {
                resumes += 1;
                let disk = Arc::new(state.fork().unwrap());
                match run(disk.clone(), &folders[target])
                    .and_then(|_| observe(&disk).map_err(|e| e.to_string()))
                {
                    Ok(got) if got == want[target] => {}
                    Ok(_) => failures.push(format!(
                        "phase {phase} {what}, folder {target}: differs from fresh"
                    )),
                    Err(e) => failures.push(format!("phase {phase} {what}, folder {target}: {e}")),
                }
            }
        }
    }
    eprintln!(
        "kill points={points} resumed runs={resumes} failures={}",
        failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
