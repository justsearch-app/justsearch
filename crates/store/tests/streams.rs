#![allow(clippy::unwrap_used)]
#[path = "support/crashes.rs"]
mod crashes;
mod support;
use jsr_store::{
    Options, Reader, Writer,
    memory::{Fault, MemoryDisk},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use support::{Observed, image, record};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Model {
    number: u64,
    table: BTreeMap<Vec<u8>, Vec<u8>>,
    records: BTreeMap<Vec<u8>, Vec<u8>>,
    pieces: BTreeMap<String, Vec<u8>>,
}
impl Model {
    fn read(r: &Reader) -> Result<Self> {
        let mut m = Self {
            number: r.commit_number(),
            ..Self::default()
        };
        m.table.extend(r.range(None, None, usize::MAX)?);
        for key in r.record_keys(b"")? {
            m.records
                .insert(key.clone(), r.record(&key)?.ok_or("record absent")?);
        }
        for (name, len) in r.pieces()? {
            m.pieces.insert(
                name.clone(),
                r.piece(&name, 0, len as usize)?.ok_or("piece absent")?,
            );
        }
        Ok(m)
    }
    fn check(&self, r: &Reader) -> Result {
        assert_eq!(Self::read(r)?, *self);
        for k in 0..12 {
            assert_eq!(r.get(&[k])?, self.table.get(&vec![k]).cloned());
        }
        for id in 0..24 {
            let keys: Vec<_> = self
                .records
                .keys()
                .filter(|k| k.starts_with(&[id; 32]))
                .cloned()
                .collect();
            assert_eq!(r.record_keys(&[id; 32])?, keys);
            let (key, _) = record(id, b"");
            assert_eq!(r.record(&key)?, self.records.get(&key).cloned());
        }
        r.check()?;
        Ok(())
    }
}
#[derive(Default)]
struct Progress {
    reported: Model,
    pending: Model,
    merges: usize,
    rewrites: usize,
}
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    *seed
}
// Exercise the failed writer itself before it is dropped, for each swept write/flush failure.
fn attempt<T>(
    w: &mut Writer,
    d: &Observed,
    call: impl FnOnce(&mut Writer) -> jsr_store::Result<T>,
) -> jsr_store::Result<T> {
    let result = call(w);
    if result.is_err() {
        let before = d.events.lock().unwrap().len();
        assert!(w.commit().is_err());
        assert!(w.upkeep().is_err());
        assert!(w.put(b"after-failure", b"value").is_err());
        assert!(w.add_piece("after-failure", b"value").is_err());
        assert!(w.reader().get(b"after-failure").is_err());
        assert_eq!(
            d.events.lock().unwrap().len(),
            before,
            "failed writer touched disk again"
        );
    }
    result
}
fn stream(d: Arc<Observed>, seed: u64, rounds: usize, p: &mut Progress) -> jsr_store::Result<()> {
    let mut rng = seed;
    let mut w = Writer::open(d.clone(), Options::small())?;
    for round in 0..rounds {
        p.pending = p.reported.clone();
        p.pending.number += 1;
        // Three commits create similar runs. Three records overflow one small record file;
        // two share a file so removing one also forces a rewrite with surviving content.
        let id_base = if seed >= 100 { 12 } else { 0 };
        let id = id_base + (round % 4 * 3) as u8;
        for i in 0..4 {
            let random_key = ((next(&mut rng) >> 32) % 10 + 2) as u8;
            let k = vec![match i {
                0 => 1,
                1 => 0,
                2 if round == 0 => 1,
                _ => random_key,
            }];
            let v = next(&mut rng).to_le_bytes().to_vec();
            if i == 0 {
                w.delete(&k)?;
                p.pending.table.remove(&k);
            } else {
                w.put(&k, &v)?;
                p.pending.table.insert(k, v);
            }
        }
        for rid in [id, id + 1, id + 2] {
            let (k, raw) = record(rid, &vec![rid; 300]);
            w.add_record(&raw)?;
            p.pending.records.entry(k).or_insert(raw);
            // First under a key stands, including after a later commit.
            let (_, other) = record(rid, &[99; 300]);
            w.add_record(&other)?;
        }
        if round % 4 == 3 {
            for rid in [id_base, id_base + 3, id_base + 6, id_base + 9] {
                let (k, _) = record(rid, b"");
                w.remove_record(&k)?;
                p.pending.records.remove(&k);
            }
        }
        let name = format!("p{seed}-{round}");
        let bytes = vec![(next(&mut rng) >> 32) as u8; 530 + round];
        attempt(&mut w, d.as_ref(), |w| w.add_piece(&name, &bytes))?;
        p.pending.pieces.insert(name, bytes);
        if round > 0 {
            let name = format!("p{seed}-{}", round - 1);
            w.drop_piece(&name)?;
            p.pending.pieces.remove(&name);
        }
        assert_eq!(
            attempt(&mut w, d.as_ref(), |w| w.commit())?,
            p.pending.number
        );
        p.reported = p.pending.clone();
        if round % 4 == 2 || round % 4 == 3 {
            // At least one merge and, after deletions, a rewrite. Exhaust all due rewrites.
            let calls = if round % 4 == 3 { 5 } else { 1 };
            for _ in 0..calls {
                p.pending = p.reported.clone();
                p.pending.number += 1;
                let work = attempt(&mut w, d.as_ref(), |w| w.upkeep())?;
                p.merges += usize::from(work.merged_runs > 0);
                p.rewrites += usize::from(work.rewritten_records > 0);
                p.reported.number = work.commit;
                p.pending = p.reported.clone();
            }
        }
        // Exercise recovery of a history as part of the swept stream too.
        if round % 4 == 3 {
            drop(w);
            w = Writer::open(d.clone(), Options::small())?;
        }
    }
    Ok(())
}
fn applicable(f: Fault, k: &str) -> bool {
    match f {
        Fault::Stop => true,
        Fault::Write => matches!(k, "create" | "append"),
        Fault::Flush => matches!(k, "flush" | "flush-dir"),
        Fault::Full => matches!(k, "create" | "append" | "link"),
    }
}
fn sweep(seeds: &[u64], rounds: usize) -> Result {
    let mut counts = [0usize; 4];
    let mut operations = 0;
    let mut merges = 0;
    let mut rewrites = 0;
    for seed in seeds {
        for history in [false, true] {
            let base = Arc::new(MemoryDisk::new());
            let mut initial = Model::default();
            if history {
                let mut p = Progress::default();
                stream(Arc::new(Observed::new(base.clone())), seed + 100, 4, &mut p)?;
                initial = p.reported;
            }
            let probe = Arc::new(Observed::new(Arc::new(base.fork()?)));
            let mut p = Progress {
                reported: initial.clone(),
                pending: initial.clone(),
                ..Progress::default()
            };
            stream(probe.clone(), *seed, rounds, &mut p)?;
            p.reported
                .check(&Reader::open(probe.disk.clone(), Options::small())?)?;
            assert!(
                p.merges > 0 && p.rewrites > 0,
                "stream must merge and rewrite: seed={seed} history={history} merges={} rewrites={}",
                p.merges,
                p.rewrites
            );
            merges += p.merges;
            rewrites += p.rewrites;
            let trace = probe.events.lock().unwrap().clone();
            // Reader validation above bypasses Observed and therefore does not extend this trace.
            let mut record_files_per_commit = BTreeMap::<_, usize>::new();
            for e in &trace {
                if e.0 == "create" && e.1.starts_with("rec-") {
                    *record_files_per_commit.entry(&e.1[..24]).or_default() += 1;
                }
            }
            assert!(
                record_files_per_commit.values().any(|n| *n >= 2),
                "record-file rollover was not reached"
            );
            operations += trace.len();
            for (at, event) in trace.iter().enumerate() {
                for (fi, fault) in [Fault::Stop, Fault::Write, Fault::Flush, Fault::Full]
                    .into_iter()
                    .enumerate()
                {
                    if !applicable(fault, event.0) {
                        continue;
                    }
                    let disk = Arc::new(base.fork()?);
                    let observed = Arc::new(Observed::new(disk.clone()));
                    disk.arm(at, fault)?;
                    let mut p = Progress {
                        reported: initial.clone(),
                        pending: initial.clone(),
                        ..Progress::default()
                    };
                    let result = stream(observed.clone(), *seed, rounds, &mut p);
                    let stop = format!(
                        "seed={seed} history={history} op={at} {} {} {fault:?}",
                        event.0, event.1
                    );
                    assert!(result.is_err(), "unreached {stop}");
                    let events = observed.events.lock().unwrap().clone();
                    assert_eq!(events.len(), at + 1, "disk used after failure: {stop}");
                    let published = events.iter().any(|e| {
                        e.2 && e.0 == "link" && e.1 == format!("commit-{:020}", p.pending.number)
                    });
                    for mode in crashes::states(&disk, &stop)? {
                        counts[fi] += 1;
                        let context = format!("{stop} state={mode}");
                        let disk = Arc::new(disk.fork()?);
                        disk.crash_state(mode)?;
                        let recovered = Reader::open(disk.clone(), Options::small())
                            .map_err(|e| format!("{context}: {e}"))?;
                        let actual =
                            Model::read(&recovered).map_err(|e| format!("{context}: {e}"))?;
                        assert!(
                            actual == p.reported || (published && actual == p.pending),
                            "wrong model: {context}\n{actual:?}\nreported={:?}\npending={:?}",
                            p.reported,
                            p.pending
                        );
                        recovered.check().map_err(|e| format!("{context}: {e}"))?;
                        let mut keep: BTreeSet<_> =
                            recovered.files()?.into_iter().map(|(_, n, _)| n).collect();
                        keep.insert("justsearch-index".into());
                        keep.insert("writer-lock".into());
                        if actual.number > 0 {
                            keep.insert(format!("pin-{:020}", actual.number));
                        }
                        // Empty interrupted creation legitimately gains its marker and lock.
                        let before = image(disk.as_ref())?;
                        drop(recovered);
                        let w = Writer::open(disk.clone(), Options::small())
                            .map_err(|e| format!("recovery {context}: {e}"))?;
                        assert_eq!(w.commit_number(), actual.number);
                        let after = image(disk.as_ref())?;
                        assert_eq!(
                            after.keys().cloned().collect::<BTreeSet<_>>(),
                            keep,
                            "cleanup {context}"
                        );
                        for (n, b) in &after {
                            if let Some(old) = before.get(n) {
                                assert_eq!(b, old, "changed retained file {context} {n}");
                            }
                        }
                        drop(w);
                        let w = Writer::open(disk.clone(), Options::small())?;
                        assert_eq!(w.commit_number(), actual.number);
                        assert_eq!(image(disk.as_ref())?, after, "second recovery {context}");
                    }
                }
            }
        }
    }
    eprintln!(
        "stream sweep: seeds={} rounds={rounds} operations={operations} stop={} write={} flush={} full={} merges={merges} rewrites={rewrites}",
        seeds.len(),
        counts[0],
        counts[1],
        counts[2],
        counts[3]
    );
    Ok(())
}
#[test]
fn mixed_stream_faults_match_whole_model() -> Result {
    sweep(&[17, 91], 4)
}
#[test]
#[ignore = "longer exhaustive operation sweep; run explicitly"]
fn mixed_stream_faults_extended() -> Result {
    sweep(&[3, 17, 91], 8)
}
