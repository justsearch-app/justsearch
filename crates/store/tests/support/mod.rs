use jsr_store::{
    Result,
    disk::{Disk, Entry, Hold, Stats},
    memory::MemoryDisk,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

pub type Event = (&'static str, String, bool);
/// Observe names and read requests without changing the memory disk's operation numbering.
pub struct Observed {
    pub disk: Arc<MemoryDisk>,
    pub events: Mutex<Vec<Event>>,
    pub ignore_locks: bool,
    pub read_bound: usize,
    /// Every read asked of the disk: name, offset, length.
    pub reads: Mutex<Vec<(String, u64, usize)>>,
}
impl Observed {
    pub fn new(disk: Arc<MemoryDisk>) -> Self {
        Self {
            disk,
            events: Mutex::new(Vec::new()),
            ignore_locks: false,
            read_bound: usize::MAX,
            reads: Mutex::new(Vec::new()),
        }
    }
    fn op<T>(&self, kind: &'static str, name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let result = f();
        self.events
            .lock()
            .unwrap()
            .push((kind, name.into(), result.is_ok()));
        result
    }
}
struct Unlocked;
impl Hold for Unlocked {}
impl Disk for Observed {
    fn prepare(&self) -> Result<()> {
        self.op("prepare", "", || self.disk.prepare())
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.op("list", "", || self.disk.list())
    }
    fn length(&self, n: &str) -> Result<u64> {
        self.op("length", n, || self.disk.length(n))
    }
    fn read(&self, n: &str, o: u64, l: usize) -> Result<Vec<u8>> {
        assert!(l <= self.read_bound, "unbounded disk read: {n} {o} {l}");
        self.reads.lock().unwrap().push((n.into(), o, l));
        self.op("read", n, || self.disk.read(n, o, l))
    }
    fn create(&self, n: &str, b: &[u8]) -> Result<()> {
        self.op("create", n, || self.disk.create(n, b))
    }
    fn append(&self, n: &str, b: &[u8]) -> Result<()> {
        self.op("append", n, || self.disk.append(n, b))
    }
    fn link(&self, s: &str, n: &str) -> Result<()> {
        self.op("link", n, || self.disk.link(s, n))
    }
    fn flush(&self, n: &str) -> Result<()> {
        self.op("flush", n, || self.disk.flush(n))
    }
    fn flush_dir(&self) -> Result<()> {
        self.op("flush-dir", "", || self.disk.flush_dir())
    }
    fn remove(&self, n: &str) -> Result<()> {
        self.op("remove", n, || self.disk.remove(n))
    }
    fn lock(&self, n: &str, s: bool) -> Result<Option<Box<dyn Hold>>> {
        self.op("lock", n, || {
            if self.ignore_locks {
                // Still execute exactly one operation on the memory disk.
                self.disk.length(n)?;
                Ok(Some(Box::new(Unlocked) as Box<dyn Hold>))
            } else {
                self.disk.lock(n, s)
            }
        })
    }
    fn stats(&self) -> Result<Stats> {
        self.disk.stats()
    }
}
pub fn image(d: &dyn Disk) -> Result<BTreeMap<String, Vec<u8>>> {
    d.list()?
        .into_iter()
        .map(|e| Ok((e.name.clone(), d.read(&e.name, 0, e.length as usize)?)))
        .collect()
}
pub fn record(id: u8, content: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let raw = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [id; 32],
            kind: "unknown",
            form: 1,
            given: b"",
            maker: b"test",
            bounds: b"",
        },
        &[jsr_record::Part {
            name: "opaque",
            bytes: content,
        }],
    )
    .unwrap();
    let key = jsr_record::Record::read(&raw, 1024 * 1024, None)
        .unwrap()
        .key
        .to_vec();
    (key, raw)
}
