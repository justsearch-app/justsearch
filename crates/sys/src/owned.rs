//! File operations supplied to the owners of the settings and run places.
use crate::{PLACE_MARKER, PlaceKind, place_marker};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Seek, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// A path for a message: unprintable characters escaped, the separators of Windows left alone.
pub(crate) fn shown(path: &Path) -> String {
    let mut text = String::new();
    let plain = ['\\', '\'', '"'];
    for part in path.display().to_string().split_inclusive(plain) {
        let words = part.trim_end_matches(plain);
        text.extend(words.escape_debug());
        text.push_str(&part[words.len()..]);
    }
    text
}

fn refused(path: &Path, kind: PlaceKind) -> io::Error {
    io::Error::other(format!(
        "{}: expected a JustSearch {} place (an empty folder or its marker)",
        shown(path),
        kind.name()
    ))
}

fn real_directory(path: &Path, kind: PlaceKind) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(true),
        // The place would be somewhere else than it seems, so that isn't used.
        Ok(meta) if meta.is_symlink() => Err(io::Error::other(format!(
            "{}: this JustSearch {} place is a link, and JustSearch does not write through one; put a folder there",
            shown(path),
            kind.name()
        ))),
        Ok(_) => Err(refused(path, kind)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// A reader never creates a place. An existing empty place can also be the
/// result of an interrupted first creation.
pub fn check(path: &Path, kind: PlaceKind) -> io::Result<()> {
    crate::met::noted(checked(path, kind))
}

fn checked(path: &Path, kind: PlaceKind) -> io::Result<()> {
    if !real_directory(path, kind)? || place_marker(path)? == Some(kind) {
        return Ok(());
    }
    let mut entries = fs::read_dir(path)?;
    match entries.next().transpose()? {
        None => Ok(()),
        Some(first)
            if first.file_name() == PLACE_MARKER && entries.next().transpose()?.is_none() =>
        {
            let file = open_regular(&first.path(), Access::Read).map_err(|e| {
                if e.kind() == io::ErrorKind::InvalidInput {
                    refused(path, kind)
                } else {
                    e
                }
            })?;
            let mut bytes = Vec::new();
            file.take(32).read_to_end(&mut bytes)?;
            if kind.marker().as_bytes().starts_with(&bytes) {
                Ok(())
            } else {
                Err(refused(path, kind))
            }
        }
        _ if place_marker(path)? == Some(kind) => Ok(()),
        _ => Err(refused(path, kind)),
    }
}

pub fn ensure(path: &Path, kind: PlaceKind) -> io::Result<()> {
    if !real_directory(path, kind)? {
        fs::create_dir_all(path)?;
        stop(kind, "directory");
    }
    if place_marker(path)? == Some(kind) {
        return Ok(());
    }

    let marker = path.join(PLACE_MARKER);
    let expected = kind.marker();
    // If the process died between creating the marker and writing it, the only
    // entry is a regular marker with an unfinished prefix. The lock serializes
    // this repair and first creation. An unrelated entry always stops adoption.
    let mut entries = fs::read_dir(path)?;
    if let Some(first) = entries.next().transpose()?
        && (first.file_name() != PLACE_MARKER || entries.next().transpose()?.is_some())
    {
        return if place_marker(path)? == Some(kind) {
            Ok(())
        } else {
            Err(refused(path, kind))
        };
    }
    let mut file = create(&marker).or_else(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            open_regular(&marker, Access::Write).map_err(|e| {
                if e.kind() == io::ErrorKind::InvalidInput {
                    refused(path, kind)
                } else {
                    e
                }
            })
        } else {
            Err(e)
        }
    })?;
    take_lock(&file, &marker, true)?;
    stop(kind, "marker-open");
    let mut bytes = Vec::new();
    (&mut file).take(32).read_to_end(&mut bytes)?;
    if bytes == expected.as_bytes() {
        return Ok(());
    }
    if !expected.as_bytes().starts_with(&bytes) {
        return Err(refused(path, kind));
    }
    file.write_all(&expected.as_bytes()[bytes.len()..])?;
    file.sync_all()?;
    crate::flush_directory(path)?;
    Ok(())
}

/// Make a new regular file, readable and writable only by its owner on Unix.
pub fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    crate::owner_only(&mut options);
    options.open(path)
}

#[derive(Clone, Copy)]
enum Access {
    Read,
    Write,
    Append,
    Replace,
}

fn open_regular(path: &Path, access: Access) -> io::Result<File> {
    crate::met::noted(open_as(path, access))
}

fn open_as(path: &Path, access: Access) -> io::Result<File> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "expected a regular file");
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(invalid());
    }
    let mut options = OpenOptions::new();
    let writing = !matches!(access, Access::Read);
    options
        .read(true)
        .write(matches!(access, Access::Write | Access::Replace))
        .append(matches!(access, Access::Append));
    #[cfg(windows)]
    if matches!(access, Access::Replace) {
        use std::os::windows::fs::OpenOptionsExt;
        // GENERIC_READ | GENERIC_WRITE | DELETE. Refuse a file held without delete sharing.
        options.access_mode(0xc001_0000);
    }
    let no_follow = crate::no_follow(&mut options);
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(invalid());
    }
    if (!no_follow || writing) && !crate::same_file(&file, path)? {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "file changed while opening",
        ));
    }
    #[cfg(unix)]
    if writing && std::os::unix::fs::MetadataExt::nlink(&metadata) != 1 {
        return Err(invalid());
    }
    Ok(file)
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut attempts = 0;
    let mut file = loop {
        match open_regular(path, Access::Read) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted && attempts < 8 => attempts += 1,
            result => break result?,
        }
    };
    let mut bytes = Vec::new();
    crate::met::noted(file.read_to_end(&mut bytes))?;
    Ok(bytes)
}

pub fn open_read(path: &Path) -> io::Result<File> {
    open_regular(path, Access::Read)
}

/// Open an existing regular file for writing without truncation. For a replacement,
/// also obtain delete access where Windows can refuse it.
pub fn open_write(path: &Path, for_replacement: bool) -> io::Result<File> {
    open_regular(
        path,
        if for_replacement {
            Access::Replace
        } else {
            Access::Write
        },
    )
}

fn take_lock(file: &File, path: &Path, wait: bool) -> io::Result<()> {
    if wait {
        file.lock()?;
    } else {
        file.try_lock().map_err(|err| match err {
            TryLockError::WouldBlock => io::Error::new(io::ErrorKind::WouldBlock, "lock held"),
            TryLockError::Error(e) => e,
        })?;
    }
    if !crate::same_file(file, path)? {
        return Err(io::Error::other("lock file changed"));
    }
    Ok(())
}

/// An empty lock file can safely survive the process that created it.
pub fn lock(path: &Path, wait: bool) -> io::Result<File> {
    let file = create(path).or_else(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            open_regular(path, Access::Write)
        } else {
            Err(e)
        }
    })?;
    take_lock(&file, path, wait)?;
    if file.metadata()?.len() != 0 {
        return Err(io::Error::other("invalid lock file"));
    }
    Ok(file)
}

/// Whether another process holds `lock`'s file. The answer takes the lock shared for an
/// instant, so whoever takes it without waiting must ask again before giving up.
pub fn lock_held(path: &Path) -> io::Result<bool> {
    let file = match open_read(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let held = match file.try_lock_shared() {
        Ok(()) => {
            #[cfg(feature = "planted")]
            if std::env::var("JSR_PLANT").as_deref() == Ok("state-keeps-run-lock") {
                std::mem::forget(file);
                return Ok(false);
            }
            file.unlock()?;
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(error)) => return Err(error),
    };
    if file.metadata()?.len() != 0 {
        return Err(io::Error::other("invalid lock file"));
    }
    if !crate::same_file(&file, path)? {
        return Err(io::Error::other("lock file changed"));
    }
    Ok(held)
}

/// Publish one whole file. A process stopped before rename leaves the last
/// published file readable. Only this call's own temporary file is cleaned up.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("file has no parent"))?;
    let tick = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pending = parent.join(format!(
        ".{}.{}-{tick}.new",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    let mut file = create(&pending)?;
    let saved = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if cfg!(feature = "planted")
            && path.file_name().is_some_and(|name| name == "journal.log")
            && std::env::var("JSR_STOP_RUN").as_deref() == Ok("journal-cut-down")
        {
            std::process::exit(99);
        }
        rename(&pending, path)
    })();
    if saved.is_err() {
        let _ = fs::remove_file(pending);
    }
    saved?;
    crate::flush_directory(parent)
}

pub fn append(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = create(path).or_else(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            open_regular(path, Access::Append)
        } else {
            Err(e)
        }
    })?;
    append_line(&mut file, bytes)
}

/// Read and append while the opened journal is held. A concurrent replacement can
/// discard this append, but writers to the same file never interleave their lines.
pub fn journal_append(
    path: &Path,
    line: impl FnOnce(&mut File) -> io::Result<Option<Vec<u8>>>,
) -> io::Result<()> {
    let mut file = match create(path) {
        Ok(_) => open_regular(path, Access::Append)?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => open_regular(path, Access::Append)?,
        Err(e) => return Err(e),
    };
    file.lock()?;
    if let Some(bytes) = line(&mut file)? {
        append_line(&mut file, &bytes)?;
        if let Some(parent) = path.parent() {
            crate::flush_directory(parent)?;
        }
    }
    Ok(())
}

fn append_line(file: &mut File, bytes: &[u8]) -> io::Result<()> {
    // A previous process may have died partway through its last line.
    if file.metadata()?.len() > 0 {
        file.seek(io::SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last != *b"\n"
            && !(cfg!(feature = "planted")
                && std::env::var("JSR_PLANT").as_deref() == Ok("journal-joins-torn-line"))
        {
            // Keep a torn record invalid even when all but its newline made it to disk.
            let mut line = Vec::with_capacity(bytes.len() + 3);
            line.extend_from_slice(b" \t\n");
            line.extend_from_slice(bytes);
            file.write_all(&line)?;
            return file.sync_all();
        }
    }
    file.write_all(bytes)?;
    file.sync_all()
}

/// The file an interrupted replacement was for: `.<file>.<process>-<tick>.new`.
pub fn pending_base(name: &str) -> Option<&str> {
    let stem = name.strip_prefix('.')?.strip_suffix(".new")?;
    let (base, suffix) = stem.rsplit_once('.')?;
    let (pid, tick) = suffix.split_once('-')?;
    (pid.parse::<u32>().is_ok() && tick.parse::<u128>().is_ok()).then_some(base)
}

/// Remove interrupted replacements whose names this owner can produce.
pub fn remove_pending(directory: &Path, names: &[&str]) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if pending_base(name).is_some_and(|base| names.contains(&base)) {
            let kind = entry.file_type()?;
            if kind.is_file() || kind.is_symlink() {
                match remove_leaf(&entry.path(), kind) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Ok(())
}

/// Remove one file or link, never what a link points to; a missing entry is no error.
pub fn remove_entry(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Err(io::Error::other(format!(
            "{}: a folder where a file was expected",
            shown(path)
        ))),
        Ok(meta) => match remove_leaf(path, meta.file_type()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Make a folder and the folders above it, as a configuration folder of the system's own.
pub fn make_folders(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

pub fn make_folder(path: &Path) -> io::Result<()> {
    fs::create_dir(path)
}

pub fn remove_empty_folder(path: &Path) -> io::Result<()> {
    fs::remove_dir(path)
}

pub fn remove_tree(path: &Path) -> io::Result<()> {
    fs::remove_dir_all(path)
}

pub fn rename(source: &Path, target: &Path) -> io::Result<()> {
    fs::rename(source, target)
}

pub fn reset_scratch(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => remove_tree(path)?,
        Ok(meta) => remove_leaf(path, meta.file_type())?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    make_folder(path)
}

fn remove_leaf(path: &Path, _kind: fs::FileType) -> io::Result<()> {
    #[cfg(windows)]
    if std::os::windows::fs::FileTypeExt::is_symlink_dir(&_kind) {
        return fs::remove_dir(path);
    }
    fs::remove_file(path)
}

fn stop(kind: PlaceKind, stage: &str) {
    if cfg!(feature = "planted")
        && std::env::var("JSR_STOP_RUN").as_deref() == Ok(&format!("{}-{stage}", kind.name()))
    {
        std::process::exit(99);
    }
}

/// Make private staging directories; a concurrent existing leaf is an error unless recursive.
pub fn make_private_folders(path: &Path, recursive: bool) -> io::Result<()> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    dir.recursive(recursive).create(path)
}
/// Publish a completed file only if no entry occupies the destination.
pub fn publish_new_link(complete: &Path, destination: &Path) -> io::Result<()> {
    fs::hard_link(complete, destination)
}

/// A file for a folder of the person's own. It is written beside its name and has the name only
/// once it is whole; one that is given up leaves nothing. Readable as any file they make.
pub struct Beside {
    file: File,
    pending: Option<std::path::PathBuf>,
}

impl Beside {
    pub fn begin(folder: &Path) -> io::Result<Self> {
        let tick = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pending = folder.join(format!(".justsearch-{}-{tick}.part", std::process::id()));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&pending)?;
        Ok(Self {
            file,
            pending: Some(pending),
        })
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)
    }

    /// What was written so far is on the drive, not only on its way.
    pub fn settle(&self) -> io::Result<()> {
        match self.file.sync_data() {
            // Some drives in the network know no such thing.
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
                ) =>
            {
                Ok(())
            }
            result => result,
        }
    }

    /// Its name, never one that is taken, and the time it was last changed. A drive that keeps
    /// no such time still gets the file.
    pub fn finish(mut self, name: &Path, changed: Option<SystemTime>) -> io::Result<()> {
        self.settle()?;
        if let Some(changed) = changed {
            let _ = self.file.set_modified(changed);
        }
        match fs::symlink_metadata(name) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_)
                if cfg!(feature = "planted")
                    && std::env::var("JSR_PLANT").as_deref() == Ok("beside-over-another") => {}
            Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        }
        if let Some(pending) = &self.pending {
            rename(pending, name)?;
        }
        self.pending = None;
        Ok(())
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            let _ = fs::remove_file(pending);
        }
    }
}

#[test]
fn a_file_written_beside_its_name_has_it_only_when_whole_and_takes_none_from_another()
-> io::Result<()> {
    let folder = std::env::temp_dir().join(format!("jsr-beside-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let there = || -> io::Result<Vec<_>> {
        let names = fs::read_dir(&folder)?.map(|entry| Ok(entry?.file_name()));
        names.collect()
    };
    let name = folder.join("Lease.pdf");
    let day = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let mut whole = Beside::begin(&folder)?;
    whole.write(b"all of it")?;
    assert!(!name.exists());
    whole.finish(&name, Some(day))?;
    assert_eq!(fs::read(&name)?, b"all of it");
    assert_eq!(fs::metadata(&name)?.modified()?, day);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let own = fs::metadata(&name)?.permissions().mode();
        let any = File::create(folder.join("any"))?.metadata()?;
        assert_eq!(own, any.permissions().mode(), "as any file they make");
        fs::remove_file(folder.join("any"))?;
    }
    let mut second = Beside::begin(&folder)?;
    second.write(b"other")?;
    let taken = second.finish(&name, None).map_err(|e| e.kind());
    assert_eq!(taken, Err(io::ErrorKind::AlreadyExists));
    let mut half = Beside::begin(&folder)?;
    half.write(b"ha")?;
    assert_eq!(there()?.len(), 2);
    drop(half);
    assert_eq!(there()?, ["Lease.pdf"]);
    assert_eq!(fs::read(&name)?, b"all of it");
    fs::remove_dir_all(&folder)
}

#[test]
fn a_path_in_a_message_reads_as_people_write_it() {
    // Also with an umlaut of two characters, and in Hindi.
    for path in [r"C:\Users\O'Neil\Blüte", "/home/u\u{308}ber/हिन्दी"] {
        assert_eq!(shown(Path::new(path)), path);
    }
    assert_eq!(shown(Path::new("/one\ntwo\u{202e}")), r"/one\ntwo\u{202e}");
}
