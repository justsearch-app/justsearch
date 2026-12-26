use crate::{
    Error, Kind, Options, Result,
    codec::{self, Cursor},
    disk::{Disk, Hold, Stats, mutex},
    folder,
    manifest::{self, FileSpec, Manifest, Run},
    piece, run,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
pub(crate) type Kv = Vec<(Vec<u8>, Vec<u8>)>;
/// The index sections a reader has loaded, least recently used dropped beyond the bound.
#[derive(Default)]
pub(crate) struct Cache {
    held: BTreeMap<String, (Arc<run::Index>, u64)>,
    bytes: u64,
    tick: u64,
}
impl Cache {
    fn get(&mut self, name: &str) -> Option<Arc<run::Index>> {
        self.tick += 1;
        let tick = self.tick;
        self.held.get_mut(name).map(|(index, used)| {
            *used = tick;
            index.clone()
        })
    }
    pub(crate) fn put(&mut self, name: &str, index: Arc<run::Index>, bound: u64, keep_all: bool) {
        self.tick += 1;
        self.bytes += index.weight();
        if let Some((old, _)) = self.held.insert(name.into(), (index, self.tick)) {
            self.bytes -= old.weight();
        }
        while self.bytes > bound && self.held.len() > 1 && !keep_all {
            let Some(oldest) = self
                .held
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(name, _)| name.clone())
            else {
                break;
            };
            if let Some((index, _)) = self.held.remove(&oldest) {
                self.bytes -= index.weight();
            }
        }
    }
    /// Keeps what the next commit still names.
    pub(crate) fn retain(&mut self, m: &Manifest) {
        let named: std::collections::BTreeSet<&str> =
            m.runs.iter().map(|r| r.file.name.as_str()).collect();
        self.held.retain(|name, _| named.contains(name.as_str()));
        self.bytes = self.held.values().map(|(index, _)| index.weight()).sum();
    }
}
/// The entries of some files of one level in key order, one file open at a time.
pub(crate) struct Chain {
    files: Vec<Run>,
    next: usize,
    walk: Option<(String, run::Walk)>,
    pub head: Option<run::Row>,
    start: Vec<u8>,
    end: Option<Vec<u8>>,
    filter_key: Option<Vec<u8>>,
}
impl Chain {
    /// `files` do not overlap and are in key order (or are a single file).
    pub fn new(files: Vec<Run>, start: &[u8], end: Option<&[u8]>) -> Self {
        Self {
            files,
            next: 0,
            walk: None,
            head: None,
            start: start.to_vec(),
            end: end.map(<[u8]>::to_vec),
            filter_key: None,
        }
    }
    pub fn advance(&mut self, r: &Reader) -> Result<()> {
        let verify = !r.plant.is("checksum-unchecked");
        loop {
            if let Some((name, walk)) = &mut self.walk {
                r.result(walk.advance(r.disk.as_ref(), name, &r.options, verify))?;
                if walk.head.is_some() {
                    self.head = walk.head.take();
                    return Ok(());
                }
                self.walk = None;
            }
            let Some(file) = self.files.get(self.next) else {
                self.head = None;
                return Ok(());
            };
            self.next += 1;
            if file.last.as_slice() < self.start.as_slice()
                || self.end.as_ref().is_some_and(|e| &file.first >= e)
            {
                continue;
            }
            let index = r.result(r.index(&file.file))?;
            if self
                .filter_key
                .as_ref()
                .is_some_and(|key| !index.may_contain(key))
            {
                continue;
            }
            self.walk = Some((
                file.file.name.clone(),
                run::Walk::new(index, &self.start, self.end.as_deref()),
            ));
        }
    }
}
/// Merges chains given newest first: for a key several hold, the first chain decides.
pub(crate) fn next_merged(
    chains: &mut [Chain],
    r: &Reader,
    oldest_wins: bool,
) -> Result<Option<run::Row>> {
    let Some(key) = chains
        .iter()
        .filter_map(|c| c.head.as_ref().map(|row| &row.0))
        .min()
        .cloned()
    else {
        return Ok(None);
    };
    let mut value = None;
    let mut decided = false;
    for chain in chains.iter_mut() {
        if chain.head.as_ref().is_some_and(|row| row.0 == key) {
            let row = chain.head.take();
            if !decided || oldest_wins {
                value = row.and_then(|row| row.1);
                decided = true;
            }
            chain.advance(r)?;
        }
    }
    Ok(Some((key, value)))
}
/// Identity for caches of one open snapshot. Even two independent
/// indexes at the same commit number have different identities.
pub struct ReaderId(std::sync::Weak<AtomicBool>);

pub struct Reader {
    pub(crate) disk: Arc<dyn Disk>,
    pub(crate) manifest: Manifest,
    pub(crate) options: Options,
    _pin: Option<Box<dyn Hold>>,
    pub(crate) active: Arc<AtomicBool>,
    pub(crate) cache: Mutex<Cache>,
    pub(crate) plant: crate::Plant,
    /// Keys this reader answers as absent: what the person's current choices leave out of an
    /// index written under earlier ones (see `leave_out`).
    left_out: Arc<std::collections::BTreeSet<Vec<u8>>>,
}
impl Reader {
    /// From now on this reader answers as if these keys were not stored: `get` finds
    /// nothing and ranges pass over them. The stored data stays as it is.
    pub fn leave_out(&mut self, keys: Arc<std::collections::BTreeSet<Vec<u8>>>) {
        if !self.plant.is("reader-shows-left-out") {
            self.left_out = keys;
        }
    }

    /// Whether `leave_out` named this key.
    pub fn leaves_out(&self, key: &[u8]) -> bool {
        !self.left_out.is_empty() && self.left_out.contains(key)
    }

    /// How many keys `leave_out` named.
    pub fn left_out_count(&self) -> usize {
        self.left_out.len()
    }

    /// Whether `leave_out` named any key.
    pub fn leaves_out_any(&self) -> bool {
        !self.left_out.is_empty()
    }

    pub fn id(&self) -> ReaderId {
        ReaderId(Arc::downgrade(&self.active))
    }

    /// Cached ranges are reusable only on the originating, still pinned reader.
    pub fn is_pinned_as(&self, id: &ReaderId) -> bool {
        self._pin.is_some() && self.id().0.ptr_eq(&id.0)
    }

    /// Inspect only the table headers named by this pinned commit. A damaged
    /// table must not hide a later format in a different key range.
    pub fn check_run_forms(&self) -> Result<()> {
        let mut failure = Ok(());
        for run in &self.manifest.runs {
            let file = &run.file;
            if let Err(error) = run::form(
                self.disk.as_ref(),
                &file.name,
                file.length,
                &self.options,
                true,
            ) {
                if error.is_newer_form() {
                    return Err(error);
                }
                failure = Err(error);
            }
        }
        failure
    }

    pub fn open(disk: Arc<dyn Disk>, options: Options) -> Result<Self> {
        options.validate()?;
        let plant = crate::Plant::open();
        #[cfg(feature = "planted")]
        if plant.is("reader-writes-folder") {
            disk.create("reader-leftover", b"")?;
        }
        if folder::inspect(disk.as_ref())? != folder::Folder::Marked {
            return Self::from_manifest(disk, Manifest::default(), options, plant);
        }
        // A folder listed while one commit replaces another can show neither. No commit is
        // there only if the folder, listed again, holds the same names.
        let mut without_commit = None;
        for _ in 0..options.open_attempts {
            let names: BTreeSet<String> = disk.list()?.into_iter().map(|e| e.name).collect();
            let Some(n) = names.iter().filter_map(|n| manifest::number(n)).max() else {
                let same = without_commit.replace(names.clone()) == Some(names);
                if same || plant.is("open-trusts-one-listing") {
                    break;
                }
                continue;
            };
            without_commit = None;
            let pin = if plant.is("commit-lock-not-taken") {
                None
            } else {
                match disk.lock(&manifest::lock_name(n), true) {
                    Ok(p) => p,
                    Err(e) if matches!(e.kind, Kind::Gone | Kind::Locked) || e.maybe_removed => {
                        continue;
                    }
                    Err(e) => return Err(e),
                }
            };
            let m = match folder::load(disk.as_ref(), n, &options, !plant.is("checksum-unchecked"))
            {
                Ok(m) => m,
                Err(e) if e.kind == Kind::Gone || e.maybe_removed => continue,
                Err(e) => return Err(e),
            };
            return Ok(Self::assemble(disk, m, options, pin, plant));
        }
        if without_commit.is_some() {
            return Self::from_manifest(disk, Manifest::default(), options, plant);
        }
        Err(Error::new(Kind::Gone, "commit gone while opening"))
    }
    pub(crate) fn from_manifest(
        disk: Arc<dyn Disk>,
        m: Manifest,
        o: Options,
        plant: crate::Plant,
    ) -> Result<Self> {
        let pin = if m.number == 0 || plant.is("commit-lock-not-taken") {
            None
        } else {
            disk.lock(&manifest::lock_name(m.number), true)?
        };
        Ok(Self::assemble(disk, m, o, pin, plant))
    }
    fn assemble(
        disk: Arc<dyn Disk>,
        manifest: Manifest,
        options: Options,
        pin: Option<Box<dyn Hold>>,
        plant: crate::Plant,
    ) -> Self {
        Self {
            disk,
            manifest,
            options,
            _pin: pin,
            active: Arc::new(AtomicBool::new(true)),
            cache: Mutex::new(Cache::default()),
            plant,
            left_out: Arc::default(),
        }
    }
    pub(crate) fn ready(&self) -> Result<()> {
        if !self.active.load(Ordering::Relaxed) {
            return Err(Error::new(Kind::Io, "writer ended after failure"));
        }
        if self.manifest.number > 0 && self._pin.is_none() {
            self.disk
                .length(&manifest::commit_name(self.manifest.number))
                .map_err(|e| {
                    if e.kind == Kind::Gone {
                        Error::new(Kind::Gone, "commit gone")
                    } else {
                        e
                    }
                })?;
        }
        Ok(())
    }
    pub(crate) fn result<T>(&self, r: Result<T>) -> Result<T> {
        r.map_err(|e| {
            if e.kind == Kind::Gone {
                match self
                    .disk
                    .length(&manifest::commit_name(self.manifest.number))
                {
                    Err(e) if e.kind == Kind::Gone => Error::new(Kind::Gone, "commit gone"),
                    _ => Error::damage("committed file is missing"),
                }
            } else {
                e
            }
        })
    }
    pub fn commit_number(&self) -> u64 {
        self.manifest.number
    }
    pub fn commit_file(&self) -> Option<String> {
        (self.manifest.number != 0).then(|| manifest::commit_name(self.manifest.number))
    }
    pub fn stats(&self) -> Result<Stats> {
        self.ready()?;
        self.disk.stats()
    }
    pub(crate) fn index(&self, f: &FileSpec) -> Result<Arc<run::Index>> {
        if let Some(i) = mutex(&self.cache)?.get(&f.name) {
            return Ok(i);
        }
        let i = Arc::new(run::index(
            self.disk.as_ref(),
            &f.name,
            f.length,
            &self.options,
            !self.plant.is("checksum-unchecked"),
        )?);
        mutex(&self.cache)?.put(
            &f.name,
            i.clone(),
            self.options.cache_bytes,
            self.plant.is("cache-unbounded"),
        );
        Ok(i)
    }
    /// Bytes of index sections held, their bound, and how many are held.
    pub fn cache(&self) -> Result<(u64, u64, usize)> {
        let cache = mutex(&self.cache)?;
        Ok((cache.bytes, self.options.cache_bytes, cache.held.len()))
    }
    fn get_in(&self, r: &Run, key: &[u8]) -> Result<Option<Option<Vec<u8>>>> {
        let i = self.result(self.index(&r.file))?;
        self.result(run::get(
            self.disk.as_ref(),
            &r.file.name,
            &i,
            key,
            &self.options,
            !self.plant.is("checksum-unchecked"),
        ))
    }
    /// Level 0 from the newest file to the oldest, then one file of each further level.
    pub(crate) fn raw_get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.ready()?;
        let m = &self.manifest;
        let mut levels: Vec<u32> = (0..=m.deepest()).collect();
        if self.plant.is("level-order-reversed") {
            levels.reverse();
        }
        for level in levels {
            let files = m.level(level);
            if level == 0 {
                for r in files.iter().rev().filter(|r| r.covers(key)) {
                    if let Some(v) = self.get_in(r, key)? {
                        return Ok(v);
                    }
                }
            } else {
                let i = files.partition_point(|r| r.last.as_slice() < key);
                if let Some(r) = files.get(i).filter(|r| r.covers(key))
                    && let Some(v) = self.get_in(r, key)?
                {
                    return Ok(v);
                }
            }
        }
        Ok(None)
    }
    /// One chain per file of level 0, newest first, then one per further level.
    pub(crate) fn chains(&self, start: &[u8], end: Option<&[u8]>) -> Vec<Chain> {
        let m = &self.manifest;
        let touches =
            |r: &&Run| r.last.as_slice() >= start && end.is_none_or(|e| r.first.as_slice() < e);
        let mut chains: Vec<Chain> = m
            .level(0)
            .iter()
            .rev()
            .filter(touches)
            .map(|r| Chain::new(vec![r.clone()], start, end))
            .collect();
        for level in 1..=m.deepest() {
            let files: Vec<Run> = m.level(level).iter().filter(touches).cloned().collect();
            if !files.is_empty() {
                chains.push(Chain::new(files, start, end));
            }
        }
        chains
    }
    pub(crate) fn raw_range(
        &self,
        start: &[u8],
        end: Option<&[u8]>,
        limit: usize,
        filter_key: Option<&[u8]>,
    ) -> Result<Kv> {
        self.raw_page(start, end, (limit, usize::MAX), filter_key)
            .map(|(rows, _)| rows)
    }
    fn raw_page(
        &self,
        start: &[u8],
        end: Option<&[u8]>,
        (limit, bytes): (usize, usize),
        filter_key: Option<&[u8]>,
    ) -> Result<(Kv, bool)> {
        self.ready()?;
        if limit == 0 || end.is_some_and(|end| start >= end) {
            return Ok((Vec::new(), false));
        }
        let mut chains = self.chains(start, end);
        for chain in &mut chains {
            chain.filter_key = filter_key.map(<[u8]>::to_vec);
            chain.advance(self)?;
        }
        let mut out = Vec::new();
        let mut size = 0usize;
        while out.len() < limit && (size < bytes || out.is_empty()) {
            let Some((key, value)) = next_merged(&mut chains, self, false)? else {
                return Ok((out, false));
            };
            if let Some(value) = value {
                size = size.saturating_add(key.len()).saturating_add(value.len());
                out.push((key, value));
            }
        }
        Ok((out, true))
    }
    /// Page in a bounded range. After the first call, pass the last returned key as
    /// `after`. A true flag indicates another page may follow. A single row may exceed
    /// the remaining byte budget.
    pub fn range_page(
        &self,
        start: &[u8],
        end: &[u8],
        after: Option<&[u8]>,
        limit: usize,
        bytes: usize,
    ) -> Result<(Kv, bool)> {
        self.options.item(start)?;
        self.options.item(end)?;
        if let Some(key) = after {
            self.options.item(key)?;
        }
        let cursor = after.filter(|key| *key >= start);
        let mut lo = namespaced(0, cursor.unwrap_or(start));
        if cursor.is_some() {
            // Seek strictly after that key, even when the key itself is at the item bound.
            lo.push(0);
        }
        let hi = namespaced(0, end);
        // Ask for as many more rows as could be left out, so a full page stays full.
        let wanted = limit.saturating_add(self.left_out.len());
        let (mut rows, mut more) = self.raw_page(&lo, Some(&hi), (wanted, bytes), None)?;
        for (key, _) in &mut rows {
            key.remove(0);
        }
        if self.leaves_out_any() {
            rows.retain(|(key, _)| !self.left_out.contains(key));
            if rows.len() > limit {
                rows.truncate(limit);
                more = true;
            }
        }
        Ok((rows, more))
    }
    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.options.item(key)?;
        if self.leaves_out(key) {
            self.ready()?;
            return Ok(None);
        }
        self.raw_get(&namespaced(0, key))
    }
    pub fn range(&self, start: Option<&[u8]>, end: Option<&[u8]>, limit: usize) -> Result<Kv> {
        if let Some(s) = start {
            self.options.item(s)?;
        }
        if let Some(e) = end {
            self.options.item(e)?;
        }
        let lo = namespaced(0, start.unwrap_or_default());
        let hi = end.map(|b| namespaced(0, b)).unwrap_or_else(|| vec![1]);
        if lo >= hi {
            self.ready()?;
            return Ok(Vec::new());
        }
        let wanted = limit.saturating_add(self.left_out.len());
        let mut r = self.raw_range(&lo, Some(&hi), wanted, None)?;
        if self.plant.is("range-skips-first") && start.is_some() && !r.is_empty() {
            r.remove(0);
        }
        for (k, _) in &mut r {
            k.remove(0);
        }
        if self.leaves_out_any() {
            r.retain(|(key, _)| !self.left_out.contains(key));
        }
        r.truncate(limit);
        Ok(r)
    }
    /// Is an exact record key present? This verifies table reads but does not
    /// open the record file or validate the pointed-to record bytes.
    pub fn has_record(&self, key: &[u8]) -> Result<bool> {
        self.options.item(key)?;
        Ok(self.raw_get(&namespaced(1, key))?.is_some())
    }

    pub fn record(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.read_record(key, |_| ())?.map(|(bytes, _)| bytes))
    }

    /// Inspect a fully verified record while its backing bytes are alive.
    /// Callers that need the parts can avoid parsing and hashing it twice.
    pub fn inspect_record<T>(
        &self,
        key: &[u8],
        inspect: impl FnOnce(jsr_record::Record<'_>) -> T,
    ) -> Result<Option<T>> {
        Ok(self.read_record(key, inspect)?.map(|(_, value)| value))
    }

    /// Inspect many records, each verified as `inspect_record` does. Records
    /// lying near one another in a file are read together, so that thousands
    /// of small ones cost few file reads. `visit` gets each key's place in
    /// `keys`, in the order the records lie; absent ones are skipped.
    pub fn inspect_records(
        &self,
        keys: &[Vec<u8>],
        mut visit: impl FnMut(usize, jsr_record::Record<'_>),
    ) -> Result<()> {
        const TOGETHER: u64 = 1 << 20;
        const GAP: u64 = 64 << 10;
        let mut wanted = Vec::with_capacity(keys.len());
        for (i, key) in keys.iter().enumerate() {
            self.options.item(key)?;
            if let Some(value) = self.raw_get(&namespaced(1, key))? {
                let (name, offset, length) = pointer(&value, &self.options)?;
                let file = self
                    .manifest
                    .records
                    .iter()
                    .position(|r| r.file.name == name)
                    .ok_or_else(|| Error::damage("record references unnamed file"))?;
                let whole = self.manifest.records[file].file.length;
                if offset < 8
                    || offset > whole
                    || length > whole - offset
                    || length > self.options.max_item_bytes as u64
                {
                    return Err(Error::damage("record pointer length"));
                }
                wanted.push((file, offset, length, i));
            }
        }
        wanted.sort_unstable();
        self.result((|| {
            let mut checked = None;
            let mut rest = wanted.as_slice();
            while let Some(&(file, start, ..)) = rest.first() {
                let named = &self.manifest.records[file].file;
                if checked != Some(file) {
                    if self.disk.length(&named.name)? != named.length {
                        return Err(Error::damage("record file length"));
                    }
                    if self.disk.read(&named.name, 0, 8)? != jsr_record::FILE_HEADER {
                        return Err(Error::damage("record file header"));
                    }
                    checked = Some(file);
                }
                let mut end = start;
                let mut count = 0;
                for &(other, offset, length, _) in rest {
                    let next = end.max(offset + length);
                    if count > 0 && (other != file || offset > end + GAP || next - start > TOGETHER)
                    {
                        break;
                    }
                    end = next;
                    count += 1;
                }
                let (now, later) = rest.split_at(count);
                rest = later;
                let bytes = self.disk.read(&named.name, start, (end - start) as usize)?;
                for &(_, offset, length, i) in now {
                    let from = (offset - start) as usize;
                    let b = bytes
                        .get(from..from + length as usize)
                        .ok_or_else(|| Error::damage("record pointer length"))?;
                    let expected = (!self.plant.is("record-key-unchecked")).then_some(&*keys[i]);
                    let r = jsr_record::Record::read(b, self.options.max_item_bytes, expected)?;
                    if r.bytes.len() != b.len() {
                        return Err(Error::damage("record pointer includes trailing bytes"));
                    }
                    visit(i, r);
                }
            }
            Ok(())
        })())
    }

    fn read_record<T>(
        &self,
        key: &[u8],
        inspect: impl FnOnce(jsr_record::Record<'_>) -> T,
    ) -> Result<Option<(Vec<u8>, T)>> {
        self.options.item(key)?;
        let Some(value) = self.raw_get(&namespaced(1, key))? else {
            return Ok(None);
        };
        let (name, offset, length) = pointer(&value, &self.options)?;
        let file = self
            .manifest
            .records
            .iter()
            .find(|r| r.file.name == name)
            .ok_or_else(|| Error::damage("record references unnamed file"))?;
        if offset < 8
            || offset > file.file.length
            || length > file.file.length - offset
            || length > self.options.max_item_bytes as u64
        {
            return Err(Error::damage("record pointer length"));
        }
        self.result((|| {
            if self.disk.length(&name)? != file.file.length {
                return Err(Error::damage("record file length"));
            }
            if self.disk.read(&name, 0, 8)? != jsr_record::FILE_HEADER {
                return Err(Error::damage("record file header"));
            }
            let b = self.disk.read(&name, offset, length as usize)?;
            let expected = if self.plant.is("record-key-unchecked") {
                None
            } else {
                Some(key)
            };
            let r = jsr_record::Record::read(&b, self.options.max_item_bytes, expected)?;
            if r.bytes.len() != b.len() {
                return Err(Error::damage("record pointer includes trailing bytes"));
            }
            let value = inspect(r);
            Ok(Some((b, value)))
        })())
    }
    pub fn record_keys(&self, prefix: &[u8]) -> Result<Vec<Vec<u8>>> {
        self.options.item(prefix)?;
        let start = namespaced(1, prefix);
        let end = prefix_end(&start);
        let rows = self.raw_range(
            &start,
            end.as_deref(),
            usize::MAX,
            (prefix.len() >= 32).then(|| &start[..33]),
        )?;
        Ok(rows
            .into_iter()
            .map(|(mut k, _)| {
                k.remove(0);
                k
            })
            .collect())
    }
    /// Files named by this snapshot, including its commit list, ordered by filename.
    pub fn files(&self) -> Result<Vec<(String, String, u64)>> {
        self.ready()?;
        if self.manifest.number == 0 {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        let name = manifest::commit_name(self.manifest.number);
        out.push((
            "commit".into(),
            name.clone(),
            self.result(self.disk.length(&name))?,
        ));
        for r in &self.manifest.runs {
            out.push(("run".into(), r.file.name.clone(), r.file.length));
        }
        for r in &self.manifest.records {
            out.push(("records".into(), r.file.name.clone(), r.file.length));
        }
        for p in self.manifest.pieces.values() {
            out.push(("piece".into(), p.file.name.clone(), p.file.length));
        }
        out.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(out)
    }
    /// The table files in the commit list's order: level, name, length, entries, deletions,
    /// first key and last key as stored.
    #[allow(clippy::type_complexity)]
    pub fn levels(&self) -> Result<Vec<(u32, String, u64, u64, u64, Vec<u8>, Vec<u8>)>> {
        self.ready()?;
        Ok(self
            .manifest
            .runs
            .iter()
            .map(|r| {
                (
                    r.level,
                    r.file.name.clone(),
                    r.file.length,
                    r.entries,
                    r.deletions,
                    r.first.clone(),
                    r.last.clone(),
                )
            })
            .collect())
    }
    pub fn pieces(&self) -> Result<Vec<(String, u64)>> {
        self.ready()?;
        Ok(self
            .manifest
            .pieces
            .iter()
            .map(|(n, p)| (n.clone(), p.length))
            .collect())
    }
    pub fn max_item_bytes(&self) -> usize {
        self.options.max_item_bytes
    }

    pub fn piece(&self, name: &str, offset: u64, length: usize) -> Result<Option<Vec<u8>>> {
        self.ready()?;
        let Some(p) = self.manifest.pieces.get(name) else {
            return Ok(None);
        };
        if offset > p.length || length as u64 > p.length - offset {
            return Err(Error::usage("piece read past end"));
        }
        self.result(piece::read(
            self.disk.as_ref(),
            &p.file.name,
            p.file.length,
            offset,
            length,
            &self.options,
            !self.plant.is("checksum-unchecked"),
        ))
        .map(Some)
    }

    pub fn check(&self) -> Result<()> {
        self.ready()?;
        let fresh = Self::from_manifest(
            self.disk.clone(),
            self.manifest.clone(),
            self.options.clone(),
            self.plant.clone(),
        )?;
        fresh.check_inner()
    }
    fn check_inner(&self) -> Result<()> {
        if folder::inspect(self.disk.as_ref())? != folder::Folder::Marked
            && self.manifest.number > 0
        {
            return Err(Error::damage("marker missing"));
        }
        if self.manifest.number == 0 {
            return Ok(());
        }
        self.result(folder::load(
            self.disk.as_ref(),
            self.manifest.number,
            &self.options,
            !self.plant.is("checksum-unchecked"),
        ))?;
        for r in &self.manifest.runs {
            let index = self.result(self.index(&r.file))?;
            let mut walk = run::Walk::new(index.clone(), b"", None);
            let mut audit = run::Audit::new();
            loop {
                self.result(walk.advance(
                    self.disk.as_ref(),
                    &r.file.name,
                    &self.options,
                    !self.plant.is("checksum-unchecked"),
                ))?;
                let Some(row) = walk.head.take() else {
                    break;
                };
                audit.see(&row);
            }
            // What the commit says of the file, and the file's own filter, decide lookups.
            if audit.entries != r.entries
                || audit.deletions != r.deletions
                || audit.first.as_ref() != Some(&r.first)
                || audit.last != r.last
            {
                return Err(Error::damage("table file differs from the commit list"));
            }
            if !audit.filter_matches(&index) {
                return Err(Error::damage(
                    "table file's filter differs from its entries",
                ));
            }
        }
        for f in &self.manifest.records {
            self.result((|| {
                if self.disk.length(&f.file.name)? != f.file.length || f.file.length < 8 {
                    return Err(Error::damage("record file length"));
                }
                if self.disk.read(&f.file.name, 0, 8)? != jsr_record::FILE_HEADER {
                    return Err(Error::damage("record file header"));
                }
                let mut offset = 8;
                while offset < f.file.length {
                    if f.file.length - offset < 8 {
                        return Err(Error::damage("cut record length"));
                    }
                    let len = self.disk.read(&f.file.name, offset, 8)?;
                    let len = u64::from_le_bytes(
                        len.as_slice()
                            .try_into()
                            .map_err(|_| Error::damage("record length"))?,
                    );
                    let whole = len
                        .checked_add(8)
                        .ok_or_else(|| Error::damage("record length overflow"))?;
                    if whole > self.options.max_item_bytes as u64
                        || len > f.file.length - offset - 8
                    {
                        return Err(Error::damage("record length"));
                    }
                    let b = self.disk.read(&f.file.name, offset, whole as usize)?;
                    let r = jsr_record::Record::read(&b, self.options.max_item_bytes, None)?;
                    offset += r.bytes.len() as u64;
                }
                Ok(())
            })())?;
        }
        for k in self.record_keys(b"")? {
            self.record(&k)?;
        }
        for (name, p) in &self.manifest.pieces {
            let mut offset = 0;
            // Even an empty piece has a header to verify.
            loop {
                let n = (p.length - offset).min(self.options.block_bytes as u64) as usize;
                self.piece(name, offset, n)?;
                offset += n as u64;
                if offset == p.length {
                    break;
                }
            }
        }
        Ok(())
    }
}
pub(crate) fn namespaced(n: u8, k: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(k.len() + 1);
    b.push(n);
    b.extend_from_slice(k);
    b
}
pub(crate) fn prefix_end(p: &[u8]) -> Option<Vec<u8>> {
    let mut p = p.to_vec();
    while let Some(b) = p.pop() {
        if b < 255 {
            p.push(b + 1);
            return Some(p);
        }
    }
    None
}
pub(crate) fn make_pointer(name: &str, offset: u64, length: u64) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    codec::sized(&mut out, name.as_bytes())?;
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&length.to_le_bytes());
    Ok(out)
}
pub(crate) fn pointer(b: &[u8], o: &Options) -> Result<(String, u64, u64)> {
    let mut c = Cursor::new(b, o.max_item_bytes);
    let n = c.string()?;
    let offset = c.u64()?;
    let length = c.u64()?;
    c.done()?;
    Ok((n, offset, length))
}
