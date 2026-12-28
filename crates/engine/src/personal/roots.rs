//! Translate retained file names between the old and current working roots.
use super::super::name_words;
use super::*;
use crate::{Error, Kind, Place, damage, identity::Observation, model, word_error};
use jsr_settings::follow_path;
use jsr_sys::{names_equal, path_within};

pub(crate) struct Projection<'a> {
    pub(crate) choice: &'a WorkingFolder<'a>,
    from: Vec<Vec<u8>>,
    to: Vec<Vec<u8>>,
}

fn components_after(path: &Path, root: &Path) -> Vec<Vec<u8>> {
    path.components()
        .skip(root.components().count())
        .map(|part| part.as_os_str().as_encoded_bytes().to_vec())
        .collect()
}

pub(crate) fn projections<'a>(
    path: &Path,
    working: &'a [WorkingFolder<'a>],
    places: &Places,
) -> Result<Vec<Projection<'a>>> {
    if let Some(choice) = working
        .iter()
        .find(|f| choice_bytes(f.path) == choice_bytes(path))
    {
        return Ok(if allowed(choice, places)? {
            vec![Projection {
                choice,
                from: Vec::new(),
                to: Vec::new(),
            }]
        } else {
            Vec::new()
        });
    }
    if plant("personal-drops-rebased-roots") {
        return Ok(Vec::new());
    }
    let (old, _) = follow_path(path);
    let mut mapped = Vec::new();
    for choice in working {
        if let Some(projection) = Projection::between(&old, choice)
            && allowed(choice, places)?
        {
            mapped.push(projection);
        }
    }
    Ok(mapped)
}

fn allowed(choice: &WorkingFolder<'_>, places: &Places) -> io::Result<bool> {
    if let Some(real) = &choice.resolved {
        Ok(!in_place(places, choice.path, real)?)
    } else {
        Ok(!places.contains(choice.path) && !places.contains(choice.followed()))
    }
}

fn parts(relative: &[u8]) -> Result<Vec<&[u8]>> {
    let parts: Vec<_> = relative.split(|&byte| byte == b'/').collect();
    if parts.iter().any(|p| {
        p.is_empty()
            || matches!(*p, b"." | b"..")
            || p.contains(&0)
            || cfg!(windows) && (p.contains(&b'\\') || p.contains(&b':'))
    }) {
        return Err(damage("invalid relative path in retained file list"));
    }
    Ok(parts)
}

impl<'choice> Projection<'choice> {
    pub(crate) fn between(old: &Path, choice: &'choice WorkingFolder<'choice>) -> Option<Self> {
        let new = choice.followed();
        let (from, to) = if path_within(old, new) {
            (Vec::new(), components_after(old, new))
        } else if path_within(new, old) {
            (components_after(new, old), Vec::new())
        } else {
            return None;
        };
        Some(Self { choice, from, to })
    }

    pub(crate) fn file(&self, relative: &[u8]) -> Result<Option<Vec<u8>>> {
        let parts = parts(relative)?;
        let Some(parts) = self.translate(&parts) else {
            return Ok(None);
        };
        // A file at the chosen directory's name belongs to an enclosing
        // root. Unlike a mount observation, it cannot name the root itself.
        if parts.is_empty() && !plant("personal-projects-directory-as-file") {
            return Ok(None);
        }
        if self.choice.excludes_recorded(&parts) {
            return Ok(None);
        }
        Ok(Some(parts.join(&b'/')))
    }

    fn translate<'a>(&'a self, parts: &[&'a [u8]]) -> Option<Vec<&'a [u8]>> {
        if parts.len() < self.from.len()
            || !parts
                .iter()
                .zip(&self.from)
                .all(|(part, prefix)| names_equal(part, prefix))
        {
            return None;
        }
        Some(
            self.to
                .iter()
                .map(Vec::as_slice)
                .chain(parts[self.from.len()..].iter().copied())
                .collect(),
        )
    }

    /// Keep a child's filesystem observation when it becomes part of a larger
    /// working root, or recover it from the containing root's observations.
    fn observe(
        &self,
        old: &Observation,
        current: Option<Observation>,
    ) -> Result<Option<Observation>> {
        let real = self.choice.followed();
        let mut next = current.unwrap_or_else(|| Observation {
            chosen: self.choice.path.to_owned(),
            root: Location {
                real: real.to_owned(),
                identity: "unknown".into(),
            },
            mounts: BTreeMap::new(),
        });
        if !jsr_settings::same_path(&next.root.real, real) {
            return Ok(None);
        }
        let mut old_location = old.root.clone();
        let child_real = append(real, &self.to.iter().map(Vec::as_slice).collect::<Vec<_>>())?;
        let expected = append(
            &old.root.real,
            &self.from.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        )?;
        if !jsr_settings::same_path(&expected, &child_real) {
            // The chosen name now points elsewhere. The previous location does
            // not prove an absence under the new spelling.
            return Ok(None);
        }
        if !self.from.is_empty() {
            if let Some(mount) = old
                .mounts
                .values()
                .filter(|m| path_within(&expected, &m.real))
                .max_by_key(|m| m.real.components().count())
            {
                old_location.identity.clone_from(&mount.identity);
            }
            old_location.real = expected;
        }
        if self.to.is_empty() {
            if next.root.identity == "unknown" {
                next.root.identity = old_location.identity;
            }
        } else {
            old_location.real = child_real;
            let relative = self
                .to
                .iter()
                .map(Vec::as_slice)
                .collect::<Vec<_>>()
                .join(&b'/');
            next.mounts.entry(relative).or_insert(old_location);
        }
        for (relative, location) in &old.mounts {
            let parts = parts(relative)?;
            if let Some(parts) = self.translate(&parts)
                && !parts.is_empty()
            {
                let mut location = location.clone();
                location.real = append(real, &parts)?;
                next.mounts.entry(parts.join(&b'/')).or_insert(location);
            }
        }
        Ok(Some(next))
    }
}

fn append(root: &Path, parts: &[&[u8]]) -> io::Result<PathBuf> {
    let mut path = root.to_owned();
    for part in parts {
        path.push(jsr_sys::os_string(part)?);
    }
    Ok(path)
}

/// What a moved place still has in its kept records.
enum Moved {
    Missing,
    Words,
    WordsAndVectors(Vec<Vec<u8>>),
}

struct Kept<'a>(&'a Engine);

impl jsr_meaning::Records for Kept<'_> {
    type Error = Error;

    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if let Some(record) = self.0.scan_records.get(key) {
            return Ok(Some(record.clone()));
        }
        self.0.writer.reader().record(key)
    }
}

impl Engine {
    pub(crate) fn project_observation(
        &mut self,
        projection: &Projection<'_>,
        bytes: &[u8],
        origin: &Folder,
        target: &Folder,
        staged: &mut BTreeMap<u64, Observation>,
    ) -> Result<()> {
        let (old, at) = Observation::decode_at(bytes)?;
        if choice_bytes(&old.chosen) != choice_bytes(&os_path(&origin.path)?) {
            return Ok(());
        }
        let key = identity::key(target.id);
        let committed = self.writer.reader().get(&key)?;
        let current = if let Some(observation) = staged.get(&target.id) {
            Some(observation.clone())
        } else {
            committed.as_deref().map(Observation::decode).transpose()?
        };
        if let Some(observation) = projection.observe(&old, current)? {
            self.writer.put(&key, &observation.encode(at))?;
            self.dirty = true;
            staged.insert(target.id, observation);
        }
        Ok(())
    }

    /// Move the current rows before a walk can decide which files are absent. A published
    /// portion changes both place keys together, so a restart can never leave two searchable
    /// copies of a file.
    pub fn reconcile_working_roots(
        &mut self,
        working: &[WorkingFolder<'_>],
        places: &Places,
        out: &mut dyn Write,
    ) -> Result<bool> {
        let recorded = folders(self.writer.reader())?;
        let mut targets = Self::recorded_roots(&recorded)?;
        let mut last_id = recorded.iter().map(|f| f.id).max().unwrap_or(0);
        let mut observed = BTreeMap::new();
        for folder in &recorded {
            let path = os_path(&folder.path)?;
            if working
                .iter()
                .any(|choice| choice_bytes(choice.path) == choice_bytes(&path))
            {
                continue;
            }
            let projections = projections(&path, working, places)?;
            if projections.is_empty() {
                continue;
            }
            let observation = self.writer.reader().get(&identity::key(folder.id))?;
            let mut destinations = Vec::new();
            for projection in projections {
                let chosen = choice_bytes(projection.choice.path);
                let target = match targets.get(chosen) {
                    Some(target) => target.clone(),
                    None => {
                        last_id = last_id
                            .checked_add(1)
                            .ok_or_else(|| damage("folder number exhausted"))?;
                        let target = Folder {
                            id: last_id,
                            path: chosen.to_vec(),
                            seen: false,
                            complete: false,
                        };
                        self.folder_row(&target)?;
                        targets.insert(chosen.to_vec(), target.clone());
                        target
                    }
                };
                if let Some(bytes) = &observation {
                    self.project_observation(&projection, bytes, folder, &target, &mut observed)?;
                }
                destinations.push((projection, target));
            }
            let prefix = model::place_prefix(folder.id);
            let mut list = super::super::Page::new(prefix.clone(), model::end(&prefix));
            while let Some((key, bytes)) = list.next(self.writer.reader())? {
                if self.interrupted() {
                    self.commit(out)?;
                    return Ok(false);
                }
                let relative = model::path_bytes(&key)?;
                for (projection, target) in &destinations {
                    if let Some(relative) = projection.file(&relative)? {
                        self.move_place(&key, target, &relative, Place::decode(&bytes)?)?;
                        self.flush_walk(out)?;
                        break;
                    }
                }
            }
            self.commit(out)?;
        }
        Ok(true)
    }

    pub(crate) fn recorded_roots(recorded: &[Folder]) -> Result<BTreeMap<Vec<u8>, Folder>> {
        recorded
            .iter()
            .map(|folder| {
                Ok((
                    choice_bytes(&os_path(&folder.path)?).to_vec(),
                    folder.clone(),
                ))
            })
            .collect()
    }

    /// The records already belong to this index. Rebuild only the rows whose
    /// identity depends on the folder ID and relative name.
    fn move_place(
        &mut self,
        old_key: &[u8],
        target: &Folder,
        relative: &[u8],
        mut place: Place,
    ) -> Result<()> {
        let key = model::place_key(target.id, relative);
        if key == old_key {
            return Ok(());
        }
        if self.writer.reader().get(&key)?.is_none() {
            let old = place.clone();
            let codes = match place
                .served
                .as_mut()
                .map(|served| self.index_again(&key, served))
                .transpose()?
            {
                Some(Moved::Missing) => {
                    return Err(damage("the moved file's served text is unreadable"));
                }
                Some(Moved::Words) if old.served.as_ref().is_some_and(|s| s.meaning.is_some()) => {
                    return Err(damage("the moved file's served vectors are unreadable"));
                }
                Some(Moved::WordsAndVectors(codes)) => Some(codes),
                _ => None,
            };
            if let Some(at) = Self::last_check(self.writer.reader(), old_key)? {
                self.set_last_check(&key, at)?;
            }
            let codes = codes.filter(|_| !plant("roots-move-without-vectors"));
            self.put(&key, None, Some(&place), None, codes.as_deref())?;
            return self.remove(old_key, &old);
        }
        self.remove(old_key, &place)
    }

    /// The words and codes of a served version under its new name, from the kept records.
    fn index_again(&mut self, key: &[u8], served: &mut crate::Served) -> Result<Moved> {
        let Some(bytes) = jsr_meaning::Records::bytes(&Kept(self), &served.record)? else {
            return Ok(Moved::Missing);
        };
        let record = jsr_record::Record::read(&bytes, bytes.len(), Some(&served.record))?;
        let Ok(text) = record.text() else {
            return Ok(Moved::Missing);
        };
        if !record.known()
            || record.fingerprint != served.fingerprint.as_slice()
            || record.kind == "vectors"
        {
            return Ok(Moved::Missing);
        }
        let path = model::path_bytes(key)?;
        let path = String::from_utf8_lossy(&path);
        let fields = [name_words(&path), text.unwrap_or("")];
        let map = record
            .parts
            .iter()
            .find(|p| p.name == crate::messages::PART)
            .and_then(|p| std::str::from_utf8(p.bytes).ok());
        self.staged_bytes += fields[1].len();
        served.lengths = self
            .docs
            .push(
                model::identity(key)?,
                crate::run::field_words(),
                |field, emit| {
                    crate::run::body_words(field, fields[field], map, emit);
                },
            )
            .map_err(word_error)?;
        let mut codes = Vec::new();
        if let Some(state) = &served.meaning {
            let result = jsr_meaning::inspect_groups(
                &Kept(self),
                &served.meaning_version()?,
                state,
                |_, _, record, vectors| {
                    let passages = vectors.vectors.as_chunks::<{ jsr_meaning::DIMENSIONS }>().0;
                    codes.push(jsr_meaning::code::group_value(record, passages)?);
                    Ok(())
                },
            );
            match result {
                Ok(()) => return Ok(Moved::WordsAndVectors(codes)),
                Err(jsr_meaning::Error::Ledger(error)) if error.kind != Kind::Damaged => {
                    return Err(error);
                }
                Err(_) => {
                    served.meaning = None;
                    served.meaning_last_try = None;
                }
            }
        }
        Ok(Moved::Words)
    }
}
