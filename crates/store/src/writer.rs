use crate::{
    Error, Options, Plant, Reader, Result, codec,
    disk::{Disk, Hold, mutex},
    folder,
    manifest::{self, DEEPEST, FileSpec, Manifest, Piece, Records, Run},
    piece,
    reader::{Chain, make_pointer, namespaced, next_merged, pointer},
    run,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, atomic::Ordering},
    time::Instant,
};
/// The most bytes a record's row holds as its value: the record file's name with its
/// length, the place and the length of the record.
const POINTER_MOST: usize = 4 + 45 + 16;
/// What one call of upkeep or table rewrite did.
#[derive(Debug, Default)]
pub struct Upkeep {
    pub commit: u64,
    pub more: bool,
    /// `none`, `level0`, `push`, `deletions`, `records`, `join` or `rewrite`.
    pub step: &'static str,
    /// The source level for an upkeep table step.
    pub from: Option<u32>,
    /// Table files read and written, and the summed lengths of those read.
    pub inputs: usize,
    pub outputs: usize,
    pub input_bytes: u64,
    pub read_bytes: u64,
    pub written_bytes: u64,
    pub merged_runs: usize,
    pub rewritten_records: usize,
}
/// The step that is due, the first of the four in the README's order.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    None,
    /// A file of a level over its target, by its place in the list.
    Push(usize),
    Level0,
    /// A file whose entries are deletions by half or more.
    Deletions(usize),
    Records(usize),
    /// Small record files, two or more, that fit one.
    Join(Vec<usize>),
}
fn due(m: &Manifest, o: &Options, plant: &Plant, tables_only: bool) -> Step {
    let deepest = m.deepest();
    for level in 1..=deepest.min(DEEPEST - 1) {
        let files = m.level(level);
        let bytes = files
            .iter()
            .fold(0u64, |n, r| n.saturating_add(r.file.length));
        if bytes > o.level_target(level) {
            // The file with the fewest bytes below it; among equals the first by key.
            let below = m.level(level + 1);
            let offset = m.runs.partition_point(|r| r.level < level);
            let overlap = |r: &Run| {
                below
                    .iter()
                    .filter(|b| b.overlaps(&r.first, &r.last))
                    .fold(0u64, |n, b| n.saturating_add(b.file.length))
            };
            if let Some(i) = (0..files.len()).min_by_key(|i| overlap(&files[*i])) {
                return Step::Push(offset + i);
            }
        }
    }
    let level0 = m.level(0);
    // Planted: level 0 is merged at the growth per level, whatever its own option says.
    let trigger = if plant.is("level0-trigger-is-growth") {
        o.run_fanout
    } else {
        o.level0_files
    };
    if level0.len() >= trigger || level0.iter().any(Run::mostly_deletions) {
        return Step::Level0;
    }
    if let Some(i) = m
        .runs
        .iter()
        .position(|r| r.level >= 1 && r.level < DEEPEST && r.mostly_deletions())
    {
        return Step::Deletions(i);
    }
    if tables_only {
        return Step::None;
    }
    let fits = |r: &&Records| r.dead > 0 && r.file.length <= o.upkeep_bytes;
    if let Some(i) = m
        .records
        .iter()
        .position(|r| fits(&r) && r.dead >= o.rewrite_dead_bytes)
        .or_else(|| m.records.iter().position(|r| fits(&r)))
    {
        return Step::Records(i);
    }
    // Every commit with a record makes a file, and a store holds only so many.
    if m.records.len() >= o.join_files && !plant.is("record-files-never-joined") {
        let small: Vec<usize> = (0..m.records.len())
            .filter(|i| m.records[*i].file.length <= o.record_file_bytes as u64 / 2)
            .collect();
        if small.len() >= o.join_files {
            let mut bytes = 0;
            return Step::Join(
                small
                    .into_iter()
                    .take(o.join_files)
                    .take_while(|i| {
                        bytes += m.records[*i].file.length;
                        bytes <= o.record_file_bytes as u64
                    })
                    .collect(),
            );
        }
    }
    Step::None
}
pub struct Writer {
    reader: Reader,
    _lock: Box<dyn Hold>,
    changes: run::Rows,
    record_adds: BTreeMap<Vec<u8>, Vec<u8>>,
    pieces: BTreeMap<String, Option<Piece>>,
    sequence: u64,
    staged_sequence: u64,
    deferred: Vec<String>,
}
impl Writer {
    pub fn open(disk: Arc<dyn Disk>, options: Options) -> Result<Self> {
        Self::open_checked(disk, options, |_| Ok(()))
    }
    /// As `open`, with `check` asked about the last complete commit once the writer's lock is
    /// held and before any recovery or cleanup. For a folder that already holds a store, a
    /// refusal leaves every file as it was; an empty folder is made a store first.
    pub fn open_checked(
        disk: Arc<dyn Disk>,
        options: Options,
        check: impl FnOnce(&Reader) -> Result<()>,
    ) -> Result<Self> {
        options.validate()?;
        let plant = Plant::open();
        let state = folder::inspect(disk.as_ref())?;
        // Unknown forms are identified before creating a lock or recovering anything.
        if state == folder::Folder::Marked
            && let Some(n) = folder::commits(disk.as_ref())?.last()
        {
            let verify = !plant.is("checksum-unchecked");
            let m = folder::load(disk.as_ref(), *n, &options, verify)?;
            for r in &m.runs {
                run::form(disk.as_ref(), &r.file.name, r.file.length, &options, verify)?;
            }
            for p in m.pieces.values() {
                piece::read(
                    disk.as_ref(),
                    &p.file.name,
                    p.file.length,
                    0,
                    0,
                    &options,
                    verify,
                )?;
            }
        }
        folder::initialize(disk.as_ref(), state)?;
        let lock = folder::writer_lock(disk.as_ref())?;
        let m = if let Some(n) = folder::commits(disk.as_ref())?.last() {
            folder::load(disk.as_ref(), *n, &options, !plant.is("checksum-unchecked"))?
        } else {
            Manifest::default()
        };
        // The reader `check` is given is the writer's own: cleanup keeps the commit it holds.
        let reader = Reader::from_manifest(disk.clone(), m, options.clone(), plant.clone())?;
        check(&reader)?;
        // A writer that ended without a power loss may have left changes of names unsaved,
        // the switch to the list just loaded among them: save them before removing anything.
        if !plant.is("cleanup-before-names-saved") {
            disk.flush_dir()?;
        }
        folder::clean(
            disk.as_ref(),
            &reader.manifest,
            &options,
            !plant.is("checksum-unchecked"),
            plant.is("recovery-removes-named"),
            &BTreeSet::new(),
        )?;
        Ok(Self {
            reader,
            _lock: lock,
            changes: BTreeMap::new(),
            record_adds: BTreeMap::new(),
            pieces: BTreeMap::new(),
            sequence: 0,
            staged_sequence: 0,
            deferred: Vec::new(),
        })
    }
    /// Remove what only earlier commits name and nobody holds open any more. False while another
    /// reader still holds one.
    pub fn clean(&self) -> Result<bool> {
        self.ready()?;
        let disk = self.reader.disk.as_ref();
        folder::clean(
            disk,
            &self.reader.manifest,
            &self.reader.options,
            true,
            false,
            &self.staged_files(),
        )?;
        let current = self.commit_number();
        Ok(folder::commits(disk)?.iter().all(|n| *n == current))
    }
    fn staged_files(&self) -> BTreeSet<String> {
        self.pieces
            .values()
            .filter_map(|p| p.as_ref().map(|p| p.file.name.clone()))
            .collect()
    }
    pub fn reader(&self) -> &Reader {
        &self.reader
    }
    pub fn commit_number(&self) -> u64 {
        self.reader.commit_number()
    }
    fn ready(&self) -> Result<()> {
        self.reader.ready()
    }
    /// Check whether a row can be staged, without changing the transaction.
    pub fn check_put(&self, key: &[u8], value_len: usize) -> Result<()> {
        self.checked_put_key(key, value_len).map(|_| ())
    }
    fn checked_put_key(&self, key: &[u8], value_len: usize) -> Result<Vec<u8>> {
        self.ready()?;
        self.reader.options.item(key)?;
        self.reader.options.item_len(value_len)?;
        let key = namespaced(0, key);
        run::stands_alone(&key, value_len, &self.reader.options)?;
        Ok(key)
    }
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        let key = self.checked_put_key(key, value.len())?;
        self.changes.insert(key, Some(value.to_vec()));
        Ok(())
    }
    pub fn delete(&mut self, key: &[u8]) -> Result<()> {
        self.ready()?;
        self.reader.options.item(key)?;
        let key = namespaced(0, key);
        run::stands_alone(&key, 0, &self.reader.options)?;
        self.changes.insert(key, None);
        Ok(())
    }
    pub fn add_record(&mut self, bytes: &[u8]) -> Result<()> {
        self.ready()?;
        self.reader.options.item(bytes)?;
        if bytes.len() as u64 + 8 > self.reader.options.upkeep_bytes {
            return Err(Error::usage("record exceeds upkeep input bound"));
        }
        if bytes.len() as u64 + 8 > self.reader.options.max_file_bytes
            && !self.reader.options.plant_index_unbounded()
        {
            return Err(Error::usage("record exceeds file bound"));
        }
        let r = jsr_record::Record::read(bytes, self.reader.options.max_item_bytes, None)?;
        if r.bytes.len() != bytes.len() {
            return Err(Error::damage("rec-add expects exactly one record"));
        }
        let key = r.key.to_vec();
        let k = namespaced(1, &key);
        run::stands_alone(&k, POINTER_MOST, &self.reader.options)?;
        if self.reader.raw_get(&k)?.is_some() {
            self.changes.remove(&k);
            return Ok(());
        }
        self.changes.remove(&k);
        self.record_adds
            .entry(key)
            .or_insert_with(|| bytes.to_vec());
        Ok(())
    }
    pub fn remove_record(&mut self, key: &[u8]) -> Result<()> {
        self.ready()?;
        self.reader.options.item(key)?;
        let k = namespaced(1, key);
        run::stands_alone(&k, 0, &self.reader.options)?;
        self.record_adds.remove(key);
        self.changes.insert(k, None);
        Ok(())
    }
    pub fn add_piece(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        self.add_piece_from_reader(name, bytes.len() as u64, &mut std::io::Cursor::new(bytes))
    }
    /// Writes front to back with one block in memory, without publishing before commit.
    pub fn add_piece_from_reader(
        &mut self,
        name: &str,
        length: u64,
        source: &mut dyn std::io::Read,
    ) -> Result<()> {
        self.ready()?;
        if !manifest::piece_name(name) {
            return Err(Error::usage("invalid piece name"));
        }
        if self.reader.manifest.pieces.contains_key(name)
            || self.pieces.get(name).is_some_and(Option::is_some)
        {
            return Err(Error::usage("piece name already held"));
        }
        let o = &self.reader.options;
        let blocks = length.div_ceil(o.block_bytes as u64);
        let physical = length
            .checked_add(56)
            .and_then(|n| blocks.checked_mul(32).and_then(|k| n.checked_add(k)))
            .ok_or_else(|| Error::usage("piece length overflow"))?;
        if physical > o.max_file_bytes {
            return Err(Error::usage("piece exceeds file bound"));
        }
        let n = self
            .reader
            .manifest
            .number
            .checked_add(1)
            .ok_or_else(|| Error::usage("commit number exhausted"))?;
        let file_name = format!("piece-{n:020}-stage{:020}", self.staged_sequence);
        self.staged_sequence += 1;
        let result: Result<()> = (|| {
            self.reader
                .disk
                .create(&file_name, &piece::header(length, o.block_bytes))?;
            let mut left = length;
            while left > 0 {
                let mut b = vec![0; left.min(o.block_bytes as u64) as usize];
                source.read_exact(&mut b)?;
                self.reader.disk.append(&file_name, &codec::seal(b))?;
                left -= left.min(o.block_bytes as u64);
            }
            self.reader.disk.flush(&file_name)?;
            Ok(())
        })();
        if result.is_err() {
            self.reader.active.store(false, Ordering::Relaxed);
        }
        result?;
        self.pieces.insert(
            name.into(),
            Some(Piece {
                file: FileSpec {
                    name: file_name,
                    length: physical,
                },
                length,
            }),
        );
        Ok(())
    }
    pub fn drop_piece(&mut self, name: &str) -> Result<()> {
        self.ready()?;
        if !manifest::piece_name(name) {
            return Err(Error::usage("invalid piece name"));
        }
        self.pieces.insert(name.into(), None);
        Ok(())
    }
    fn next_manifest(&mut self) -> Result<Manifest> {
        self.sequence = 0;
        self.deferred.clear();
        let mut m = self.reader.manifest.clone();
        m.number = m
            .number
            .checked_add(1)
            .ok_or_else(|| Error::usage("commit number exhausted"))?;
        Ok(m)
    }
    fn write(&mut self, prefix: &str, n: u64, bytes: &[u8]) -> Result<FileSpec> {
        if bytes.len() as u64 > self.reader.options.max_file_bytes {
            return Err(Error::usage("file exceeds bound"));
        }
        let name = format!("{prefix}-{n:020}-{:020}", self.sequence);
        self.sequence += 1;
        self.reader.disk.create(&name, bytes)?;
        if self.reader.plant.is("publish-before-flush") {
            self.deferred.push(name.clone());
        } else {
            self.reader.disk.flush(&name)?;
        }
        Ok(FileSpec {
            name,
            length: bytes.len() as u64,
        })
    }
    /// Writes one table file and gives what the commit list says of it.
    fn write_table(&mut self, number: u64, table: run::Written, level: u32) -> Result<Run> {
        let file = self.write("run", number, &table.bytes)?;
        mutex(&self.reader.cache)?.put(
            &file.name,
            Arc::new(table.index),
            self.reader.options.cache_bytes,
            self.reader.plant.is("cache-unbounded"),
        );
        Ok(Run {
            file,
            level,
            entries: table.entries,
            deletions: table.deletions,
            first: table.first,
            last: table.last,
        })
    }
    /// A commit's table changes: one file of level 0, the newest.
    fn write_run(&mut self, m: &mut Manifest, rows: &run::Rows) -> Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        // One file, unless a bound of the form ends it early: then the commit's rows, which
        // are in key order, go on in a further file of level 0.
        let o = self.reader.options.clone();
        let mut builder = run::Builder::new();
        for (key, value) in rows {
            if builder.bound_before(key, value.as_deref(), &o) {
                let table = std::mem::replace(&mut builder, run::Builder::new())
                    .finish(&o, &self.reader.plant)?;
                m.runs.push(self.write_table(m.number, table, 0)?);
            }
            builder.push(key, value.as_deref(), &o)?;
        }
        let table = builder.finish(&o, &self.reader.plant)?;
        m.runs.push(self.write_table(m.number, table, 0)?);
        m.order_runs();
        Ok(())
    }
    /// Merges chains, given newest first, into files of `level`; one output file and one
    /// block of each input are in memory at a time.
    fn merge(
        &mut self,
        number: u64,
        mut chains: Vec<Chain>,
        level: u32,
        drop_deletions: bool,
    ) -> Result<Vec<Run>> {
        let o = self.reader.options.clone();
        for chain in &mut chains {
            chain.advance(&self.reader)?;
        }
        let oldest_wins = self.reader.plant.is("merge-keeps-older");
        let drop_deletions = drop_deletions || self.reader.plant.is("merge-keeps-deleted");
        let mut written = Vec::new();
        let mut builder = run::Builder::new();
        while let Some((key, value)) = next_merged(&mut chains, &self.reader, oldest_wins)? {
            if value.is_none() && drop_deletions {
                continue;
            }
            if builder.ends_before(&key, value.as_deref(), &o) {
                let table = std::mem::replace(&mut builder, run::Builder::new())
                    .finish(&o, &self.reader.plant)?;
                written.push(self.write_table(number, table, level)?);
            }
            builder.push(&key, value.as_deref(), &o)?;
        }
        if !builder.is_empty() {
            let table = builder.finish(&o, &self.reader.plant)?;
            written.push(self.write_table(number, table, level)?);
        }
        Ok(written)
    }
    /// Try a single small file instead of rewriting a much larger level 1.
    /// No deletion can be dropped here: an older value might still be visible
    /// below. Reject a result that would immediately be due again. Nothing
    /// reaches disk before the ordinary bounds and this test have passed.
    fn fold_changes(&self, mut chains: Vec<Chain>, limit: u64) -> Result<Option<run::Written>> {
        let o = &self.reader.options;
        for chain in &mut chains {
            chain.advance(&self.reader)?;
        }
        let mut builder = run::Builder::new();
        let oldest = self.reader.plant.is("merge-keeps-older");
        while let Some((key, value)) = next_merged(&mut chains, &self.reader, oldest)? {
            if builder.bound_before(&key, value.as_deref(), o) {
                return Ok(None);
            }
            builder.push(&key, value.as_deref(), o)?;
        }
        if builder.is_empty() {
            return Ok(None);
        }
        let table = builder.finish(o, &self.reader.plant)?;
        Ok(
            (table.bytes.len() as u64 <= limit
                && table.deletions < table.entries - table.deletions)
                .then_some(table),
        )
    }
    /// Take level 0's oldest files, as many as fit the budget.
    fn level0_step(&mut self, m: &mut Manifest, work: &mut Upkeep) -> Result<()> {
        let o = self.reader.options.clone();
        let mut selected: Vec<Run> = Vec::new();
        let mut bytes = 0u64;
        for r in m.level(0) {
            bytes = bytes.saturating_add(r.file.length);
            if !selected.is_empty() && bytes > o.upkeep_bytes {
                break;
            }
            selected.push(r.clone());
        }
        let Some(first) = selected.iter().map(|r| &r.first).min().cloned() else {
            return Ok(());
        };
        let last = selected
            .iter()
            .map(|r| &r.last)
            .max()
            .cloned()
            .unwrap_or_default();
        let below: Vec<Run> = m
            .level(1)
            .iter()
            .filter(|r| r.overlaps(&first, &last))
            .cloned()
            .collect();
        let changes = || {
            selected
                .iter()
                .rev()
                .map(|r| Chain::new(vec![r.clone()], b"", None))
                .collect::<Vec<_>>()
        };
        work.step = "level0";
        work.from = Some(0);
        // Only fold a complete level. Appending a folded older prefix would
        // put it ahead of changes it should never shadow. One file must be
        // below the trigger, and the set of input files must shrink.
        let overlap = below
            .iter()
            .fold(0_u64, |n, r| n.saturating_add(r.file.length));
        // Let larger base ranges absorb more edits before we rewrite them.
        // Never keep more than one 256 KiB batch, even for the largest ranges.
        let limit = o
            .table_file_bytes
            .min((overlap / 32).clamp(64 * 1024, 256 * 1024));
        if o.level0_files > 1
            && !self.reader.plant.is("upkeep-rewrites-large-base")
            && selected.len() > 1
            && selected.len() == m.level(0).len()
            && bytes <= limit
            && overlap > bytes * 4
            && let Some(table) = self.fold_changes(changes(), limit)?
        {
            let folded = self.write_table(m.number, table, 0)?;
            self.replace(m, selected.iter(), vec![folded], work);
            return Ok(());
        }
        let mut chains = changes();
        if !below.is_empty() {
            chains.push(Chain::new(below.clone(), b"", None));
        }
        let written = self.merge(m.number, chains, 1, m.deepest() <= 1)?;
        self.replace(m, selected.iter().chain(&below), written, work);
        Ok(())
    }
    /// One file into the next level, with the files there that overlap it, up to the budget.
    fn push_step(&mut self, m: &mut Manifest, at: usize, work: &mut Upkeep) -> Result<()> {
        let o = self.reader.options.clone();
        let x = m.runs[at].clone();
        let overlapping: Vec<Run> = m
            .level(x.level + 1)
            .iter()
            .filter(|r| r.overlaps(&x.first, &x.last))
            .cloned()
            .collect();
        let mut taken = 0;
        let mut bytes = 0u64;
        for r in &overlapping {
            bytes = bytes.saturating_add(r.file.length);
            if taken > 0 && bytes > o.upkeep_bytes {
                break;
            }
            taken += 1;
        }
        // Where an overlapping file is left out, the step ends at its first key.
        let mut cut = overlapping.get(taken).map(|r| r.first.clone());
        if self.reader.plant.is("overlap-missed") && taken > 0 && cut.is_none() {
            taken -= 1;
        }
        let below = &overlapping[..taken];
        let mut chains = vec![Chain::new(vec![x.clone()], b"", cut.as_deref())];
        if !below.is_empty() {
            chains.push(Chain::new(below.to_vec(), b"", None));
        }
        let mut written = self.merge(m.number, chains, x.level + 1, m.deepest() <= x.level + 1)?;
        if self.reader.plant.is("remainder-lost") {
            cut = None;
        }
        if let Some(cut) = &cut {
            // What is left of X stays in its level, in X's place.
            let mut rest = Chain::new(vec![x.clone()], cut, None);
            rest.advance(&self.reader)?;
            let mut builder = run::Builder::new();
            while let Some((key, value)) = rest.head.take() {
                if builder.bound_before(&key, value.as_deref(), &o) {
                    let table = std::mem::replace(&mut builder, run::Builder::new())
                        .finish(&o, &self.reader.plant)?;
                    written.push(self.write_table(m.number, table, x.level)?);
                }
                builder.push(&key, value.as_deref(), &o)?;
                rest.advance(&self.reader)?;
            }
            if !builder.is_empty() {
                let table = builder.finish(&o, &self.reader.plant)?;
                written.push(self.write_table(m.number, table, x.level)?);
            }
        }
        work.from = Some(x.level);
        self.replace(m, std::iter::once(&x).chain(below), written, work);
        Ok(())
    }
    /// Takes the files a step read out of the list and puts those it wrote in.
    fn replace<'a>(
        &self,
        m: &mut Manifest,
        read: impl Iterator<Item = &'a Run>,
        written: Vec<Run>,
        work: &mut Upkeep,
    ) {
        let read: Vec<&Run> = read.collect();
        work.inputs = read.len();
        work.merged_runs = read.len();
        work.input_bytes = read
            .iter()
            .fold(0u64, |n, r| n.saturating_add(r.file.length));
        work.outputs = written.len();
        let names: BTreeSet<&str> = read.iter().map(|r| r.file.name.as_str()).collect();
        m.runs.retain(|r| !names.contains(r.file.name.as_str()));
        m.runs.extend(written);
        m.order_runs();
        if self.reader.plant.is("merge-loses-untouched") && m.runs.len() > 1 {
            // A file the step did not read: the last of the deepest level.
            m.runs.pop();
        }
    }
    fn write_records(
        &mut self,
        m: &mut Manifest,
        rows: &mut run::Rows,
        records: &BTreeMap<Vec<u8>, Vec<u8>>,
    ) -> Result<usize> {
        let mut bytes = jsr_record::FILE_HEADER.to_vec();
        let mut pointers = Vec::new();
        let mut count = 0;
        for (key, raw) in records {
            if bytes.len() > 8 && bytes.len() + raw.len() > self.reader.options.record_file_bytes {
                self.finish_records(m, rows, &bytes, &pointers)?;
                bytes = jsr_record::FILE_HEADER.to_vec();
                pointers.clear();
            }
            pointers.push((key.clone(), bytes.len() as u64, raw.len() as u64));
            bytes.extend_from_slice(raw);
            count += 1;
        }
        if bytes.len() > 8 {
            self.finish_records(m, rows, &bytes, &pointers)?;
        }
        Ok(count)
    }
    fn finish_records(
        &mut self,
        m: &mut Manifest,
        rows: &mut run::Rows,
        bytes: &[u8],
        pointers: &[(Vec<u8>, u64, u64)],
    ) -> Result<()> {
        let file = self.write("rec", m.number, bytes)?;
        for (key, offset, length) in pointers {
            rows.insert(
                namespaced(1, key),
                Some(make_pointer(&file.name, *offset, *length)?),
            );
        }
        m.records.push(Records { file, dead: 0 });
        Ok(())
    }
    fn publish(&mut self, m: Manifest) -> Result<(u64, Instant)> {
        let bytes = m.encode(&self.reader.options)?;
        let temp = format!("{}.new", manifest::commit_name(m.number));
        self.reader.disk.create(&temp, &bytes)?;
        self.reader.disk.flush(&temp)?;
        let lock = manifest::lock_name(m.number);
        self.reader.disk.create(&lock, b"")?;
        self.reader.disk.flush(&lock)?;
        // All referenced names and the complete, empty pin file must survive before the list.
        if !self.reader.plant.is("publish-before-flush") {
            self.reader.disk.flush_dir()?;
        }
        self.reader
            .disk
            .link(&temp, &manifest::commit_name(m.number))?;
        for name in std::mem::take(&mut self.deferred) {
            self.reader.disk.flush(&name)?;
        }
        self.reader.disk.flush_dir()?;
        let published = Instant::now();
        self.reader.disk.remove(&temp)?;
        let new = Reader::from_manifest(
            self.reader.disk.clone(),
            m.clone(),
            self.reader.options.clone(),
            self.reader.plant.clone(),
        )?;
        let mut cache = std::mem::take(&mut *mutex(&self.reader.cache)?);
        cache.retain(&m);
        *mutex(&new.cache)? = cache;
        self.reader = new;
        folder::clean(
            self.reader.disk.as_ref(),
            &m,
            &self.reader.options,
            !self.reader.plant.is("checksum-unchecked"),
            false,
            &self.staged_files(),
        )?;
        Ok((m.number, published))
    }
    fn commit_inner(&mut self) -> Result<(u64, Instant)> {
        let mut m = self.next_manifest()?;
        let mut rows = self.changes.clone();
        for (key, v) in &rows {
            if key.first() == Some(&1)
                && v.is_none()
                && let Some(old) = self.reader.raw_get(key)?
            {
                let (n, _, len) = pointer(&old, &self.reader.options)?;
                let file = m
                    .records
                    .iter_mut()
                    .find(|f| f.file.name == n)
                    .ok_or_else(|| Error::damage("removed record file not named"))?;
                file.dead = file
                    .dead
                    .checked_add(len)
                    .ok_or_else(|| Error::damage("dead bytes overflow"))?;
            }
        }
        let records = self.record_adds.clone();
        self.write_records(&mut m, &mut rows, &records)?;
        for (name, content) in self.pieces.clone() {
            if let Some(piece) = content {
                m.pieces.insert(name, piece);
            } else {
                m.pieces.remove(&name);
            }
        }
        self.write_run(&mut m, &rows)?;
        let receipt = self.publish(m)?;
        self.changes.clear();
        self.record_adds.clear();
        self.pieces.clear();
        Ok(receipt)
    }
    pub fn commit(&mut self) -> Result<u64> {
        self.commit_timed().map(|(number, _)| number)
    }
    /// Like `commit`, with the instant the published list's directory flush
    /// completed. Cleanup still has to succeed before the caller gets either.
    pub fn commit_timed(&mut self) -> Result<(u64, Instant)> {
        self.ready()?;
        let result = self.commit_inner();
        if result.is_err() {
            self.reader.active.store(false, Ordering::Relaxed);
        }
        result
    }
    pub fn upkeep(&mut self) -> Result<Upkeep> {
        self.report_step(|writer| writer.upkeep_inner(false))
    }
    /// Keep table lookups bounded without opening files of records.
    pub fn upkeep_tables(&mut self) -> Result<Upkeep> {
        self.report_step(|writer| writer.upkeep_inner(true))
    }
    /// Replaces all committed table files with the visible rows and record pointers.
    /// Staged changes are left for the next commit.
    pub fn rewrite_table(&mut self) -> Result<Upkeep> {
        self.report_step(Self::rewrite_table_inner)
    }
    fn report_step(&mut self, step: fn(&mut Self) -> Result<Upkeep>) -> Result<Upkeep> {
        self.ready()?;
        let before = self.reader.disk.stats()?;
        let result = step(self);
        if result.is_err() {
            self.reader.active.store(false, Ordering::Relaxed);
        }
        let mut work = result?;
        let delta = self.reader.disk.stats()? - before;
        work.read_bytes = delta.read_bytes;
        work.written_bytes = delta.written_bytes;
        Ok(work)
    }
    fn rewrite_table_inner(&mut self) -> Result<Upkeep> {
        if self.reader.manifest.runs.is_empty() {
            return Ok(Upkeep {
                commit: self.commit_number(),
                step: "none",
                ..Upkeep::default()
            });
        }
        let mut m = self.next_manifest()?;
        let chains = self.reader.chains(b"", None);
        let keep_old = self.reader.plant.is("rewrite-keeps-old-run");
        let drop_deletions = !self.reader.plant.is("rewrite-keeps-deletion");
        // The shallowest level whose target holds the table, so that upkeep does not push
        // the rewritten rows down again level by level. The planted old file can overlap
        // the new ones, so the plant keeps them all in level 0.
        let input_bytes = m
            .runs
            .iter()
            .fold(0u64, |n, r| n.saturating_add(r.file.length));
        let mut level = 1;
        while level < DEEPEST && input_bytes > self.reader.options.level_target(level) {
            level += 1;
        }
        let level = if keep_old { 0 } else { level };
        let written = self.merge(m.number, chains, level, drop_deletions)?;
        let mut work = Upkeep {
            step: "rewrite",
            inputs: m.runs.len(),
            outputs: written.len(),
            input_bytes,
            merged_runs: m.runs.len(),
            ..Upkeep::default()
        };
        if keep_old {
            m.runs.truncate(1);
            m.runs[0].level = 0;
        } else {
            m.runs.clear();
        }
        m.runs.extend(written);
        work.commit = self.publish(m)?.0;
        Ok(work)
    }
    fn upkeep_inner(&mut self, tables_only: bool) -> Result<Upkeep> {
        let o = self.reader.options.clone();
        let mut work = Upkeep {
            step: "none",
            ..Upkeep::default()
        };
        let step = due(&self.reader.manifest, &o, &self.reader.plant, tables_only);
        if step == Step::None {
            folder::clean(
                self.reader.disk.as_ref(),
                &self.reader.manifest,
                &o,
                !self.reader.plant.is("checksum-unchecked"),
                false,
                &self.staged_files(),
            )?;
            work.commit = self.reader.manifest.number;
            return Ok(work);
        }
        let mut m = self.next_manifest()?;
        match step {
            Step::None => {}
            Step::Level0 => self.level0_step(&mut m, &mut work)?,
            Step::Push(at) => {
                work.step = "push";
                self.push_step(&mut m, at, &mut work)?;
            }
            Step::Deletions(at) => {
                work.step = "deletions";
                self.push_step(&mut m, at, &mut work)?;
            }
            Step::Records(i) => {
                work.step = "records";
                self.rewrite_records(&mut m, &[i], &mut work)?;
            }
            Step::Join(files) => {
                work.step = "join";
                self.rewrite_records(&mut m, &files, &mut work)?;
            }
        }
        work.more = due(&m, &o, &self.reader.plant, tables_only) != Step::None;
        work.commit = self.publish(m)?.0;
        Ok(work)
    }
    /// Record files, by their places in order, written again as one row of files without their
    /// removed records.
    fn rewrite_records(
        &mut self,
        m: &mut Manifest,
        files: &[usize],
        work: &mut Upkeep,
    ) -> Result<()> {
        let o = self.reader.options.clone();
        let mut rows = run::Rows::new();
        let mut records = BTreeMap::new();
        for i in files {
            self.live_records(&m.records[*i].file, &mut records)?;
        }
        for i in files.iter().rev() {
            m.records.remove(*i);
        }
        work.rewritten_records = self.write_records(m, &mut rows, &records)?;
        if self.reader.plant.is("rewrite-misplaces-record")
            && let Some(value) = rows.values_mut().find_map(Option::as_mut)
        {
            let (name, at, len) = pointer(value, &o)?;
            *value = make_pointer(&name, at + 1, len)?;
        }
        self.write_run(m, &rows)
    }
    /// The records of one file that the table still points to.
    fn live_records(
        &self,
        f: &manifest::FileSpec,
        records: &mut BTreeMap<Vec<u8>, Vec<u8>>,
    ) -> Result<()> {
        let o = &self.reader.options;
        if self.reader.disk.length(&f.name)? != f.length {
            return Err(Error::damage("record file length"));
        }
        let bytes = self.reader.disk.read(&f.name, 0, f.length as usize)?;
        let mut offset = 8;
        for r in jsr_record::RecordFile::read(&bytes, o.max_item_bytes)? {
            let r = r?;
            if let Some(p) = self.reader.raw_get(&namespaced(1, r.key))? {
                let (name, at, len) = pointer(&p, o)?;
                if name == f.name && at == offset && len == r.bytes.len() as u64 {
                    records.insert(r.key.to_vec(), r.bytes.to_vec());
                }
            }
            offset += r.bytes.len() as u64;
        }
        Ok(())
    }
}
