//! Small changes above a much larger table: avoid rewriting that table without
//! losing old rows, resurrecting deleted ones or missing a durability boundary.
#[path = "support/crashes.rs"]
mod crashes;

use jsr_store::{
    Options, Reader, Upkeep, Writer,
    memory::{Fault, MemoryDisk},
};
use std::sync::Arc;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn base(o: &Options, rows: u16) -> Result<(Arc<MemoryDisk>, Writer)> {
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), o.clone())?;
    for id in 0..rows {
        w.put(&id.to_be_bytes(), &[7; 256])?;
    }
    w.commit()?;
    w.rewrite_table()?;
    assert_eq!(w.reader().levels()?.len(), 1);
    Ok((disk, w))
}

fn changes(w: &mut Writer) -> Result {
    w.put(&[0, 1], b"older")?;
    w.put(&[0, 4], b"four")?;
    w.commit()?;
    w.delete(&[0, 2])?;
    w.commit()?;
    w.put(&[0, 1], b"latest")?;
    w.put(&[0, 3], b"temporary")?;
    w.commit()?;
    w.delete(&[0, 3])?;
    w.put(&[0, 5], b"five")?;
    w.commit()?;
    Ok(())
}

#[test]
fn tiny_edits_keep_the_big_file_and_respect_pins_and_deletions() -> Result {
    let o = Options::default();
    let (disk, mut w) = base(&o, 512)?;
    let old = Reader::open(disk.clone(), o.clone())?;
    let big = old.levels()?.pop().ok_or("no base table")?;
    changes(&mut w)?;
    let before = Reader::open(disk.clone(), o.clone())?;
    let expected = before.range(None, None, usize::MAX)?;
    assert_eq!(expected.len(), 510);
    let work = w.upkeep()?;
    assert_eq!(work.step, "level0");
    assert_eq!((work.from, work.inputs, work.outputs), (Some(0), 4, 1));
    assert!(!work.more);
    assert!(work.written_bytes < big.2 / 8, "{work:?}");
    let kept = w.reader().levels()?;
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1], big);
    assert_eq!((kept[0].0, kept[0].3, kept[0].4), (0, 5, 2));
    assert_eq!(w.upkeep()?.step, "none");
    assert_eq!(w.reader().get(&[0, 1])?.as_deref(), Some(&b"latest"[..]));
    for id in [2, 3] {
        assert_eq!(w.reader().get(&[0, id])?, None);
        assert_eq!(old.get(&[0, id])?, Some(vec![7; 256]));
    }
    w.reader().check()?;
    w.rewrite_table()?;
    let reopened = Reader::open(disk, o)?;
    assert_eq!(reopened.range(None, None, usize::MAX)?, expected);
    assert_eq!(before.range(None, None, usize::MAX)?, expected);
    assert!(reopened.levels()?.iter().all(|r| r.0 != 0 && r.4 == 0));
    old.check()?;
    before.check()?;
    reopened.check()?;
    Ok(())
}

#[test]
fn folds_are_bounded_and_do_not_hide_a_deletion_majority() -> Result {
    let o = Options::default();
    let (_, mut w) = base(&o, 4096)?;
    let mut base_name = w.reader().levels()?[0].1.clone();
    for n in 0_u16..37 {
        w.put(&n.to_be_bytes(), &[n as u8; 2048])?;
        w.commit()?;
        let work = w.upkeep()?;
        assert!(!work.more);
        if work.step == "level0" {
            let files = w.reader().levels()?;
            assert!(files.iter().filter(|r| r.0 == 0).all(|r| r.2 <= 64 * 1024));
            if n == 3 {
                assert_eq!(
                    files.len(),
                    2,
                    "the initial edits should not rewrite the base"
                );
                assert_eq!(files[1].1, base_name);
            }
        }
    }
    let promoted = w
        .reader()
        .levels()?
        .into_iter()
        .find(|r| r.0 == 1)
        .ok_or("no stable table")?;
    assert_ne!(
        promoted.1, base_name,
        "growing changes must eventually be pushed down"
    );
    base_name = promoted.1;
    for n in 0_u16..37 {
        assert_eq!(w.reader().get(&n.to_be_bytes())?, Some(vec![n as u8; 2048]));
    }
    for n in 0_u16..64 {
        w.delete(&n.to_be_bytes())?;
    }
    w.commit()?;
    let step = w.upkeep()?;
    assert_eq!(step.step, "level0");
    assert!(!step.more);
    assert!(
        w.reader()
            .levels()?
            .iter()
            .all(|r| r.0 == 1 && r.1 != base_name && r.4 == 0)
    );
    assert_eq!(w.reader().range(None, None, usize::MAX)?.len(), 4096 - 64);
    w.reader().check()?;
    Ok(())
}

#[test]
fn upkeep_budget_never_folds_an_older_prefix_above_newer_rows() -> Result {
    let o = Options {
        upkeep_bytes: 220,
        record_file_bytes: 128,
        ..Options::default()
    };
    let (_, mut w) = base(&o, 128)?;
    changes(&mut w)?;
    let expected = w.reader().range(None, None, usize::MAX)?;
    let step = w.upkeep()?;
    assert_eq!(step.step, "level0");
    assert!(step.more);
    assert_eq!(step.inputs, 2); // one change and the base
    assert_eq!(w.reader().range(None, None, usize::MAX)?, expected);
    for _ in 0..5 {
        if !w.upkeep()?.more {
            break;
        }
    }
    assert_eq!(w.upkeep()?.step, "none");
    assert_eq!(w.reader().range(None, None, usize::MAX)?, expected);
    w.reader().check()?;
    Ok(())
}

fn step(d: Arc<MemoryDisk>, o: &Options) -> jsr_store::Result<Upkeep> {
    Writer::open(d, o.clone())?.upkeep()
}

#[test]
fn an_interrupted_fold_keeps_exactly_the_committed_rows() -> Result {
    let o = Options::default();
    let (d, mut w) = base(&o, 32)?;
    changes(&mut w)?;
    let old = w.commit_number();
    let expected = w.reader().range(None, None, usize::MAX)?;
    drop(w);
    let dry = Arc::new(d.fork()?);
    let work = step(dry.clone(), &o)?;
    assert_eq!((work.inputs, work.outputs), (4, 1));
    let trace = dry.trace()?;
    let mut trials = 0;
    for (at, op) in trace.iter().enumerate() {
        for fault in [Fault::Stop, Fault::Write, Fault::Flush, Fault::Full] {
            if fault == Fault::Write && !matches!(*op, "create" | "append")
                || fault == Fault::Flush && !matches!(*op, "flush" | "flush-dir")
                || fault == Fault::Full && !matches!(*op, "create" | "append" | "link")
            {
                continue;
            }
            let stopped = Arc::new(d.fork()?);
            stopped.arm(at, fault)?;
            assert!(
                step(stopped.clone(), &o).is_err(),
                "missed fault {fault:?} at {at}: {op}"
            );
            for state in crashes::states(&stopped, "level-0 fold")? {
                let recovered = Arc::new(stopped.fork()?);
                recovered.crash_state(state)?;
                let r = Reader::open(recovered.clone(), o.clone())?;
                assert!([old, old + 1].contains(&r.commit_number()));
                assert_eq!(r.range(None, None, usize::MAX)?, expected);
                r.check()?;
                drop(r);
                let mut resume = Writer::open(recovered, o.clone())?;
                assert!(!resume.upkeep()?.more);
                assert_eq!(resume.reader().range(None, None, usize::MAX)?, expected);
                resume.reader().check()?;
                trials += 1;
            }
        }
    }
    assert!(trials > trace.len());
    eprintln!("fold sweep: operations={} states={trials}", trace.len());
    Ok(())
}

#[test]
fn larger_bases_accept_one_larger_batch_but_never_an_unbounded_one() -> Result {
    let o = Options {
        table_file_bytes: 16 * 1024 * 1024,
        ..Options::default()
    };
    let (_, mut w) = base(&o, 32768)?;
    let table = w.reader().levels()?[0].clone();
    assert!(table.2 > 8 * 1024 * 1024);
    let mut promoted = false;
    for n in 0_u16..16 {
        w.put(&n.to_be_bytes(), &[n as u8; 20 * 1024])?;
        w.commit()?;
        let work = w.upkeep()?;
        assert!(!work.more);
        if work.step != "level0" {
            continue;
        }
        let files = w.reader().levels()?;
        if n == 3 {
            assert_eq!(
                files.len(),
                2,
                "80 KiB of edits should not rewrite an 8 MiB base"
            );
            assert_eq!(files[1], table);
        }
        if files.iter().all(|r| r.0 != 0) {
            promoted = true;
            break;
        }
        assert_eq!(files[0].0, 0);
        assert!(files[0].2 <= 256 * 1024);
    }
    assert!(promoted, "even large bases must absorb a growing batch");
    for n in 0_u16..4 {
        assert_eq!(
            w.reader().get(&n.to_be_bytes())?,
            Some(vec![n as u8; 20 * 1024])
        );
    }
    w.reader().check()?;
    Ok(())
}
