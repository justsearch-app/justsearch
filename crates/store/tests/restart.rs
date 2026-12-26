//! A15: a writer that ends WITHOUT a power loss, then a new writer, then a power loss during
//! that writer's opening. (The stops of A4 all lose power at the moment of the stop.)
//! First the single case that showed the fault (ended right after a commit's switch, before the
//! folder flush; power lost right after the next writer's cleanup removed the old commit list),
//! then every stop of a piece of work, every disk call of the restart, and every state of
//! unsaved changes.
#[path = "support/crashes.rs"]
mod crashes;
use jsr_store::{
    Options, Reader, Writer,
    memory::{Fault, MemoryDisk},
};
use std::sync::Arc;
type Result = std::result::Result<(), Box<dyn std::error::Error>>;
fn third_commit(d: Arc<MemoryDisk>) -> jsr_store::Result<u64> {
    let mut w = Writer::open(d, Options::small())?;
    w.put(b"key", b"third")?;
    w.commit()
}
#[test]
fn kill_after_the_switch_then_power_loss_during_cleanup() -> Result {
    // two whole commits
    let base = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(base.clone(), Options::small())?;
    w.put(b"key", b"first")?;
    w.commit()?;
    w.put(b"key", b"second")?;
    let second = w.commit()?;
    drop(w);
    // where is the switch of the third commit?
    let probe = Arc::new(base.fork()?);
    let third = third_commit(probe.clone())?;
    let trace = probe.trace()?;
    let switch = trace.iter().rposition(|k| *k == "link").ok_or("no link")?;
    assert_eq!(trace[switch + 1], "flush-dir");
    // the process dies right after the switch, before the folder flush; the machine stays up
    let killed = Arc::new(base.fork()?);
    killed.arm(switch + 1, Fault::Stop)?;
    assert!(third_commit(killed.clone()).is_err());
    let alive = Arc::new(killed.fork()?); // same disk state, unsaved changes still unsaved
    // a restart: where does its cleanup remove the old commit?
    let probe = Arc::new(alive.fork()?);
    drop(Writer::open(probe.clone(), Options::small())?);
    let trace = probe.trace()?;
    let removes: Vec<usize> = trace
        .iter()
        .enumerate()
        .filter(|(_, k)| **k == "remove")
        .map(|(i, _)| i)
        .collect();
    let (mut trials, mut lost) = (0, Vec::new());
    for at in removes.iter().map(|i| i + 1) {
        let d = Arc::new(alive.fork()?);
        d.arm(at, Fault::Stop)?;
        let _ = Writer::open(d.clone(), Options::small());
        for seed in crashes::states(&d, &format!("restart cleanup stop {at}"))? {
            trials += 1;
            let d = Arc::new(d.fork()?);
            d.crash_state(seed)?; // power loss during the restart
            match Reader::open(d.clone(), Options::small()) {
                Ok(r) => {
                    let n = r.commit_number();
                    let v = r.get(b"key")?;
                    let fine = n == third && v.as_deref() == Some(&b"third"[..])
                        || n == second && v.as_deref() == Some(&b"second"[..]);
                    if !fine {
                        lost.push(format!(
                            "stop at {at} state {seed}: commit {n} value {:?}",
                            v.map(|v| String::from_utf8_lossy(&v).into_owned())
                        ));
                    }
                }
                Err(e) => lost.push(format!("stop at {at} state {seed}: open fails: {e}")),
            }
        }
    }
    eprintln!(
        "trials={trials} wrong={} (second commit={second}, third={third})",
        lost.len()
    );
    for l in lost.iter().take(6) {
        eprintln!("  {l}");
    }
    assert!(lost.is_empty());
    Ok(())
}

fn work(d: Arc<MemoryDisk>, upkeep: bool) -> jsr_store::Result<u64> {
    let mut w = Writer::open(d, Options::small())?;
    if upkeep {
        return Ok(w.upkeep()?.commit);
    }
    w.put(b"key", b"new")?;
    w.add_piece("piece", b"bytes")?;
    w.commit()
}
/// Every stop of a piece of work WITHOUT a power loss, then a restart, then a power loss at
/// every disk call of the restart, in every state of unsaved changes.
fn two_stage(
    base: &MemoryDisk,
    upkeep: bool,
    old: u64,
    new: u64,
) -> std::result::Result<(usize, Vec<String>), Box<dyn std::error::Error>> {
    let probe = Arc::new(base.fork()?);
    work(probe.clone(), upkeep)?;
    let (mut trials, mut wrong) = (0, Vec::new());
    for at in 0..probe.trace()?.len() {
        let killed = Arc::new(base.fork()?);
        killed.arm(at, Fault::Stop)?;
        assert!(work(killed.clone(), upkeep).is_err());
        let alive = killed.fork()?; // the process is gone, the machine is up
        let restart = Arc::new(alive.fork()?);
        drop(Writer::open(restart.clone(), Options::small())?);
        for at2 in 0..restart.trace()?.len() {
            let d = Arc::new(alive.fork()?);
            d.arm(at2, Fault::Stop)?;
            assert!(Writer::open(d.clone(), Options::small()).is_err());
            for mode in crashes::states(&d, &format!("stop {at}, restart stop {at2}"))? {
                trials += 1;
                let d = Arc::new(d.fork()?);
                d.crash_state(mode)?;
                let verdict = (|| -> std::result::Result<(), String> {
                    let r = Reader::open(d.clone(), Options::small())
                        .map_err(|e| format!("open: {e}"))?;
                    let n = r.commit_number();
                    if n != old && n != new {
                        return Err(format!("commit {n}"));
                    }
                    r.check().map_err(|e| format!("check: {e}"))?;
                    if !upkeep {
                        let want = if n == new {
                            Some(b"new".to_vec())
                        } else if old > 0 {
                            Some(b"old".to_vec())
                        } else {
                            None
                        };
                        if r.get(b"key").map_err(|e| e.to_string())? != want {
                            return Err("wrong value".into());
                        }
                    }
                    drop(r);
                    let w = Writer::open(d.clone(), Options::small())
                        .map_err(|e| format!("writer: {e}"))?;
                    w.reader()
                        .check()
                        .map_err(|e| format!("check after writer: {e}"))
                })();
                if let Err(e) = verdict {
                    wrong.push(format!("stop {at}, restart stop {at2}, state {mode}: {e}"));
                }
            }
        }
    }
    Ok((trials, wrong))
}
#[test]
fn stop_then_restart_then_power_loss() -> Result {
    let empty = MemoryDisk::new();
    let (mut trials, mut wrong) = two_stage(&empty, false, 0, 1)?;
    let old = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(old.clone(), Options::small())?;
    w.put(b"key", b"old")?;
    let n = w.commit()?;
    drop(w);
    let (t, x) = two_stage(&old, false, n, n + 1)?;
    trials += t;
    wrong.extend(x);
    // a store with enough to merge, for upkeep
    let big = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(big.clone(), Options::small())?;
    for c in 0..6u32 {
        for i in 0..8u32 {
            w.put(format!("k{c}-{i}").as_bytes(), &[c as u8; 60])?;
        }
        w.commit()?;
    }
    let n = w.commit_number();
    drop(w);
    let probe = Arc::new(big.fork()?);
    let after = work(probe, true)?;
    let (t, x) = two_stage(&big, true, n, after)?;
    trials += t;
    wrong.extend(x);
    eprintln!("two-stage sweep: trials={trials} wrong={}", wrong.len());
    for l in wrong.iter().take(8) {
        eprintln!("  {l}");
    }
    assert!(wrong.is_empty());
    Ok(())
}
