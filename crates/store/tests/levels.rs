//! The table in levels: equality with a plain table while steps move files down, what the
//! commit list says of the files, the bounds of a step, the cache, deletions that go, and a
//! stop at every disk operation of every kind of step.
#![allow(clippy::unwrap_used, clippy::unreachable, dead_code)]
#[path = "support/crashes.rs"]
mod crashes;
mod support;
use jsr_store::{
    Kind, Options, Reader, Upkeep, Writer,
    disk::Disk,
    memory::{Fault, MemoryDisk},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use support::Observed;
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
type Table = BTreeMap<Vec<u8>, Vec<u8>>;

/// Triggers set low: a few hundred small rows reach four levels, a push meets more files
/// below it than its budget takes, and the cache holds two or three index sections.
fn tiny() -> Options {
    Options {
        block_bytes: 64,
        run_fanout: 3,
        table_file_bytes: 512,
        cache_bytes: 1024,
        record_file_bytes: 512,
        upkeep_bytes: 1500,
        ..Options::small()
    }
}
/// Upkeep until nothing is due. A fault that keeps a step due for ever fails here.
fn drain(w: &mut Writer) -> Result {
    for _ in 0..5000 {
        if !w.upkeep()?.more {
            return Ok(());
        }
    }
    Err("upkeep is still due after 5,000 steps".into())
}
fn target(o: &Options, level: u32) -> u64 {
    o.table_file_bytes * (o.run_fanout as u64).pow(level)
}
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}
fn key(n: u64) -> Vec<u8> {
    format!("key-{n:05}").into_bytes()
}
#[derive(Clone, Debug)]
struct File {
    level: u32,
    name: String,
    length: u64,
    entries: u64,
    deletions: u64,
    first: Vec<u8>,
    last: Vec<u8>,
}
fn shape(r: &Reader) -> Result<Vec<File>> {
    Ok(r.levels()?
        .into_iter()
        .map(
            |(level, name, length, entries, deletions, first, last)| File {
                level,
                name,
                length,
                entries,
                deletions,
                first,
                last,
            },
        )
        .collect())
}
fn of(files: &[File], level: u32) -> impl Iterator<Item = &File> {
    files.iter().filter(move |f| f.level == level)
}
fn sum(files: &[File], level: u32) -> u64 {
    of(files, level).map(|f| f.length).sum()
}
fn largest(files: &[File], level: u32) -> u64 {
    of(files, level).map(|f| f.length).max().unwrap_or(0)
}
fn deepest(files: &[File]) -> u32 {
    files.iter().map(|f| f.level).max().unwrap_or(0)
}
fn mostly_deletions(f: &File) -> bool {
    f.deletions > 0 && f.deletions >= f.entries - f.deletions
}

/// What the commit list must say of the table at any moment (C2).
fn list_is_true(files: &[File]) {
    for level in 1..=deepest(files) {
        let level: Vec<&File> = of(files, level).collect();
        for pair in level.windows(2) {
            assert!(
                pair[0].last < pair[1].first,
                "files of a level overlap or are out of order: {} {}",
                pair[0].name,
                pair[1].name
            );
        }
    }
    for f in files {
        assert!(f.first <= f.last && f.entries > 0 && f.deletions <= f.entries);
    }
    let deepest = deepest(files);
    if deepest >= 1 {
        assert!(
            of(files, deepest).all(|f| f.deletions == 0),
            "a deletion is left in the deepest level"
        );
    }
}
/// What holds once upkeep says nothing more is due (C2).
fn nothing_is_due(files: &[File], o: &Options) {
    assert!(
        of(files, 0).count() < o.level0_files,
        "level 0 at its trigger"
    );
    for level in 1..deepest(files) {
        assert!(
            sum(files, level) <= target(o, level),
            "level {level} over its target"
        );
    }
    assert!(
        !files
            .iter()
            .any(|f| f.level < deepest(files).max(1) && mostly_deletions(f)),
        "a file that is mostly deletions is left"
    );
}

#[derive(Default, Debug)]
struct Seen {
    level0: bool,
    level0_left_some: bool,
    push: bool,
    several: bool,
    cut: bool,
    deletions: bool,
    records: bool,
    deepest: u32,
}
/// The bounds of one step (C3), judged from the lists before and after it.
/// The longest entry of a table file as its blocks hold it: two lengths of four bytes, the key
/// and the value. Read from the file's own bytes, by the form the README describes.
fn largest_entry(d: &dyn Disk, name: &str, blocks_end: u64) -> u64 {
    let u32_at = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let length = d.length(name).unwrap();
    let index = d
        .read(name, blocks_end, (length - blocks_end) as usize)
        .unwrap();
    let (mut at, mut largest) = (4, 0);
    for _ in 0..u32_at(&index, 0) {
        for _ in 0..2 {
            at += 4 + u32_at(&index, at) as usize;
        }
        let offset = u64::from_le_bytes(index[at..at + 8].try_into().unwrap());
        let size = u64::from_le_bytes(index[at + 8..at + 16].try_into().unwrap()) as usize;
        at += 16;
        let block = d.read(name, offset, size).unwrap();
        let mut p = 0;
        while p < size - 32 {
            let key = u32_at(&block, p) as usize;
            let value = match u32_at(&block, p + 4 + key) {
                u32::MAX => 0,
                n => n as usize,
            };
            largest = largest.max(8 + key + value);
            p += 8 + key + value;
        }
    }
    largest as u64
}
/// The longest index section among these files, as bytes 20..28 of each file say.
fn largest_index(d: &dyn Disk, files: &[File]) -> u64 {
    let section =
        |f: &File| u64::from_le_bytes(d.read(&f.name, 20, 8).unwrap().try_into().unwrap());
    files.iter().map(section).max().unwrap_or(0)
}
fn judge(d: &dyn Disk, before: &[File], after: &[File], u: &Upkeep, o: &Options, seen: &mut Seen) {
    let had: BTreeSet<&str> = before.iter().map(|f| f.name.as_str()).collect();
    let has: BTreeSet<&str> = after.iter().map(|f| f.name.as_str()).collect();
    match u.step {
        "level0" => {
            seen.level0 = true;
            assert_eq!(u.from, Some(0));
            assert!(
                sum(before, 1) <= target(o, 1),
                "level 1 is over its target when a level-0 step starts"
            );
            assert!(u.input_bytes <= o.upkeep_bytes.max(largest(before, 0)) + sum(before, 1));
            // The oldest files go first: those taken are the front of level 0.
            let taken = of(before, 0)
                .take_while(|f| !has.contains(f.name.as_str()))
                .count();
            assert!(taken >= 1);
            assert!(
                of(before, 0)
                    .skip(taken)
                    .all(|f| has.contains(f.name.as_str())),
                "a level-0 step took a newer file and left an older one"
            );
            seen.level0_left_some |= of(before, 0).count() > taken;
        }
        "push" | "deletions" => {
            let from = u.from.unwrap();
            assert!(from >= 1);
            assert!(
                u.input_bytes
                    <= largest(before, from) + o.upkeep_bytes.max(largest(before, from + 1)),
                "a push took more than one file and the budget below it"
            );
            assert_eq!(
                of(before, from)
                    .filter(|f| !has.contains(f.name.as_str()))
                    .count(),
                1,
                "a push takes one file of its level"
            );
            if u.step == "push" {
                assert!(sum(before, from) > target(o, from));
                seen.push = true;
            } else {
                seen.deletions = true;
            }
            seen.cut |= of(after, from).count() == of(before, from).count();
            seen.several |= u.outputs >= 3;
        }
        "records" => seen.records = true,
        other => unreachable!("unknown step {other}"),
    }
    for f in after
        .iter()
        .filter(|f| f.level >= 1 && !had.contains(f.name.as_str()))
    {
        // Bytes 12..20 of a table file: where its blocks end and its index section starts.
        let at = u64::from_le_bytes(d.read(&f.name, 12, 8).unwrap().try_into().unwrap());
        assert!(
            at - 60 <= o.table_file_bytes + largest_entry(d, &f.name, at),
            "{}: {} bytes of blocks, the file target is {}",
            f.name,
            at - 60,
            o.table_file_bytes
        );
    }
    seen.deepest = seen.deepest.max(deepest(after));
}

#[derive(Default, Clone)]
struct Model {
    table: Table,
    records: BTreeMap<Vec<u8>, Vec<u8>>,
    removed: Vec<Vec<u8>>,
    pieces: BTreeMap<String, u64>,
}
const KEYS: u64 = 700;
fn compare(r: &Reader, m: &Model, rng: &mut Rng) -> Result {
    let all: Vec<_> = m
        .table
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    assert_eq!(r.range(None, None, usize::MAX)?, all);
    for _ in 0..16 {
        let k = key(rng.below(KEYS));
        assert_eq!(r.get(&k)?, m.table.get(&k).cloned(), "get");
    }
    for _ in 0..4 {
        let (a, b) = (rng.below(KEYS), rng.below(KEYS));
        let (a, b) = (key(a.min(b)), key(a.max(b)));
        let limit = rng.below(40) as usize;
        let bounded: Vec<_> = m
            .table
            .range(a.clone()..b.clone())
            .take(limit)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert_eq!(r.range(Some(&a), Some(&b), limit)?, bounded, "range");
        let open: Vec<_> = m
            .table
            .range(a.clone()..)
            .take(limit)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert_eq!(r.range(Some(&a), None, limit)?, open, "open range");
    }
    for (k, raw) in &m.records {
        assert_eq!(r.record(k)?.as_ref(), Some(raw), "record");
        assert_eq!(r.record_keys(&k[..32])?, vec![k.clone()], "record keys");
    }
    for k in &m.removed {
        assert_eq!(r.record(k)?, None, "removed record");
    }
    assert_eq!(
        r.pieces()?,
        m.pieces
            .iter()
            .map(|(n, l)| (n.clone(), *l))
            .collect::<Vec<_>>()
    );
    r.check()?;
    list_is_true(&shape(r)?);
    Ok(())
}
/// One round of changes, staged in the writer and in the model.
fn change(w: &mut Writer, m: &mut Model, rng: &mut Rng, round: u64) -> Result {
    if round % 9 == 8 {
        // A stretch of neighbouring keys goes: whole files become deletions.
        let from = rng.below(KEYS - 120);
        for n in from..from + 120 {
            w.delete(&key(n))?;
            m.table.remove(&key(n));
        }
    } else {
        for _ in 0..1 + rng.below(40) {
            let k = key(rng.below(KEYS));
            if rng.below(5) == 0 {
                w.delete(&k)?;
                m.table.remove(&k);
            } else {
                let v = vec![b'a' + (round % 26) as u8; 8 + rng.below(40) as usize];
                w.put(&k, &v)?;
                m.table.insert(k, v);
            }
        }
    }
    if round.is_multiple_of(3) {
        let (k, raw) =
            support::record(round as u8, &vec![round as u8; 100 + (round as usize % 90)]);
        if !m.records.contains_key(&k) && !m.removed.contains(&k) {
            w.add_record(&raw)?;
            m.records.insert(k, raw);
        }
    }
    if round % 5 == 4
        && let Some(k) = m.records.keys().next().cloned()
    {
        w.remove_record(&k)?;
        m.records.remove(&k);
        m.removed.push(k);
    }
    if round % 16 == 5 {
        let name = format!("piece-{round}");
        w.add_piece(&name, &vec![7; round as usize])?;
        m.pieces.insert(name, round);
    }
    if round % 16 == 13
        && let Some(name) = m.pieces.keys().next().cloned()
    {
        w.drop_piece(&name)?;
        m.pieces.remove(&name);
    }
    Ok(())
}

/// C1, C2, C3: a seeded stream against a plain table, with single steps, drained upkeep,
/// reopenings and a reader opened apart; every step judged against its bounds.
#[test]
fn a_table_in_levels_equals_a_plain_table() -> Result {
    let o = tiny();
    let memory = Arc::new(MemoryDisk::new());
    let disk = Arc::new(Observed::new(memory.clone()));
    let mut w = Writer::open(disk.clone(), o.clone())?;
    let mut m = Model::default();
    let mut rng = Rng(11);
    let mut seen = Seen::default();
    // Where each table file's index section lies, noted while the file exists.
    let mut index: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut learn = |r: &Reader| -> Result {
        for f in shape(r)? {
            if let std::collections::btree_map::Entry::Vacant(slot) = index.entry(f.name.clone()) {
                let b = memory.read(&f.name, 12, 16)?;
                slot.insert((
                    u64::from_le_bytes(b[..8].try_into().unwrap()),
                    u64::from_le_bytes(b[8..].try_into().unwrap()),
                ));
            }
        }
        Ok(())
    };
    for round in 0..150 {
        change(&mut w, &mut m, &mut rng, round)?;
        w.commit()?;
        learn(w.reader())?;
        compare(w.reader(), &m, &mut rng)?;
        let steps = [0, 1, 3, 5000][round as usize % 4];
        for _ in 0..steps {
            let before = shape(w.reader())?;
            let u = w.upkeep()?;
            if u.step == "none" {
                assert!(!u.more);
                nothing_is_due(&before, &o);
                break;
            }
            let after = shape(w.reader())?;
            learn(w.reader())?;
            judge(memory.as_ref(), &before, &after, &u, &o, &mut seen);
            compare(w.reader(), &m, &mut rng)?;
            let (bytes, bound, indexes) = w.reader().cache()?;
            assert!(
                bytes <= bound || (indexes == 1 && bytes <= largest_index(memory.as_ref(), &after)),
                "the cache holds {bytes} bytes in {indexes} index sections, its bound is {bound}"
            );
            if !u.more {
                nothing_is_due(&after, &o);
                break;
            }
        }
        if round % 10 == 9 {
            drop(w);
            w = Writer::open(disk.clone(), o.clone())?;
            compare(w.reader(), &m, &mut rng)?;
        }
        if round % 7 == 3 {
            let apart = Reader::open(disk.clone(), o.clone())?;
            compare(&apart, &m, &mut rng)?;
            let (bytes, bound, indexes) = apart.cache()?;
            assert!(bytes <= bound || indexes == 1);
            // With no cache at all a reader holds the one index section in use, counted as
            // its bytes in the file.
            let none = Options {
                cache_bytes: 0,
                ..o.clone()
            };
            let bare = Reader::open(disk.clone(), none)?;
            compare(&bare, &m, &mut rng)?;
            let (bytes, _, indexes) = bare.cache()?;
            let files = shape(&bare)?;
            assert!(
                indexes <= 1 && bytes <= largest_index(memory.as_ref(), &files),
                "without a cache: {bytes} bytes in {indexes} index sections"
            );
        }
    }
    eprintln!("levels stream: {seen:?}");
    assert!(
        seen.deepest >= 3,
        "the stream reached level {}",
        seen.deepest
    );
    assert!(seen.level0 && seen.level0_left_some && seen.push && seen.several);
    assert!(seen.cut, "no push was cut at the budget");
    assert!(seen.deletions && seen.records);
    // C3: no read of a table file is larger than one block or the file's index section.
    let reads = disk.reads.lock().unwrap();
    let mut table_reads = 0;
    for (name, offset, length) in reads.iter().filter(|r| r.0.starts_with("run-")) {
        table_reads += 1;
        let length = *length as u64;
        if *offset == 0 && length == 60 {
            continue;
        }
        let (at, len) = index[name];
        assert!(
            (*offset == at && length == len) || length <= o.block_bytes as u64 + 160,
            "a read of {length} bytes at {offset} of {name}: neither a block nor its index section"
        );
    }
    assert!(table_reads > 1000);
    Ok(())
}

/// C4: after most keys are deleted and upkeep is drained, their bytes are gone.
#[test]
fn deleted_content_goes() -> Result {
    let o = tiny();
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), o.clone())?;
    for round in 0..20 {
        for n in (0..1000).filter(|n| n % 20 == round) {
            w.put(&key(n), &[b'v'; 40])?;
        }
        w.commit()?;
        drain(&mut w)?;
    }
    let before = shape(w.reader())?;
    assert!(deepest(&before) >= 3, "only {} levels", deepest(&before));
    let bytes_before: u64 = before.iter().map(|f| f.length).sum();
    for round in 0..9 {
        for n in round * 100..(round + 1) * 100 {
            w.delete(&key(n))?;
        }
        w.commit()?;
    }
    drain(&mut w)?;
    let after = shape(w.reader())?;
    let bytes_after: u64 = after.iter().map(|f| f.length).sum();
    assert!(
        bytes_after * 2 < bytes_before,
        "nine tenths of the keys are deleted: {bytes_before} bytes before, {bytes_after} after"
    );
    assert_eq!(
        after.iter().map(|f| f.deletions).sum::<u64>(),
        0,
        "deletions are left after upkeep ended"
    );
    nothing_is_due(&after, &o);
    assert_eq!(w.reader().range(None, None, usize::MAX)?.len(), 100);
    w.reader().check()?;
    Ok(())
}

/// Level 0 has a trigger of its own. Set above the growth per level, level 0 holds one file
/// less than it says before a step merges it, and every answer equals a plain table on the
/// way: a caller whose commits are small does not have level 1 written again every few.
#[test]
fn level_0_holds_as_many_files_as_its_own_option_says() -> Result {
    let o = Options {
        level0_files: 7,
        ..tiny()
    };
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), o.clone())?;
    let mut table = Table::new();
    let mut most = 0;
    for n in 0..40u64 {
        let (k, v) = (key(n % 25), format!("value-{n}").into_bytes());
        w.put(&k, &v)?;
        table.insert(k, v);
        w.commit()?;
        drain(&mut w)?;
        let files = shape(w.reader())?;
        nothing_is_due(&files, &o);
        list_is_true(&files);
        most = most.max(of(&files, 0).count());
        let all: Table = w
            .reader()
            .range(None, None, usize::MAX)?
            .into_iter()
            .collect();
        assert_eq!(all, table, "after commit {n}");
    }
    assert_eq!(
        most, 6,
        "level 0 was merged before it held as many files as its option says"
    );
    let apart = Reader::open(disk, o)?;
    for (k, v) in &table {
        assert_eq!(apart.get(k)?.as_deref(), Some(v.as_slice()));
    }
    apart.check()?;
    Ok(())
}

/// No commit and no step fails on the bound of an index section or of a file: a file ends
/// before the entry that would take it past either, whatever its target says, and a row that
/// could not stand in a file by itself is refused when it is staged, the writer left as it was.
#[test]
fn a_file_ends_before_a_bound_of_its_form() -> Result {
    let cases = [
        (
            "index",
            Options {
                table_file_bytes: 1 << 20,
                upkeep_bytes: 1 << 20,
                max_index_bytes: 2048,
                ..tiny()
            },
        ),
        (
            "file",
            Options {
                table_file_bytes: 4096,
                upkeep_bytes: 1 << 20,
                max_file_bytes: 4096,
                ..tiny()
            },
        ),
    ];
    for (case, o) in cases {
        let disk = Arc::new(MemoryDisk::new());
        let mut w = Writer::open(disk.clone(), o.clone())?;
        let mut table = Table::new();
        let mut most = 0;
        // Commits that each fit a file and together do not, then one larger than a file may be.
        for (round, rows) in [(0u64, 60u64), (1, 60), (2, 60), (3, 60), (4, 60), (5, 600)] {
            for n in 0..rows {
                let (k, v) = (
                    key(round * 1000 + n),
                    format!("value-{round}-{n}").into_bytes(),
                );
                w.put(&k, &v)?;
                table.insert(k, v);
            }
            w.commit()
                .map_err(|e| format!("{case}: commit {round} failed: {e}"))?;
            drain(&mut w)
                .map_err(|e| format!("{case}: upkeep after commit {round} failed: {e}"))?;
            let files = shape(w.reader())?;
            list_is_true(&files);
            most = most.max(files.len());
            assert!(
                largest_index(disk.as_ref(), &files) <= o.max_index_bytes as u64,
                "{case}: an index section over its bound"
            );
            assert!(
                files.iter().all(|f| f.length <= o.max_file_bytes),
                "{case}: a file over its bound"
            );
        }
        assert!(most > 1, "{case}: the bound ended no file");
        // A row that no file could hold: refused where it is staged, nothing else changed.
        let long = vec![b'k'; 3000];
        for refused in [
            w.put(&long, b"v").unwrap_err(),
            w.delete(&long).unwrap_err(),
        ] {
            assert_eq!(refused.kind, Kind::Usage, "{case}: {refused}");
        }
        if case == "file" {
            let (_, record) = support::record(7, &[b'r'; 5000]);
            let refused = w.add_record(&record).unwrap_err();
            assert_eq!(refused.kind, Kind::Usage, "{case}: {refused}");
        }
        w.put(b"after", b"refusal")?;
        table.insert(b"after".to_vec(), b"refusal".to_vec());
        w.commit()?;
        drain(&mut w)?;
        let apart = Reader::open(disk, o)?;
        let all: Table = apart.range(None, None, usize::MAX)?.into_iter().collect();
        assert_eq!(all, table, "{case}");
        apart.check()?;
    }
    Ok(())
}

/// A step whose input is all deleted writes no file, and a table with nothing in it has none.
#[test]
fn everything_deleted_leaves_no_table_file() -> Result {
    let o = tiny();
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), o.clone())?;
    for round in 0..12 {
        for n in (0..600).filter(|n| n % 12 == round) {
            w.put(&key(n), &[b'v'; 30])?;
        }
        w.commit()?;
        drain(&mut w)?;
    }
    assert!(deepest(&shape(w.reader())?) >= 2);
    for round in 0..6 {
        for n in round * 100..(round + 1) * 100 {
            w.delete(&key(n))?;
        }
        w.commit()?;
        drain(&mut w)?;
    }
    assert!(shape(w.reader())?.is_empty(), "{:?}", shape(w.reader())?);
    assert!(w.reader().range(None, None, usize::MAX)?.is_empty());
    assert_eq!(w.reader().get(&key(5))?, None);
    w.reader().check()?;
    drop(w);
    let w = Writer::open(disk, o)?;
    assert!(w.reader().range(None, None, usize::MAX)?.is_empty());
    Ok(())
}

/// The state right before a step of each wanted kind, found in one seeded stream.
#[derive(Default)]
struct Bases {
    level0: Option<(MemoryDisk, Model)>,
    several: Option<(MemoryDisk, Model)>,
    cut: Option<(MemoryDisk, Model)>,
    deletions: Option<(MemoryDisk, Model)>,
    records: Option<(MemoryDisk, Model)>,
}
fn bases(o: &Options) -> Result<Bases> {
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), o.clone())?;
    let mut m = Model::default();
    let mut rng = Rng(23);
    let mut found = Bases::default();
    for round in 0..150 {
        change(&mut w, &mut m, &mut rng, round)?;
        w.commit()?;
        for step in 0.. {
            if step == 5000 {
                return Err("upkeep is still due after 5,000 steps".into());
            }
            let base = disk.fork()?;
            let before = shape(w.reader())?;
            let u = w.upkeep()?;
            let after = shape(w.reader())?;
            let slot = match u.step {
                "level0" if deepest(&before) >= 2 => &mut found.level0,
                "push"
                    if u.outputs >= 3
                        && of(&after, u.from.unwrap()).count()
                            < of(&before, u.from.unwrap()).count() =>
                {
                    &mut found.several
                }
                "push"
                    if of(&after, u.from.unwrap()).count()
                        == of(&before, u.from.unwrap()).count() =>
                {
                    &mut found.cut
                }
                "deletions" => &mut found.deletions,
                "records" => &mut found.records,
                _ => &mut None,
            };
            if slot.is_none() && u.outputs <= 6 {
                *slot = Some((base, m.clone()));
            }
            if !u.more {
                break;
            }
        }
    }
    Ok(found)
}
fn one_step(d: Arc<MemoryDisk>, o: &Options) -> jsr_store::Result<Upkeep> {
    let mut w = Writer::open(d, o.clone())?;
    w.upkeep()
}
/// What a sweep stops: a writer's opening and one act of it; the act's name is returned.
type Act = fn(Arc<MemoryDisk>, &Options) -> jsr_store::Result<&'static str>;
fn step(d: Arc<MemoryDisk>, o: &Options) -> jsr_store::Result<&'static str> {
    one_step(d, o).map(|u| u.step)
}
/// A commit that stages every row again with the value it has: the content stays the same.
fn commit_all_again(d: Arc<MemoryDisk>, o: &Options) -> jsr_store::Result<&'static str> {
    let mut w = Writer::open(d, o.clone())?;
    for (k, v) in w.reader().range(None, None, usize::MAX)? {
        w.put(&k, &v)?;
    }
    w.commit()?;
    Ok("commit")
}
/// Every disk operation of a writer's opening and one step (or another act that leaves the
/// content as it is): a stop there with every state a power loss can leave, a failed write,
/// a failed flush, a full disk. What is found afterwards is the content of before,
/// undamaged, in the old commit or the new one.
fn sweep(base: &MemoryDisk, m: &Model, o: &Options, kind: &str, act: Act) -> Result {
    let (old, content) = {
        let r = Reader::open(Arc::new(base.fork()?), o.clone())?;
        (r.commit_number(), r.range(None, None, usize::MAX)?)
    };
    let probe = Arc::new(base.fork()?);
    let done = act(probe.clone(), o)?;
    assert_eq!(done, kind.split(' ').next().unwrap(), "the prepared step");
    let trace = probe.trace()?;
    let mut trials = 0;
    for (at, operation) in trace.iter().enumerate() {
        for fault in [Fault::Stop, Fault::Write, Fault::Flush, Fault::Full] {
            if fault == Fault::Write && !matches!(*operation, "create" | "append")
                || fault == Fault::Flush && !matches!(*operation, "flush" | "flush-dir")
                || fault == Fault::Full && !matches!(*operation, "create" | "append" | "link")
            {
                continue;
            }
            let stopped = Arc::new(base.fork()?);
            stopped.arm(at, fault)?;
            assert!(
                act(stopped.clone(), o).is_err(),
                "{kind}: fault {fault:?} at {at} {operation} was not reached"
            );
            let label = format!("{kind} {at} {operation} {fault:?}");
            for state in crashes::states(&stopped, &label)? {
                trials += 1;
                let d = Arc::new(stopped.fork()?);
                d.crash_state(state)?;
                let r = Reader::open(d.clone(), o.clone())
                    .map_err(|e| format!("open at {label} state {state}: {e}"))?;
                assert!([old, old + 1].contains(&r.commit_number()));
                r.check()
                    .map_err(|e| format!("check at {label} state {state}: {e}"))?;
                assert_eq!(
                    r.range(None, None, usize::MAX)?,
                    content,
                    "content at {label} state {state}"
                );
                list_is_true(&shape(&r)?);
                for (k, raw) in &m.records {
                    assert_eq!(
                        r.record(k)?.as_ref(),
                        Some(raw),
                        "record at {label} state {state}"
                    );
                }
                for k in &m.removed {
                    assert_eq!(
                        r.record(k)?,
                        None,
                        "removed record at {label} state {state}"
                    );
                }
                assert_eq!(
                    r.pieces()?.len(),
                    m.pieces.len(),
                    "pieces at {label} state {state}"
                );
                drop(r);
                let mut w = Writer::open(d.clone(), o.clone())?;
                w.reader().check()?;
                if trials % 8 == 0 {
                    // And the work goes on from there.
                    drain(&mut w)?;
                    assert_eq!(w.reader().range(None, None, usize::MAX)?, content);
                    w.reader().check()?;
                }
            }
        }
    }
    eprintln!(
        "step sweep: {kind}: operations={} trials={trials}",
        trace.len()
    );
    Ok(())
}
/// C6: a stop at every disk operation of each kind of step.
#[test]
fn every_stop_in_every_kind_of_step() -> Result {
    let o = tiny();
    let found = bases(&o)?;
    for (kind, base) in [
        ("level0", found.level0),
        ("push with several files", found.several),
        ("push cut at the budget", found.cut),
        ("deletions", found.deletions),
        ("records", found.records),
    ] {
        let (base, model) = base.ok_or(format!("the stream never reached: {kind}"))?;
        sweep(&base, &model, &o, kind, step)?;
    }
    Ok(())
}

/// Seeded bounds and rows: whatever bounds of an index section and of a file are accepted,
/// and whatever rows are accepted under them, no commit and no step fails, every file is
/// within both bounds, and the content equals a plain table.
#[test]
fn seeded_bounds_fail_no_commit_and_no_step() -> Result {
    let mut rng = Rng(77);
    let (mut refused, mut ended_early) = (0, 0);
    for case in 0..60u64 {
        let max_file_bytes = 173 + rng.below(6000);
        let o = Options {
            block_bytes: 64 + rng.below(200) as usize,
            run_fanout: 2 + rng.below(3) as usize,
            level0_files: 1 + rng.below(5) as usize,
            table_file_bytes: (64 + rng.below(6000)).min(max_file_bytes),
            record_file_bytes: 8,
            upkeep_bytes: 8 + rng.below(4000),
            max_index_bytes: 72 + rng.below(1500) as usize,
            max_file_bytes,
            ..tiny()
        };
        let label = format!(
            "case {case}: block {} target {} index {} file {}",
            o.block_bytes, o.table_file_bytes, o.max_index_bytes, o.max_file_bytes
        );
        let disk = Arc::new(MemoryDisk::new());
        let mut w = Writer::open(disk.clone(), o.clone()).map_err(|e| format!("{label}: {e}"))?;
        let mut table = Table::new();
        let mut records = Table::new();
        for round in 0..12u64 {
            for _ in 0..rng.below(6) {
                // A record's key stands for its content: the same id, the same bytes.
                let id = rng.below(40);
                let (k, raw) = support::record(id as u8, &vec![b'r'; (id * id) as usize % 700]);
                let held = records.remove(&k).is_some();
                let staged = if held {
                    w.remove_record(&k)
                } else {
                    w.add_record(&raw)
                };
                if let Err(e) = &staged {
                    assert_eq!(e.kind, Kind::Usage, "{label}: {e}");
                    refused += 1;
                }
                // Held and not removed, or not held and added: it is in the store.
                if held == staged.is_err() {
                    records.insert(k, raw);
                }
            }
            for _ in 0..rng.below(40) {
                let mut k = key(rng.below(300));
                k.resize(
                    k.len() + (rng.below(8) * rng.below(8) * rng.below(8)) as usize,
                    b'k',
                );
                let staged = if rng.below(5) == 0 {
                    w.delete(&k).map(|()| table.remove(&k)).map(|_| ())
                } else {
                    let v = vec![b'v'; (rng.below(9) * rng.below(9) * rng.below(9)) as usize];
                    w.put(&k, &v)
                        .map(|()| table.insert(k.clone(), v))
                        .map(|_| ())
                };
                if let Err(e) = staged {
                    assert_eq!(e.kind, Kind::Usage, "{label}: {e}");
                    refused += 1;
                }
            }
            w.commit()
                .map_err(|e| format!("{label}: commit {round}: {e}"))?;
            drain(&mut w).map_err(|e| format!("{label}: upkeep after commit {round}: {e}"))?;
            let files = shape(w.reader())?;
            list_is_true(&files);
            assert!(
                largest_index(disk.as_ref(), &files) <= o.max_index_bytes as u64
                    && files.iter().all(|f| f.length <= o.max_file_bytes),
                "{label}: a file over a bound"
            );
            ended_early += files
                .iter()
                .filter(|f| f.level > 0 && f.length < o.table_file_bytes / 2)
                .count();
            let all: Table = w
                .reader()
                .range(None, None, usize::MAX)?
                .into_iter()
                .collect();
            assert_eq!(all, table, "{label}: after commit {round}");
            for (k, raw) in &records {
                assert_eq!(w.reader().record(k)?.as_ref(), Some(raw), "{label}");
            }
        }
        let apart = Reader::open(disk, o).map_err(|e| format!("{label}: {e}"))?;
        apart.check().map_err(|e| format!("{label}: {e}"))?;
    }
    eprintln!("seeded bounds: refused rows={refused} small files below level 0={ended_early}");
    assert!(refused > 0 && ended_early > 0, "the bounds were never met");
    Ok(())
}

/// C6 where a bound of the form ends files early: a stop at every disk operation of a step
/// that writes such files, and of a commit that writes several files of level 0.
#[test]
fn every_stop_where_a_bound_ends_the_files() -> Result {
    let o = Options {
        table_file_bytes: 1 << 20,
        upkeep_bytes: 1 << 20,
        max_index_bytes: 2048,
        ..tiny()
    };
    let disk = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(disk.clone(), o.clone())?;
    for round in 0..3u64 {
        for n in 0..80 {
            w.put(&key(n * 3 + round), b"v")?;
        }
        w.commit()?;
    }
    drop(w);
    let probe = Arc::new(disk.fork()?);
    assert!(
        one_step(probe, &o)?.outputs >= 2,
        "the step wrote one file: the bound ended none"
    );
    sweep(&disk, &Model::default(), &o, "level0", step)?;
    let drained = Arc::new(disk.fork()?);
    drain(&mut Writer::open(drained.clone(), o.clone())?)?;
    let probe = Arc::new(drained.fork()?);
    commit_all_again(probe.clone(), &o)?;
    let after = shape(&Reader::open(probe, o.clone())?)?;
    assert!(
        of(&after, 0).count() >= 2,
        "the commit wrote one file: the bound ended none"
    );
    sweep(&drained, &Model::default(), &o, "commit", commit_all_again)
}

/// C5: absent keys are answered by the saved filters, in a store of several levels and many
/// files, by the writer, by a reader opened apart and after reopening.
#[test]
fn absent_keys_read_no_block_in_levels() -> Result {
    let o = Options {
        block_bytes: 256,
        run_fanout: 3,
        table_file_bytes: 2048,
        cache_bytes: 1 << 20,
        upkeep_bytes: 8192,
        ..Options::small()
    };
    let fingerprint = |n: u64| -> [u8; 32] {
        let mut bytes = [0; 32];
        let mut seed = n ^ 0x9e37_79b9_7f4a_7c15;
        for chunk in bytes.chunks_mut(8) {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            chunk.copy_from_slice(&(seed ^ (seed >> 29)).to_be_bytes());
        }
        bytes
    };
    let record = |n: u64| -> (Vec<u8>, Vec<u8>) {
        let raw = jsr_record::encode(
            &jsr_record::Key {
                fingerprint: fingerprint(n),
                kind: "unknown",
                form: 1,
                given: b"",
                maker: b"levels",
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
    };
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), o.clone())?;
    for round in 0..40u64 {
        for i in 0..40 {
            let n = (i * 40 + round) * 2;
            w.put(&fingerprint(n), b"value")?;
            w.add_record(&record(n).1)?;
        }
        w.commit()?;
        drain(&mut w)?;
    }
    // Two more commits stay in level 0.
    for round in 40..42u64 {
        for i in 0..40 {
            let n = (i * 40 + round) * 2;
            w.put(&fingerprint(n), b"value")?;
        }
        w.commit()?;
    }
    let files = shape(w.reader())?;
    assert!(
        deepest(&files) >= 3 && files.len() >= 24,
        "{} files, deepest level {}",
        files.len(),
        deepest(&files)
    );
    let observed = Arc::new(Observed::new(d.clone()));
    // Reads of blocks since the last call: neither a file's header nor its index section.
    let blocks = || -> usize {
        let mut reads = observed.reads.lock().unwrap();
        let count = reads
            .iter()
            .filter(|(name, offset, length)| {
                let at = u64::from_le_bytes(d.read(name, 12, 8).unwrap().try_into().unwrap());
                name.starts_with("run-") && !(*offset == 0 && *length == 60) && *offset < at
            })
            .count();
        reads.clear();
        count
    };
    let absent = |r: &Reader, who: &str| -> Result {
        blocks();
        for kind in 0..4 {
            let mut without = 0;
            for i in 0..1000 {
                let n = i * 2 + 1;
                let (key, _) = record(n);
                match kind {
                    0 => assert_eq!(r.get(&fingerprint(n))?, None),
                    1 => assert_eq!(r.record(&key)?, None),
                    2 => assert!(r.record_keys(&key[..32])?.is_empty()),
                    _ => assert!(r.record_keys(&key[..33])?.is_empty()),
                }
                without += u32::from(blocks() == 0);
            }
            assert!(
                without >= 950,
                "{who}, absent kind {kind}: {without}/1000 answered without a read of a block"
            );
        }
        assert_eq!(r.get(&fingerprint(0))?, Some(b"value".to_vec()));
        assert_eq!(blocks(), 1, "{who}: a present key reads one block");
        Ok(())
    };
    drop(w);
    let w = Writer::open(observed.clone(), o.clone())?;
    absent(w.reader(), "the reopened writer")?;
    // Opening a reader reads the commit list and nothing of the table.
    observed.reads.lock().unwrap().clear();
    let apart = Reader::open(observed.clone(), o.clone())?;
    assert!(
        !observed
            .reads
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.0.starts_with("run-")),
        "opening a reader read a table file"
    );
    absent(&apart, "a reader opened apart")?;
    // And with a cache that drops index sections all the time.
    let small = Reader::open(
        observed.clone(),
        Options {
            cache_bytes: 1024,
            ..o.clone()
        },
    )?;
    absent(&small, "a reader with a small cache")?;
    Ok(())
}

/// C6: a reader in another process keeps its commit through 100 further commits with steps.
#[test]
fn a_reader_keeps_its_commit_through_steps() -> Result {
    let o = tiny();
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), o.clone())?;
    let mut m = Model::default();
    let mut rng = Rng(3);
    for round in 0..30 {
        change(&mut w, &mut m, &mut rng, round)?;
        w.commit()?;
        drain(&mut w)?;
    }
    let held = Reader::open(d.clone(), o.clone())?;
    let content = held.range(None, None, usize::MAX)?;
    let mut later = Model {
        table: m.table.clone(),
        ..Model::default()
    };
    for round in 30..130 {
        change(&mut w, &mut later, &mut rng, round)?;
        w.commit()?;
        drain(&mut w)?;
    }
    assert_eq!(held.range(None, None, usize::MAX)?, content);
    for (k, v) in &m.table {
        assert_eq!(held.get(k)?.as_ref(), Some(v));
    }
    held.check()?;
    Ok(())
}
