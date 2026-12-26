use jsr_store::{
    Options, Reader, Writer,
    disk::{Disk, NoPin},
    memory::MemoryDisk,
};
use std::{collections::BTreeMap, sync::Arc};
type Result = std::result::Result<(), Box<dyn std::error::Error>>;
fn options() -> Options {
    Options::small()
}
#[test]
fn seeded_table_and_snapshot_model() -> Result {
    let disk = Arc::new(MemoryDisk::new());
    let mut writer = Writer::open(disk.clone(), options())?;
    let mut model = BTreeMap::new();
    let mut seed = 17u64;
    let mut number = 0;
    for round in 0..48 {
        for _ in 0..7 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let k = vec![(seed >> 32) as u8 % 41];
            if seed & 3 == 0 {
                writer.delete(&k)?;
                model.remove(&k);
            } else {
                let v = seed.to_le_bytes().to_vec();
                writer.put(&k, &v)?;
                model.insert(k, v);
            }
        }
        assert_eq!(writer.commit_number(), number);
        number = writer.commit()?;
        let reader = Reader::open(disk.clone(), options())?;
        for r in [writer.reader(), &reader] {
            assert_eq!(r.commit_number(), number);
            assert_eq!(
                r.range(None, None, usize::MAX)?,
                model
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<Vec<_>>()
            );
            for k in 0..41 {
                assert_eq!(r.get(&[k])?, model.get(&vec![k]).cloned());
            }
            assert_eq!(
                r.range(Some(&[12]), Some(&[30]), 5)?,
                model
                    .range(vec![12]..vec![30])
                    .take(5)
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<Vec<_>>()
            );
            r.check()?;
        }
        drop(reader);
        if round % 3 == 0 {
            number = writer.upkeep()?.commit;
        }
        if round % 8 == 0 {
            drop(writer);
            writer = Writer::open(disk.clone(), options())?;
            assert_eq!(writer.commit_number(), number);
        }
    }
    Ok(())
}
#[test]
fn records_pieces_first_stands_and_upkeep() -> Result {
    use jsr_record::{Key, Part, Record, encode};
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    let mut keys = Vec::new();
    for i in 0..10 {
        let k = Key {
            fingerprint: [i; 32],
            kind: "unknown",
            form: 19,
            given: b"",
            maker: b"test",
            bounds: b"",
        };
        let raw = encode(
            &k,
            &[Part {
                name: "opaque",
                bytes: b"first",
            }],
        )?;
        let other = encode(
            &k,
            &[Part {
                name: "opaque",
                bytes: b"other",
            }],
        )?;
        let key = Record::read(&raw, 4096, None)?.key.to_vec();
        w.add_record(&raw)?;
        w.add_record(&other)?;
        keys.push((key, raw));
    }
    w.add_piece("alpha", b"piece bytes")?;
    assert_eq!(w.reader().pieces()?.len(), 0);
    w.commit()?;
    for (k, raw) in &keys {
        assert_eq!(w.reader().record(k)?, Some(raw.clone()));
        w.add_record(&encode(
            &Key {
                fingerprint: [k[0]; 32],
                kind: "unknown",
                form: 19,
                given: b"",
                maker: b"test",
                bounds: b"",
            },
            &[Part {
                name: "opaque",
                bytes: b"third",
            }],
        )?)?;
    }
    w.commit()?;
    for (k, _) in keys.iter().step_by(2) {
        w.remove_record(k)?;
    }
    w.drop_piece("alpha")?;
    w.add_piece("beta", b"new piece")?;
    w.commit()?;
    for _ in 0..12 {
        w.upkeep()?;
    }
    w.reader().check()?;
    drop(w);
    let r = Reader::open(d, options())?;
    for (i, (k, raw)) in keys.iter().enumerate() {
        assert_eq!(
            r.record(k)?,
            if i % 2 == 0 { None } else { Some(raw.clone()) }
        );
        assert_eq!(r.record_keys(&[i as u8])?.len(), usize::from(i % 2 == 1));
    }
    assert_eq!(r.piece("beta", 1, 3)?, Some(b"ew ".to_vec()));
    assert!(r.piece("beta", 8, 10).is_err());
    assert_eq!(r.piece("alpha", 0, 0)?, None);
    Ok(())
}
#[test]
fn pinned_reader_and_gone_without_pin() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    w.put(b"k", b"old")?;
    w.commit()?;
    let pinned = Reader::open(d.clone(), options())?;
    let no_pin = Reader::open(Arc::new(NoPin(d.clone())), options())?;
    for i in 0u64..100 {
        w.put(b"k", &i.to_le_bytes())?;
        w.commit()?;
        w.upkeep()?;
    }
    assert_eq!(pinned.get(b"k")?, Some(b"old".to_vec()));
    drop(pinned);
    w.put(b"k", b"end")?;
    w.commit()?;
    assert_eq!(
        no_pin.get(b"k").err().map(|e| e.kind),
        Some(jsr_store::Kind::Gone)
    );
    Ok(())
}
#[test]
fn reader_readonly_and_one_writer() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    w.put(b"a", b"b")?;
    w.commit()?;
    let before = d.list()?;
    let bytes = before
        .iter()
        .map(|e| Ok((e.name.clone(), d.read(&e.name, 0, e.length as usize)?)))
        .collect::<std::result::Result<Vec<_>, jsr_store::Error>>()?;
    assert_eq!(
        Writer::open(d.clone(), options()).err().map(|e| e.kind),
        Some(jsr_store::Kind::Locked)
    );
    {
        let r = Reader::open(d.clone(), options())?;
        r.check()?;
        r.range(None, None, 100)?;
    }
    let after = d.list()?;
    assert_eq!(before.len(), after.len());
    for (n, b) in bytes {
        assert_eq!(d.read(&n, 0, b.len())?, b);
    }
    drop(w);
    Writer::open(d, options())?;
    Ok(())
}

#[test]
fn merge_preserves_untouched_and_deletion() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d, options())?;
    // A large untouched run, followed by three similar small runs.
    for i in 0u32..100 {
        w.put(&i.to_be_bytes(), &[7; 40])?;
    }
    w.put(b"deleted", b"old")?;
    w.commit()?;
    w.put(b"new", b"first")?;
    w.commit()?;
    w.put(b"new", b"second")?;
    w.delete(b"deleted")?;
    w.commit()?;
    w.put(b"new", b"third")?;
    w.commit()?;
    let expected = w.reader().range(None, None, usize::MAX)?;
    assert!(w.upkeep()?.merged_runs > 0);
    assert_eq!(w.reader().range(None, None, usize::MAX)?, expected);
    assert_eq!(w.reader().get(b"deleted")?, None);
    assert_eq!(w.reader().get(b"new")?, Some(b"third".to_vec()));
    Ok(())
}
#[test]
fn record_requested_key_is_checked_independently_of_checksum() -> Result {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), options())?;
    let mut k = jsr_record::Key {
        fingerprint: [3; 32],
        kind: "unknown",
        form: 1,
        given: b"",
        maker: b"maker",
        bounds: b"",
    };
    let raw = jsr_record::encode(&k, &[])?;
    let key = jsr_record::Record::read(&raw, 4096, None)?.key.to_vec();
    w.add_record(&raw)?;
    w.commit()?;
    k.fingerprint = [4; 32];
    let wrong = jsr_record::encode(&k, &[])?;
    let name = d
        .list()?
        .into_iter()
        .find(|e| e.name.starts_with("rec-"))
        .ok_or("no record file")?
        .name;
    d.fixture()
        .replace_bytes(&name, jsr_record::file([wrong.as_slice()]))?;
    assert_eq!(
        w.reader().record(&key).err().map(|e| e.kind),
        Some(jsr_store::Kind::Damaged)
    );
    Ok(())
}
