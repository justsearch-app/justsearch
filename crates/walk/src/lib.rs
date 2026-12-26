//! An ordered, bounded directory walk; file contents belong to the caller.
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Caller-chosen resource limits. Defaults are guesses, not measured limits.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub depth: usize,
    pub entries: u64,
    pub marker_read_bytes: usize,
}
impl Default for Bounds {
    fn default() -> Self {
        Self {
            depth: 64,
            entries: 10_000_000,
            marker_read_bytes: 4096,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bound {
    Depth,
    Entries,
}
#[derive(Debug)]
pub enum Event {
    File {
        parts: Vec<OsString>,
        size: u64,
        modified: SystemTime,
    },
    Offline {
        parts: Vec<OsString>,
        size: u64,
        modified: SystemTime,
    },
    Excluded {
        parts: Vec<OsString>,
    },
    /// Everything below these parts must be treated as potentially unlisted.
    Incomplete {
        parts: Vec<OsString>,
        reason: io::Error,
    },
    Bound {
        parts: Vec<OsString>,
        bound: Bound,
    },
}
impl Event {
    pub fn parts(&self) -> &[OsString] {
        match self {
            Self::File { parts, .. }
            | Self::Offline { parts, .. }
            | Self::Excluded { parts }
            | Self::Incomplete { parts, .. }
            | Self::Bound { parts, .. } => parts,
        }
    }
}
/// How a checked walk (`Walk::checked`) reads a directory: its entries, marker and entry
/// metadata.
pub enum Opened {
    /// Through `path`, which names an opened directory itself (on Linux `/proc/self/fd/<n>`),
    /// so what is read is that directory whatever its name leads to later. `held` keeps it
    /// open where the walk owns it; the caller holds the root's.
    Bound { path: PathBuf, held: Option<File> },
    /// Through its intended path (the root joined with the walked names), which must still
    /// resolve to itself after the listing: where the system binds nothing to a directory.
    Unbound,
}
/// Opens the subdirectory `name` of a directory a checked walk reads as `parent`; `intended`
/// is the subdirectory's intended path. Refuses a link and anything but a directory.
pub type OpenChild = fn(parent: &Opened, name: &OsStr, intended: &Path) -> io::Result<Opened>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Listing {
    #[default]
    Unreadable,
    Empty,
    Entries,
    Partial,
    Excluded,
}

#[derive(Debug)]
struct Entry {
    name: OsString,
    #[cfg(windows)]
    metadata: io::Result<fs::Metadata>,
    #[cfg(test)]
    attributes: Option<u32>,
}

#[cfg(test)]
impl PartialEq<OsString> for Entry {
    fn eq(&self, other: &OsString) -> bool {
        self.name == *other
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Availability {
    Local,
    Offline,
    SkipDirectory,
}

#[cfg(any(test, windows, feature = "planted"))]
fn availability(directory: bool, attributes: u32) -> Availability {
    if cfg!(feature = "planted")
        && std::env::var("JSR_PLANT").as_deref() == Ok("walk-ignores-offline-bits")
    {
        Availability::Local
    } else if directory && jsr_sys::windows_directory_unavailable(attributes | 0x10) {
        Availability::SkipDirectory
    } else if !directory && jsr_sys::windows_file_unavailable(attributes) {
        Availability::Offline
    } else {
        Availability::Local
    }
}

struct Frame {
    listing: Option<Listing>,
    parts: Vec<OsString>,
    entries: VecDeque<Entry>,
    notices: VecDeque<Event>,
    /// The opened directory of a checked walk; None in an unchecked walk.
    dir: Option<Opened>,
}
/// Entries retained in ancestor directories are counted as well as the current directory.
#[derive(Clone, Copy, Debug, Default)]
pub struct Statistics {
    pub entries_read: u64,
    pub peak_entries_held: usize,
}
pub type Exclusion<'a> = dyn Fn(&[OsString], bool) -> bool + 'a;

pub struct Walk {
    root: PathBuf,
    marker: OsString,
    prefix: Vec<u8>,
    bounds: Bounds,
    stack: Vec<Frame>,
    statistics: Statistics,
    child: Option<OpenChild>,
    stop: Option<Box<dyn Fn() -> bool>>,
}
/// Where a directory's entries are read: its opened directory, or its path.
fn listed(root: &Path, parts: &[OsString], dir: Option<&Opened>) -> PathBuf {
    match dir {
        Some(Opened::Bound { path, .. }) => path.clone(),
        Some(Opened::Unbound) | None => {
            let mut path = root.to_path_buf();
            path.extend(parts);
            path
        }
    }
}
impl Walk {
    /// Root must be a real directory. A root open failure is an error, not an empty walk.
    /// Marker must be one ordinary path component. Its prefix is supplied, never inferred.
    pub fn new(root: &Path, marker: &OsStr, prefix: &[u8], bounds: Bounds) -> io::Result<Self> {
        Self::start(root, marker, prefix, bounds, None, None)
    }
    /// As `new` for a root the caller has opened as `opened`; every subdirectory is opened by
    /// `child` from the directory above it and read as it opened it. `root` is the intended
    /// path, as canonicalisation gives it. A directory that cannot be opened or read, or that
    /// is read `Unbound` and no longer resolves to itself after its listing, is `Incomplete`:
    /// nothing read through it is given.
    pub fn checked(
        root: &Path,
        marker: &OsStr,
        prefix: &[u8],
        bounds: Bounds,
        opened: Opened,
        child: OpenChild,
    ) -> io::Result<Self> {
        Self::start(root, marker, prefix, bounds, Some((opened, child)), None)
    }

    /// Also checks for cancellation inside a directory listing, before any more work.
    pub fn checked_until(
        root: &Path,
        marker: &OsStr,
        prefix: &[u8],
        bounds: Bounds,
        opened: Opened,
        child: OpenChild,
        stop: Box<dyn Fn() -> bool>,
    ) -> io::Result<Self> {
        Self::start(
            root,
            marker,
            prefix,
            bounds,
            Some((opened, child)),
            Some(stop),
        )
    }
    fn start(
        root: &Path,
        marker: &OsStr,
        prefix: &[u8],
        bounds: Bounds,
        checked: Option<(Opened, OpenChild)>,
        stop: Option<Box<dyn Fn() -> bool>>,
    ) -> io::Result<Self> {
        if bounds.marker_read_bytes == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "zero marker read size",
            ));
        }
        let mut components = Path::new(marker).components();
        if !matches!(components.next(), Some(std::path::Component::Normal(_)))
            || components.next().is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "marker must be one name",
            ));
        }
        if checked.is_none() && !fs::symlink_metadata(root)?.file_type().is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "walk root is not a directory",
            ));
        }
        let mut walk = Self {
            root: root.to_owned(),
            marker: marker.to_owned(),
            prefix: prefix.to_vec(),
            bounds,
            stack: Vec::new(),
            statistics: Statistics::default(),
            child: checked.as_ref().map(|(_, child)| *child),
            stop,
        };
        let frame = match checked {
            None => {
                let entries = fs::read_dir(root)?;
                walk.load(Vec::new(), None, entries)
            }
            Some((opened, _)) => walk.enter(Vec::new(), Ok(opened)),
        };
        walk.stack.push(frame);
        Ok(walk)
    }
    pub fn root_listing(&self) -> Listing {
        self.stack
            .first()
            .and_then(|frame| frame.listing)
            .unwrap_or_default()
    }

    pub fn statistics(&self) -> Statistics {
        self.statistics
    }
    fn path(&self, parts: &[OsString]) -> PathBuf {
        let mut path = self.root.clone();
        path.extend(parts);
        path
    }
    fn marked(&self, path: &Path) -> io::Result<bool> {
        let ignore = cfg!(feature = "planted")
            && std::env::var("JSR_PLANT").as_deref() == Ok("walk-ignores-place-marker");
        if !ignore && jsr_sys::place_marker(path)?.is_some() {
            return Ok(true);
        }
        let marker = path.join(&self.marker);
        match fs::symlink_metadata(&marker) {
            Ok(md) if md.is_file() => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if jsr_sys::windows_file_unavailable(md.file_attributes()) {
                        return Err(io::Error::other("index marker is not on this machine"));
                    }
                }
                if self.prefix.is_empty() {
                    return Ok(true);
                }
                let mut file = File::open(marker)?;
                let mut buffer = vec![0; self.prefix.len().min(self.bounds.marker_read_bytes)];
                for expected in self.prefix.chunks(buffer.len()) {
                    match file.read_exact(&mut buffer[..expected.len()]) {
                        Ok(()) => {
                            if &buffer[..expected.len()] != expected {
                                return Ok(false);
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
                        Err(e) => return Err(e),
                    }
                }
                Ok(true)
            }
            Ok(_) => Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
    /// A directory of a checked walk: listed as it was opened, and checked.
    fn enter(&mut self, parts: Vec<OsString>, opened: io::Result<Opened>) -> Frame {
        let opened = opened.and_then(|dir| {
            fs::read_dir(listed(&self.root, &parts, Some(&dir))).map(|entries| (dir, entries))
        });
        match opened {
            Ok((dir, entries)) => self.load(parts, Some(dir), entries),
            Err(reason) => Frame {
                listing: Some(Listing::Unreadable),
                notices: VecDeque::from([Event::Incomplete {
                    parts: parts.clone(),
                    reason,
                }]),
                parts,
                entries: VecDeque::new(),
                dir: None,
            },
        }
    }
    fn load(&mut self, parts: Vec<OsString>, dir: Option<Opened>, entries: fs::ReadDir) -> Frame {
        self.load_from(
            parts,
            dir,
            entries.map(|entry| {
                entry.map(|entry| Entry {
                    name: entry.file_name(),
                    #[cfg(windows)]
                    metadata: entry.metadata(),
                    #[cfg(test)]
                    attributes: None,
                })
            }),
        )
    }
    #[cfg(test)]
    fn load_entries(
        &mut self,
        parts: Vec<OsString>,
        entries: impl Iterator<Item = io::Result<OsString>>,
    ) -> Frame {
        self.load_from(
            parts,
            None,
            entries.map(|entry| {
                entry.map(|name| Entry {
                    name,
                    #[cfg(windows)]
                    metadata: Err(io::Error::other("no entry metadata")),
                    attributes: None,
                })
            }),
        )
    }
    /// A directory's listing, or the notice that replaces it. In a checked walk a directory
    /// that nothing holds open was listed through its path: the listing and the marker belong
    /// to it only if that path, resolved again after the listing, still names itself.
    fn load_from(
        &mut self,
        parts: Vec<OsString>,
        dir: Option<Opened>,
        entries: impl Iterator<Item = io::Result<Entry>>,
    ) -> Frame {
        let recheck = self.child.is_some() && matches!(dir, Some(Opened::Unbound) | None);
        let mut frame = self.listing(parts, dir, entries);
        if !recheck {
            return frame;
        }
        let path = self.path(&frame.parts);
        let moved = match fs::canonicalize(&path) {
            Ok(real) if real == path => return frame,
            Ok(_) => io::Error::new(
                io::ErrorKind::InvalidData,
                "the folder's path now leads elsewhere",
            ),
            Err(reason) => reason,
        };
        frame.entries.clear();
        frame.listing = Some(Listing::Unreadable);
        frame.notices.clear();
        frame.notices.push_back(Event::Incomplete {
            parts: frame.parts.clone(),
            reason: moved,
        });
        frame
    }
    fn listing(
        &mut self,
        parts: Vec<OsString>,
        dir: Option<Opened>,
        entries: impl Iterator<Item = io::Result<Entry>>,
    ) -> Frame {
        let mut frame = Frame {
            listing: Some(Listing::Empty),
            parts,
            entries: VecDeque::new(),
            notices: VecDeque::new(),
            dir,
        };
        match self.marked(&listed(&self.root, &frame.parts, frame.dir.as_ref())) {
            Ok(true) => {
                frame.listing = Some(Listing::Excluded);
                frame.notices.push_back(Event::Excluded {
                    parts: frame.parts.clone(),
                });
                return frame;
            }
            Err(reason) => {
                frame.listing = Some(Listing::Unreadable);
                frame.notices.push_back(Event::Incomplete {
                    parts: frame.parts.clone(),
                    reason,
                });
                return frame;
            }
            Ok(false) => {}
        }
        for entry in entries {
            if self.interrupted() {
                frame.entries.clear();
                frame.listing = Some(Listing::Unreadable);
                return frame;
            }
            if self.statistics.entries_read == self.bounds.entries {
                frame.listing = Some(Listing::Partial);
                frame.notices.push_back(Event::Bound {
                    parts: frame.parts.clone(),
                    bound: Bound::Entries,
                });
                break;
            }
            self.statistics.entries_read += 1;
            match entry {
                Ok(entry) => {
                    frame.listing = Some(Listing::Entries);
                    frame.entries.push_back(entry);
                }
                Err(reason) => {
                    frame.listing = Some(if frame.entries.is_empty() {
                        Listing::Unreadable
                    } else {
                        Listing::Partial
                    });
                    frame.notices.push_back(Event::Incomplete {
                        parts: frame.parts.clone(),
                        reason,
                    });
                    break;
                }
            }
        }
        frame
            .entries
            .make_contiguous()
            .sort_by(|a, b| a.name.as_encoded_bytes().cmp(b.name.as_encoded_bytes()));
        let held = frame.entries.len() + self.stack.iter().map(|f| f.entries.len()).sum::<usize>();
        self.statistics.peak_entries_held = self.statistics.peak_entries_held.max(held);
        frame
    }
    /// Advance the same walk, pruning excluded directories before entering them.
    pub fn next_with(&mut self, exclude: &Exclusion<'_>) -> Option<Event> {
        self.next_observed(exclude, &mut |_, _, _| false)
    }

    /// The observer may protect a directory after its own listing and before any descendants.
    pub fn next_observed(
        &mut self,
        exclude: &Exclusion<'_>,
        observe: &mut impl FnMut(&[OsString], Listing, Option<&Opened>) -> bool,
    ) -> Option<Event> {
        self.next_observed_file(exclude, observe, &mut |_| {})
    }

    /// The file observer sees metadata already obtained for a listed, available file.
    pub fn next_observed_file(
        &mut self,
        exclude: &Exclusion<'_>,
        observe: &mut impl FnMut(&[OsString], Listing, Option<&Opened>) -> bool,
        file: &mut impl FnMut(&std::fs::Metadata),
    ) -> Option<Event> {
        loop {
            if self.interrupted() {
                self.stack.clear();
                return None;
            }
            let frame = self.stack.last_mut()?;
            if let Some(listing) = frame.listing.take()
                && observe(&frame.parts, listing, frame.dir.as_ref())
            {
                let frame = self.stack.pop()?;
                return Some(Event::Incomplete {
                    parts: frame.parts,
                    reason: io::Error::other("file system not seen"),
                });
            }
            if let Some(notice) = frame.notices.pop_front() {
                return Some(notice);
            }
            let Some(entry) = frame.entries.pop_front() else {
                self.stack.pop();
                continue;
            };
            #[cfg(not(windows))]
            let metadata = fs::symlink_metadata(
                listed(&self.root, &frame.parts, frame.dir.as_ref()).join(&entry.name),
            );
            #[cfg(windows)]
            let metadata = entry.metadata;
            let mut parts = frame.parts.clone();
            parts.push(entry.name);
            // symlink_metadata examines the link, not its target.
            let metadata = match metadata {
                Ok(metadata) => metadata,
                Err(reason) => return Some(Event::Incomplete { parts, reason }),
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            #[cfg(windows)]
            let availability = {
                use std::os::windows::fs::MetadataExt;
                let attributes = metadata.file_attributes();
                availability(attributes & 0x10 != 0, attributes)
            };
            #[cfg(not(windows))]
            let availability = Availability::Local;
            #[cfg(test)]
            let availability = entry.attributes.map_or(availability, |attributes| {
                self::availability(metadata.is_dir(), attributes)
            });
            #[cfg(feature = "planted")]
            let availability = match std::env::var_os("JSR_TEST_OFFLINE_ENTRY") {
                Some(name) if parts.last() == Some(&name) => {
                    self::availability(metadata.is_dir(), 0x40000)
                }
                _ => availability,
            };
            if (metadata.is_dir() || metadata.is_file() || availability == Availability::Offline)
                && exclude(&parts, metadata.is_dir())
            {
                return Some(Event::Excluded { parts });
            }
            if availability == Availability::SkipDirectory {
                return Some(Event::Incomplete {
                    parts,
                    reason: io::Error::other("folder not on this machine"),
                });
            }
            if metadata.is_dir() {
                if parts.len() > self.bounds.depth {
                    return Some(Event::Bound {
                        parts,
                        bound: Bound::Depth,
                    });
                }
                if let Some(child) = self.child {
                    let parent = self
                        .stack
                        .last()
                        .and_then(|f| f.dir.as_ref())
                        .unwrap_or(&Opened::Unbound);
                    let name = parts.last().cloned().unwrap_or_default();
                    let opened = child(parent, &name, &self.path(&parts));
                    let frame = self.enter(parts, opened);
                    self.stack.push(frame);
                    continue;
                }
                match fs::read_dir(self.path(&parts)) {
                    Ok(entries) => {
                        let frame = self.load(parts, None, entries);
                        self.stack.push(frame);
                    }
                    Err(reason) => return Some(Event::Incomplete { parts, reason }),
                }
            } else if metadata.is_file() || availability == Availability::Offline {
                match metadata.modified() {
                    Ok(modified) => {
                        let size = metadata.len();
                        return Some(if availability == Availability::Offline {
                            Event::Offline {
                                parts,
                                size,
                                modified,
                            }
                        } else {
                            file(&metadata);
                            Event::File {
                                parts,
                                size,
                                modified,
                            }
                        });
                    }
                    Err(reason) => return Some(Event::Incomplete { parts, reason }),
                }
            }
        }
    }

    fn interrupted(&self) -> bool {
        self.stop.as_ref().is_some_and(|stop| stop())
    }
}

impl Iterator for Walk {
    type Item = Event;
    fn next(&mut self) -> Option<Event> {
        self.next_with(&|_, _| false)
    }
}

#[cfg(test)]
#[path = "../tests/unit/listing.rs"]
mod listing;
