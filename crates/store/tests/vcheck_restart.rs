//! S6, S10: restart at every call; legal pinned reader/non-default bounds.
#![allow(clippy::unwrap_used, clippy::manual_contains)]
use jsr_store::{
    Options, Reader, Writer,
    memory::{Fault, MemoryDisk},
};
use std::sync::Arc;
fn options() -> Options {
    Options {
        block_bytes: 128,
        table_file_bytes: 512,
        run_fanout: 2,
        level0_files: 2,
        cache_bytes: 1,
        ..Options::small()
    }
}
fn work(d: Arc<MemoryDisk>, phase: usize) -> jsr_store::Result<()> {
    let mut w = Writer::open(d, options())?;
    if phase == 2 {
        w.upkeep()?;
    } else {
        w.put(b"work", b"work-value")?;
        w.add_piece("piece", &[7; 600])?;
        w.commit()?;
    }
    Ok(())
}
#[test]
fn s6_restart_writes_after_every_call_of_creation_commit_upkeep() {
    let mut total = 0;
    for phase in 0..3 {
        let base = Arc::new(MemoryDisk::new());
        if phase > 0 {
            let mut w = Writer::open(base.clone(), options()).unwrap();
            for round in 0..6u8 {
                for key in 0..12u8 {
                    w.put(&[round, key], &[round; 80]).unwrap();
                }
                w.commit().unwrap();
            }
        }
        let probe = Arc::new(base.fork().unwrap());
        work(probe.clone(), phase).unwrap();
        let trace = probe.trace().unwrap();
        if phase == 2 {
            assert!(
                trace.iter().any(|x| *x == "link"),
                "fixture must exercise real upkeep"
            );
        }
        for (at, call) in trace.iter().enumerate() {
            let stopped = Arc::new(base.fork().unwrap());
            stopped.arm(at, Fault::Stop).unwrap();
            assert!(
                work(stopped.clone(), phase).is_err(),
                "phase={phase} stop={at} {call}"
            );
            // Reopen without losing unsaved state, as after killing a process (not power).
            let live = Arc::new(stopped.fork().unwrap());
            let mut w = Writer::open(live.clone(), options())
                .unwrap_or_else(|e| panic!("phase={phase} stop={at} {call}: {e}"));
            w.put(b"restart", b"new-commit").unwrap();
            let n = w.commit().unwrap();
            assert!(n > 0);
            w.reader().check().unwrap();
            drop(w);
            let r = Reader::open(live, options()).unwrap();
            assert_eq!(r.commit_number(), n);
            assert_eq!(r.get(b"restart").unwrap(), Some(b"new-commit".to_vec()));
            r.check().unwrap();
            total += 1;
        }
        eprintln!("phase {phase}: {} stop/restart/write courses", trace.len());
    }
    eprintln!("total restart courses={total}");
}
#[test]
fn s10_pinned_old_reader_and_nondefault_bounds_are_legal() {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options()).unwrap();
    w.put(b"key", b"old").unwrap();
    w.commit().unwrap();
    let old = Reader::open(d.clone(), options()).unwrap();
    for round in 0..8u8 {
        w.put(b"key", &[round; 100]).unwrap();
        w.commit().unwrap();
        w.upkeep().unwrap();
    }
    assert_eq!(old.get(b"key").unwrap(), Some(b"old".to_vec()));
    old.check().unwrap();
    w.reader().check().unwrap();
    drop(old);
    w.upkeep().unwrap();
    drop(w);
    Reader::open(d, options()).unwrap().check().unwrap();
}
