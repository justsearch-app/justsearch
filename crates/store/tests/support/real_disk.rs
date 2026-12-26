//! Observe the real disk at its public interface, including requests beyond a file's end.
#![allow(dead_code)]
use jsr_store::{
    Error, Kind, Result,
    disk::{Disk, Entry, Hold, RealDisk, Stats},
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};
pub struct Observed {
    pub disk: RealDisk,
    pub root: PathBuf,
    pub calls: AtomicUsize,
    pub bad: AtomicBool,
    pub collision: Option<(String, PathBuf)>,
    pub planted: AtomicBool,
}
impl Observed {
    pub fn new(root: PathBuf) -> Self {
        Self {
            disk: RealDisk::new(&root),
            root,
            calls: AtomicUsize::new(0),
            bad: AtomicBool::new(false),
            collision: None,
            planted: AtomicBool::new(false),
        }
    }
    fn collide(&self, n: &str) -> Result<()> {
        if let Some((name, target)) = &self.collision
            && n == name
            && !self.planted.swap(true, Ordering::Relaxed)
        {
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, self.root.join(n))?;
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(target, self.root.join(n))?;
        }
        Ok(())
    }
    fn tick(&self) {
        self.calls.fetch_add(1, Ordering::Relaxed);
    }
}
impl Disk for Observed {
    fn prepare(&self) -> Result<()> {
        self.tick();
        self.disk.prepare()
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.tick();
        self.disk.list()
    }
    fn length(&self, n: &str) -> Result<u64> {
        self.tick();
        self.disk.length(n)
    }
    fn read(&self, n: &str, o: u64, l: usize) -> Result<Vec<u8>> {
        self.tick();
        let size = std::fs::metadata(self.root.join(n))?.len();
        if o > size || l as u64 > size.saturating_sub(o) {
            self.bad.store(true, Ordering::Relaxed);
            return Err(Error::new(Kind::Damaged, "observer: read beyond real file"));
        }
        self.disk.read(n, o, l)
    }
    fn create(&self, n: &str, b: &[u8]) -> Result<()> {
        self.tick();
        self.collide(n)?;
        self.disk.create(n, b)
    }
    fn create_held(&self, n: &str, b: &[u8]) -> Result<Box<dyn Hold>> {
        self.tick();
        self.collide(n)?;
        self.disk.create_held(n, b)
    }
    fn append(&self, n: &str, b: &[u8]) -> Result<()> {
        self.tick();
        self.disk.append(n, b)
    }
    fn link(&self, s: &str, n: &str) -> Result<()> {
        self.tick();
        self.collide(n)?;
        self.disk.link(s, n)
    }
    fn flush(&self, n: &str) -> Result<()> {
        self.tick();
        self.disk.flush(n)
    }
    fn flush_dir(&self) -> Result<()> {
        self.tick();
        self.disk.flush_dir()
    }
    fn remove(&self, n: &str) -> Result<()> {
        self.tick();
        self.disk.remove(n)
    }
    fn lock(&self, n: &str, s: bool) -> Result<Option<Box<dyn Hold>>> {
        self.tick();
        self.disk.lock(n, s)
    }
    fn stats(&self) -> Result<Stats> {
        self.disk.stats()
    }
}
