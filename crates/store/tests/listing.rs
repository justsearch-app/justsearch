//! An index opened while a writer publishes one commit after another is neither damaged nor
//! without a commit.
#![allow(clippy::unwrap_used, clippy::panic)]
use jsr_store::{
    Options, Reader, Result, Writer,
    disk::{Disk, Entry, Hold, RealDisk, Stats},
    memory::MemoryDisk,
};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("jsr-store-{tag}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_opening_during_commits_finds_a_commit() {
    let scratch = Scratch::new("openings");
    let mut writer = Writer::open(Arc::new(RealDisk::new(&scratch.0)), Options::small()).unwrap();
    writer.put(b"key", b"value").unwrap();
    writer.commit().unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        let disk = Arc::new(RealDisk::new(&scratch.0));
                        match Reader::open(disk, Options::small()) {
                            Ok(reader) if reader.commit_number() > 0 => {}
                            result => {
                                return Some(format!("{:?}", result.map(|r| r.commit_number())));
                            }
                        }
                    }
                    None
                })
            })
            .collect();
        let written = (0u32..40).try_for_each(|n| {
            writer.put(&n.to_be_bytes(), &[b'v'; 30])?;
            writer.commit().map(drop)
        });
        done.store(true, Ordering::Relaxed);
        written.unwrap();
        for reader in readers {
            assert_eq!(reader.join().unwrap(), None);
        }
    });
}

#[test]
fn files_removed_during_a_listing_do_not_fail_it() {
    let scratch = Scratch::new("listing");
    let folder = &scratch.0;
    fs::write(folder.join("kept"), b"").unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                for n in 0..100 {
                    // Windows refuses a name that is still being removed.
                    let _ = fs::write(folder.join(format!("file-{n}")), b"");
                }
                for n in 0..100 {
                    let _ = fs::remove_file(folder.join(format!("file-{n}")));
                }
            }
        });
        let disk = RealDisk::new(folder);
        let failure = (0..2000).find_map(|_| match disk.list() {
            Ok(names) if names.iter().any(|entry| entry.name == "kept") => None,
            result => Some(format!("{result:?}")),
        });
        done.store(true, Ordering::Relaxed);
        assert_eq!(failure, None);
    });
}

/// A disk whose listing number `at` shows no name that begins with `hidden`, as a listing
/// taken while names come and go may.
struct Blink {
    disk: Arc<MemoryDisk>,
    hidden: &'static [&'static str],
    at: usize,
    listings: AtomicUsize,
}
impl Disk for Blink {
    fn list(&self) -> Result<Vec<Entry>> {
        let mut names = self.disk.list()?;
        if self.listings.fetch_add(1, Ordering::Relaxed) == self.at {
            names.retain(|entry| !self.hidden.iter().any(|part| entry.name.starts_with(part)));
        }
        Ok(names)
    }
    fn prepare(&self) -> Result<()> {
        self.disk.prepare()
    }
    fn length(&self, name: &str) -> Result<u64> {
        self.disk.length(name)
    }
    fn read(&self, name: &str, offset: u64, length: usize) -> Result<Vec<u8>> {
        self.disk.read(name, offset, length)
    }
    fn create(&self, name: &str, bytes: &[u8]) -> Result<()> {
        self.disk.create(name, bytes)
    }
    fn create_held(&self, name: &str, bytes: &[u8]) -> Result<Box<dyn Hold>> {
        self.disk.create_held(name, bytes)
    }
    fn append(&self, name: &str, bytes: &[u8]) -> Result<()> {
        self.disk.append(name, bytes)
    }
    fn link(&self, source: &str, name: &str) -> Result<()> {
        self.disk.link(source, name)
    }
    fn flush(&self, name: &str) -> Result<()> {
        self.disk.flush(name)
    }
    fn flush_dir(&self) -> Result<()> {
        self.disk.flush_dir()
    }
    fn remove(&self, name: &str) -> Result<()> {
        self.disk.remove(name)
    }
    fn lock(&self, name: &str, shared: bool) -> Result<Option<Box<dyn Hold>>> {
        self.disk.lock(name, shared)
    }
    fn stats(&self) -> Result<Stats> {
        self.disk.stats()
    }
}

fn opened(disk: &Arc<MemoryDisk>, hidden: &'static [&'static str], at: usize) -> Result<u64> {
    let blink = Blink {
        disk: disk.clone(),
        hidden,
        at,
        listings: AtomicUsize::new(0),
    };
    Ok(Reader::open(Arc::new(blink), Options::small())?.commit_number())
}

#[test]
fn a_listing_that_misses_the_commit_is_taken_again() {
    let disk = Arc::new(MemoryDisk::new());
    let mut writer = Writer::open(disk.clone(), Options::small()).unwrap();
    assert_eq!(opened(&disk, &[], 9).unwrap(), 0);
    writer.put(b"key", b"value").unwrap();
    writer.commit().unwrap();
    assert_eq!(opened(&disk, &["commit-", "pin-", "run-"], 1).unwrap(), 1);
}

#[test]
fn a_listing_that_misses_the_marker_is_taken_again() {
    let disk = Arc::new(MemoryDisk::new());
    let _writer = Writer::open(disk.clone(), Options::small()).unwrap();
    assert_eq!(opened(&disk, &["justsearch-index"], 0).unwrap(), 0);
}
