//! Can this freshly built index take the place of the old one?
//! The same source can move from a chosen child to a newly chosen parent.
//! A complete walk on the wrong filesystem is not evidence that a file was deleted.
use super::{Folder, Index, Place, Result, model};
use crate::identity::{self, Observation};
use jsr_settings::WorkingFolder;
use std::path::{Path, PathBuf};

struct Root<'a> {
    folder: &'a Folder,
    chosen: PathBuf,
    observed: Option<Observation>,
}
impl<'a> Root<'a> {
    fn new(index: &Index, folder: &'a Folder) -> Result<Self> {
        let chosen = PathBuf::from(jsr_sys::os_string(&folder.path)?);
        let observed = index
            .reader
            .get(&identity::key(folder.id))?
            .map(|b| Observation::decode(&b))
            .transpose()?
            .filter(|o| jsr_settings::same_path(&o.chosen, &chosen));
        Ok(Self {
            folder,
            chosen,
            observed,
        })
    }
    fn disk_for<'b>(&'b self, relative: &[u8]) -> Option<&'b str> {
        let o = self.observed.as_ref()?;
        // Match whole components, not e.g. /drive vs /drive-backup.
        let location = o
            .mounts
            .iter()
            .filter(|(p, _)| {
                relative == p.as_slice()
                    || relative
                        .strip_prefix(p.as_slice())
                        .is_some_and(|tail| tail.starts_with(b"/"))
            })
            .max_by_key(|(p, _)| p.len())
            .map_or(&o.root, |(_, l)| l);
        (location.identity != "unknown").then_some(location.identity.as_str())
    }
    fn filename(&self, relative: &Path) -> Option<PathBuf> {
        Some(self.observed.as_ref()?.root.real.join(relative))
    }
}
/// Slash-separated storage key in the selected native root, preserving byte values.
fn below(path: &Path, root: &Path) -> Option<Vec<u8>> {
    if !jsr_sys::path_within(path, root) {
        return None;
    }
    let parts: Vec<_> = path
        .components()
        .skip(root.components().count())
        .map(|p| p.as_os_str().as_encoded_bytes())
        .collect();
    (!parts.is_empty()).then(|| parts.join(&b'/'))
}
fn keeps(was: &Place, now: &Place) -> bool {
    let Some(before) = was.served.as_ref() else {
        return true;
    };
    let Some(after) = now.served.as_ref() else {
        return false;
    };
    now.seen
        && (before.fingerprint != after.fingerprint
            || ((before.lengths[0] == 0 || after.lengths[0] > 0)
                && was.recognition.recognized <= now.recognition.recognized
                && before.meaning.as_ref().is_none_or(|b| {
                    b.groups.is_empty()
                        || after.meaning.as_ref().is_some_and(|a| {
                            !a.groups.is_empty()
                                && (a.maker != b.maker
                                    || a.cut != b.cut
                                    || a.groups.len() >= b.groups.len())
                        })
                })))
}
pub enum ReadingGap {
    MissingVolume,
    Reading,
}
impl ReadingGap {
    pub fn needs_more_reading(&self) -> bool {
        matches!(self, Self::Reading)
    }
}
impl Index {
    /// Compare public search availability across committed personal snapshots, without
    /// reading or touching the source files. Explicitly excluded/removed choices do not
    /// need re-creating. Absent files are accepted only on the same recorded filesystem.
    pub fn missing_readings_from(
        &self,
        old: &Self,
        working: &[WorkingFolder<'_>],
    ) -> Result<Option<ReadingGap>> {
        let mut current = Vec::new();
        for folder in &self.folders {
            if let Some(choice) = working.iter().find(|r| {
                r.path.as_os_str().as_encoded_bytes() == folder.path && !r.entire_excluded()
            }) {
                current.push((choice, Root::new(self, folder)?));
            }
        }

        for folder in &old.folders {
            let from = Root::new(old, folder)?;
            let prefix = model::place_prefix(folder.id);
            let mut rows = crate::run::Page::new(prefix.clone(), model::end(&prefix));
            while let Some((key, value)) = rows.next(&old.reader)? {
                let was = Place::decode(&value)?;
                if was.served.is_none() {
                    continue;
                }
                let name = model::path_bytes(&key)?;
                let native = PathBuf::from(jsr_sys::os_string(&name)?);
                let chosen = from.chosen.join(&native);
                let real = from.filename(&native);
                for (choice, to) in &current {
                    let mapped = below(&chosen, &to.chosen).or_else(|| {
                        let base = &to.observed.as_ref()?.root.real;
                        below(real.as_ref()?, base)
                    });
                    let Some(mapped) = mapped else {
                        continue;
                    };
                    let parts: Vec<_> = mapped.split(|c| *c == b'/').collect();
                    if choice.excludes_recorded(&parts) {
                        continue;
                    }
                    if let Some(b) = self.reader.get(&model::place_key(to.folder.id, &mapped))? {
                        if !keeps(&was, &Place::decode(&b)?) {
                            return Ok(Some(ReadingGap::Reading));
                        }
                    } else {
                        let same_place = real
                            .as_ref()
                            .zip(
                                to.filename(Path::new(&jsr_sys::os_string(&mapped)?))
                                    .as_ref(),
                            )
                            .is_some_and(|(a, b)| jsr_settings::same_path(a, b));
                        let same_disk = from
                            .disk_for(&name)
                            .zip(to.disk_for(&mapped))
                            .is_some_and(|(a, b)| a == b);
                        if !same_place || !same_disk {
                            return Ok(Some(ReadingGap::MissingVolume));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    /// The same for an earlier index that is damaged where its files are written down: none of what
    /// it had can be named any more, so each file of this one is looked up there. Where that can't be
    /// read either, the file must be read here in full. What has no row here is gone only if every
    /// folder was gone through on the drives of before.
    pub fn has_all_of_damaged(&self, old: &Self, working: &[WorkingFolder<'_>]) -> Result<bool> {
        let mut current = Vec::new();
        for choice in working.iter().filter(|w| !w.entire_excluded()) {
            let folder = self.recorded_folder(choice.path.as_os_str().as_encoded_bytes());
            let Some(folder) = folder.filter(|folder| folder.seen && folder.complete) else {
                return Ok(false);
            };
            current.push(Root::new(self, folder)?);
        }
        let mut before = Vec::new();
        for folder in &old.folders {
            let from = Root::new(old, folder)?;
            let touches = |path: &Path| {
                current.iter().any(|to| {
                    let real = to.observed.as_ref().map(|o| o.root.real.as_path());
                    [Some(to.chosen.as_path()), real]
                        .into_iter()
                        .flatten()
                        .any(|to| jsr_sys::path_within(path, to) || jsr_sys::path_within(to, path))
                })
            };
            let real = from.observed.as_ref().map(|o| o.root.real.clone());
            if !touches(&from.chosen) && !real.as_deref().is_some_and(touches) {
                // Taken out by the person since.
                continue;
            }
            let Some(seen) = &from.observed else {
                return Ok(false);
            };
            // One of a drive that is away now, or that nobody can tell, may have held more.
            let there = |identity: &str| {
                identity != "unknown"
                    && (current.iter().filter_map(|to| to.observed.as_ref())).any(|now| {
                        now.root.identity == identity
                            || now.mounts.values().any(|l| l.identity == identity)
                    })
            };
            let known =
                there(&seen.root.identity) && seen.mounts.values().all(|l| there(&l.identity));
            if !known {
                return Ok(false);
            }
            before.push(from);
        }
        for to in &current {
            let prefix = model::place_prefix(to.folder.id);
            let mut rows = crate::run::Page::new(prefix.clone(), model::end(&prefix));
            while let Some((key, value)) = rows.next(&self.reader)? {
                let now = Place::decode(&value)?;
                let native = PathBuf::from(jsr_sys::os_string(&model::path_bytes(&key)?)?);
                let names = [Some(to.chosen.join(&native)), to.filename(&native)];
                for from in &before {
                    let real = from.observed.as_ref().map(|o| o.root.real.as_path());
                    let mut mapped = names.iter().flatten().filter_map(|name| {
                        below(name, &from.chosen).or_else(|| below(name, real?))
                    });
                    let Some(mapped) = mapped.next() else {
                        continue;
                    };
                    let was = (old.reader.get(&model::place_key(from.folder.id, &mapped)))
                        .and_then(|row| row.map(|row| Place::decode(&row)).transpose());
                    let kept = match was {
                        Ok(was) => was.is_none_or(|was| keeps(&was, &now)),
                        Err(error) if error.kind == crate::Kind::Damaged => {
                            now.seen
                                && now.served.is_some()
                                && now.serves_earlier().is_none()
                                && now.recognition.waiting == 0
                        }
                        Err(error) => return Err(error),
                    };
                    if !kept {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }
}
