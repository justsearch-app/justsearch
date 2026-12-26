use crate::{
    Error, Kind, Options, Result,
    disk::{Disk, Entry, Hold},
    manifest::{self, Manifest},
};
use std::collections::BTreeSet;
pub const MARKER: &str = "justsearch-index";
pub const SEARCH_FORM: u32 = if cfg!(feature = "test-new-search") {
    2
} else {
    1
};
const SEARCH_TAG: &[u8] = b"JSSEARCH";

fn marker_bytes() -> Vec<u8> {
    let mut bytes = jsr_record::MARKER.to_vec();
    if SEARCH_FORM > 1 {
        bytes.extend(SEARCH_TAG);
        bytes.extend(SEARCH_FORM.to_le_bytes());
    }
    bytes
}

/// Read only the store marker, including its optional search form. Missing or
/// unrecognized markers give no ownership evidence.
pub fn marker_form(d: &dyn Disk) -> Result<Option<u32>> {
    let start = jsr_record::MARKER.len();
    let length = match d.length(MARKER) {
        Ok(length) => length,
        Err(e) if matches!(e.kind, Kind::Gone | Kind::Refused) => return Ok(None),
        Err(e) => return Err(e),
    };
    if length < start as u64 || d.read(MARKER, 0, start)? != jsr_record::MARKER {
        return Ok(None);
    }
    let width = SEARCH_TAG.len() + 4;
    if length >= (start + width) as u64 {
        let suffix = d.read(MARKER, start as u64, width)?;
        if let Some(number) = suffix.strip_prefix(SEARCH_TAG) {
            return Ok(Some(u32::from_le_bytes(
                number
                    .try_into()
                    .map_err(|_| Error::damage("marker search form width"))?,
            )));
        }
    }
    Ok(Some(1))
}

const NEW: &str = "justsearch-index.new";
pub(crate) const WRITER_LOCK: &str = "writer-lock";
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Folder {
    Empty,
    Interrupted,
    Marked,
}
pub(crate) fn inspect(d: &dyn Disk) -> Result<Folder> {
    // The first file of a creation can go between the listing and its reading, when its
    // creator finishes: then the folder is looked at again.
    for _ in 0..8 {
        match inspect_once(d) {
            Err(e) if e.kind == Kind::Gone || e.maybe_removed => {}
            result => return result,
        }
    }
    Err(Error::new(
        Kind::Locked,
        "another writer is creating this index",
    ))
}
fn inspect_once(d: &dyn Disk) -> Result<Folder> {
    let names = d.list()?;
    if names.is_empty() {
        return Ok(Folder::Empty);
    }
    if let Some(e) = names.iter().find(|e| e.name == MARKER) {
        if !e.regular || e.length < jsr_record::MARKER.len() as u64 {
            return Err(Error::new(Kind::Refused, "invalid marker"));
        }
        match marker_form(d)? {
            None => return Err(Error::new(Kind::Refused, "invalid marker")),
            Some(form) if form > SEARCH_FORM => {
                return Err(Error::new(
                    Kind::AnotherForm,
                    format!("{} (index-refused, marker form {form})", crate::NEWER_DATA),
                ));
            }
            Some(_) => {}
        }
        return Ok(Folder::Marked);
    }
    let bytes = marker_bytes();
    if names.len() == 1
        && names[0].name == NEW
        && names[0].regular
        && names[0].length <= bytes.len() as u64
    {
        let b = d.read(NEW, 0, names[0].length as usize)?;
        if bytes.starts_with(&b) {
            return Ok(Folder::Interrupted);
        }
    }
    #[cfg(feature = "planted")]
    if crate::Plant::open().is("foreign-folder-accepted") {
        return Ok(Folder::Empty);
    }
    // The marker can get its name while the folder is listed: then it is looked at again.
    match d.length(MARKER) {
        Err(e) if e.kind == Kind::Gone => {
            Err(Error::new(Kind::Refused, "nonempty folder without marker"))
        }
        Ok(_) => Err(Error::new(Kind::Gone, "marker named while listing")),
        Err(e) => Err(e),
    }
}
/// The first creation. Two writers may be here at once: the marker's first file is created
/// together with a lock only its creator holds, and a first file found in the folder is a
/// leftover, to be removed, only if that lock can be taken.
pub(crate) fn initialize(d: &dyn Disk, mut folder: Folder) -> Result<()> {
    let plant = crate::Plant::open();
    let guarded = !plant.is("first-creation-unguarded");
    let marker = marker_bytes();
    for _ in 0..8 {
        match folder {
            Folder::Marked => return Ok(()),
            Folder::Empty => {}
            Folder::Interrupted if !guarded => {
                d.remove(NEW)?;
                d.flush_dir()?;
            }
            Folder::Interrupted => match d.lock(NEW, false) {
                Ok(Some(hold)) => {
                    remove_new(d)?;
                    d.flush_dir()?;
                    drop(hold);
                }
                Ok(None) => return Err(Error::new(Kind::Locked, "exclusive lock unavailable")),
                // Its creator finished or gave way meanwhile: look again.
                Err(e) if e.kind == Kind::Gone => {
                    folder = inspect(d)?;
                    continue;
                }
                // `Locked`: another writer is creating this index right now.
                Err(e) => return Err(e),
            },
        }
        let hold = if guarded {
            match d.create_held(NEW, &marker) {
                Ok(hold) => Some(hold),
                // Another writer created it in this moment: look again, and be refused while
                // it holds the lock.
                Err(e) if e.exists => {
                    folder = inspect(d)?;
                    continue;
                }
                Err(e) => return Err(e),
            }
        } else {
            d.create(NEW, &marker)?;
            None
        };
        // A writer that opened meanwhile cleans away every file no commit names, our first
        // file among them. Then the marker has its name already: look again and go on to the
        // writer lock, which that writer holds.
        let cleaned = |e: &Error| e.kind == Kind::Gone && !plant.is("first-file-gone-is-failure");
        match d.flush(NEW) {
            Ok(()) => {}
            Err(e) if cleaned(&e) => {
                folder = inspect(d)?;
                continue;
            }
            Err(e) => return Err(e),
        }
        match d.link(NEW, MARKER) {
            Ok(()) => {}
            // Another writer gave the marker its name first; ours is not needed.
            Err(e) if e.exists => {
                remove_new(d)?;
                return d.flush_dir();
            }
            Err(e) if cleaned(&e) => {
                folder = inspect(d)?;
                continue;
            }
            Err(e) => return Err(e),
        }
        d.flush_dir()?;
        remove_new(d)?;
        d.flush_dir()?;
        drop(hold);
        return Ok(());
    }
    Err(Error::new(
        Kind::Locked,
        "another writer is creating this index",
    ))
}
/// Once the marker has its name, a writer that opened meanwhile may have cleaned the first
/// file away already.
fn remove_new(d: &dyn Disk) -> Result<()> {
    match d.remove(NEW) {
        Err(e) if e.kind != Kind::Gone => Err(e),
        _ => Ok(()),
    }
}
pub(crate) fn writer_lock(d: &dyn Disk) -> Result<Box<dyn Hold>> {
    let exists = d.list()?.iter().any(|e| e.name == WRITER_LOCK);
    if !exists {
        // A writer that ended during the first creation without a power loss may have left
        // the marker's name unsaved: save it before a further name is added, or a power loss
        // could keep the lock file and lose the marker, a folder every later opening refuses.
        #[cfg(feature = "planted")]
        let save = !crate::Plant::open().is("lock-before-marker-saved");
        #[cfg(not(feature = "planted"))]
        let save = true;
        if save {
            d.flush_dir()?;
        }
        // An empty lock file is complete at creation; no interrupted payload can be exposed.
        match d.create(WRITER_LOCK, b"") {
            Ok(()) => {
                d.flush(WRITER_LOCK)?;
                d.flush_dir()?;
            }
            // Another writer created it in this moment: it exists, which is all that is needed.
            Err(e) if e.exists => {}
            Err(e) => return Err(e),
        }
    }
    if d.length(WRITER_LOCK)? != 0 {
        return Err(Error::new(Kind::Refused, "invalid writer lock"));
    }
    #[cfg(feature = "planted")]
    if crate::Plant::open().is("writer-lock-not-taken") {
        struct Unlocked;
        impl Hold for Unlocked {}
        return Ok(Box::new(Unlocked));
    }
    d.lock(WRITER_LOCK, false)?
        .ok_or_else(|| Error::new(Kind::Locked, "exclusive lock unavailable"))
}
pub(crate) fn load(d: &dyn Disk, n: u64, o: &Options, verify: bool) -> Result<Manifest> {
    let name = manifest::commit_name(n);
    let len = d.length(&name)?;
    if len > o.max_manifest_bytes as u64 {
        return Err(Error::damage("commit list length exceeds bound"));
    }
    Manifest::decode(&d.read(&name, 0, len as usize)?, n, o, verify)
}
pub(crate) fn commits(d: &dyn Disk) -> Result<Vec<u64>> {
    let mut ns = d
        .list()?
        .iter()
        .filter_map(|e| manifest::number(&e.name))
        .collect::<Vec<_>>();
    ns.sort_unstable();
    Ok(ns)
}
/// First retire lists durably, then remove only files no surviving list names.
pub(crate) fn clean(
    d: &dyn Disk,
    current: &Manifest,
    o: &Options,
    verify: bool,
    remove_named: bool,
    extra_keep: &BTreeSet<String>,
) -> Result<()> {
    let entries = d.list()?;
    let mut keep: BTreeSet<String> = current.files().map(|f| f.name.clone()).collect();
    keep.extend(extra_keep.iter().cloned());
    keep.insert(MARKER.into());
    keep.insert(WRITER_LOCK.into());
    if current.number > 0 {
        keep.insert(manifest::commit_name(current.number));
        keep.insert(manifest::lock_name(current.number));
    }
    let mut holds = Vec::new();
    for n in entries
        .iter()
        .filter_map(|e| manifest::number(&e.name))
        .filter(|n| *n != current.number)
    {
        let lock = manifest::lock_name(n);
        let hold = match d.lock(&lock, false) {
            Ok(Some(h)) => h,
            Ok(None) => return Err(Error::new(Kind::Locked, "exclusive lock unavailable")),
            Err(e) if e.kind == Kind::Locked => {
                let m = load(d, n, o, verify)?;
                keep.extend(m.files().map(|f| f.name.clone()));
                keep.insert(manifest::commit_name(n));
                keep.insert(lock);
                continue;
            }
            Err(e) if e.kind == Kind::Gone => {
                d.remove(&manifest::commit_name(n))?;
                continue;
            }
            Err(e) => return Err(e),
        };
        d.remove(&manifest::commit_name(n))?;
        holds.push(hold);
    }
    d.flush_dir()?;
    if remove_named && let Some(f) = current.files().next() {
        d.remove(&f.name)?;
    }
    for Entry { name, .. } in entries {
        if !keep.contains(&name) && manifest::number(&name).is_none() {
            match d.remove(&name) {
                // A creation's first file is also removed by its creator.
                Err(e) if !(name == NEW && e.kind == Kind::Gone) => return Err(e),
                _ => {}
            }
        }
    }
    d.flush_dir()?;
    drop(holds);
    Ok(())
}
