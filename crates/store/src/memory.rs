//! An inode/name model: file flush persists contents; directory flush persists names.
use crate::{
    Error, Kind, Result,
    disk::{Disk, Entry, Hold, Stats, mutex},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    Stop,
    Write,
    Flush,
    Full,
}
#[derive(Clone, Default)]
pub struct MemoryDisk(Arc<Mutex<State>>);
#[derive(Clone, Default)]
struct State {
    names: BTreeMap<String, u64>,
    saved_names: BTreeMap<String, u64>,
    bytes: BTreeMap<u64, Vec<u8>>,
    saved_bytes: BTreeMap<u64, Vec<u8>>,
    writes: BTreeMap<u64, Vec<(usize, Vec<u8>)>>,
    name_changes: Vec<(String, Option<u64>)>,
    next: u64,
    locks: BTreeMap<u64, (usize, bool)>,
    stats: Stats,
    trace: Vec<&'static str>,
    plan: Option<(usize, Fault)>,
    stopped: bool,
    rules: Option<rules::Index>,
}
struct MemoryHold {
    disk: MemoryDisk,
    inode: u64,
    shared: bool,
}
impl Hold for MemoryHold {}
impl Drop for MemoryHold {
    fn drop(&mut self) {
        if let Ok(mut s) = self.disk.0.lock()
            && let Some((n, exclusive)) = s.locks.get_mut(&self.inode)
        {
            if self.shared {
                *n = n.saturating_sub(1);
            } else {
                *exclusive = false;
            }
        }
    }
}
impl MemoryDisk {
    pub fn new() -> Self {
        Self::default()
    }
    /// A separate disk, including durable state but no process locks or fault plan.
    pub fn fork(&self) -> Result<Self> {
        let mut s = mutex(&self.0)?.clone();
        s.locks.clear();
        s.plan = None;
        s.stopped = false;
        s.trace.clear();
        s.stats = Stats::default();
        Ok(Self(Arc::new(Mutex::new(s))))
    }
    pub fn arm(&self, at: usize, fault: Fault) -> Result<()> {
        let mut s = mutex(&self.0)?;
        s.trace.clear();
        s.plan = Some((at, fault));
        s.stopped = false;
        Ok(())
    }
    pub fn trace(&self) -> Result<Vec<&'static str>> {
        Ok(mutex(&self.0)?.trace.clone())
    }
    /// Unsaved name changes and writes, including changes to the same name or inode.
    pub fn unsaved_changes(&self) -> Result<(usize, usize)> {
        let s = mutex(&self.0)?;
        Ok((s.name_changes.len(), s.writes.values().map(Vec::len).sum()))
    }
    /// One binary choice per name change and one ternary choice per write.
    pub fn crash_states(&self) -> Result<usize> {
        let (names, writes) = self.unsaved_changes()?;
        (0..names)
            .map(|_| 2usize)
            .chain((0..writes).map(|_| 3))
            .try_fold(1usize, |n, radix| n.checked_mul(radix))
            .ok_or_else(|| Error::usage("crash state count overflow"))
    }
    /// Apply a mixed-radix state: names in issue order, then writes in inode and
    /// issue order. Name digits are lost/kept; write digits are lost/whole/midpoint.
    pub fn crash_state(&self, state: usize) -> Result<()> {
        if state >= self.crash_states()? {
            return Err(Error::usage("crash state out of range"));
        }
        let mut digits = state;
        self.apply_crash(|name| {
            let radix = if name { 2 } else { 3 };
            let digit = digits % radix;
            digits /= radix;
            digit
        })
    }
    /// Independently retain unsaved writes and name changes. Seeds 0..=3 choose
    /// none, all, names only, or content only; other even seeds also tear writes.
    pub fn crash(&self, seed: u64) -> Result<()> {
        let mut random = seed;
        self.apply_crash(|name| {
            let keep = match seed {
                0 => false,
                1 => true,
                2 => name,
                3 => !name,
                _ => choose(&mut random),
            };
            if !keep {
                0
            } else if !name && seed >= 4 && seed.is_multiple_of(2) {
                2
            } else {
                1
            }
        })
    }
    fn apply_crash(&self, mut choice: impl FnMut(bool) -> usize) -> Result<()> {
        let mut s = mutex(&self.0)?;
        // Replay each unsaved change in issue order, selecting it independently. Writes
        // retain their original offsets: a later kept append leaves a zero-filled hole
        // where an earlier append was lost; lost trailing writes add no length.
        for (name, id) in std::mem::take(&mut s.name_changes) {
            if choice(true) == 1 {
                if let Some(id) = id {
                    s.saved_names.insert(name, id);
                } else {
                    s.saved_names.remove(&name);
                }
            }
        }
        for (id, writes) in std::mem::take(&mut s.writes) {
            for (offset, bytes) in writes {
                let digit = choice(false);
                if digit != 0 {
                    let len = if digit == 2 {
                        bytes.len() / 2
                    } else {
                        bytes.len()
                    };
                    if len > 0 {
                        let saved = s.saved_bytes.entry(id).or_default();
                        saved.resize(saved.len().max(offset + len), 0);
                        saved[offset..offset + len].copy_from_slice(&bytes[..len]);
                    }
                }
            }
        }
        s.names = s.saved_names.clone();
        s.bytes = s.saved_bytes.clone();
        let ids: Vec<_> = s.names.values().copied().collect();
        for id in ids {
            s.bytes.entry(id).or_default();
        }
        s.plan = None;
        s.stopped = false;
        s.trace.clear();
        s.locks.clear();
        s.rules = None;
        Ok(())
    }
    fn step(s: &mut State, kind: &'static str) -> Result<()> {
        if s.stopped {
            return Err(Error::new(Kind::Io, "disk stopped"));
        }
        let op = s.trace.len();
        s.trace.push(kind);
        s.stats.disk_ops += 1;
        if let Some((at, fault)) = s.plan
            && op == at
        {
            match fault {
                Fault::Stop => {
                    s.stopped = true;
                    return Err(Error::new(Kind::Io, "injected stop"));
                }
                Fault::Write if matches!(kind, "create" | "append") => {
                    return Err(Error::new(Kind::Io, "injected write failure"));
                }
                Fault::Flush if matches!(kind, "flush" | "flush-dir") => {
                    return Err(Error::new(Kind::Io, "injected flush failure"));
                }
                Fault::Full if matches!(kind, "create" | "append" | "link") => {
                    return Err(Error::new(Kind::Full, "injected full disk"));
                }
                _ => {}
            }
        }
        Ok(())
    }
}
fn choose(random: &mut u64) -> bool {
    *random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
    *random >> 32 & 1 != 0
}
fn inode(s: &State, name: &str) -> Result<u64> {
    s.names
        .get(name)
        .copied()
        .ok_or_else(|| Error::new(Kind::Gone, format!("missing {name}")))
}
struct Access<'a> {
    disk: &'a MemoryDisk,
    checked: bool,
}
impl Disk for Access<'_> {
    fn prepare(&self) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "prepare")?;
        self.check(&mut s, "prepare", ".", None, None);
        Ok(())
    }
    fn list(&self) -> Result<Vec<Entry>> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "list")?;
        Ok(s.names
            .iter()
            .map(|(n, id)| Entry {
                name: n.clone(),
                length: s.bytes.get(id).map_or(0, |b| b.len() as u64),
                regular: true,
            })
            .collect())
    }
    fn length(&self, n: &str) -> Result<u64> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "length")?;
        let id = inode(&s, n)?;
        Ok(s.bytes.get(&id).map_or(0, |b| b.len() as u64))
    }
    fn read(&self, n: &str, o: u64, l: usize) -> Result<Vec<u8>> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "read")?;
        let id = inode(&s, n)?;
        let bytes = s
            .bytes
            .get(&id)
            .ok_or_else(|| Error::damage("missing inode content"))?;
        if o > bytes.len() as u64 || l as u64 > bytes.len() as u64 - o {
            return Err(Error::damage("short file"));
        }
        let out = bytes[o as usize..o as usize + l].to_vec();
        s.stats.read_bytes += l as u64;
        s.stats.read_calls += 1;
        s.stats.largest_read = s.stats.largest_read.max(l as u64);
        Ok(out)
    }
    fn create(&self, n: &str, b: &[u8]) -> Result<()> {
        self.create_with(n, b, "create")
    }
    /// One operation, as on the real disk: the lock is on the file just created.
    fn create_held(&self, n: &str, b: &[u8]) -> Result<Box<dyn Hold>> {
        self.create_with(n, b, "create_held")?;
        let mut s = mutex(&self.disk.0)?;
        let id = inode(&s, n)?;
        s.locks.entry(id).or_default().1 = true;
        Ok(Box::new(MemoryHold {
            disk: self.disk.clone(),
            inode: id,
            shared: false,
        }))
    }
    fn append(&self, n: &str, b: &[u8]) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        let result = MemoryDisk::step(&mut s, "append");
        let id = inode(&s, n)?;
        if !s.stopped {
            self.check(&mut s, "append", n, None, None);
            let bytes = if result.is_ok() { b } else { &b[..b.len() / 2] };
            let file = s
                .bytes
                .get_mut(&id)
                .ok_or_else(|| Error::damage("missing inode"))?;
            let offset = file.len();
            file.extend_from_slice(bytes);
            s.writes
                .entry(id)
                .or_default()
                .push((offset, bytes.to_vec()));
            rules::content_changed(&mut s, id);
        }
        result?;
        s.stats.written_bytes += b.len() as u64;
        Ok(())
    }
    fn link(&self, source: &str, n: &str) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "link")?;
        if s.names.contains_key(n) {
            return Err(Error::exists("link destination exists"));
        }
        let id = inode(&s, source)?;
        self.check(&mut s, "link", n, Some(id), None);
        s.names.insert(n.into(), id);
        s.name_changes.push((n.into(), Some(id)));
        rules::name_changed(&mut s, n, Some(id));
        Ok(())
    }
    fn flush(&self, n: &str) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "flush")?;
        let id = inode(&s, n)?;
        self.check(&mut s, "flush", n, None, None);
        let bytes = s
            .bytes
            .get(&id)
            .cloned()
            .ok_or_else(|| Error::damage("missing inode"))?;
        s.saved_bytes.insert(id, bytes);
        s.writes.remove(&id);
        s.stats.flushes += 1;
        Ok(())
    }
    fn flush_dir(&self) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "flush-dir")?;
        self.check(&mut s, "flush_dir", ".", None, None);
        s.saved_names = s.names.clone();
        s.name_changes.clear();
        rules::names_saved(&mut s);
        s.stats.flushes += 1;
        Ok(())
    }
    fn remove(&self, n: &str) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "remove")?;
        if s.names.contains_key(n) {
            self.check(&mut s, "remove", n, None, None);
        }
        s.names
            .remove(n)
            .ok_or_else(|| Error::new(Kind::Gone, "remove missing"))?;
        s.name_changes.push((n.into(), None));
        rules::name_changed(&mut s, n, None);
        Ok(())
    }
    fn lock(&self, n: &str, shared: bool) -> Result<Option<Box<dyn Hold>>> {
        let mut s = mutex(&self.disk.0)?;
        MemoryDisk::step(&mut s, "lock")?;
        let id = inode(&s, n)?;
        let (count, ex) = s.locks.entry(id).or_default();
        if *ex || (!shared && *count != 0) {
            return Err(Error::new(Kind::Locked, "lock held"));
        }
        if shared {
            *count += 1;
        } else {
            *ex = true;
        }
        Ok(Some(Box::new(MemoryHold {
            disk: self.disk.clone(),
            inode: id,
            shared,
        })))
    }
    fn stats(&self) -> Result<Stats> {
        Ok(mutex(&self.disk.0)?.stats)
    }
}

impl Access<'_> {
    fn check(
        &self,
        s: &mut State,
        call: &str,
        name: &str,
        source: Option<u64>,
        new_bytes: Option<&[u8]>,
    ) {
        if self.checked {
            rules::check(s, call, name, source, new_bytes);
        }
    }
    fn create_with(&self, n: &str, b: &[u8], call: &str) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        if s.names.contains_key(n) {
            return Err(Error::exists("file exists"));
        }
        let result = MemoryDisk::step(&mut s, "create");
        if !s.stopped {
            self.check(&mut s, call, n, None, Some(b));
            s.next += 1;
            let id = s.next;
            s.names.insert(n.into(), id);
            s.name_changes.push((n.into(), Some(id)));
            let bytes = if result.is_ok() { b } else { &b[..b.len() / 2] };
            s.bytes.insert(id, bytes.to_vec());
            s.writes.entry(id).or_default().push((0, bytes.to_vec()));
            rules::name_changed(&mut s, n, Some(id));
        }
        result?;
        s.stats.written_bytes += b.len() as u64;
        Ok(())
    }
}

/// Explicit raw fixture operations. This handle does not implement `Disk`, so a writer
/// cannot inherit an exemption. It changes neither fault numbering nor durability.
///
/// ```compile_fail
/// use jsr_store::{Writer, Options, memory::MemoryDisk};
/// use std::sync::Arc;
/// let d = MemoryDisk::new();
/// Writer::open(Arc::new(d.fixture()), Options::small());
/// ```
pub struct FixtureDisk<'a> {
    disk: &'a MemoryDisk,
}
impl MemoryDisk {
    pub fn fixture(&self) -> FixtureDisk<'_> {
        FixtureDisk { disk: self }
    }
}
impl FixtureDisk<'_> {
    pub fn change(&self, name: &str, offset: usize) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        let id = inode(&s, name)?;
        let byte = s
            .bytes
            .get_mut(&id)
            .and_then(|b| b.get_mut(offset))
            .ok_or_else(|| Error::usage("corruption offset"))?;
        *byte ^= 1;
        rules::content_changed(&mut s, id);
        Ok(())
    }
    /// Fault-injection support: replace bytes without updating any checksum.
    pub fn replace_bytes(&self, name: &str, bytes: Vec<u8>) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        let id = inode(&s, name)?;
        s.bytes.insert(id, bytes);
        rules::content_changed(&mut s, id);
        Ok(())
    }
    pub fn truncate(&self, name: &str, length: usize) -> Result<()> {
        let mut s = mutex(&self.disk.0)?;
        let id = inode(&s, name)?;
        s.bytes
            .get_mut(&id)
            .ok_or_else(|| Error::usage("missing inode"))?
            .truncate(length);
        rules::content_changed(&mut s, id);
        Ok(())
    }
}

// Both entry points use the same model; only the explicitly raw fixture entry skips rules.
macro_rules! forward {
    ($checked:expr; $(fn $method:ident(&self $(, $arg:ident: $ty:ty)*) -> $result:ty;)*) => {
        $(fn $method(&self $(, $arg: $ty)*) -> $result {
            Access { disk: self, checked: $checked }.$method($($arg),*)
        })*
    };
}
impl Disk for MemoryDisk {
    forward! { true;
        fn prepare(&self) -> Result<()>;
        fn list(&self) -> Result<Vec<Entry>>;
        fn length(&self, n: &str) -> Result<u64>;
        fn read(&self, n: &str, o: u64, l: usize) -> Result<Vec<u8>>;
        fn create(&self, n: &str, b: &[u8]) -> Result<()>;
        fn create_held(&self, n: &str, b: &[u8]) -> Result<Box<dyn Hold>>;
        fn append(&self, n: &str, b: &[u8]) -> Result<()>;
        fn link(&self, source: &str, n: &str) -> Result<()>;
        fn flush(&self, n: &str) -> Result<()>;
        fn flush_dir(&self) -> Result<()>;
        fn remove(&self, n: &str) -> Result<()>;
        fn lock(&self, n: &str, shared: bool) -> Result<Option<Box<dyn Hold>>>;
        fn stats(&self) -> Result<Stats>;
    }
}
impl FixtureDisk<'_> {
    pub fn prepare(&self) -> Result<()> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .prepare()
    }
    pub fn create(&self, n: &str, b: &[u8]) -> Result<()> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .create(n, b)
    }
    pub fn create_held(&self, n: &str, b: &[u8]) -> Result<Box<dyn Hold>> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .create_held(n, b)
    }
    pub fn append(&self, n: &str, b: &[u8]) -> Result<()> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .append(n, b)
    }
    pub fn link(&self, source: &str, n: &str) -> Result<()> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .link(source, n)
    }
    pub fn flush(&self, n: &str) -> Result<()> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .flush(n)
    }
    pub fn flush_dir(&self) -> Result<()> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .flush_dir()
    }
    pub fn remove(&self, n: &str) -> Result<()> {
        Access {
            disk: self.disk,
            checked: false,
        }
        .remove(n)
    }
}

/// Single-call safety obligations, evaluated against live and independently optional names.
mod rules {
    use super::State;
    use crate::{Options, manifest};
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    };
    const MARKER: &str = "justsearch-index";
    const NEW: &str = "justsearch-index.new";
    type Names = BTreeMap<String, BTreeSet<Option<u64>>>;

    /// Derived state only: updated with each name change, rebuilt after a crash.
    /// No changing-call check walks the disk's write/name-change history. Lists
    /// are decoded once per inode/number until their content changes, including
    /// through fixture aliases. Only possible highest lists need remain cached.
    #[derive(Clone, Default)]
    pub(super) struct Index {
        possible: Names,
        changed: BTreeSet<String>,
        commits: BTreeMap<(u64, String), BTreeSet<Option<u64>>>,
        certain: BTreeSet<(u64, String)>,
        decoded: BTreeMap<(u64, u64), Arc<[String]>>,
        protection: Option<Protection>,
        tops_changed: bool,
    }
    #[derive(Clone, Default)]
    struct Protection {
        tops: BTreeSet<(u64, u64)>,
        commits: BTreeSet<u64>,
        names: BTreeMap<String, usize>,
        inodes: BTreeMap<u64, usize>,
    }
    fn add<K: Ord>(counts: &mut BTreeMap<K, usize>, key: K) {
        *counts.entry(key).or_default() += 1;
    }
    fn retire<K: Ord>(counts: &mut BTreeMap<K, usize>, key: &K) -> bool {
        if let Some(count) = counts.get_mut(key) {
            *count -= 1;
            if *count == 0 {
                counts.remove(key);
                return true;
            }
        }
        false
    }
    impl Index {
        fn new(s: &State) -> Self {
            let possible = possible(s);
            let commits: BTreeMap<_, _> = possible
                .iter()
                .filter_map(|(n, ids)| Some(((manifest::number(n)?, n.clone()), ids.clone())))
                .collect();
            let certain = commits
                .iter()
                .filter(|(_, ids)| !ids.contains(&None))
                .map(|(key, _)| key.clone())
                .collect();
            Self {
                possible,
                changed: s.name_changes.iter().map(|(n, _)| n.clone()).collect(),
                commits,
                certain,
                ..Self::default()
            }
        }
        fn protect(&mut self, s: &State, call: &str, name: &str) {
            if self.protection.is_some() && !self.tops_changed {
                return;
            }
            let tops = self.tops();
            let mut protection = self.protection.take().unwrap_or_default();
            // Add first: shared dependencies keep their entries and inode counts
            // while the older list retires. Each name contributes its possible
            // inode bindings once, however many highest lists refer to it.
            for &(n, id) in tops.difference(&protection.tops) {
                add(&mut protection.inodes, id);
                let refs = self.refs(s, id, n, call, name);
                for r in refs.iter() {
                    if let Some(count) = protection.names.get_mut(r) {
                        *count += 1;
                    } else {
                        protection.names.insert(r.clone(), 1);
                        if let Some(ids) = self.possible.get(r) {
                            for id in ids.iter().flatten() {
                                add(&mut protection.inodes, *id);
                            }
                        }
                    }
                }
            }
            for &(n, id) in protection.tops.difference(&tops) {
                retire(&mut protection.inodes, &id);
                let refs = self.refs(s, id, n, call, name);
                for r in refs.iter() {
                    if retire(&mut protection.names, r)
                        && let Some(ids) = self.possible.get(r)
                    {
                        for id in ids.iter().flatten() {
                            retire(&mut protection.inodes, id);
                        }
                    }
                }
            }
            self.decoded.retain(|(id, n), _| tops.contains(&(*n, *id)));
            protection.commits = tops.iter().map(|(n, _)| *n).collect();
            protection.tops = tops;
            self.protection = Some(protection);
            self.tops_changed = false;
        }
        fn tops(&self) -> BTreeSet<(u64, u64)> {
            let mut tops = BTreeSet::new();
            // Every live binding is also crash-possible. The highest certainly
            // present number bounds the possible winners, including the live one.
            let certain = self.certain.last().map_or(0, |(n, _)| *n);
            for ((n, _), ids) in self.commits.range((certain, String::new())..) {
                tops.extend(ids.iter().flatten().map(|id| (*n, *id)));
            }
            tops
        }
        fn refs(
            &mut self,
            s: &State,
            id: u64,
            number: u64,
            call: &str,
            name: &str,
        ) -> Arc<[String]> {
            self.decoded
                .entry((id, number))
                .or_insert_with(|| refs(s, id, number, call, name).into())
                .clone()
        }
    }

    pub(super) fn name_changed(s: &mut State, name: &str, id: Option<u64>) {
        let Some(index) = &mut s.rules else {
            return;
        };
        index.changed.insert(name.into());
        let ids = index
            .possible
            .entry(name.into())
            .or_insert_with(|| BTreeSet::from([None]));
        if ids.insert(id)
            && let Some(id) = id
            && let Some(protection) = &mut index.protection
            && protection.names.contains_key(name)
        {
            add(&mut protection.inodes, id);
        }
        if let Some(n) = manifest::number(name) {
            let key = (n, name.into());
            index.commits.insert(key.clone(), ids.clone());
            if ids.contains(&None) {
                index.certain.remove(&key);
            } else {
                index.certain.insert(key);
            }
            index.tops_changed = true;
        }
    }
    pub(super) fn names_saved(s: &mut State) {
        let Some(index) = &mut s.rules else {
            return;
        };
        // Settle only names touched since the last directory flush, not every
        // name ever saved. Losing optional bindings can release old protection.
        for name in std::mem::take(&mut index.changed) {
            let saved = s.names.get(&name).copied();
            let ids = saved.map(|id| BTreeSet::from([Some(id)]));
            if let Some(n) = manifest::number(&name) {
                let key = (n, name.clone());
                if let Some(ids) = &ids {
                    index.commits.insert(key.clone(), ids.clone());
                    index.certain.insert(key);
                } else {
                    index.commits.remove(&key);
                    index.certain.remove(&key);
                }
                index.tops_changed = true;
            }
            if let Some(protection) = &mut index.protection
                && protection.names.contains_key(&name)
                && let Some(old) = index.possible.get(&name)
            {
                for id in old.iter().flatten().filter(|id| Some(**id) != saved) {
                    retire(&mut protection.inodes, id);
                }
            }
            if let Some(ids) = ids {
                index.possible.insert(name, ids);
            } else {
                index.possible.remove(&name);
            }
        }
    }
    pub(super) fn content_changed(s: &mut State, id: u64) {
        if let Some(index) = &mut s.rules {
            let keys: Vec<_> = index
                .decoded
                .range((id, 0)..=(id, u64::MAX))
                .map(|(key, _)| *key)
                .collect();
            if !keys.is_empty() {
                for key in keys {
                    index.decoded.remove(&key);
                }
                index.protection = None;
            }
        }
    }

    fn possible(s: &State) -> Names {
        let mut names = Names::new();
        for (n, id) in &s.saved_names {
            names.insert(n.clone(), BTreeSet::from([Some(*id)]));
        }
        for (n, id) in &s.name_changes {
            names
                .entry(n.clone())
                .or_insert_with(|| BTreeSet::from([None]))
                .insert(*id);
        }
        names
    }
    fn clean(s: &State, id: u64) -> bool {
        !s.writes.contains_key(&id) && s.saved_bytes.get(&id) == s.bytes.get(&id)
    }
    fn saved(p: &Names, n: &str, id: u64) -> bool {
        p.get(n)
            .is_some_and(|v| v.len() == 1 && v.contains(&Some(id)))
    }
    fn shown(p: &Names, n: &str) -> bool {
        p.get(n).is_some_and(|v| v.iter().any(Option::is_some))
    }
    fn refs(s: &State, id: u64, number: u64, call: &str, name: &str) -> Vec<String> {
        // These are format ceilings, not an individual Reader's opening bounds.
        let options = Options {
            max_files: crate::FILE_COUNT_CEILING as usize,
            max_file_bytes: crate::BYTE_CEILING,
            max_item_bytes: crate::ITEM_CEILING as usize,
            max_manifest_bytes: crate::BYTE_CEILING as usize,
            ..Options::default()
        };
        let decoded = s
            .bytes
            .get(&id)
            .and_then(|b| manifest::Manifest::decode(b, number, &options, true).ok());
        assert!(
            decoded.is_some(),
            "rule 3: {call} {name}: {} cannot be decoded",
            manifest::commit_name(number)
        );
        // Manifest::decode already rejects duplicate file names. These prefixes
        // cannot be either the marker or pin, so no second deduplication is needed.
        let mut refs = vec![MARKER.into(), manifest::lock_name(number)];
        if let Some(m) = decoded {
            refs.extend(m.files().map(|f| f.name.clone()));
        }
        refs
    }
    // A crash may lose each write independently. All saved bytes and each possible
    // write must agree with the marker, and no write may leave a hole if earlier
    // unsaved writes disappear. Cuts of such writes remain prefixes too.
    fn marker_prefixes(s: &State, id: u64) -> bool {
        let marker = jsr_record::MARKER;
        let saved = s.saved_bytes.get(&id).map_or(&[][..], Vec::as_slice);
        marker.starts_with(saved)
            && s.bytes.get(&id).is_some_and(|b| marker.starts_with(b))
            && s.writes.get(&id).is_none_or(|writes| {
                writes.iter().all(|(offset, bytes)| {
                    bytes.is_empty()
                        || (*offset <= saved.len()
                            && marker
                                .get(*offset..)
                                .is_some_and(|tail| tail.starts_with(bytes)))
                })
            })
    }
    pub fn check(
        s: &mut State,
        call: &str,
        name: &str,
        source: Option<u64>,
        new_bytes: Option<&[u8]>,
    ) {
        let mut index = s.rules.take().unwrap_or_else(|| Index::new(s));
        let p = &index.possible;
        let adding = matches!(call, "create" | "create_held" | "link");
        let writing = call == "append";
        let removing = call == "remove";
        let marker = s.names.get(MARKER).copied();
        let marked = marker.is_some_and(|id| {
            saved(p, MARKER, id)
                && clean(s, id)
                && s.bytes
                    .get(&id)
                    .is_some_and(|b| b.starts_with(jsr_record::MARKER))
        });
        if adding && name != MARKER && name != NEW && manifest::number(name).is_none() {
            assert!(marked, "rule 6: {call} {name}: marker not saved");
        }
        if adding && name == MARKER {
            assert!(
                source.is_some_and(|id| clean(s, id)
                    && s.bytes
                        .get(&id)
                        .is_some_and(|b| b.starts_with(jsr_record::MARKER))),
                "rule 6: {call} {name}: marker content not flushed"
            );
        }
        assert!(
            !(removing && name == MARKER),
            "rule 6: {call} {name}: removing marker"
        );
        if writing && let Some(id) = s.names.get(name) {
            assert!(
                marker != Some(*id) && !p.get(MARKER).is_some_and(|v| v.contains(&Some(*id))),
                "rule 6: {call} {name}: writing marker inode"
            );
        }
        // Every call requires valid current/crash-possible tops, even flush/prepare.
        // Reuse their protection until a relevant binding or list's bytes change.
        index.protect(s, call, name);
        if adding {
            // Concurrent first creators can reuse this scratch name before another
            // creator saves its removal. Every interrupted marker prefix is admitted
            // identically, so only this name and these contents permit reuse.
            let marker_reuse = name == NEW
                && index
                    .possible
                    .get(NEW)
                    .is_some_and(|ids| ids.iter().flatten().all(|id| marker_prefixes(s, *id)))
                && new_bytes.map_or_else(
                    || source.is_some_and(|id| marker_prefixes(s, id)),
                    |b| jsr_record::MARKER.starts_with(b),
                );
            assert!(
                !shown(&index.possible, name) || marker_reuse,
                "rule 1: {call} {name}: name can survive a crash"
            );
            if let Some(number) = manifest::number(name) {
                let above = index
                    .commits
                    .last_key_value()
                    .is_none_or(|((n, _), _)| number > *n);
                assert!(
                    above,
                    "rule 3: {call} {name}: number not above existing commits"
                );
                assert!(
                    source.is_some_and(|id| clean(s, id)),
                    "rule 3: {call} {name}: list not flushed"
                );
                if let Some(id) = source {
                    let refs = index.refs(s, id, number, call, name);
                    for dependency in refs.iter() {
                        let durable = s.names.get(dependency).is_some_and(|id| {
                            clean(s, *id) && saved(&index.possible, dependency, *id)
                        });
                        assert!(
                            durable,
                            "rule 3: {call} {name}: dependency {dependency} not saved and flushed"
                        );
                    }
                }
            }
        }
        if writing
            && let Some(id) = s.names.get(name)
            && let Some(protection) = &index.protection
        {
            assert!(
                !protection.inodes.contains_key(id),
                "rule 2: {call} {name}: newest commit depends on inode"
            );
        }
        if removing && let Some(protection) = &index.protection {
            assert!(
                !manifest::number(name).is_some_and(|n| protection.commits.contains(&n)),
                "rule 5: {call} {name}: newest commit"
            );
            assert!(
                !protection.names.contains_key(name),
                "rule 4: {call} {name}: newest commit names it"
            );
        }
        s.rules = Some(index);
    }
}
