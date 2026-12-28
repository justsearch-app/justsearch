//! Every store disk operation passes through this interface, including locks and metadata.
use crate::{Error, Kind, Result};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Stats {
    pub read_bytes: u64,
    pub read_calls: u64,
    pub written_bytes: u64,
    pub flushes: u64,
    pub disk_ops: u64,
    /// The most bytes asked for in one read since opening; a difference keeps the later value.
    pub largest_read: u64,
}
impl std::ops::Sub for Stats {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self {
            read_bytes: self.read_bytes - b.read_bytes,
            read_calls: self.read_calls - b.read_calls,
            written_bytes: self.written_bytes - b.written_bytes,
            flushes: self.flushes - b.flushes,
            disk_ops: self.disk_ops - b.disk_ops,
            largest_read: self.largest_read,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub length: u64,
    pub regular: bool,
}
pub trait Hold: Send + Sync {}
struct RealHold(File);
impl Hold for RealHold {}
impl Drop for RealHold {
    fn drop(&mut self) {
        // Closing alone leaves a Linux lock held by copies inherited between fork and exec,
        // or by the disk's own unflushed creation handle. The hold owns the lock's lifetime.
        // Drop cannot report an unlock error; closing this handle is still the fallback.
        let _ = self.0.unlock();
    }
}
pub trait Disk: Send + Sync {
    fn prepare(&self) -> Result<()>;
    fn list(&self) -> Result<Vec<Entry>>;
    fn length(&self, name: &str) -> Result<u64>;
    fn read(&self, name: &str, offset: u64, length: usize) -> Result<Vec<u8>>;
    /// Read a table block as part of a range walk.
    fn read_page(&self, name: &str, offset: u64, length: usize) -> Result<Vec<u8>> {
        self.read(name, offset, length)
    }
    fn create(&self, name: &str, bytes: &[u8]) -> Result<()>;
    /// Creates a file and takes its lock alone, so that nobody can take the new file for one
    /// its maker left behind. `Locked` means another took it first; the file is then theirs.
    fn create_held(&self, name: &str, bytes: &[u8]) -> Result<Box<dyn Hold>> {
        self.create(name, bytes)?;
        self.lock(name, false)?
            .ok_or_else(|| Error::new(Kind::Locked, "exclusive lock unavailable"))
    }
    fn append(&self, name: &str, bytes: &[u8]) -> Result<()>;
    fn link(&self, source: &str, name: &str) -> Result<()>;
    fn flush(&self, name: &str) -> Result<()>;
    fn flush_dir(&self) -> Result<()>;
    fn remove(&self, name: &str) -> Result<()>;
    /// None means shared locking is unsupported; exclusive locking must never silently succeed.
    fn lock(&self, name: &str, shared: bool) -> Result<Option<Box<dyn Hold>>>;
    fn stats(&self) -> Result<Stats>;
}
pub(crate) fn mutex<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| Error::new(Kind::Io, "disk mutex poisoned"))
}
fn valid_name(n: &str) -> Result<()> {
    if n.is_empty()
        || n.len() > 240
        || !n
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return Err(Error::usage("invalid disk filename"));
    }
    Ok(())
}
struct RealState {
    stats: Stats,
    changes: u64,
    created: BTreeMap<String, File>,
    /// Files being read, the last used first. A block is a few kilobytes, and opening its file
    /// anew for each cost more than reading it, on Windows many times more.
    reading: VecDeque<(String, Arc<File>)>,
    pages: Option<PageCounts>,
}

/// So many files stay open for reading in one disk.
const READING: usize = 32;

/// Written once, then never changed under their name: only these stay open. Nothing is kept
/// over a listing, with which every opening of a commit begins, so a name is not trusted longer
/// than the commit it was read for.
fn stays(name: &str) -> bool {
    ["run-", "piece-", "rec-"]
        .iter()
        .any(|kind| name.starts_with(kind))
        && !crate::Plant::open().is("store-opens-for-every-block")
}

impl RealState {
    fn forget(&mut self, name: &str) {
        self.reading.retain(|(n, _)| n != name);
    }
    fn held(&mut self, name: &str) -> Option<Arc<File>> {
        let at = self.reading.iter().position(|(n, _)| n == name)?;
        let held = self.reading.remove(at)?;
        let file = held.1.clone();
        self.reading.push_front(held);
        Some(file)
    }
}

#[derive(Default)]
struct PageCounts {
    files: HashMap<String, HashMap<u64, bool>>,
    requests: u64,
    reread: u64,
}

impl PageCounts {
    fn read(&mut self, name: &str, offset: u64) {
        let pages = if let Some(pages) = self.files.get_mut(name) {
            pages
        } else {
            self.files.entry(name.to_owned()).or_default()
        };
        self.requests += 1;
        match pages.entry(offset) {
            std::collections::hash_map::Entry::Vacant(page) => {
                page.insert(false);
            }
            std::collections::hash_map::Entry::Occupied(mut page) => {
                self.reread += u64::from(!page.insert(true));
            }
        }
    }
}

pub struct RealDisk {
    root: PathBuf,
    state: Mutex<RealState>,
    stop: Option<u64>,
}
/// Reads from a place of its own: threads share the handle, and with it its position.
fn read_exact_at(file: &File, mut offset: u64, mut out: &mut [u8]) -> std::io::Result<()> {
    while !out.is_empty() {
        #[cfg(unix)]
        let read = std::os::unix::fs::FileExt::read_at(file, out, offset);
        #[cfg(windows)]
        let read = std::os::windows::fs::FileExt::seek_read(file, out, offset);
        match read {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                offset += n as u64;
                out = &mut out[n..];
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
impl RealDisk {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::stopping(root, None)
    }
    pub fn stopping(root: impl Into<PathBuf>, stop: Option<u64>) -> Self {
        Self {
            root: root.into(),
            stop,
            state: Mutex::new(RealState {
                stats: Stats::default(),
                changes: 0,
                created: BTreeMap::new(),
                reading: VecDeque::new(),
                pages: None,
            }),
        }
    }

    /// The identity of the index's immutable marker, present after its first creation.
    pub fn marker_stamp(&self) -> Result<Option<Vec<u8>>> {
        match Self::open_existing(&self.path(crate::folder::MARKER)?, false) {
            Ok(file) => Ok(Some(jsr_sys::file_stamp(&file.metadata()?))),
            Err(error) if error.kind == Kind::Gone => Ok(None),
            Err(error) => Err(error),
        }
    }
    /// Start tracking range-walk block requests and repeated blocks on this disk.
    pub fn measure_pages(&self) -> Result<()> {
        mutex(&self.state)?.pages = Some(PageCounts::default());
        Ok(())
    }
    /// Total block requests and distinct blocks requested more than once since tracking began.
    pub fn page_counts(&self) -> Result<(u64, u64)> {
        Ok(mutex(&self.state)?
            .pages
            .as_ref()
            .map_or((0, 0), |pages| (pages.requests, pages.reread)))
    }
    fn step(&self, change: bool) -> Result<()> {
        let mut s = mutex(&self.state)?;
        s.stats.disk_ops += 1;
        if change {
            s.changes += 1;
            if self.stop == Some(s.changes) {
                std::process::exit(99);
            }
        }
        Ok(())
    }
    fn path(&self, n: &str) -> Result<PathBuf> {
        valid_name(n)?;
        Ok(self.root.join(n))
    }
    fn read_file<const PAGE: bool>(&self, n: &str, offset: u64, length: usize) -> Result<Vec<u8>> {
        self.step(false)?;
        let file = self.open_to_read(n)?;
        let size = file.metadata()?.len();
        if offset > size || length as u64 > size - offset {
            return Err(Error::damage(format!("{n}: short file")));
        }
        let mut out = vec![0; length];
        read_exact_at(&file, offset, &mut out)?;
        let mut s = mutex(&self.state)?;
        s.stats.read_bytes += length as u64;
        s.stats.read_calls += 1;
        s.stats.largest_read = s.stats.largest_read.max(length as u64);
        if PAGE && let Some(pages) = &mut s.pages {
            pages.read(n, offset);
        }
        Ok(out)
    }
    fn open_to_read(&self, n: &str) -> Result<Arc<File>> {
        let path = self.path(n)?;
        if !stays(n) {
            return Ok(Arc::new(Self::open_existing(&path, false)?));
        }
        let held = mutex(&self.state)?.held(n);
        if let Some(file) = held {
            return Ok(file);
        }
        let file = Arc::new(Self::open_existing(&path, false)?);
        let mut s = mutex(&self.state)?;
        s.forget(n);
        s.reading.push_front((n.to_owned(), file.clone()));
        s.reading.truncate(READING);
        Ok(file)
    }
    /// Opens a file that exists. The opening itself refuses a link put in the name's place
    /// where the system part can ask for that; elsewhere there is only the look before it.
    fn open_existing(path: &Path, write: bool) -> Result<File> {
        let mut options = OpenOptions::new();
        options.read(true).write(write);
        #[cfg(feature = "planted")]
        if crate::Plant::open().is("store-open-follows-link") {
            return Ok(options.open(path)?);
        }
        if !jsr_sys::no_follow(&mut options) {
            Self::regular(path)?;
        }
        let file = match options.open(path) {
            Ok(file) => file,
            Err(e) => {
                return Err(match fs::symlink_metadata(path) {
                    Ok(meta) if !meta.is_file() => {
                        Error::new(Kind::Refused, "store file is not a regular file")
                    }
                    _ => e.into(),
                });
            }
        };
        if !file.metadata()?.is_file() {
            return Err(Error::new(
                Kind::Refused,
                "store file is not a regular file",
            ));
        }
        Ok(file)
    }
    /// For creating: fails if the name exists, also as a link; for the owner only.
    fn create_options() -> OpenOptions {
        let mut options = OpenOptions::new();
        options.write(true).read(true).create_new(true);
        #[cfg(feature = "planted")]
        if crate::Plant::open().is("index-open-to-others") {
            return options;
        }
        jsr_sys::owner_only(&mut options);
        options
    }
    fn regular(path: &Path) -> Result<u64> {
        let meta = fs::symlink_metadata(path)?;
        if !meta.is_file() {
            return Err(Error::new(
                Kind::Refused,
                "store file is not a regular file",
            ));
        }
        Ok(meta.len())
    }
}
impl Disk for RealDisk {
    fn prepare(&self) -> Result<()> {
        self.step(true)?;
        fs::create_dir_all(&self.root)?;
        Ok(())
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.step(false)?;
        mutex(&self.state)?.reading.clear();
        let entries = match fs::read_dir(&self.root) {
            Ok(x) => x,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::new(Kind::Refused, "folder does not exist"));
            }
            Err(e) => return Err(e.into()),
        };
        let mut listed = Vec::new();
        for e in entries {
            let e = e?;
            let meta = match fs::symlink_metadata(e.path()) {
                Ok(meta) => meta,
                // Removed since it was listed, as a commit removes what it replaces.
                Err(e)
                    if e.kind() == std::io::ErrorKind::NotFound
                        && !crate::Plant::open().is("listing-fails-on-removed-file") =>
                {
                    continue;
                }
                // Windows refuses a file that is just being removed; its listing still tells.
                Err(denied) if denied.kind() == std::io::ErrorKind::PermissionDenied => {
                    e.metadata()?
                }
                Err(e) => return Err(e.into()),
            };
            let name = e
                .file_name()
                .into_string()
                .map_err(|_| Error::new(Kind::Refused, "non-UTF-8 filename"))?;
            listed.push(Entry {
                name,
                length: meta.len(),
                regular: meta.is_file(),
            });
        }
        Ok(listed)
    }
    fn length(&self, n: &str) -> Result<u64> {
        self.step(false)?;
        let held = mutex(&self.state)?.held(n);
        match held {
            Some(file) => Ok(file.metadata()?.len()),
            None => Self::regular(&self.path(n)?),
        }
    }
    fn read(&self, n: &str, offset: u64, length: usize) -> Result<Vec<u8>> {
        self.read_file::<false>(n, offset, length)
    }
    fn read_page(&self, n: &str, offset: u64, length: usize) -> Result<Vec<u8>> {
        self.read_file::<true>(n, offset, length)
    }
    fn create(&self, n: &str, b: &[u8]) -> Result<()> {
        self.step(true)?;
        let mut file = Self::create_options().open(self.path(n)?)?;
        file.write_all(b)?;
        let mut s = mutex(&self.state)?;
        s.stats.written_bytes += b.len() as u64;
        s.forget(n);
        s.created.insert(n.into(), file);
        Ok(())
    }
    fn create_held(&self, n: &str, b: &[u8]) -> Result<Box<dyn Hold>> {
        self.step(true)?;
        let file = Self::create_options().open(self.path(n)?)?;
        // The lock is taken on the handle that created the file, before anything is written:
        // whoever holds it holds this very file, whatever its name leads to later.
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(Error::new(Kind::Locked, "lock held"));
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        #[cfg(all(test, target_os = "linux"))]
        tests::retain(&file);
        let mut hold = RealHold(file);
        let file = hold.0.try_clone()?;
        // Write through the handle that took the lock: Windows locks also govern I/O.
        hold.0.write_all(b)?;
        let mut s = mutex(&self.state)?;
        s.stats.written_bytes += b.len() as u64;
        s.created.insert(n.into(), file);
        Ok(Box::new(hold))
    }
    fn append(&self, n: &str, bytes: &[u8]) -> Result<()> {
        self.step(true)?;
        let mut s = mutex(&self.state)?;
        s.created
            .get_mut(n)
            .ok_or_else(|| Error::new(Kind::Io, "append to file not created by this disk"))?
            .write_all(bytes)?;
        s.stats.written_bytes += bytes.len() as u64;
        Ok(())
    }
    fn link(&self, source: &str, n: &str) -> Result<()> {
        self.step(true)?;
        mutex(&self.state)?.forget(n);
        fs::hard_link(self.path(source)?, self.path(n)?)?;
        Ok(())
    }
    fn flush(&self, n: &str) -> Result<()> {
        self.step(true)?;
        let mut s = mutex(&self.state)?;
        let f = s
            .created
            .get(n)
            .ok_or_else(|| Error::new(Kind::Io, "flush of a file not created by this disk"))?;
        f.sync_all()?;
        s.stats.flushes += 1;
        s.created.remove(n);
        Ok(())
    }
    fn flush_dir(&self) -> Result<()> {
        self.step(true)?;
        jsr_sys::flush_directory(&self.root)?;
        mutex(&self.state)?.stats.flushes += 1;
        Ok(())
    }
    fn remove(&self, n: &str) -> Result<()> {
        self.step(true)?;
        // Closed first: where a system keeps a name until its last handle goes, it goes now.
        mutex(&self.state)?.forget(n);
        fs::remove_file(self.path(n)?)?;
        mutex(&self.state)?.created.remove(n);
        Ok(())
    }
    fn lock(&self, n: &str, shared: bool) -> Result<Option<Box<dyn Hold>>> {
        self.step(false)?;
        let path = self.path(n)?;
        let file = Self::open_existing(&path, !shared)?;
        let result = if shared {
            file.try_lock_shared()
        } else {
            file.try_lock()
        };
        match result {
            Ok(()) => {
                #[cfg(all(test, target_os = "linux"))]
                tests::retain(&file);
                let hold = RealHold(file);
                // A lock counts only if the name still leads to the locked file: the file may
                // have been replaced between opening and locking. Errors also drop the hold.
                if !crate::Plant::open().is("store-open-follows-link")
                    && !jsr_sys::same_file(&hold.0, &path)?
                {
                    return Err(Error::new(
                        Kind::Gone,
                        "the name no longer leads to the locked file",
                    ));
                }
                Ok(Some(Box::new(hold)))
            }
            Err(std::fs::TryLockError::WouldBlock) => Err(Error::new(Kind::Locked, "lock held")),
            Err(std::fs::TryLockError::Error(e))
                if shared && e.kind() == std::io::ErrorKind::Unsupported =>
            {
                Ok(None)
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }
    fn stats(&self) -> Result<Stats> {
        Ok(mutex(&self.state)?.stats)
    }
}
#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/support/lock_lifetime.rs"]
mod tests;
/// Used by the example's --no-pin: the store receives the normal disk interface.
pub struct NoPin(pub Arc<dyn Disk>);
impl Disk for NoPin {
    fn prepare(&self) -> Result<()> {
        self.0.prepare()
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.0.list()
    }
    fn length(&self, n: &str) -> Result<u64> {
        self.0.length(n)
    }
    fn read(&self, n: &str, o: u64, l: usize) -> Result<Vec<u8>> {
        self.0.read(n, o, l)
    }
    fn create(&self, n: &str, b: &[u8]) -> Result<()> {
        self.0.create(n, b)
    }
    fn create_held(&self, n: &str, b: &[u8]) -> Result<Box<dyn Hold>> {
        self.0.create_held(n, b)
    }
    fn append(&self, n: &str, b: &[u8]) -> Result<()> {
        self.0.append(n, b)
    }
    fn link(&self, s: &str, n: &str) -> Result<()> {
        self.0.link(s, n)
    }
    fn flush(&self, n: &str) -> Result<()> {
        self.0.flush(n)
    }
    fn flush_dir(&self) -> Result<()> {
        self.0.flush_dir()
    }
    fn remove(&self, n: &str) -> Result<()> {
        self.0.remove(n)
    }
    fn lock(&self, n: &str, s: bool) -> Result<Option<Box<dyn Hold>>> {
        if s { Ok(None) } else { self.0.lock(n, s) }
    }
    fn stats(&self) -> Result<Stats> {
        self.0.stats()
    }
}
