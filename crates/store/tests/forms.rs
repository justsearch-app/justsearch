#![allow(clippy::unwrap_used)]
mod support;
use jsr_store::{Kind, Options, Reader, Writer, disk::Disk, memory::MemoryDisk};
use std::sync::Arc;
use support::{Observed, image, record};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
fn u32_at(b: &[u8], p: usize) -> usize {
    u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as usize
}
fn u64_at(b: &[u8], p: usize) -> usize {
    u64::from_le_bytes(b[p..p + 8].try_into().unwrap()) as usize
}
fn blob_end(b: &[u8], p: usize) -> usize {
    p + 4 + u32_at(b, p)
}
fn seal(b: &mut [u8], start: usize, end: usize) {
    let sum = jsr_record::checksum(&b[start..end - 32]);
    b[end - 32..end].copy_from_slice(&sum);
}
fn fixture() -> Result<Arc<MemoryDisk>> {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), Options::small())?;
    w.put(b"key", b"value")?;
    for id in [1, 2] {
        w.add_record(&record(id, b"record content").1)?;
    }
    w.add_piece("alpha", &[42; 600])?;
    w.commit()?;
    Ok(d)
}
fn named(d: &MemoryDisk, prefix: &str) -> String {
    d.list()
        .unwrap()
        .into_iter()
        .find(|e| e.name.starts_with(prefix))
        .unwrap()
        .name
}
fn bytes(d: &MemoryDisk, name: &str) -> Vec<u8> {
    d.read(name, 0, d.length(name).unwrap() as usize).unwrap()
}
/// Field offsets are walked from the documented form, independently of the store decoder.
#[derive(Clone)]
struct Field {
    label: String,
    offset: usize,
    width: usize,
    seal_start: usize,
    seal_end: usize,
}
fn field(v: &mut Vec<Field>, label: &str, offset: usize, width: usize, start: usize, end: usize) {
    v.push(Field {
        label: label.into(),
        offset,
        width,
        seal_start: start,
        seal_end: end,
    });
}
fn manifest_fields(b: &[u8]) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut p = 20;
    for (role, extra) in [("run", 4), ("records", 8), ("piece", 8)] {
        field(&mut fields, &format!("{role} count"), p, 4, 0, b.len());
        let count = u32_at(b, p);
        p += 4;
        for _ in 0..count {
            if role == "piece" {
                field(&mut fields, "piece logical name length", p, 4, 0, b.len());
                p = blob_end(b, p);
            }
            field(
                &mut fields,
                &format!("{role} filename length"),
                p,
                4,
                0,
                b.len(),
            );
            p = blob_end(b, p);
            field(
                &mut fields,
                &format!("{role} physical length"),
                p,
                8,
                0,
                b.len(),
            );
            p += 8;
            if role == "run" {
                field(&mut fields, "run level", p, 4, 0, b.len());
                field(&mut fields, "run entries", p + 4, 8, 0, b.len());
                field(&mut fields, "run deletions", p + 12, 8, 0, b.len());
                p += 20;
                field(&mut fields, "run first key length", p, 4, 0, b.len());
                p = blob_end(b, p);
                field(&mut fields, "run last key length", p, 4, 0, b.len());
                p = blob_end(b, p);
                continue;
            }
            if extra == 8 {
                field(
                    &mut fields,
                    &format!("{role} content/dead length"),
                    p,
                    8,
                    0,
                    b.len(),
                );
            }
            p += extra;
        }
    }
    assert_eq!(p, b.len() - 32);
    fields
}
fn run_fields(b: &[u8]) -> Vec<Field> {
    let mut fields = Vec::new();
    field(&mut fields, "index offset", 12, 8, 0, 60);
    field(&mut fields, "index length", 20, 8, 0, 60);
    let index = u64_at(b, 12);
    let count = u32_at(b, index);
    let mut p = index + 4;
    field(&mut fields, "index block count", index, 4, index, b.len());
    for _ in 0..count {
        field(&mut fields, "first key length", p, 4, index, b.len());
        p = blob_end(b, p);
        field(&mut fields, "last key length", p, 4, index, b.len());
        p = blob_end(b, p);
        let start = u64_at(b, p);
        let end = start + u64_at(b, p + 8);
        field(&mut fields, "block offset", p, 8, index, b.len());
        field(&mut fields, "block length", p + 8, 8, index, b.len());
        p += 16;
        let mut row = start;
        while row < end - 32 {
            let internal = b[row + 4];
            field(&mut fields, "row key length", row, 4, start, end);
            row = blob_end(b, row);
            let size = u32_at(b, row);
            if size != u32::MAX as usize {
                field(&mut fields, "row value length", row, 4, start, end);
                if internal == 1 {
                    let at = row + 4;
                    field(
                        &mut fields,
                        "record pointer filename length",
                        at,
                        4,
                        start,
                        end,
                    );
                    let at = blob_end(b, at);
                    field(&mut fields, "record pointer offset", at, 8, start, end);
                    field(&mut fields, "record pointer length", at + 8, 8, start, end);
                }
                row += 4 + size;
            } else {
                row += 4;
            }
        }
        assert_eq!(row, end - 32);
    }
    field(&mut fields, "filter bits", p, 8, index, b.len());
    let bits = u64_at(b, p);
    p += 8 + bits.div_ceil(8);
    assert_eq!(p, b.len() - 32);
    fields
}
#[test]
fn huge_store_fields_are_bounded_before_read_or_allocation() -> Result {
    let base = fixture()?;
    let mut cases = 0;
    for prefix in ["commit-", "run-", "piece-"] {
        let name = named(&base, prefix);
        let original = bytes(&base, &name);
        let fields = match prefix {
            "commit-" => manifest_fields(&original),
            "run-" => run_fields(&original),
            _ => vec![
                Field {
                    label: "piece logical length".into(),
                    offset: 12,
                    width: 8,
                    seal_start: 0,
                    seal_end: 56,
                },
                Field {
                    label: "piece block length".into(),
                    offset: 20,
                    width: 4,
                    seal_start: 0,
                    seal_end: 56,
                },
            ],
        };
        for f in fields {
            cases += 1;
            let values = if f.width == 4 {
                vec![u32::MAX as u64 - 1, 1 << 31]
            } else {
                vec![u64::MAX, 1 << 63, 1 << 61, 7 * (1 << 61) + 224]
            };
            for value in values {
                for options in bound_sets() {
                    let d = Arc::new(base.fork()?);
                    let mut b = original.clone();
                    b[f.offset..f.offset + f.width]
                        .copy_from_slice(&value.to_le_bytes()[..f.width]);
                    seal(&mut b, f.seal_start, f.seal_end);
                    d.fixture().replace_bytes(&name, b)?;
                    let before = image(d.as_ref())?;
                    let mut observed = Observed::new(d.clone());
                    observed.read_bound = 4096;
                    let result =
                        Reader::open(Arc::new(observed), options.clone()).and_then(|r| r.check());
                    assert_eq!(
                        result.err().map(|e| e.kind),
                        Some(Kind::Damaged),
                        "{prefix} {} value={value} {options:?}",
                        f.label
                    );
                    assert_eq!(image(d.as_ref())?, before);
                }
            }
        }
    }
    assert_eq!(cases, 43);
    eprintln!("huge fields: {cases} checksum-correct mutations");
    Ok(())
}
#[test]
fn unknown_store_forms_are_distinct_and_read_only() -> Result {
    let base = fixture()?;
    for prefix in ["commit-", "run-", "piece-"] {
        let d = Arc::new(base.fork()?);
        let n = named(&d, prefix);
        let mut b = bytes(&d, &n);
        b[8..12].copy_from_slice(&99u32.to_le_bytes());
        let end = match prefix {
            "run-" => 60,
            "piece-" => 56,
            _ => b.len(),
        };
        seal(&mut b, 0, end);
        d.fixture().replace_bytes(&n, b)?;
        // An interrupted write can coexist with a store from a later version.
        // Refusing that version must not run recovery and delete its files first.
        d.fixture().create("run-orphan", b"unfinished")?;
        let before = image(d.as_ref())?;
        for writer in [false, true] {
            let result = if writer {
                Writer::open(d.clone(), Options::small()).and_then(|w| w.reader().check())
            } else {
                Reader::open(d.clone(), Options::small()).and_then(|r| r.check())
            };
            assert_eq!(
                result.err().map(|e| e.kind),
                Some(Kind::AnotherForm),
                "{prefix} writer={writer}"
            );
            assert_eq!(image(d.as_ref())?, before, "{prefix} writer={writer}");
        }
    }
    Ok(())
}
#[test]
fn pointer_to_other_valid_record_is_refused_by_key() -> Result {
    let d = fixture()?;
    let n = named(&d, "run-");
    let mut b = bytes(&d, &n);
    let fields = run_fields(&b);
    let offsets: Vec<_> = fields
        .iter()
        .filter(|f| f.label == "record pointer offset")
        .collect();
    assert_eq!(offsets.len(), 2);
    let other = b[offsets[1].offset..offsets[1].offset + 8].to_vec();
    b[offsets[0].offset..offsets[0].offset + 8].copy_from_slice(&other);
    seal(&mut b, offsets[0].seal_start, offsets[0].seal_end);
    d.fixture().replace_bytes(&n, b)?;
    let r = Reader::open(d, Options::small())?;
    assert_eq!(
        r.record(&record(2, b"").0)?,
        Some(record(2, b"record content").1)
    );
    assert_eq!(
        r.record(&record(1, b"").0).err().map(|e| e.kind),
        Some(Kind::Damaged)
    );
    assert_eq!(r.check().err().map(|e| e.kind), Some(Kind::Damaged));
    Ok(())
}

#[test]
fn run_index_bound_is_checked_before_reading() -> Result {
    let d = fixture()?;
    let name = named(&d, "run-");
    let b = bytes(&d, &name);
    let mut options = Options::small();
    options.max_index_bytes = u64_at(&b, 20) - 1;
    let observed = Arc::new(Observed::new(d));
    let r = Reader::open(observed.clone(), options)?;
    let before = observed.disk.stats()?.read_bytes;
    assert_eq!(r.get(b"key").err().map(|e| e.kind), Some(Kind::Damaged));
    assert_eq!(
        observed.disk.stats()?.read_bytes - before,
        60,
        "only the run header may be read"
    );
    Ok(())
}

#[test]
fn damage_in_each_piece_block_is_detected_on_read_and_check() -> Result {
    let base = fixture()?;
    let name = named(&base, "piece-");
    let b = bytes(&base, &name);
    let size = u64_at(&b, 12);
    let block = u32_at(&b, 20);
    assert!(size.div_ceil(block) >= 3);
    for i in 0..size.div_ceil(block) {
        let d = Arc::new(base.fork()?);
        d.fixture().change(&name, 56 + i * (block + 32))?;
        let r = Reader::open(d.clone(), Options::small())?;
        // Only the requested block must be read; an untouched block still works.
        let good = if i == 0 { 1 } else { 0 };
        assert_eq!(r.piece("alpha", (good * block) as u64, 1)?, Some(vec![42]));
        assert_eq!(
            r.piece("alpha", (i * block) as u64, 1)
                .err()
                .map(|e| e.kind),
            Some(Kind::Damaged),
            "read block {i}"
        );
        let fresh = Reader::open(d, Options::small())?;
        assert_eq!(
            fresh.check().err().map(|e| e.kind),
            Some(Kind::Damaged),
            "check block {i}"
        );
    }
    Ok(())
}

// The format ceilings differ for the two u32 byte fields and the file count.
type Limit = (&'static str, u64, fn(&mut Options, u64));
fn limits() -> [Limit; 12] {
    [
        ("block_bytes", (1 << 32) - 2, |o, n| {
            o.block_bytes = n as usize
        }),
        ("record_file_bytes", 1 << 48, |o, n| {
            o.record_file_bytes = n as usize
        }),
        ("rewrite_dead_bytes", 1 << 48, |o, n| {
            o.rewrite_dead_bytes = n
        }),
        ("upkeep_bytes", 1 << 48, |o, n| o.upkeep_bytes = n),
        ("max_item_bytes", (1 << 32) - 2, |o, n| {
            o.max_item_bytes = n as usize
        }),
        ("max_file_bytes", 1 << 48, |o, n| o.max_file_bytes = n),
        ("max_manifest_bytes", 1 << 48, |o, n| {
            o.max_manifest_bytes = n as usize
        }),
        ("max_index_bytes", 1 << 48, |o, n| {
            o.max_index_bytes = n as usize
        }),
        ("run_fanout", 1 << 32, |o, n| o.run_fanout = n as usize),
        ("level0_files", 1 << 32, |o, n| o.level0_files = n as usize),
        ("max_files", (1 << 32) - 1, |o, n| o.max_files = n as usize),
        ("open_attempts", 1 << 32, |o, n| {
            o.open_attempts = n as usize
        }),
    ]
}
fn bound_sets() -> Vec<Options> {
    let mut sets = vec![Options::small(), Options::default()];
    for (name, ceiling, set) in limits().into_iter().take(8) {
        let mut o = Options::small();
        set(&mut o, ceiling);
        if name == "block_bytes" {
            o.max_item_bytes = ceiling as usize;
        }
        if name == "record_file_bytes" {
            o.max_file_bytes = ceiling;
            o.upkeep_bytes = ceiling;
        }
        sets.push(o);
    }
    let mut all = Options::small();
    for (_, ceiling, set) in limits().into_iter().take(8) {
        set(&mut all, ceiling);
    }
    sets.push(all.clone());
    for (_, ceiling, set) in limits().into_iter().skip(8) {
        set(&mut all, ceiling);
    }
    sets.push(all);
    sets
}
#[test]
fn opening_bounds_are_validated_before_disk_calls() -> Result {
    let base = fixture()?;
    for o in bound_sets() {
        let d = Arc::new(base.fork()?);
        Reader::open(d.clone(), o.clone())?.check()?;
        Writer::open(d, o)?.reader().check()?;
    }
    let mut invalid = Vec::new();
    for (name, ceiling, set) in limits() {
        for value in [ceiling + 1, u64::MAX, 0] {
            if name == "rewrite_dead_bytes" && value == 0 {
                continue;
            }
            let mut o = Options::small();
            set(&mut o, value);
            invalid.push(o);
        }
    }
    for (index, value) in [(0, 63), (0, 1024 * 1024 + 1), (8, 1), (1, 7), (4, 255)] {
        let mut o = Options::small();
        limits()[index].2(&mut o, value);
        invalid.push(o);
    }
    let mut o = Options::small();
    o.record_file_bytes = o.max_file_bytes as usize + 1;
    invalid.push(o);
    let mut o = Options::small();
    o.record_file_bytes = o.upkeep_bytes as usize + 1;
    invalid.push(o);
    for o in invalid {
        for committed in [false, true] {
            let d = if committed {
                Arc::new(base.fork()?)
            } else {
                Arc::new(MemoryDisk::new())
            };
            let before = image(d.as_ref())?;
            let observed = Arc::new(Observed::new(d.clone()));
            assert_eq!(
                Reader::open(observed.clone(), o.clone())
                    .err()
                    .map(|e| e.kind),
                Some(Kind::Usage),
                "{o:?}"
            );
            assert_eq!(
                Writer::open(observed.clone(), o.clone())
                    .err()
                    .map(|e| e.kind),
                Some(Kind::Usage),
                "{o:?}"
            );
            assert!(observed.events.lock().unwrap().is_empty(), "{o:?}");
            assert_eq!(image(d.as_ref())?, before);
        }
    }
    Ok(())
}
#[test]
fn wrapped_piece_lengths_are_damage_under_every_bound() -> Result {
    // 56 + size + ceil(size / 224) * 32 wraps to 312 for this hostile size.
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), Options::small())?;
    w.add_piece("alpha", &[42; 224])?;
    w.commit()?;
    drop(w);
    let name = named(&d, "piece-");
    let mut b = bytes(&d, &name);
    assert_eq!(b.len(), 312);
    b[12..20].copy_from_slice(&(7 * (1u64 << 61) + 224).to_le_bytes());
    b[20..24].copy_from_slice(&224u32.to_le_bytes());
    seal(&mut b, 0, 56);
    d.fixture().replace_bytes(&name, b)?;
    for o in bound_sets() {
        let mut observed = Observed::new(d.clone());
        observed.read_bound = 4096;
        let r = Reader::open(Arc::new(observed), o)?;
        assert_eq!(
            r.piece("alpha", 0, 0).err().map(|e| e.kind),
            Some(Kind::Damaged)
        );
        assert_eq!(r.check().err().map(|e| e.kind), Some(Kind::Damaged));
    }
    Ok(())
}
#[test]
fn full_check_rejects_appended_committed_bytes() -> Result {
    let base = fixture()?;
    for prefix in ["run-", "piece-", "commit-", "rec-"] {
        let d = Arc::new(base.fork()?);
        let r = Reader::open(d.clone(), Options::small())?;
        // Cache the run index before changing its physical length.
        r.get(b"key")?;
        let name = named(&d, prefix);
        let mut b = bytes(&d, &name);
        b.push(0);
        d.fixture().replace_bytes(&name, b)?;
        assert_eq!(
            r.check().err().map(|e| e.kind),
            Some(Kind::Damaged),
            "{prefix}"
        );
    }
    Ok(())
}

/// C7: an index folder written by the store before the table was kept in levels (commit list
/// and table files of form 1; made with the example tool of that version: two commits, a
/// piece, a replaced and a deleted key). Reader and writer say "another form" and change
/// nothing.
#[test]
fn an_index_of_the_earlier_form_is_told_apart() -> Result {
    let files: [(&str, &[u8]); 7] = [
        (
            "justsearch-index",
            include_bytes!("data/form1/justsearch-index"),
        ),
        ("writer-lock", include_bytes!("data/form1/writer-lock")),
        (
            "commit-00000000000000000002",
            include_bytes!("data/form1/commit-00000000000000000002"),
        ),
        (
            "pin-00000000000000000002",
            include_bytes!("data/form1/pin-00000000000000000002"),
        ),
        (
            "piece-00000000000000000001-stage00000000000000000000",
            include_bytes!("data/form1/piece-00000000000000000001-stage00000000000000000000"),
        ),
        (
            "run-00000000000000000001-00000000000000000000",
            include_bytes!("data/form1/run-00000000000000000001-00000000000000000000"),
        ),
        (
            "run-00000000000000000002-00000000000000000000",
            include_bytes!("data/form1/run-00000000000000000002-00000000000000000000"),
        ),
    ];
    let d = Arc::new(MemoryDisk::new());
    for (name, bytes) in files {
        d.fixture().create(name, bytes)?;
        d.fixture().flush(name)?;
    }
    d.fixture().flush_dir()?;
    let before = image(d.as_ref())?;
    for options in [Options::small(), Options::default()] {
        for writer in [false, true] {
            let result = if writer {
                Writer::open(d.clone(), options.clone()).map(drop)
            } else {
                Reader::open(d.clone(), options.clone()).map(drop)
            };
            assert_eq!(
                result.err().map(|e| e.kind),
                Some(Kind::AnotherForm),
                "writer={writer}"
            );
            assert_eq!(image(d.as_ref())?, before, "writer={writer}");
        }
    }
    Ok(())
}

#[test]
fn record_inspection_only_sees_the_verified_requested_record() -> Result {
    let disk = fixture()?;
    let (key, expected) = record(1, b"record content");
    let reader = Reader::open(disk.clone(), Options::small())?;
    assert_eq!(
        reader.inspect_record(&key, |parsed| parsed.bytes.to_vec())?,
        Some(expected)
    );
    let mut called = false;
    assert_eq!(
        reader.inspect_record(&record(3, b"").0, |_| called = true)?,
        None
    );
    assert!(!called);
    drop(reader);

    // Keep length, framing and checksum valid but replace the first record
    // with the second. No callback may see the wrong file, even temporarily.
    let name = named(&disk, "rec-");
    let mut bytes = bytes(&disk, &name);
    let other = record(2, b"record content").1;
    bytes[8..8 + other.len()].copy_from_slice(&other);
    disk.fixture().replace_bytes(&name, bytes)?;
    let reader = Reader::open(disk, Options::small())?;
    let result = reader.inspect_record(&key, |_| called = true);
    assert!(!called);
    assert_eq!(result.err().map(|e| e.kind), Some(Kind::Damaged));
    Ok(())
}

#[test]
fn records_inspected_together_are_each_the_verified_requested_one() -> Result {
    let disk = fixture()?;
    let (one, two) = (record(1, b"record content"), record(2, b"record content"));
    let absent = record(3, b"").0;
    let keys = [two.0.clone(), absent, one.0.clone(), two.0.clone()];
    let reader = Reader::open(disk.clone(), Options::small())?;
    let mut seen = vec![None; keys.len()];
    reader.inspect_records(&keys, |i, parsed| seen[i] = Some(parsed.bytes.to_vec()))?;
    assert_eq!(
        seen,
        [Some(two.1.clone()), None, Some(one.1), Some(two.1.clone())]
    );
    reader.inspect_records(&[], |_, _| panic!("no key, no record"))?;
    drop(reader);

    // The first record replaced by the second: nothing is seen under its key.
    let name = named(&disk, "rec-");
    let mut bytes = bytes(&disk, &name);
    bytes[8..8 + two.1.len()].copy_from_slice(&two.1);
    disk.fixture().replace_bytes(&name, bytes)?;
    let reader = Reader::open(disk, Options::small())?;
    let mut wrong = false;
    let result = reader.inspect_records(&keys, |i, _| wrong |= i == 2);
    assert!(!wrong);
    assert_eq!(result.err().map(|e| e.kind), Some(Kind::Damaged));
    Ok(())
}
