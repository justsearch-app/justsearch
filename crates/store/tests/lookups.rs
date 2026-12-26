#![allow(clippy::unwrap_used)]
use jsr_store::{Options, Reader, Writer, disk::Disk, memory::MemoryDisk};
use std::sync::Arc;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

/// These checks count reads of blocks. The small options drop index sections from the cache
/// all the time, and loading one again is a read too: here the cache holds them all.
fn options() -> Options {
    Options {
        cache_bytes: 1 << 20,
        ..Options::small()
    }
}

fn fingerprint(n: u64) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&n.to_be_bytes());
    let mut seed = n;
    for chunk in bytes[8..].chunks_mut(8) {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        chunk.copy_from_slice(&seed.to_be_bytes());
    }
    bytes
}

fn record(n: u64) -> (Vec<u8>, Vec<u8>) {
    let raw = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: fingerprint(n),
            kind: "unknown",
            form: 1,
            given: b"",
            maker: b"lookups",
            bounds: b"",
        },
        &[],
    )
    .unwrap();
    let key = jsr_record::Record::read(&raw, 4096, None)
        .unwrap()
        .key
        .to_vec();
    (key, raw)
}

fn absent_reads(w: &Writer, d: &MemoryDisk) -> Result {
    for kind in 0..4 {
        let mut without_reads = 0;
        for i in 0..1000 {
            let n = i * 4 + 1;
            let (key, _) = record(n);
            let before = d.stats()?;
            match kind {
                0 => assert_eq!(w.reader().get(&fingerprint(n))?, None),
                1 => assert_eq!(w.reader().record(&key)?, None),
                2 => assert!(w.reader().record_keys(&key[..32])?.is_empty()),
                _ => assert!(w.reader().record_keys(&key[..33])?.is_empty()),
            }
            let delta = d.stats()? - before;
            if delta.read_bytes == 0 && delta.disk_ops == 0 {
                without_reads += 1;
            }
        }
        assert!(
            without_reads >= 950,
            "R1.1 absent kind {kind}: {without_reads}/1000 answered without disk reads"
        );
    }
    Ok(())
}

#[test]
fn absent_lookups_skip_written_runs_and_upkeep_output() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    for round in 0..3 {
        for i in 0..512 {
            let n = i * 8 + round * 2;
            w.put(&fingerprint(n), b"value")?;
            w.add_record(&record(n).1)?;
        }
        w.commit()?;
    }
    absent_reads(&w, &d)?;
    w.reader().check()?;
    absent_reads(&w, &d)?;
    assert_eq!(w.upkeep()?.merged_runs, 3);
    absent_reads(&w, &d)?;
    Ok(())
}

/// A question for an absent key asks every run's filter, so the filters' errors add up over
/// the runs: with many runs the answer must still come without a read in 95 of 100 cases.
#[test]
fn absent_lookups_skip_many_written_runs() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    for round in 0..24 {
        for i in 0..128 {
            // Every run spans the whole range of keys, as runs of fingerprints do.
            let n = (i * 24 + round) * 4;
            w.put(&fingerprint(n), b"value")?;
            w.add_record(&record(n).1)?;
        }
        w.commit()?;
    }
    assert_eq!(
        w.reader().files()?.iter().filter(|f| f.0 == "run").count(),
        24
    );
    absent_reads(&w, &d)
}

#[test]
fn commits_retain_loaded_run_indexes() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    for i in 0..128 {
        w.put(&fingerprint(i), b"value")?;
    }
    w.commit()?;
    // Reopen so this also covers a remembered index with no filter.
    drop(w);
    let mut w = Writer::open(d.clone(), options())?;
    let key = fingerprint(64);
    assert_eq!(w.reader().get(&key)?, Some(b"value".to_vec()));
    let before = d.stats()?;
    assert_eq!(w.reader().get(&key)?, Some(b"value".to_vec()));
    let warm = (d.stats()? - before).read_bytes;
    assert!(warm > 0);
    for i in 0..3 {
        w.put(&fingerprint(1000 + i), b"new")?;
        w.commit()?;
        let before = d.stats()?;
        assert_eq!(w.reader().get(&key)?, Some(b"value".to_vec()));
        assert_eq!(
            (d.stats()? - before).read_bytes,
            warm,
            "R1.2 surviving run index was read again after commit"
        );
    }
    Ok(())
}

fn present(r: &Reader, start: u64, end: u64) -> Result {
    for n in start..end {
        let (key, raw) = record(n);
        assert_eq!(
            r.get(&fingerprint(n))?,
            Some(b"value".to_vec()),
            "R1.3 filter retains every table key"
        );
        assert_eq!(
            r.record(&key)?,
            Some(raw),
            "R1.3 filter retains every record key"
        );
        for prefix in [&key[..31], &key[..32], &key[..33], key.as_slice()] {
            assert_eq!(
                r.record_keys(prefix)?,
                vec![key.clone()],
                "R1.3 filter retains record prefixes"
            );
        }
    }
    Ok(())
}

#[test]
fn present_keys_old_runs_filters_and_removals() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    for n in 0..128 {
        w.put(&fingerprint(n), b"value")?;
        w.add_record(&record(n).1)?;
    }
    w.commit()?;
    present(w.reader(), 0, 128)?;
    drop(w);
    let mut w = Writer::open(d.clone(), options())?;
    present(w.reader(), 0, 128)?;
    for n in 128..256 {
        w.put(&fingerprint(n), b"value")?;
        w.add_record(&record(n).1)?;
    }
    w.commit()?;
    present(w.reader(), 0, 256)?;
    present(&Reader::open(d.clone(), options())?, 0, 256)?;
    for n in (0..256).step_by(2) {
        w.delete(&fingerprint(n))?;
        w.remove_record(&record(n).0)?;
    }
    w.commit()?;
    for r in [w.reader(), &Reader::open(d, options())?] {
        for n in 0..256 {
            if n % 2 == 0 {
                let key = record(n).0;
                assert_eq!(
                    r.get(&fingerprint(n))?,
                    None,
                    "R1.3 removal hides old table value"
                );
                assert_eq!(r.record(&key)?, None, "R1.3 removal hides old record");
                assert!(
                    r.record_keys(&key[..32])?.is_empty(),
                    "R1.3 removal hides old record prefix"
                );
            } else {
                present(r, n, n + 1)?;
            }
        }
    }
    Ok(())
}
