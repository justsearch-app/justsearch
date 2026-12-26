//! An in-memory negative hint must not hide a matching key or a deletion.
use jsr_store::{Kind, Options, Reader, Writer, memory::MemoryDisk};
use std::sync::Arc;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

fn record(id: u8) -> std::result::Result<Vec<u8>, jsr_record::Damage> {
    jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [id; 32],
            kind: "retained",
            form: 1,
            given: b"",
            maker: b"fixture",
            bounds: b"",
        },
        &[],
    )
}

#[test]
fn hints_cover_records_not_table_rows_and_respect_the_pinned_snapshot() -> Result {
    let disk = Arc::new(MemoryDisk::new());
    let o = Options::small();
    let mut w = Writer::open(disk.clone(), o.clone())?;
    w.put(b"\x01not a pointer", b"value")?;
    w.commit()?;
    assert!(w.reader().record_keys(b"")?.is_empty());
    let before = Reader::open(disk.clone(), o.clone())?;
    for id in 0..=23 {
        w.add_record(&record(id)?)?;
        if id % 4 == 3 {
            w.commit()?;
            while w.upkeep()?.more {}
        }
    }
    let pinned = Reader::open(disk, o)?;
    let keys = pinned.record_keys(b"")?;
    assert_eq!(keys.len(), 24);
    for key in &keys {
        let mut absent = key[..32].to_vec();
        absent.extend_from_slice(b"\x07vectors");
        assert!(pinned.record_keys(&absent)?.is_empty());
        assert_eq!(pinned.record_keys(&key[..40])?, vec![key.clone()]);
        w.remove_record(key)?;
    }
    w.commit()?;
    assert!(w.reader().record_keys(b"")?.is_empty());
    assert!(before.record_keys(b"")?.is_empty());
    assert_eq!(pinned.record_keys(&keys[23])?, vec![keys[23].clone()]);
    for key in &keys {
        assert!(w.reader().record_keys(&key[..40])?.is_empty());
    }
    w.rewrite_table()?;
    assert!(w.reader().record_keys(b"")?.is_empty());
    assert_eq!(pinned.record_keys(b"")?, keys);
    Ok(())
}

#[test]
fn pointer_walk_never_turns_a_damaged_block_into_a_miss() -> Result {
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), Options::default())?;
    w.add_record(&record(33)?)?;
    w.commit()?;
    let key = w.reader().record_keys(b"")?.pop().ok_or("no record")?;
    let table = w.reader().levels()?.pop().ok_or("no table")?;
    disk.fixture().change(&table.1, 64)?;
    let error = w
        .reader()
        .record_keys(&key[..40])
        .err()
        .ok_or("corruption accepted")?;
    assert_eq!(error.kind, Kind::Damaged);
    Ok(())
}

#[test]
fn negative_lookups_share_checked_blocks_without_hiding_shorter_prefixes() -> Result {
    let disk = Arc::new(MemoryDisk::new());
    let o = Options::default();
    let mut w = Writer::open(disk.clone(), o.clone())?;
    for id in 0..96 {
        w.add_record(&record(id)?)?;
    }
    w.commit()?;
    let reader = Reader::open(disk.clone(), o)?;
    let before = reader.stats()?;
    for id in 0..96 {
        // Every fingerprint is present. It is the requested kind that is missing.
        let mut prefix = vec![id; 32];
        prefix.extend_from_slice(b"\x07vectors");
        assert!(reader.record_keys(&prefix)?.is_empty());
    }
    let cost = reader.stats()? - before;
    eprintln!("96 misses: {cost:?}");
    assert!(cost.read_bytes < 96 * 1024, "{cost:?}");
    let keys = reader.record_keys(b"")?;
    assert_eq!(keys.len(), 96);
    for key in &keys {
        for n in [32, 39, 40, key.len()] {
            assert_eq!(reader.record_keys(&key[..n])?, vec![key.clone()]);
        }
    }
    // A cached miss is not a permanent answer about future files.
    let mut prefix = vec![49; 32];
    prefix.extend_from_slice(b"\x07vectors");
    let new = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [49; 32],
            kind: "vectors",
            form: 1,
            given: b"",
            maker: b"fixture",
            bounds: b"",
        },
        &[],
    )?;
    w.add_record(&new)?;
    w.commit()?;
    let added = w.reader().record_keys(&prefix)?;
    assert_eq!(added.len(), 1);
    assert!(reader.record_keys(&prefix)?.is_empty());
    w.remove_record(&added[0])?;
    w.commit()?;
    assert!(w.reader().record_keys(&prefix)?.is_empty());
    w.reader().check()?;
    Ok(())
}
