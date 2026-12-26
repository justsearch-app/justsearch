//! Helpers at the same time, with a reader of the test's own in the helper's place: how many
//! run at once, the order results are taken in, and that a run is the same for every number of
//! helpers. No assertion looks at a clock; where a reader waits, it waits for a notice.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_engine::{
    Bounds, Engine, FolderSource, Index, Options, Place, Result,
    helper::{Answer, HelperResult, Readers},
};
use jsr_store::memory::MemoryDisk;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, UNIX_EPOCH},
};

struct Tmp(PathBuf);
impl Tmp {
    fn new(tag: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("jsr-helpers-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p.canonicalize().unwrap())
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// A file with a fixed time, so that what a run stores does not depend on when it ran.
fn put(dir: &Path, name: &str, text: &str, seconds: u64) {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}
fn full(file: &mut File) -> Result<HelperResult> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_string(&mut text)?;
    Ok(HelperResult::Answer(Answer {
        parts: vec![
            ("outcome".into(), b"full".to_vec()),
            ("text".into(), text.into_bytes()),
        ],
    }))
}
fn options(helpers: usize) -> Options {
    Options {
        helpers,
        now: Some(10_000_000_000),
        ..Options::default()
    }
}
fn index(d: &Arc<MemoryDisk>) -> Index {
    Index::reader(jsr_store::Reader::open(d.clone(), Options::default().store()).unwrap()).unwrap()
}
/// Every place by its path: its outcome and its two counts of failed readings.
fn places(ix: &Index) -> BTreeMap<String, (String, u64, u64)> {
    ix.reader
        .range(Some(b"p"), Some(b"q"), 1000)
        .unwrap()
        .into_iter()
        .map(|(k, v)| {
            let p = Place::decode(&v).unwrap();
            (
                String::from_utf8_lossy(&k[10..]).into_owned(),
                (p.outcome, p.tries, p.deaths),
            )
        })
        .collect()
}

#[derive(Default)]
struct State {
    active: usize,
    most: usize,
    open: bool,
    waiting_for: Option<usize>,
    delivered: Vec<Vec<u8>>,
    calls: BTreeMap<Vec<u8>, usize>,
}
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}
impl Shared {
    fn noted(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap());
        self.changed.notify_all();
    }
}

/// Every reading waits until as many run at once as can, or until the run waits for a result
/// while all started readings are inside this reader: then no further one can start.
struct Overlap {
    shared: Shared,
    target: usize,
}
impl Readers for Overlap {
    fn read(&self, _: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
        let mut s = self.shared.state.lock().unwrap();
        s.active += 1;
        s.most = s.most.max(s.active);
        self.shared.changed.notify_all();
        while !(s.open || s.most >= self.target || s.waiting_for == Some(s.active)) {
            s = self.shared.changed.wait(s).unwrap();
        }
        s.open = true;
        s.active -= 1;
        self.shared.changed.notify_all();
        drop(s);
        full(file)
    }
    fn waiting(&self, in_flight: usize) {
        self.shared.noted(|s| s.waiting_for = Some(in_flight));
    }
}
#[test]
fn as_many_helpers_run_at_once_as_the_bound_allows() {
    for helpers in [1, 2, 4, 8] {
        let tmp = Tmp::new(&format!("overlap-{helpers}"));
        for n in 0..6 {
            put(
                &tmp.0,
                &format!("{n}.txt"),
                &format!("words of file {n}"),
                1,
            );
        }
        let disk = Arc::new(MemoryDisk::new());
        let mut e = Engine::on_disk(disk.clone(), options(helpers)).unwrap();
        let readers = Arc::new(Overlap {
            shared: Shared::default(),
            target: helpers.min(6),
        });
        e.readers = readers.clone();
        e.run(
            std::slice::from_ref(&tmp.0),
            &FolderSource,
            &mut std::io::sink(),
        )
        .unwrap();
        assert_eq!(e.readers_run, 6);
        assert_eq!(
            readers.shared.state.lock().unwrap().most,
            helpers.min(6),
            "with --helpers {helpers} and six files to read"
        );
        assert_eq!(index(&disk).search("words", 10).unwrap().len(), 6);
    }
}

/// The first file's reading ends only after the second one's result is there.
struct SecondFirst(Shared);
impl Readers for SecondFirst {
    fn read(&self, path: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
        if path == b"a.txt" {
            let mut s = self.0.state.lock().unwrap();
            // Without the second reading in flight there is nothing to wait for.
            while !(s.delivered.iter().any(|p| p == b"b.txt") || s.waiting_for == Some(1)) {
                s = self.0.changed.wait(s).unwrap();
            }
        }
        full(file)
    }
    fn delivered(&self, path: &[u8]) {
        self.0.noted(|s| s.delivered.push(path.to_vec()));
    }
    fn waiting(&self, in_flight: usize) {
        self.0.noted(|s| s.waiting_for = Some(in_flight));
    }
}
/// At every commit of a run: which of the two files' words are found.
struct Commits {
    disk: Arc<MemoryDisk>,
    seen: Vec<(bool, bool)>,
}
impl Write for Commits {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.starts_with(b"committed") {
            let ix = index(&self.disk);
            let found = |word| !ix.search(word, 10).unwrap().is_empty();
            self.seen.push((found("firstword"), found("secondword")));
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[test]
fn results_are_taken_in_the_order_of_the_list() {
    let tmp = Tmp::new("order");
    put(&tmp.0, "a.txt", "firstword", 1);
    put(&tmp.0, "b.txt", "secondword", 1);
    let disk = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        disk.clone(),
        Options {
            commit_every: 1,
            ..options(2)
        },
    )
    .unwrap();
    e.readers = Arc::new(SecondFirst(Shared::default()));
    let mut out = Commits {
        disk: disk.clone(),
        seen: Vec::new(),
    };
    e.run(std::slice::from_ref(&tmp.0), &FolderSource, &mut out)
        .unwrap();
    // The second file's result arrived first; its words are committed after the first file's.
    assert!(out.seen.contains(&(true, false)), "{:?}", out.seen);
    assert!(!out.seen.contains(&(false, true)), "{:?}", out.seen);
    assert_eq!(out.seen.last(), Some(&(true, true)));
}

/// Readers that fail in each way, by the file's name and by how often it was asked for.
struct Scripted {
    root: PathBuf,
    shared: Shared,
}
impl Readers for Scripted {
    fn read(&self, path: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
        let call = {
            let mut s = self.shared.state.lock().unwrap();
            let n = s.calls.entry(path.to_vec()).or_default();
            *n += 1;
            *n
        };
        let name = String::from_utf8_lossy(path).into_owned();
        match (name.as_str(), call) {
            ("03-slow.txt", _) => Ok(HelperResult::Timeout),
            ("04-dies.txt", 1) => Ok(HelperResult::Died),
            ("05-moves.txt", 1) => {
                // The file changes while it is read: by a byte, and to a fixed time.
                let answer = full(file);
                put(&self.root, &name, "moving words!", 2);
                answer
            }
            ("06-unread.txt", 1) => Ok(HelperResult::Unread("the disk said no".into())),
            _ => full(file),
        }
    }
}
/// Everything a run leaves that can be told from outside or from the list.
#[derive(Debug, PartialEq)]
struct Course {
    runs: Vec<(String, String, u64)>,
    listing: String,
    dump: String,
    answers: Vec<Vec<(String, f64)>>,
    places: BTreeMap<String, (String, u64, u64)>,
}
fn course(helpers: usize) -> Course {
    let tmp = Tmp::new("same");
    for (name, text) in [
        ("01-plain.txt", "plain words"),
        ("02-twin.txt", "twin words"),
        ("03-slow.txt", "slow words"),
        ("04-dies.txt", "dying words"),
        ("05-moves.txt", "moving words"),
        ("06-unread.txt", "unread words"),
        ("07-twin.txt", "twin words"),
        ("08-last.txt", "last words"),
    ] {
        put(&tmp.0, name, text, 1);
    }
    let disk = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        disk.clone(),
        Options {
            commit_every: 2,
            ..options(helpers)
        },
    )
    .unwrap();
    e.readers = Arc::new(Scripted {
        root: tmp.0.clone(),
        shared: Shared::default(),
    });
    let mut runs = Vec::new();
    for _ in 0..3 {
        let mut out = Vec::new();
        let report = e
            .run(std::slice::from_ref(&tmp.0), &FolderSource, &mut out)
            .unwrap();
        runs.push((report, String::from_utf8(out).unwrap(), e.readers_run));
    }
    let ix = index(&disk);
    ix.check().unwrap();
    let (mut listing, mut dump) = (Vec::new(), Vec::new());
    ix.list(&mut listing).unwrap();
    ix.dump(&mut dump).unwrap();
    let answers = ["words", "twin", "moving", "slow", "\"dying words\""]
        .iter()
        .map(|q| {
            let hits = ix.search(q, 10).unwrap();
            hits.into_iter().map(|h| (h.path, h.score)).collect()
        })
        .collect();
    Course {
        runs,
        listing: String::from_utf8(listing).unwrap(),
        dump: String::from_utf8(dump).unwrap(),
        answers,
        places: places(&ix),
    }
}
#[test]
fn a_run_is_the_same_for_every_number_of_helpers() {
    let one = course(1);
    // What the course is, said once: the twins are read once, the slow file runs out of time
    // three times, the dying one dies once and is read at the next run, the moving one waits
    // and is read at the next run, the unread one is read at the next run.
    assert_eq!(
        one.runs[0].2, 7,
        "readings of the first run: {:?}",
        one.runs
    );
    assert_eq!(
        one.places["03-slow.txt"],
        ("failed time bound".into(), 3, 0)
    );
    assert_eq!(one.places["04-dies.txt"], ("full".into(), 0, 1));
    assert_eq!(one.places["05-moves.txt"].0, "full");
    assert_eq!(one.places["06-unread.txt"], ("full".into(), 0, 0));
    assert_eq!(one.answers[1].len(), 2);
    assert_eq!(one.answers[2].len(), 1);
    for helpers in [2, 4, 8] {
        assert_eq!(course(helpers), one, "with --helpers {helpers}");
    }
}

/// A file that cannot be read at any run is tried at every run, and a run in which nothing
/// else changed commits nothing and prints nothing.
#[test]
fn a_file_that_can_never_be_read_makes_no_commit_by_itself() {
    struct Never;
    impl Readers for Never {
        fn read(&self, path: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
            if path == b"a.txt" {
                return Ok(HelperResult::Unread("input/output error".into()));
            }
            full(file)
        }
    }
    let tmp = Tmp::new("never");
    put(&tmp.0, "a.txt", "never read", 1);
    put(&tmp.0, "b.txt", "read at once", 1);
    let disk = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(disk.clone(), options(1)).unwrap();
    e.readers = Arc::new(Never);
    let run = |e: &mut Engine| {
        let mut out = Vec::new();
        e.run(std::slice::from_ref(&tmp.0), &FolderSource, &mut out)
            .unwrap();
        String::from_utf8(out).unwrap()
    };
    assert!(run(&mut e).contains("committed"));
    let commit = e.writer.commit_number();
    for round in 1..=3 {
        assert_eq!(run(&mut e), "", "run {round} printed");
        assert_eq!(e.writer.commit_number(), commit, "run {round} committed");
        assert_eq!(e.readers_run, 1, "run {round} did not try the file again");
    }
    let at = places(&index(&disk));
    assert_eq!(at["a.txt"].0, "unopened reading: input/output error");
    assert_eq!(at["b.txt"].0, "full");
}

/// A reading that could not get the file's bytes keeps nothing: the place says so and is read
/// again, and another file of the same content is read as if the first had not been tried.
#[test]
fn a_reading_that_could_not_get_the_bytes_keeps_nothing() {
    struct Once(Shared);
    impl Readers for Once {
        fn read(&self, path: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
            let mut first = false;
            self.0.noted(|s| {
                let n = s.calls.entry(path.to_vec()).or_default();
                *n += 1;
                first = *n == 1;
            });
            if path == b"a.txt" && first {
                return Ok(HelperResult::Unread("input/output error".into()));
            }
            full(file)
        }
    }
    let tmp = Tmp::new("unread");
    put(&tmp.0, "a.txt", "shared content", 1);
    put(&tmp.0, "b.txt", "shared content", 1);
    let disk = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(disk.clone(), options(1)).unwrap();
    e.readers = Arc::new(Once(Shared::default()));
    let run = |e: &mut Engine| {
        e.run(
            std::slice::from_ref(&tmp.0),
            &FolderSource,
            &mut std::io::sink(),
        )
        .unwrap()
    };
    run(&mut e);
    let ix = index(&disk);
    let at = places(&ix);
    assert_eq!(
        at["a.txt"].0, "unopened reading: input/output error",
        "{at:?}"
    );
    assert_eq!(at["b.txt"].0, "full");
    assert_eq!(e.readers_run, 2);
    // One record: the full reading. Nothing says "failed" for this content.
    let keys = ix.reader.record_keys(b"").unwrap();
    assert_eq!(keys.len(), 1);
    let mut dump = Vec::new();
    ix.dump(&mut dump).unwrap();
    assert!(!String::from_utf8(dump).unwrap().contains("failed io"));
    run(&mut e);
    assert_eq!(e.readers_run, 0, "the record of the copy serves");
    assert_eq!(places(&index(&disk))["a.txt"].0, "full");
    index(&disk).check().unwrap();
}

/// A file that changes while it is read leaves no record: nothing is stored that the counts
/// of records do not know, and the next run reads it as any other file.
#[test]
fn a_file_changed_while_read_leaves_no_record() {
    struct Moves(PathBuf, Shared);
    impl Readers for Moves {
        fn read(&self, path: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
            let mut first = false;
            self.1.noted(|s| {
                let n = s.calls.entry(path.to_vec()).or_default();
                *n += 1;
                first = *n == 1;
            });
            let answer = full(file);
            if first {
                put(&self.0, "a.txt", "changed content!", 2);
            }
            answer
        }
    }
    let tmp = Tmp::new("moves");
    put(&tmp.0, "a.txt", "first content", 1);
    let disk = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(disk.clone(), options(1)).unwrap();
    e.readers = Arc::new(Moves(tmp.0.clone(), Shared::default()));
    let run = |e: &mut Engine| {
        e.run(
            std::slice::from_ref(&tmp.0),
            &FolderSource,
            &mut std::io::sink(),
        )
        .unwrap()
    };
    run(&mut e);
    let ix = index(&disk);
    assert_eq!(places(&ix)["a.txt"].0, "waiting");
    assert!(
        ix.reader.record_keys(b"").unwrap().is_empty(),
        "a record was stored for a reading that was not admitted"
    );
    assert_eq!((e.summary.held_records, e.summary.held_bytes), (0, 0));
    drop(ix);
    // A writer opened anew goes on from what is stored.
    drop(e);
    let mut e = Engine::on_disk(disk.clone(), options(1)).unwrap();
    e.readers = Arc::new(Moves(
        tmp.0.clone(),
        Shared {
            state: Mutex::new(State {
                calls: [(b"a.txt".to_vec(), 1)].into_iter().collect(),
                ..State::default()
            }),
            changed: Condvar::new(),
        },
    ));
    run(&mut e);
    let ix = index(&disk);
    assert_eq!(places(&ix)["a.txt"].0, "full");
    assert_eq!(ix.search("changed", 10).unwrap().len(), 1);
    assert_eq!(ix.reader.record_keys(b"").unwrap().len(), 1);
    drop(ix);
    assert_eq!(e.forget().unwrap().0, 0);
    index(&disk).check().unwrap();
}

/// One reading that ran out of time and one whose helper died make neither lasting.
#[test]
fn deaths_and_time_outs_are_counted_apart() {
    struct Sequence(Shared);
    impl Readers for Sequence {
        fn read(&self, path: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
            let mut call = 0;
            self.0.noted(|s| {
                let n = s.calls.entry(path.to_vec()).or_default();
                *n += 1;
                call = *n;
            });
            match call {
                1 => Ok(HelperResult::Timeout),
                2 => Ok(HelperResult::Died),
                3 => Ok(HelperResult::Timeout),
                4 => Ok(HelperResult::Died),
                _ => full(file),
            }
        }
    }
    let tmp = Tmp::new("apart");
    put(&tmp.0, "a.txt", "content", 1);
    let disk = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(disk.clone(), options(1)).unwrap();
    e.readers = Arc::new(Sequence(Shared::default()));
    let mut seen = Vec::new();
    for _ in 0..4 {
        e.run(
            std::slice::from_ref(&tmp.0),
            &FolderSource,
            &mut std::io::sink(),
        )
        .unwrap();
        seen.push(places(&index(&disk))["a.txt"].clone());
    }
    assert_eq!(
        seen,
        [
            ("waiting".into(), 1, 0),
            ("waiting".into(), 1, 1),
            ("waiting".into(), 2, 1),
            ("died".into(), 2, 2),
        ]
    );
}

/// A helper started late has its whole time: the bound counts from its own start. The first
/// file's helper never answers and is ended at the bound; the second answers at once.
#[test]
fn each_helpers_time_counts_from_its_own_start() {
    let tmp = Tmp::new("time");
    put(&tmp.0, "1-hang.txt", "hang", 1);
    put(&tmp.0, "2-quick.txt", "quick words", 1);
    let code = "import sys,struct,time\nd=sys.stdin.buffer.read()\nif d.startswith(b'hang'): time.sleep(60)\nfor n,v in [(b'outcome',b'full'),(b'text',d)]: sys.stdout.buffer.write(bytes([len(n)])+n+struct.pack('<Q',len(v))+v)";
    let disk = Arc::new(MemoryDisk::new());
    let mut o = options(1);
    o.bounds.ms = 1500;
    let mut e = Engine::on_disk(disk.clone(), o).unwrap();
    e.readers = Arc::new(jsr_engine::helper::HelperCommand(vec![
        "python3".into(),
        "-c".into(),
        code.into(),
    ]));
    e.run(
        std::slice::from_ref(&tmp.0),
        &FolderSource,
        &mut std::io::sink(),
    )
    .unwrap();
    let at = places(&index(&disk));
    assert_eq!(at["1-hang.txt"], ("waiting".into(), 1, 0));
    assert_eq!(at["2-quick.txt"].0, "full", "{at:?}");
}

#[test]
fn a_file_is_opened_only_when_a_helper_is_free() {
    /// The first file's reading waits until the run waits for it, then changes the second
    /// file: with one helper the second file has not been looked at by then.
    struct ChangesNext(PathBuf, Shared);
    impl Readers for ChangesNext {
        fn read(&self, path: &[u8], file: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
            if path == b"a.txt" {
                let mut s = self.1.state.lock().unwrap();
                while s.waiting_for != Some(1) {
                    s = self.1.changed.wait(s).unwrap();
                }
                drop(s);
                put(&self.0, "b.txt", "laterword", 2);
            }
            full(file)
        }
        fn waiting(&self, in_flight: usize) {
            self.1.noted(|s| s.waiting_for = Some(in_flight));
        }
    }
    let tmp = Tmp::new("free");
    put(&tmp.0, "a.txt", "firstword", 1);
    put(&tmp.0, "b.txt", "earlyword", 1);
    let disk = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(disk.clone(), options(1)).unwrap();
    e.readers = Arc::new(ChangesNext(tmp.0.clone(), Shared::default()));
    e.run(
        std::slice::from_ref(&tmp.0),
        &FolderSource,
        &mut std::io::sink(),
    )
    .unwrap();
    // The second file is looked at after the first one's result: it differs from what the
    // walk saw, so it waits for the next run and no reading is spent on it. Opened ahead, it
    // would have been fingerprinted and read, and the reading thrown away.
    let ix = index(&disk);
    assert_eq!(ix.search("firstword", 10).unwrap().len(), 1);
    assert_eq!(places(&ix)["b.txt"].0, "waiting");
    assert_eq!(
        (e.fingerprinted, e.readers_run),
        (1, 1),
        "the second file was opened before a helper was free"
    );
}

/// Keep the real disk's duplicate creation handle open after the writer lock is handed out.
/// This is a deterministic stand-in for an inherited duplicate while a child starts: the
/// actual lock and its hold come from RealDisk, and all writes and flushes still reach disk.
#[cfg(target_os = "linux")]
struct RetainedWriter {
    disk: jsr_store::disk::RealDisk,
    root: PathBuf,
    hold: Mutex<Option<Box<dyn jsr_store::disk::Hold>>>,
}
#[cfg(target_os = "linux")]
impl jsr_store::disk::Disk for RetainedWriter {
    fn prepare(&self) -> jsr_store::Result<()> {
        self.disk.prepare()
    }
    fn list(&self) -> jsr_store::Result<Vec<jsr_store::disk::Entry>> {
        self.disk.list()
    }
    fn length(&self, n: &str) -> jsr_store::Result<u64> {
        self.disk.length(n)
    }
    fn read(&self, n: &str, o: u64, l: usize) -> jsr_store::Result<Vec<u8>> {
        self.disk.read(n, o, l)
    }
    fn create(&self, n: &str, b: &[u8]) -> jsr_store::Result<()> {
        if n == "writer-lock" {
            *self.hold.lock().unwrap() = Some(self.disk.create_held(n, b)?);
            Ok(())
        } else {
            self.disk.create(n, b)
        }
    }
    fn create_held(&self, n: &str, b: &[u8]) -> jsr_store::Result<Box<dyn jsr_store::disk::Hold>> {
        self.disk.create_held(n, b)
    }
    fn append(&self, n: &str, b: &[u8]) -> jsr_store::Result<()> {
        self.disk.append(n, b)
    }
    fn link(&self, from: &str, n: &str) -> jsr_store::Result<()> {
        self.disk.link(from, n)
    }
    fn flush(&self, n: &str) -> jsr_store::Result<()> {
        if n == "writer-lock" {
            // Save the file, retaining RealDisk's creation handle instead of closing it.
            File::options()
                .read(true)
                .write(true)
                .open(self.root.join(n))?
                .sync_all()?;
            Ok(())
        } else {
            self.disk.flush(n)
        }
    }
    fn flush_dir(&self) -> jsr_store::Result<()> {
        self.disk.flush_dir()
    }
    fn remove(&self, n: &str) -> jsr_store::Result<()> {
        self.disk.remove(n)
    }
    fn lock(
        &self,
        n: &str,
        shared: bool,
    ) -> jsr_store::Result<Option<Box<dyn jsr_store::disk::Hold>>> {
        if n == "writer-lock" && !shared {
            let hold = self.hold.lock().unwrap().take();
            if hold.is_some() {
                return Ok(hold);
            }
        }
        self.disk.lock(n, shared)
    }
    fn stats(&self) -> jsr_store::Result<jsr_store::disk::Stats> {
        self.disk.stats()
    }
}

/// W2-S5: use the real disk and real helper processes, then reopen in this same process.
#[cfg(target_os = "linux")]
#[test]
fn a_real_helper_run_can_immediately_reopen_its_index() {
    let tmp = Tmp::new("reopen");
    let input = tmp.0.join("input");
    std::fs::create_dir(&input).unwrap();
    for n in 0..8 {
        put(&input, &format!("{n}.txt"), &format!("unique{n} words"), 1);
    }
    let index = tmp.0.join("index");
    let o = Options {
        helper: vec![
            "python3".into(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts_helper.py").into(),
            "text".into(),
            "unused".into(),
        ],
        ..options(4)
    };
    let disk = Arc::new(RetainedWriter {
        disk: jsr_store::disk::RealDisk::new(&index),
        root: index.clone(),
        hold: Mutex::new(None),
    });
    let mut engine = Engine::on_disk(disk.clone(), o.clone()).unwrap();
    engine
        .run(std::slice::from_ref(&input), &FolderSource, &mut Vec::new())
        .unwrap();
    assert_eq!(engine.readers_run, 8);
    drop(engine);
    let reopened = Engine::open(&index, o).unwrap();
    // Keep the duplicate alive throughout the second open.
    jsr_store::disk::Disk::flush(&disk.disk, "writer-lock").unwrap();
    assert_eq!(reopened.readers_run, 0);
    let view = Index::open(&index).unwrap();
    view.check().unwrap();
    assert_eq!(view.search("alpha", 10).unwrap().len(), 8);
}
