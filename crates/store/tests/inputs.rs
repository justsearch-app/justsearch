#![allow(clippy::unwrap_used)]
#[path = "support/crashes.rs"]
mod crashes;
mod support;
use jsr_store::{
    Kind, Options, Reader, Writer,
    disk::Disk,
    memory::{Fault, MemoryDisk},
};
use std::{
    io::{self, Read},
    sync::Arc,
};
use support::{Observed, image, record};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Portions<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl Read for Portions<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let size = [1, 7, 253, 2, 31][self.at % 5]
            .min(out.len())
            .min(self.bytes.len());
        self.at += 1;
        out[..size].copy_from_slice(&self.bytes[..size]);
        self.bytes = &self.bytes[size..];
        Ok(size)
    }
}
#[test]
fn portioned_pieces_equal_whole_across_blocks() -> Result {
    for len in [0, 1, 255, 256, 257, 777] {
        let d = Arc::new(MemoryDisk::new());
        let mut w = Writer::open(d.clone(), Options::small())?;
        let content: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let mut source = Portions {
            bytes: &content,
            at: 0,
        };
        w.add_piece_from_reader("portions", len as u64, &mut source)?;
        w.add_piece("whole", &content)?;
        assert!(w.reader().pieces()?.is_empty());
        w.commit()?;
        let files: Vec<_> = w
            .reader()
            .files()?
            .into_iter()
            .filter(|(role, _, _)| role == "piece")
            .collect();
        assert_eq!(files.len(), 2);
        assert_eq!(
            d.read(&files[0].1, 0, files[0].2 as usize)?,
            d.read(&files[1].1, 0, files[1].2 as usize)?
        );
        drop(w);
        let r = Reader::open(d, Options::small())?;
        assert_eq!(r.piece("portions", 0, len)?, Some(content.clone()));
        for (start, size) in [
            (0, len),
            (len.min(250), len.saturating_sub(250).min(20)),
            (len, 0),
        ] {
            assert_eq!(
                r.piece("portions", start as u64, size)?,
                Some(content[start..start + size].to_vec())
            );
        }
        r.check()?;
    }
    Ok(())
}
#[test]
fn portioned_piece_fault_at_every_input_operation() -> Result {
    let base = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(base.clone(), Options::small())?;
    w.put(b"old", b"kept")?;
    w.add_record(&record(1, b"kept").1)?;
    w.add_piece("old", b"kept")?;
    w.commit()?;
    drop(w);
    let content: Vec<u8> = (0..777).map(|i| (i % 251) as u8).collect();
    let probe = Arc::new(base.fork()?);
    let mut w = Writer::open(probe.clone(), Options::small())?;
    probe.arm(usize::MAX, Fault::Stop)?;
    w.add_piece_from_reader(
        "new",
        777,
        &mut Portions {
            bytes: &content,
            at: 0,
        },
    )?;
    let trace = probe.trace()?;
    let mut trials = 0;
    for (at, kind) in trace.iter().enumerate() {
        for fault in [Fault::Stop, Fault::Write, Fault::Flush, Fault::Full] {
            if fault == Fault::Write && !matches!(*kind, "create" | "append")
                || fault == Fault::Flush && *kind != "flush"
                || fault == Fault::Full && !matches!(*kind, "create" | "append" | "link")
            {
                continue;
            }
            let d = Arc::new(base.fork()?);
            let mut w = Writer::open(d.clone(), Options::small())?;
            d.arm(at, fault)?;
            assert!(
                w.add_piece_from_reader(
                    "new",
                    777,
                    &mut Portions {
                        bytes: &content,
                        at: 0
                    }
                )
                .is_err()
            );
            let before = d.trace()?;
            assert!(w.commit().is_err());
            assert!(w.upkeep().is_err());
            assert!(w.put(b"x", b"x").is_err());
            assert!(w.add_piece("x", b"x").is_err());
            assert!(w.reader().check().is_err());
            assert_eq!(
                before,
                d.trace()?,
                "disk touched after {at} {kind} {fault:?}"
            );
            drop(w);
            for mode in crashes::states(&d, &format!("input {at} {kind} {fault:?}"))? {
                trials += 1;
                let d = Arc::new(d.fork()?);
                d.crash_state(mode)?;
                let r = Reader::open(d.clone(), Options::small())?;
                assert_eq!(r.commit_number(), 1);
                assert_eq!(
                    r.range(None, None, usize::MAX)?,
                    vec![(b"old".to_vec(), b"kept".to_vec())]
                );
                assert_eq!(r.record_keys(b"")?, vec![record(1, b"kept").0]);
                assert_eq!(r.record(&record(1, b"kept").0)?, Some(record(1, b"kept").1));
                assert_eq!(r.pieces()?, vec![("old".into(), 4)]);
                assert_eq!(r.piece("old", 0, 4)?, Some(b"kept".to_vec()));
                r.check()?;
                drop(r);
                let w = Writer::open(d.clone(), Options::small())?;
                w.reader().check()?;
                assert!(!d.list()?.iter().any(|e| e.name.contains("stage")
                    && e.name.starts_with("piece-00000000000000000002")));
                drop(w);
                let after = image(d.as_ref())?;
                let _w = Writer::open(d.clone(), Options::small())?;
                assert_eq!(after, image(d.as_ref())?);
            }
        }
    }
    eprintln!("input sweep: operations={} trials={trials}", trace.len());
    Ok(())
}
#[test]
fn same_process_second_writer_is_refused_without_changes() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut first = Writer::open(d.clone(), Options::small())?;
    first.put(b"key", b"first")?;
    first.commit()?;
    let before = image(d.as_ref())?;
    assert_eq!(
        Writer::open(d.clone(), Options::small())
            .err()
            .map(|e| e.kind),
        Some(Kind::Locked)
    );
    assert_eq!(image(d.as_ref())?, before);
    drop(first);
    Writer::open(d, Options::small())?;
    Ok(())
}
#[test]
fn foreign_folder_is_refused_unchanged() -> Result {
    let d = Arc::new(MemoryDisk::new());
    d.fixture()
        .create("foreign-data", b"belongs to someone else")?;
    let before = image(d.as_ref())?;
    assert_eq!(
        Reader::open(d.clone(), Options::small())
            .err()
            .map(|e| e.kind),
        Some(Kind::Refused)
    );
    assert_eq!(image(d.as_ref())?, before);
    assert_eq!(
        Writer::open(d.clone(), Options::small())
            .err()
            .map(|e| e.kind),
        Some(Kind::Refused)
    );
    assert_eq!(image(d.as_ref())?, before);
    Ok(())
}

#[test]
fn reader_leaves_folder_unchanged_with_and_without_writer() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), Options::small())?;
    w.put(b"key", b"value")?;
    w.add_record(&record(1, b"content").1)?;
    w.add_piece("piece", b"content")?;
    w.commit()?;
    for idle in [Some(w), None] {
        let before = image(d.as_ref())?;
        let r = Reader::open(d.clone(), Options::small())?;
        assert_eq!(r.get(b"key")?, Some(b"value".to_vec()));
        r.range(None, None, usize::MAX)?;
        for key in r.record_keys(b"")? {
            r.record(&key)?;
        }
        for (name, len) in r.pieces()? {
            r.piece(&name, 0, len as usize)?;
        }
        r.check()?;
        drop(r);
        assert_eq!(image(d.as_ref())?, before);
        drop(idle);
    }
    Ok(())
}
#[test]
fn writers_past_lock_cannot_overwrite_commit() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut observed = Observed::new(d.clone());
    observed.ignore_locks = true;
    let observed = Arc::new(observed);
    let mut first = Writer::open(observed.clone(), Options::small())?;
    let mut second = Writer::open(observed.clone(), Options::small())?;
    assert_eq!(first.commit()?, 1);
    let name = "commit-00000000000000000001";
    let original = d.read(name, 0, d.length(name)? as usize)?;
    // Empty commits avoid colliding data names: the collision is in publication itself.
    assert_eq!(second.commit().err().map(|e| e.kind), Some(Kind::Io));
    assert_eq!(second.commit_number(), 0);
    assert_eq!(d.read(name, 0, original.len())?, original);
    let events = observed.events.lock().unwrap().clone();
    assert!(
        events
            .iter()
            .any(|e| !e.2 && e.0 == "create" && e.1 == "pin-00000000000000000001")
    );
    // The final link independently refuses a preexisting list, even without lock protection.
    assert!(d.link("commit-00000000000000000001.new", name).is_err());
    assert_eq!(d.read(name, 0, original.len())?, original);
    first.reader().check()?;
    Ok(())
}
