#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A checked opening asks before recovery and cleanup: its refusal leaves every file.
use jsr_store::{Error, Kind, Options, Reader, Writer, disk::Disk, memory::MemoryDisk};
use std::collections::BTreeMap;
use std::sync::Arc;

fn files(d: &MemoryDisk) -> BTreeMap<String, Vec<u8>> {
    d.list()
        .unwrap()
        .into_iter()
        .filter(|e| e.regular)
        .map(|e| {
            let bytes = d.read(&e.name, 0, e.length as usize).unwrap();
            (e.name, bytes)
        })
        .collect()
}

#[test]
fn a_refused_checked_open_changes_no_file_with_a_stale_generation_present() {
    let d = Arc::new(MemoryDisk::new());
    {
        let mut w = Writer::open(d.clone(), Options::small()).unwrap();
        w.put(b"key", b"old").unwrap();
        w.commit().unwrap();
        // A reader pins the first commit while the second is made, so the first is left behind.
        let pin = Reader::open(d.clone(), Options::small()).unwrap();
        w.put(b"key", b"new").unwrap();
        w.commit().unwrap();
        drop(pin);
    }
    let before = files(&d);
    let probe = Arc::new(d.fork().unwrap());
    let refused = Writer::open_checked(probe.clone(), Options::small(), |r| {
        assert_eq!(r.commit_number(), 2);
        assert_eq!(r.get(b"key")?, Some(b"new".to_vec()));
        Err(Error::new(Kind::Usage, "refused by the caller"))
    });
    assert_eq!(refused.err().map(|e| e.kind), Some(Kind::Usage));
    assert_eq!(files(&probe), before);
    let trace = probe.trace().unwrap();
    assert!(
        !trace
            .iter()
            .any(|k| matches!(*k, "create" | "append" | "link" | "remove")),
        "{trace:?}"
    );
    // The same opening without a refusal does recover: there was something to clean.
    drop(Writer::open_checked(probe.clone(), Options::small(), |_| Ok(())).unwrap());
    assert_ne!(files(&probe), before);
    assert_eq!(
        Reader::open(probe, Options::small())
            .unwrap()
            .get(b"key")
            .unwrap(),
        Some(b"new".to_vec())
    );
}
