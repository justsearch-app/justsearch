#![allow(clippy::unwrap_used, clippy::expect_used)]
use jsr_store::{
    Kind, Options, Reader, Writer,
    disk::{Disk, Entry, Hold, Stats},
    memory::{Fault, MemoryDisk},
};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, mpsc},
    thread,
};

type Result = jsr_store::Result<()>;
type Files = Vec<(String, String, u64)>;

fn fixture() -> jsr_store::Result<(Arc<MemoryDisk>, Vec<u8>, Vec<u8>)> {
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), Options::small())?;
    let record = |fingerprint| {
        jsr_record::encode(
            &jsr_record::Key {
                fingerprint: [fingerprint; 32],
                kind: "unknown",
                form: 1,
                given: b"",
                maker: b"rewrite-check",
                bounds: b"",
            },
            &[],
        )
    };
    let kept = record(1)?;
    let removed = record(2)?;
    let removed_key = jsr_record::Record::read(&removed, 4096, None)?.key.to_vec();
    w.put(b"same", b"earlier")?;
    w.put(b"deleted", b"should disappear")?;
    w.add_record(&kept)?;
    w.add_record(&removed)?;
    w.add_piece("kept", b"piece bytes")?;
    w.commit()?;
    w.put(b"same", b"latest")?;
    w.delete(b"deleted")?;
    w.remove_record(&removed_key)?;
    w.commit()?;
    drop(w);
    Ok((disk, kept, removed_key))
}

fn answers(r: &Reader, kept: &[u8], removed_key: &[u8]) -> Result {
    r.check()?;
    assert_eq!(r.get(b"same")?, Some(b"latest".to_vec()));
    assert_eq!(r.get(b"deleted")?, None);
    assert_eq!(
        r.range(None, None, 99)?,
        [(b"same".to_vec(), b"latest".to_vec())]
    );
    let key = jsr_record::Record::read(kept, 4096, None)?.key;
    assert_eq!(r.record(key)?.as_deref(), Some(kept));
    assert_eq!(r.record(removed_key)?, None);
    assert_eq!(r.record_keys(b"")?, [key.to_vec()]);
    assert_eq!(r.piece("kept", 0, 11)?, Some(b"piece bytes".to_vec()));
    Ok(())
}

fn clean_runs(r: &Reader, old: &Files) -> Result {
    let runs = r.levels()?;
    assert!(!runs.is_empty(), "fixture's live table disappeared");
    assert!(
        runs.iter().all(|run| run.0 == runs[0].0),
        "different levels"
    );
    assert!(
        runs.iter()
            .all(|run| old.iter().all(|file| file.1 != run.1)),
        "rewrite retains an earlier run"
    );
    assert!(
        runs.iter().all(|run| run.4 == 0),
        "rewrite retains a deletion"
    );
    assert_eq!(runs.iter().map(|run| run.3).sum::<u64>(), 2);
    r.check()
}

fn assert_clean(disk: &MemoryDisk, r: &Reader) -> Result {
    let n = r.commit_number();
    let wanted = r.files()?.into_iter().map(|(_, name, _)| name).chain([
        format!("pin-{n:020}"),
        "justsearch-index".into(),
        "writer-lock".into(),
    ]);
    let actual = disk.list()?.into_iter().map(|entry| entry.name);
    assert_eq!(actual.collect::<BTreeSet<_>>(), wanted.collect());
    Ok(())
}

#[test]
fn rewrite_replaces_all_old_runs() -> Result {
    let rewrite: fn(&mut Writer) -> jsr_store::Result<jsr_store::Upkeep> = Writer::rewrite_table;
    let (disk, kept, removed) = fixture()?;
    let mut w = Writer::open(disk.clone(), Options::small())?;
    let old = w.reader().files()?;
    assert!(old.iter().filter(|f| f.0 == "run").count() >= 2);
    let n = w.commit_number();
    let report = rewrite(&mut w)?;
    assert_eq!(
        (report.commit, report.step, report.more),
        (n + 1, "rewrite", false)
    );
    clean_runs(w.reader(), &old)?;
    answers(w.reader(), &kept, &removed)?;
    assert_clean(&disk, w.reader())
}

#[test]
fn rewrite_drops_all_deletions() -> Result {
    let (disk, kept, removed) = fixture()?;
    let mut w = Writer::open(disk, Options::small())?;
    let old = w.reader().levels()?;
    assert!(old.iter().map(|run| run.4).sum::<u64>() >= 2);
    w.rewrite_table()?;
    let runs = w.reader().levels()?;
    assert!(
        runs.iter().all(|run| run.4 == 0),
        "rewrite retained a tombstone"
    );
    assert_eq!(runs.iter().map(|run| run.3).sum::<u64>(), 2);
    answers(w.reader(), &kept, &removed)
}

#[test]
fn rewrite_checks_every_call_and_recovers_from_every_stop() -> Result {
    let (base, kept, removed) = fixture()?;
    let options = Options::small();
    let probe = Arc::new(base.fork()?);
    let mut w = Writer::open(probe.clone(), options.clone())?;
    let old_number = w.commit_number();
    let old = w.reader().files()?;
    probe.arm(usize::MAX, Fault::Stop)?;
    let report = w.rewrite_table()?;
    let trace = probe.trace()?;
    let new = w.reader().files()?;
    let new_number = report.commit;
    assert_eq!(new_number, old_number + 1);
    assert!(trace.contains(&"link"));
    clean_runs(w.reader(), &old)?;
    let manifest = |disk: &MemoryDisk, number| {
        let name = format!("commit-{number:020}");
        disk.read(&name, 0, disk.length(&name)? as usize)
    };
    let old_list = manifest(&base, old_number)?;
    let new_list = manifest(&probe, new_number)?;
    drop(w);
    let mut old_states = 0;
    let mut new_states = 0;
    for (at, kind) in trace.iter().enumerate() {
        let stopped = Arc::new(base.fork()?);
        let mut w = Writer::open(stopped.clone(), options.clone())?;
        stopped.arm(at, Fault::Stop)?;
        let _acknowledgment = w.rewrite_table();
        assert_eq!(
            stopped.trace()?.get(at),
            Some(kind),
            "stop did not reach {at} {kind}"
        );
        drop(w);
        for state in 0..stopped.crash_states()? {
            let disk = Arc::new(stopped.fork()?);
            disk.crash_state(state)?;
            let context = format!("call {at} {kind}, crash state {state}");
            let r = Reader::open(disk.clone(), options.clone()).expect(&context);
            answers(&r, &kept, &removed).expect(&context);
            let n = r.commit_number();
            if n == old_number {
                assert_eq!(r.files()?, old, "{context}");
                assert_eq!(manifest(&disk, n)?, old_list, "{context}");
                old_states += 1;
            } else {
                assert_eq!(n, new_number, "{context}");
                assert_eq!(r.files()?, new, "{context}");
                assert_eq!(manifest(&disk, n)?, new_list, "{context}");
                new_states += 1;
            }
            let previous = r.files()?;
            drop(r);
            let mut w = Writer::open(disk.clone(), options.clone()).expect(&context);
            assert_clean(&disk, w.reader()).expect(&context);
            let retry = w.rewrite_table().expect(&context);
            assert_eq!(
                (retry.commit, retry.step, retry.more),
                (n + 1, "rewrite", false)
            );
            clean_runs(w.reader(), &previous).expect(&context);
            answers(w.reader(), &kept, &removed).expect(&context);
            assert_clean(&disk, w.reader()).expect(&context);
        }
    }
    assert!(
        old_states > 0 && new_states > 0,
        "both sides of publication must be reached"
    );
    println!(
        "checked rewrite calls={} crash states old={old_states} new={new_states}",
        trace.len()
    );
    Ok(())
}

#[test]
fn rewrite_write_flush_and_full_failures_disable_writer() -> Result {
    let (base, kept, removed) = fixture()?;
    let options = Options::small();
    let probe = Arc::new(base.fork()?);
    let mut w = Writer::open(probe.clone(), options.clone())?;
    let n = w.commit_number();
    probe.arm(usize::MAX, Fault::Stop)?;
    w.rewrite_table()?;
    let trace = probe.trace()?;
    drop(w);
    for (fault, operations, expected) in [
        (Fault::Write, &["create", "append"][..], Kind::Io),
        (Fault::Flush, &["flush", "flush-dir"][..], Kind::Io),
        (Fault::Full, &["create", "append", "link"][..], Kind::Full),
    ] {
        let mut trials = 0;
        for (at, kind) in trace
            .iter()
            .enumerate()
            .filter(|(_, kind)| operations.contains(kind))
        {
            let disk = Arc::new(base.fork()?);
            let mut w = Writer::open(disk.clone(), options.clone())?;
            disk.arm(at, fault)?;
            let context = format!("{fault:?} at {at} {kind}");
            assert_eq!(
                w.rewrite_table().expect_err(&context).kind,
                expected,
                "{context}"
            );
            let before = disk.trace()?;
            assert!(w.put(b"unfinished", b"forbidden").is_err(), "{context}");
            assert!(w.commit().is_err(), "{context}");
            assert!(w.upkeep().is_err(), "{context}");
            assert!(w.rewrite_table().is_err(), "{context}");
            assert!(w.reader().get(b"same").is_err(), "{context}");
            assert_eq!(
                disk.trace()?,
                before,
                "{context}: disabled writer accessed disk"
            );
            drop(w);
            let r = Reader::open(Arc::new(disk.fork()?), options.clone()).expect(&context);
            assert!([n, n + 1].contains(&r.commit_number()), "{context}");
            answers(&r, &kept, &removed).expect(&context);
            trials += 1;
        }
        assert!(trials > 0, "no injection sites for {fault:?}");
        println!("rewrite {fault:?}: {trials} sites");
    }
    Ok(())
}

#[test]
fn rewrite_bounds_leave_the_commit_unchanged() -> Result {
    let base = Arc::new(MemoryDisk::new());
    let options = Options {
        table_file_bytes: 64 * 1024,
        ..Options::small()
    };
    let mut w = Writer::open(base.clone(), options.clone())?;
    for k in 0_u8..24 {
        w.put(&[k], &[k; 380])?;
    }
    w.add_piece("fixed", b"piece")?;
    let n = w.commit()?;
    let old_files = w.reader().files()?;
    let old_answers = w.reader().range(None, None, usize::MAX)?;
    let old_list = format!("commit-{n:020}");
    let length = base.length(&old_list)? as usize;
    let bytes = base.read(&old_list, 0, length)?;
    assert_eq!(w.reader().levels()?.len(), 1);
    drop(w);
    let small = Options {
        table_file_bytes: 1024,
        ..options
    };
    let probe = Arc::new(base.fork()?);
    let mut w = Writer::open(probe, small.clone())?;
    let output = w.rewrite_table()?;
    assert!(
        output.outputs >= 2,
        "unbounded control must exceed the two new limits"
    );
    let new_list_length = w
        .reader()
        .files()?
        .into_iter()
        .find(|f| f.0 == "commit")
        .unwrap()
        .2;
    assert!(
        new_list_length > length as u64,
        "unbounded control must exceed old list length"
    );
    for (limits, message) in [
        (
            Options {
                max_files: 2,
                ..small.clone()
            },
            "too many store files",
        ),
        (
            Options {
                max_manifest_bytes: length,
                ..small
            },
            "commit list exceeds bound",
        ),
    ] {
        let disk = Arc::new(base.fork()?);
        let mut w = Writer::open(disk.clone(), limits.clone())?;
        assert_eq!(w.commit_number(), n);
        let error = w.rewrite_table().expect_err(message);
        assert_eq!(error.kind, Kind::Usage);
        assert_eq!(error.message, message);
        assert!(w.commit().is_err());
        drop(w);
        let w = Writer::open(disk.clone(), limits)?;
        assert_eq!(w.commit_number(), n);
        assert_eq!(disk.read(&old_list, 0, length)?, bytes);
        assert_eq!(w.reader().files()?, old_files);
        assert_eq!(w.reader().range(None, None, usize::MAX)?, old_answers);
        w.reader().check()?;
        assert_clean(&disk, w.reader())?;
    }
    Ok(())
}

/// Hold the writer inside the existing publication call while the pinned reader reads.
struct PublishGate {
    disk: Arc<MemoryDisk>,
    published: mpsc::Sender<()>,
    resume: Mutex<mpsc::Receiver<()>>,
}

impl Disk for PublishGate {
    fn prepare(&self) -> Result {
        self.disk.prepare()
    }
    fn list(&self) -> jsr_store::Result<Vec<Entry>> {
        self.disk.list()
    }
    fn length(&self, name: &str) -> jsr_store::Result<u64> {
        self.disk.length(name)
    }
    fn read(&self, name: &str, offset: u64, length: usize) -> jsr_store::Result<Vec<u8>> {
        self.disk.read(name, offset, length)
    }
    fn create(&self, name: &str, bytes: &[u8]) -> Result {
        self.disk.create(name, bytes)
    }
    fn create_held(&self, name: &str, bytes: &[u8]) -> jsr_store::Result<Box<dyn Hold>> {
        self.disk.create_held(name, bytes)
    }
    fn append(&self, name: &str, bytes: &[u8]) -> Result {
        self.disk.append(name, bytes)
    }
    fn link(&self, source: &str, name: &str) -> Result {
        self.disk.link(source, name)?;
        if name.starts_with("commit-") && !name.ends_with(".new") {
            self.published.send(()).unwrap();
            let _ = self.resume.lock().unwrap().recv();
        }
        Ok(())
    }
    fn flush(&self, name: &str) -> Result {
        self.disk.flush(name)
    }
    fn flush_dir(&self) -> Result {
        self.disk.flush_dir()
    }
    fn remove(&self, name: &str) -> Result {
        self.disk.remove(name)
    }
    fn lock(&self, name: &str, shared: bool) -> jsr_store::Result<Option<Box<dyn Hold>>> {
        self.disk.lock(name, shared)
    }
    fn stats(&self) -> jsr_store::Result<Stats> {
        self.disk.stats()
    }
}

#[test]
fn rewrite_pinned_reader_during_publication() -> Result {
    let (disk, kept, removed) = fixture()?;
    let options = Options::small();
    let held = Reader::open(disk.clone(), options.clone())?;
    let old = held.files()?;
    let n = held.commit_number();
    thread::scope(|scope| -> Result {
        let (notify, published) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        let gate = Arc::new(PublishGate {
            disk: disk.clone(),
            published: notify,
            resume: Mutex::new(wait),
        });
        let writer = scope.spawn(move || -> Result {
            let mut w = Writer::open(gate, options.clone())?;
            let report = w.rewrite_table()?;
            assert_eq!(report.commit, n + 1);
            Ok(())
        });
        // On an unexpected early result, the writer drops the only sender.
        published.recv().expect("rewrite never linked its commit");
        assert_eq!(held.commit_number(), n);
        assert_eq!(held.files()?, old);
        answers(&held, &kept, &removed)?;
        resume.send(()).unwrap();
        drop(resume);
        writer.join().unwrap()
    })?;
    assert_eq!(held.commit_number(), n);
    assert_eq!(held.files()?, old);
    answers(&held, &kept, &removed)?;
    let mut w = Writer::open(disk.clone(), Options::small())?;
    clean_runs(w.reader(), &old)?;
    assert!(
        old.iter()
            .filter(|f| f.0 == "run")
            .all(|f| disk.length(&f.1).is_ok())
    );
    drop(held);
    w.upkeep()?;
    assert!(
        old.iter()
            .filter(|f| f.0 == "run")
            .all(|f| disk.length(&f.1).is_err_and(|e| e.kind == Kind::Gone))
    );
    answers(w.reader(), &kept, &removed)?;
    assert_clean(&disk, w.reader())
}
