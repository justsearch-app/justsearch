//! Reconciliation for the settings-driven index, through the regular engine.
#[path = "personal/roots.rs"]
pub(super) mod roots;
use super::{
    Engine, Folder, Input, Result, Root, Source, SourceEvent, bind_root, checked_walk, folders, ns,
    open_at, open_below, os_path, parts_bytes, source_event,
};
use crate::{
    Options, Slice, WorkStage, format_path,
    identity::{self, Filesystems, Found, Location, Look, Observation},
    plant,
};
use jsr_settings::{WorkingFolder, in_place};
use jsr_sys::{Places, choice_bytes};
use jsr_walk::Listing;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

// Only Linux status-change time is used as an optional hint. In particular,
// Windows creation time is not a last-change timestamp.
#[cfg(target_os = "linux")]
fn status_change_ms(metadata: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    u64::try_from(metadata.ctime())
        .ok()?
        .checked_mul(1000)?
        .checked_add(u64::try_from(metadata.ctime_nsec()).ok()? / 1_000_000)
}

#[cfg(not(target_os = "linux"))]
fn status_change_ms(_: &std::fs::Metadata) -> Option<u64> {
    None
}

struct Selection<'a> {
    choice: &'a WorkingFolder<'a>,
    place: io::Result<bool>,
    root: RefCell<Option<std::result::Result<Root, io::Error>>>,
    observed: RefCell<Observed>,
}

#[derive(Default)]
struct Observed {
    root: Option<Location>,
    mount_points: Option<BTreeMap<PathBuf, u64>>,
    mounts: BTreeMap<Vec<u8>, Location>,
    visited: BTreeSet<Vec<u8>>,
    unseen: BTreeSet<Vec<u8>>,
    gone_mounts: BTreeSet<Vec<u8>>,
    gone: bool,
    root_changed: bool,
    replaced_mounts: Vec<Vec<u8>>,
}

struct PersonalSource<'a> {
    folders: BTreeMap<&'a [u8], Selection<'a>>,
    slice: Option<Rc<Slice>>,
    records: BTreeMap<Vec<u8>, Observation>,
}

impl<'a> PersonalSource<'a> {
    fn new(
        working: &'a [WorkingFolder<'a>],
        places: &Places,
        out: &mut dyn Write,
        slice: Option<Rc<Slice>>,
        records: BTreeMap<Vec<u8>, Observation>,
    ) -> Result<Self> {
        let mut folders = BTreeMap::new();
        for choice in working {
            let path = choice.path.as_os_str().as_encoded_bytes();
            let place = if plant("personal-ignores-place-roots") {
                Ok(false)
            } else {
                match &choice.resolved {
                    Some(real) => in_place(places, choice.path, real),
                    None => Ok(places.contains(choice.path)),
                }
            };
            match &place {
                Ok(true) => writeln!(
                    out,
                    "not walked {}: inside a JustSearch place",
                    format_path(path)
                )?,
                Err(error) => {
                    if plant("personal-aborts-on-place-check") {
                        return Err(io::Error::new(error.kind(), error.to_string()).into());
                    }
                    writeln!(
                        out,
                        "not walked {}: could not check for a JustSearch place: {error}",
                        format_path(path)
                    )?;
                }
                Ok(false) => {}
            }
            folders.insert(
                path,
                Selection {
                    choice,
                    place,
                    root: RefCell::new(None),
                    observed: RefCell::new(Observed::default()),
                },
            );
        }
        Ok(Self {
            folders,
            slice,
            records,
        })
    }

    fn missing(&self, path: &Path, old: Option<&Location>) -> Look {
        #[cfg(windows)]
        if jsr_sys::path_has_unavailable_directory(path) {
            return Look::Unseen;
        }
        if !path
            .metadata()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return Look::Unseen;
        }
        if plant("gone-keeps-proven-files") {
            Look::Unseen
        } else {
            self.absence(path, old)
        }
    }

    fn absence(&self, path: &Path, old: Option<&Location>) -> Look {
        let Some(old) = old else { return Look::Unseen };
        let (followed, _) = jsr_settings::follow_path(path);
        let Some(parent) = identity::nearest(&old.real) else {
            return Look::Unseen;
        };
        let current = Filesystems::identity(parent);
        if jsr_settings::follow_path(path).0 != followed
            || identity::nearest(&old.real) != Some(parent)
        {
            return Look::Unseen;
        }
        identity::decide(Found::EmptyOrMissing, Some(old), &followed, &current)
    }

    fn selection(&self, folder: &Folder) -> io::Result<&Selection<'a>> {
        self.folders
            .get(folder.path.as_slice())
            .ok_or_else(|| io::Error::other("folder is not in the working set"))
    }
}

impl PersonalSource<'_> {
    fn bind_choices(&self) {
        for selected in self.folders.values() {
            if self.slice.as_ref().is_some_and(|slice| slice.interrupted()) {
                break;
            }
            if let Some(real) = selected
                .choice
                .resolved
                .as_deref()
                .filter(|_| matches!(selected.place, Ok(false)))
            {
                selected.root.replace(Some(bind_root(real)));
            }
        }
    }

    fn known_unseen(&self, folder: &Folder) -> bool {
        let Ok(selected) = self.selection(folder) else {
            return false;
        };
        if !matches!(selected.place, Ok(false)) {
            return true;
        }
        if selected.choice.resolved.is_some() && selected.choice.entire_excluded() {
            return false;
        }
        let old = self
            .records
            .get(&folder.path)
            .map(|observation| &observation.root);
        let binding = selected.root.borrow();
        let (root, real) = match selected.real_root(&binding) {
            Ok(binding) => binding,
            Err(error) => {
                return error.kind() != io::ErrorKind::NotFound
                    || self.missing(selected.choice.path, old) != Look::Gone;
            }
        };
        let held = root.held.as_ref();
        let bound = || still_at(real, held.map(|(file, _)| file));
        if !bound() {
            return true;
        }
        // Peek at most one entry, never its contents. A populated replacement is not an
        // empty mountpoint. The regular walk checks markers, permissions and exclusions.
        match std::fs::read_dir(held.map_or(real, |(_, path)| path.as_path())) {
            Err(_) => true,
            Ok(mut entries) => {
                let empty = entries.next().is_none();
                (empty && self.absence(selected.choice.path, old) != Look::Gone) || !bound()
            }
        }
    }
}

impl Source for PersonalSource<'_> {
    fn events(
        &self,
        folder: &Folder,
        options: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        let selected = self.selection(folder)?;
        if !matches!(selected.place, Ok(false)) {
            return Ok(Box::new(std::iter::once(Ok(SourceEvent::Unseen))));
        }
        if selected.choice.resolved.is_some() && selected.choice.entire_excluded() {
            return Ok(Box::new(std::iter::once(Ok(SourceEvent::Excluded(
                Vec::new(),
            )))));
        }
        let old = self.records.get(&folder.path);
        let root = selected.root.borrow();
        let (root, real) = match selected.real_root(&root) {
            Ok(binding) => binding,
            Err(error) => {
                let gone = error.kind() == io::ErrorKind::NotFound
                    && self.missing(selected.choice.path, old.map(|old| &old.root)) == Look::Gone;
                selected.observed.borrow_mut().gone = gone;
                if gone && let Some(slice) = &self.slice {
                    slice
                        .facts
                        .borrow_mut()
                        .no_longer_here
                        .insert(folder.path.clone());
                }
                return Ok(Box::new(std::iter::once(Ok(if gone {
                    SourceEvent::Gone
                } else {
                    SourceEvent::Unseen
                }))));
            }
        };
        let opened = match &root.held {
            Some((_, held)) => jsr_walk::Opened::Bound {
                path: held.clone(),
                held: None,
            },
            None => jsr_walk::Opened::Unbound,
        };
        let mut walk = checked_walk(real, options, opened, self.slice.clone())?;
        let root_listing = walk.root_listing();
        let found = match root_listing {
            Listing::Entries | Listing::Excluded | Listing::Partial => Found::Entries,
            Listing::Empty => Found::EmptyOrMissing,
            Listing::Unreadable => Found::Unreadable,
        };
        let bound = || still_at(real, root.held.as_ref().map(|(file, _)| file));
        if identity::decide(found, None, real, "unknown") != Look::Present {
            let gone = root_listing == Listing::Empty
                && bound()
                && self.absence(selected.choice.path, old.map(|old| &old.root)) == Look::Gone
                && bound();
            selected.observed.borrow_mut().gone = gone;
            return Ok(Box::new(std::iter::once(Ok(if gone {
                SourceEvent::Gone
            } else {
                SourceEvent::Unseen
            }))));
        }
        let location = Location {
            real: real.to_owned(),
            identity: Filesystems::identity(real),
        };
        if !bound() {
            return Ok(Box::new(std::iter::once(Ok(SourceEvent::Unseen))));
        }
        let live_mounts = Filesystems::below(real);
        {
            let mut observed = selected.observed.borrow_mut();
            observed.mount_points = live_mounts.clone();
            observed.root_changed = old.is_some_and(|old| replaced(&old.root, &location));
            observed.root = Some(location);
        }
        let live_mounts = live_mounts.unwrap_or_default();
        let old_mounts = old
            .filter(|old| old.root.real == real)
            .map(|old| &old.mounts);
        let real = real.to_owned();
        Ok(Box::new(
            std::iter::from_fn(move || {
                let mut changed = None;
                let event = walk.next_observed_file(
                    &|parts, directory| {
                        let parts: Vec<_> =
                            parts.iter().map(|part| part.as_encoded_bytes()).collect();
                        !plant("personal-ignores-exclusions")
                            && selected.choice.excludes(&parts, directory)
                    },
                    &mut |parts, listing, opened| {
                        if parts.is_empty()
                            || (live_mounts.is_empty() && old_mounts.is_none_or(BTreeMap::is_empty))
                        {
                            return false;
                        }
                        let mut path = real.clone();
                        path.extend(parts);
                        let relative = parts_bytes(parts);
                        let recorded = old_mounts.and_then(|mounts| mounts.get(&relative));
                        if recorded.is_none() && !live_mounts.contains_key(&path) {
                            return false;
                        }
                        let mut observed = selected.observed.borrow_mut();
                        observed.visited.insert(relative.clone());
                        let file = match opened {
                            Some(jsr_walk::Opened::Bound { held, .. }) => held.as_ref(),
                            _ => None,
                        };
                        if listing == Listing::Unreadable || !still_at(&path, file) {
                            observed.unseen.insert(relative);
                            return true;
                        }
                        if listing == Listing::Empty && recorded.is_some() {
                            if self.absence(&path, recorded) != Look::Gone || !still_at(&path, file)
                            {
                                observed.unseen.insert(relative);
                                return true;
                            }
                            observed.gone_mounts.insert(relative.clone());
                        }
                        if listing == Listing::Entries
                            || live_mounts.contains_key(&path) && listing == Listing::Empty
                        {
                            let location = Location {
                                identity: Filesystems::identity(&path),
                                real: path.clone(),
                            };
                            if !still_at(&path, file) {
                                observed.unseen.insert(relative);
                                return true;
                            }
                            if recorded.is_some_and(|old| replaced(old, &location)) {
                                observed.replaced_mounts.push(relative.clone());
                            }
                            if live_mounts.contains_key(&path) {
                                observed.mounts.insert(relative, location);
                            }
                        }
                        false
                    },
                    &mut |metadata| changed = status_change_ms(metadata),
                )?;
                Some(match (source_event(event), changed) {
                    (SourceEvent::File(file), Some(ms)) => SourceEvent::FileWithChange(file, ms),
                    (event, _) => event,
                })
            })
            .map(Ok),
        ))
    }

    fn open(&self, folder: &Folder, path: &[u8]) -> io::Result<Input> {
        let selected = self.selection(folder)?;
        let root = selected.root.borrow();
        let (root, real) = selected.real_root(&root)?;
        match &root.held {
            Some((_, held)) => open_below(held, path),
            None => open_at(real, path),
        }
    }

    fn excludes(&self, folder: &Folder, path: &[u8]) -> bool {
        !plant("personal-ignores-exclusions")
            && self.selection(folder).is_ok_and(|selected| {
                matches!(selected.place, Ok(true))
                    || selected
                        .choice
                        .excludes_recorded(&path.split(|b| *b == b'/').collect::<Vec<_>>())
            })
    }

    fn personal_listing(&self) -> bool {
        true
    }

    fn different_filesystem(&self, folder: &Folder, path: &[u8]) -> bool {
        self.folders
            .get(folder.path.as_slice())
            .is_some_and(|selection| {
                let observed = selection.observed.borrow();
                observed.root_changed
                    || observed.replaced_mounts.iter().any(|prefix| {
                        path.strip_prefix(prefix.as_slice())
                            .is_some_and(|rest| rest.starts_with(b"/"))
                    })
            })
    }

    fn protect_unseen_mounts(&self, folder: &Folder, out: &mut dyn Write) -> Result<Vec<Vec<u8>>> {
        let selected = self.selection(folder)?;
        let mut observed = selected.observed.borrow_mut();
        if let Some(old) = self.records.get(&folder.path)
            && (observed.gone
                || observed
                    .root
                    .as_ref()
                    .is_some_and(|root| root.real == old.root.real))
        {
            for (relative, location) in &old.mounts {
                if observed.visited.contains(relative) {
                    continue;
                }
                let parts: Vec<_> = relative.split(|&byte| byte == b'/').collect();
                if selected.choice.excludes(&parts, true) {
                    continue;
                }
                if self.missing(&location.real, Some(location)) == Look::Gone {
                    observed.gone_mounts.insert(relative.clone());
                } else if !plant("gone-forgets-unseen-mount") {
                    observed.unseen.insert(relative.clone());
                }
            }
        }
        let actual = selected.root.borrow();
        if let Some(record) = &observed.root
            && let Ok((root, path)) = selected.real_root(&actual)
        {
            if !still_at(path, root.held.as_ref().map(|(file, _)| file))
                || !jsr_settings::same_path(
                    &jsr_settings::follow_path(selected.choice.path).0,
                    &record.real,
                )
            {
                observed.unseen.insert(Vec::new());
            } else if let (Some(initial), Some(current)) =
                (&observed.mount_points, Filesystems::below(path))
            {
                let changed: Vec<_> = initial
                    .iter()
                    .filter(|(point, id)| current.get(*point) != Some(*id))
                    .map(|(point, _)| point)
                    .chain(current.keys().filter(|point| !initial.contains_key(*point)))
                    .filter_map(|point| point.strip_prefix(path).ok())
                    .map(|relative| {
                        parts_bytes(
                            &relative
                                .iter()
                                .map(|name| name.to_os_string())
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect();
                observed.unseen.extend(changed);
            } else {
                observed.unseen.insert(Vec::new());
            }
        }
        for path in &observed.gone_mounts {
            writeln!(
                out,
                "gone {} / {}: mounted folder",
                format_path(&folder.path),
                format_path(path)
            )?;
        }
        for path in &observed.unseen {
            if path.is_empty() {
                writeln!(
                    out,
                    "incomplete {}: the chosen path or its mounted folders could not be confirmed",
                    format_path(&folder.path)
                )?;
            } else {
                writeln!(
                    out,
                    "not seen {} / {}: mounted folder",
                    format_path(&folder.path),
                    format_path(path)
                )?;
            }
        }
        Ok(observed.unseen.iter().cloned().collect())
    }

    fn completed_look(&self, folder: &Folder, out: &mut dyn Write) -> Result<Option<Vec<u8>>> {
        let selected = self.selection(folder)?;
        let observed = selected.observed.borrow();
        if observed.gone {
            // The same listing outcome retires old entries for two different observations.
            // Report the root we actually opened, without looking up its path again.
            let path = format_path(&folder.path);
            if selected.real_root(&selected.root.borrow()).is_ok() {
                writeln!(out, "empty {path}: the chosen folder contained no files")?;
            } else {
                writeln!(
                    out,
                    "gone {path}: the chosen folder was no longer at this location"
                )?;
            }
        }
        let Some(root) = observed.root.clone() else {
            return Ok(None);
        };
        let chosen = if plant("look-records-only-real-path") {
            root.real.clone()
        } else {
            os_path(&folder.path)?
        };
        let observation = Observation {
            chosen,
            root,
            mounts: observed.mounts.clone(),
        };
        Ok((self.records.get(&folder.path) != Some(&observation)
            || plant("look-rewrites-identity"))
        .then(|| observation.encode(ns(SystemTime::now()))))
    }

    fn exclusion_seen(&self) -> bool {
        true
    }
}

fn still_at(path: &Path, file: Option<&std::fs::File>) -> bool {
    file.is_none_or(|file| jsr_sys::same_file(file, path).unwrap_or(false))
}

fn replaced(old: &Location, new: &Location) -> bool {
    old.real != new.real
        || (old.identity != "unknown" && new.identity != "unknown" && old.identity != new.identity)
}

impl Selection<'_> {
    fn real_root<'a>(
        &'a self,
        root: &'a Option<std::result::Result<Root, io::Error>>,
    ) -> io::Result<(&'a Root, &'a Path)> {
        match (root, self.choice.resolved.as_deref()) {
            (Some(Ok(root)), Some(real)) => Ok((root, real)),
            (Some(Err(e)), _) => Err(io::Error::new(e.kind(), e.to_string())),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }
}

impl Engine {
    pub fn reconcile(
        &mut self,
        working: &[WorkingFolder<'_>],
        places: &Places,
        out: &mut dyn Write,
    ) -> Result<String> {
        // A preference is not a new root. Use only a scope already resolved and selected
        // by the settings working set, including its original exclusions and path bytes.
        self.focus = working.iter().find_map(|folder| {
            folder
                .priority_components()
                .map(|parts| super::priority::Focus {
                    root: choice_bytes(folder.path).to_vec(),
                    relative: parts.join(&b'/'),
                })
        });
        let desired: Vec<PathBuf> = working.iter().map(|entry| entry.path.to_owned()).collect();
        let recorded = folders(self.writer.reader())?;
        let mut observations = BTreeMap::new();
        for folder in &recorded {
            if let Some(bytes) = self.writer.reader().get(&identity::key(folder.id))? {
                let path = os_path(&folder.path)?;
                let observation = Observation::decode(&bytes)?;
                // A form-7 program that predates observations can reuse a folder number.
                // Its former occupant's evidence belongs to the old chosen path.
                if choice_bytes(&path) == choice_bytes(&observation.chosen) {
                    observations.insert(choice_bytes(&path).to_vec(), observation);
                }
            }
        }
        let source = PersonalSource::new(working, places, out, self.slice.clone(), observations)?;
        let mut kept: BTreeSet<_> = recorded
            .iter()
            .filter(|folder| source.folders.contains_key(folder.path.as_slice()))
            .map(|folder| folder.path.clone())
            .collect();
        // A busy live root, an explicit removal, or normalizing an old key can publish
        // before another chosen folder is walked. Bind all choices exactly once here.
        source.bind_choices();
        let other_can_publish = desired.len() > 1 || recorded.len() > 1;
        let mut leaving = Vec::new();
        let mut renamed = Vec::new();
        for mut folder in recorded {
            let renamed_choice = !source.folders.contains_key(folder.path.as_slice());
            if renamed_choice {
                let path = os_path(&folder.path)?;
                let chosen = choice_bytes(&path);
                if !source.folders.contains_key(chosen) || !kept.insert(chosen.to_vec()) {
                    leaving.push(path);
                    continue;
                }
                // An older run could have recorded the trailing separator. Preserve its ID.
                folder.path = chosen.to_vec();
            }
            if (other_can_publish || renamed_choice)
                && !self.interrupted()
                && folder.seen
                && source.known_unseen(&folder)
            {
                folder.seen = false;
                folder.complete = false;
                self.folder_row(&folder)?;
            }
            if renamed_choice {
                renamed.push(folder);
            }
        }

        // Dropping commits in portions and removes the folder row last, so if a
        // process stops here the next run sees exactly which folders still need work.
        if !leaving.is_empty() {
            writeln!(
                out,
                "folders still leaving {}",
                leaving
                    .iter()
                    .map(|path| { format_path(path.as_os_str().as_encoded_bytes()) })
                    .collect::<Vec<_>>()
                    .join(", ")
            )?;
            out.flush()?;
        }
        if !plant("personal-keeps-dropped-folders") {
            for path in leaving {
                if self.interrupted() {
                    break;
                }
                if let Some(slice) = &self.slice {
                    slice.work(WorkStage::Removing, 1);
                }
                self.drop_folder(&[path], out)?;
            }
        }
        if !renamed.is_empty() {
            for folder in renamed {
                self.folder_row(&folder)?;
            }
            self.commit(out)?;
        }

        // Even a first run with zero folders publishes a readable empty index.
        if self.writer.commit_number() == 0 {
            self.dirty = true;
        }
        self.run(&desired, &source, out)
    }
}
