#[path = "support/crashes.rs"]
mod crashes;
use jsr_store::{
    Kind, Options, Reader, Writer,
    disk::Disk,
    memory::{Fault, MemoryDisk},
};
use std::sync::Arc;
type Result = std::result::Result<(), Box<dyn std::error::Error>>;
fn work(d: Arc<MemoryDisk>, upkeep: bool) -> jsr_store::Result<u64> {
    let mut w = Writer::open(d, Options::small())?;
    if upkeep {
        return Ok(w.upkeep()?.commit);
    }
    w.put(b"key", b"new")?;
    w.add_piece("piece", b"bytes")?;
    w.commit()
}
fn sweep(base: &MemoryDisk, upkeep: bool, old: u64, new: u64) -> Result {
    let probe = Arc::new(base.fork()?);
    work(probe.clone(), upkeep)?;
    let trace = probe.trace()?;
    let mut trials = 0;
    for (at, kind) in trace.iter().enumerate() {
        for fault in [Fault::Stop, Fault::Write, Fault::Flush, Fault::Full] {
            if fault == Fault::Write && !matches!(*kind, "create" | "append")
                || fault == Fault::Flush && !matches!(*kind, "flush" | "flush-dir")
                || fault == Fault::Full && !matches!(*kind, "create" | "append" | "link")
            {
                continue;
            }
            let stopped = Arc::new(base.fork()?);
            stopped.arm(at, fault)?;
            let result = work(stopped.clone(), upkeep);
            assert!(
                result.is_err(),
                "fault {fault:?} at {at} {kind} was not reached"
            );
            for mode in crashes::states(&stopped, &format!("recovery {at} {kind} {fault:?}"))? {
                trials += 1;
                let d = Arc::new(stopped.fork()?);
                d.crash_state(mode)?;
                let r = Reader::open(d.clone(), Options::small())
                    .map_err(|e| format!("open at {at} {kind} {fault:?} mode {mode}: {e}"))?;
                assert!([old, new].contains(&r.commit_number()));
                r.check()
                    .map_err(|e| format!("check at {at} {kind} {fault:?} mode {mode}: {e}"))?;
                if !upkeep {
                    assert_eq!(
                        r.get(b"key")?,
                        if r.commit_number() == new {
                            Some(b"new".to_vec())
                        } else if old > 0 {
                            Some(b"old".to_vec())
                        } else {
                            None
                        }
                    );
                }
                drop(r);
                let w = Writer::open(d.clone(), Options::small())?;
                w.reader().check()?;
            }
        }
    }
    eprintln!(
        "recovery sweep: upkeep={upkeep} old={old} new={new} operations={} trials={trials}",
        trace.len()
    );
    Ok(())
}
#[test]
fn all_operations_first_creation_and_commit() -> Result {
    sweep(&MemoryDisk::new(), false, 0, 1)?;
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), Options::small())?;
    w.put(b"key", b"old")?;
    w.commit()?;
    drop(w);
    sweep(&d, false, 1, 2)
}
#[test]
fn all_operations_upkeep() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), Options::small())?;
    for i in 0..4 {
        w.put(b"key", &[i])?;
        w.commit()?;
    }
    drop(w);
    sweep(&d, true, 4, 5)
}
#[test]
fn failed_writer_never_touches_disk_again() -> Result {
    for fault in [Fault::Write, Fault::Flush, Fault::Full] {
        let d = Arc::new(MemoryDisk::new());
        let mut w = Writer::open(d.clone(), Options::small())?;
        w.put(b"k", b"v")?;
        let p = Arc::new(d.fork()?);
        let mut probe = Writer::open(p.clone(), Options::small())?;
        probe.put(b"k", b"v")?;
        p.arm(usize::MAX, Fault::Stop)?;
        probe.commit()?;
        let trace = p.trace()?;
        for (at, k) in trace.iter().enumerate() {
            if fault == Fault::Write && !matches!(*k, "create" | "append")
                || fault == Fault::Flush && !matches!(*k, "flush" | "flush-dir")
                || fault == Fault::Full && !matches!(*k, "create" | "append" | "link")
            {
                continue;
            }
            let dd = Arc::new(d.fork()?);
            let mut ww = Writer::open(dd.clone(), Options::small())?;
            ww.put(b"k", b"v")?;
            dd.arm(at, fault)?;
            assert!(ww.commit().is_err());
            let before = dd.trace()?;
            assert!(ww.commit().is_err());
            assert!(ww.put(b"a", b"b").is_err());
            assert!(ww.reader().get(b"k").is_err());
            assert_eq!(before, dd.trace()?);
        }
    }
    Ok(())
}
#[test]
fn damage_and_length_bounds() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), Options::small())?;
    w.put(b"k", b"value")?;
    w.add_piece("a", b"piece")?;
    let raw = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [1; 32],
            kind: "unknown",
            form: 1,
            given: b"",
            maker: b"x",
            bounds: b"",
        },
        &[],
    )?;
    w.add_record(&raw)?;
    w.commit()?;
    drop(w);
    for e in d.list()? {
        if e.name == "justsearch-index"
            || e.name.starts_with("commit-")
            || e.name.starts_with("run-")
            || e.name.starts_with("rec-")
            || e.name.starts_with("piece-")
        {
            for cut in [false, true] {
                let dd = Arc::new(d.fork()?);
                if cut {
                    dd.fixture().truncate(&e.name, (e.length / 2) as usize)?;
                } else {
                    dd.fixture().change(&e.name, (e.length / 2) as usize)?;
                }
                let result = Reader::open(dd, Options::small()).and_then(|r| r.check());
                let kind = result.err().map(|e| e.kind);
                assert!(
                    matches!(kind, Some(Kind::Damaged | Kind::Refused)),
                    "{} {cut}: {kind:?}",
                    e.name
                );
            }
        }
    }
    Ok(())
}

// A piece-only commit has no deferred data writes under publish-before-flush.
fn four_name_commit(d: Arc<MemoryDisk>) -> jsr_store::Result<u64> {
    let mut w = Writer::open(d, Options::small())?;
    w.add_piece("four", b"bytes")?;
    w.commit()
}
#[test]
fn four_unsaved_names_at_publication() -> Result {
    let base = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(base.clone(), Options::small())?;
    assert_eq!(w.commit()?, 1);
    drop(w);
    let probe = Arc::new(base.fork()?);
    assert_eq!(four_name_commit(probe.clone())?, 2);
    let trace = probe.trace()?;
    let switch = trace
        .iter()
        .rposition(|k| *k == "link")
        .ok_or("no switch")?;
    // Inspect just before the prepublication folder flush (or the switch, when
    // that flush is planted out). Without that flush, publication adds name four.
    let before_flush = if trace[switch - 1] == "flush-dir" {
        switch - 1
    } else {
        switch
    };
    let unflushed = Arc::new(base.fork()?);
    unflushed.arm(before_flush, Fault::Stop)?;
    assert!(four_name_commit(unflushed.clone()).is_err());
    assert_eq!(
        unflushed.unsaved_changes()?,
        (3, 0),
        "piece, temporary list, pin"
    );
    let unflushed = unflushed.fork()?;
    unflushed.fixture().link(
        "commit-00000000000000000002.new",
        "commit-00000000000000000002",
    )?;
    assert_eq!(
        unflushed.unsaved_changes()?,
        (4, 0),
        "four unsaved names at the switch without its preceding flush"
    );
    assert_eq!(unflushed.crash_states()?, 16);

    let mut trials = 0;
    for (at, kind) in trace.iter().enumerate() {
        let stopped = Arc::new(base.fork()?);
        stopped.arm(at, Fault::Stop)?;
        assert!(four_name_commit(stopped.clone()).is_err());
        for state in crashes::states(&stopped, &format!("four-name stop {at} {kind}"))? {
            trials += 1;
            let d = Arc::new(stopped.fork()?);
            d.crash_state(state)?;
            let verdict = (|| -> jsr_store::Result<bool> {
                let r = Reader::open(d.clone(), Options::small())?;
                r.check()?;
                let complete = match r.commit_number() {
                    1 => r.pieces()?.is_empty(),
                    2 => {
                        r.pieces()? == vec![("four".into(), 5)]
                            && r.piece("four", 0, 5)? == Some(b"bytes".to_vec())
                    }
                    _ => false,
                };
                drop(r);
                let w = Writer::open(d, Options::small())?;
                w.reader().check()?;
                Ok(complete)
            })();
            assert!(
                matches!(verdict, Ok(true)),
                "four-name publication must recover a complete commit: stop {at} {kind}, state {state}: {verdict:?}"
            );
        }
    }
    eprintln!(
        "four-name sweep: operations={} trials={trials}",
        trace.len()
    );
    Ok(())
}
