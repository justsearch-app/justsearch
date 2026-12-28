//! Consent, resumed downloads, and publication after the offline probe.
mod curl;
#[cfg(test)]
mod tests;

use super::{
    Consent, Entry, FORM, InputFile, ModelCheck, ModelLock, ModelStatus, Note, Phase, Places,
    Stamp, at, check_model_directory, check_parents, check_place, ensure_place, file_metadata,
    matches_pin, open_regular, owned, physical_metadata, plant, probe_failed, read_json,
    refuse_newer_notes, shown, unchanged, verify_files, write_note, write_note_to,
};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::{self, Read, Seek},
    path::{Path, PathBuf},
};

const RESERVE: u64 = 512 * 1024 * 1024;
type FetchResult<T> = Result<T, ModelCheck>;

/// The curl this computer has, in an absolute folder on PATH.
pub fn curl() -> Option<PathBuf> {
    curl::find()
}

/// Ends the download this program is at. Its curl ends too, and what was loaded stays.
pub fn stop_download() {
    curl::stop();
}

/// Whether this is a plain https address at one of these hosts, as a redirect has to be.
pub fn allowed(address: &str, hosts: &[&str]) -> bool {
    let hosts: Vec<_> = hosts.iter().map(|&host| host.to_owned()).collect();
    curl::allow(address, &hosts).is_ok()
}

pub(super) fn run(
    places: &Places,
    entry: &Entry,
    agreed_digest: &str,
    probe: impl FnOnce(&Path) -> Result<(), String>,
) -> ModelCheck {
    run_with(
        places,
        entry,
        agreed_digest,
        jsr_sys::available_space,
        curl::find,
        probe,
    )
}

fn run_with(
    places: &Places,
    entry: &Entry,
    agreed_digest: &str,
    space: impl Fn(&Path) -> io::Result<u64>,
    tool: impl Fn() -> Option<PathBuf>,
    probe: impl FnOnce(&Path) -> Result<(), String>,
) -> ModelCheck {
    let result = (|| {
        if agreed_digest != entry.digest && !plant("fetch-without-consent") {
            return Err(ModelCheck::refused("To fetch this entry, give --agree."));
        }
        check_place(places).map_err(refused)?;
        refuse_newer_notes(&places.models, entry).map_err(refused)?;
        ensure_place(places).map_err(refused)?;
        let place = &places.models;
        check_model_directory(place).map_err(refused)?;
        let _held = match entry.take_lock(place) {
            Ok(file) => Some(file),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if !plant("fetch-ignores-lock") {
                    return Err(ModelCheck::failed(
                        3,
                        format!("another fetch or check of {} is working", entry.name),
                    ));
                }
                None
            }
            Err(error) => return Err(refused(error)),
        };
        refuse_newer_notes(place, entry).map_err(refused)?;
        record_consent(place, entry).map_err(refused)?;

        for (spec, target) in entry.files(place) {
            check_parents(place, &target, true).map_err(refused)?;
            physical_metadata(&target, false).map_err(refused)?;
            let partial = entry.partial(spec, &target);
            partial_metadata(&partial).map_err(refused)?;
            if entry.language() {
                remove_superseded_partials(spec, &target, &partial).map_err(refused)?;
            }
        }
        let stage = Stage(entry.folder(place).join(format!(".{}-probe", entry.name)));
        stage.clear(place, entry).map_err(refused)?;
        let note = read_json::<Note>(&entry.note(place)).ok().flatten();
        if let Some(Note {
            form: FORM,
            digest,
            result: Phase::Usable { files },
        }) = &note
            && digest == &entry.digest
            && unchanged(place, entry, files).is_ok()
        {
            entry.remove_old(place);
            return Ok("already there");
        }

        // Keep a previous revision's admission visible until the replacement passes its probe.
        let phase_path = if note
            .as_ref()
            .is_some_and(|note| note.usable_revision_before(entry))
        {
            entry.fetch_note(place)
        } else {
            entry.note(place)
        };
        write_note_to(place, entry, &phase_path, Phase::Fetching).map_err(refused)?;
        match fetch_files(place, entry, &phase_path, &stage, &space, &tool, probe) {
            Ok((outcome, files)) => {
                write_note(place, entry, Phase::Usable { files }).map_err(after_request)?;
                if phase_path != entry.note(place) {
                    let _ = owned::remove_entry(&phase_path);
                }
                entry.remove_old(place);
                Ok(outcome)
            }
            Err(error) => {
                let why = error.status.why.as_deref().unwrap_or_default();
                if let Err(note_error) =
                    write_note_to(place, entry, &phase_path, Phase::Failed { why: why.into() })
                {
                    return Err(ModelCheck::failed(
                        error.exit_code,
                        format!("{why}\n{note_error}"),
                    ));
                }
                Err(error)
            }
        }
    })();
    result.map_or_else(
        |error| error,
        |state| ModelCheck {
            status: ModelStatus::new(state),
            exit_code: 0,
        },
    )
}

fn remove_superseded_partials(spec: &InputFile, target: &Path, current: &Path) -> io::Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("model file has no folder"))?;
    let prefix = format!("{}.", spec.name);
    for item in fs::read_dir(parent).map_err(|e| at(parent, e))? {
        let item = item.map_err(|e| at(parent, e))?;
        let name = item.file_name();
        let revision = name
            .to_str()
            .and_then(|name| name.strip_prefix(&prefix)?.strip_suffix(".part"));
        let path = item.path();
        if revision.is_some_and(|rev| rev.len() == 8 && rev.bytes().all(|b| b.is_ascii_hexdigit()))
            && path != current
            && partial_metadata(&path)?.is_some()
        {
            owned::remove_entry(&path).map_err(|e| at(&path, e))?;
        }
    }
    Ok(())
}

fn record_consent(place: &Path, entry: &Entry) -> io::Result<()> {
    let lock = place.join("agreed.lock");
    physical_metadata(&lock, false)?;
    let _held = ModelLock(owned::lock(&lock, true).map_err(|e| at(&lock, e))?);
    let path = place.join("agreed.json");
    let mut consent = read_json::<Consent>(&path)?.unwrap_or_else(|| Consent {
        form: FORM,
        agreed: BTreeMap::new(),
    });
    if consent.form != FORM {
        return Err(at(&path, io::Error::other("unknown consent form")));
    }
    if consent.agreed.get(&entry.name) != Some(&entry.digest) {
        consent
            .agreed
            .insert(entry.name.clone(), entry.digest.clone());
        owned::replace(&path, &serde_json::to_vec(&consent)?).map_err(|e| at(&path, e))?;
    }
    Ok(())
}

struct Stage(PathBuf);

impl Stage {
    fn clear(&self, place: &Path, entry: &Entry) -> io::Result<()> {
        if physical_metadata(&self.0, true)?.is_none() {
            return Ok(());
        }
        // Only remove the paths that a previous probe of this entry could have created.
        let mut dirs = std::collections::BTreeSet::new();
        for spec in &entry.files {
            let path = self.0.join(&spec.name);
            if file_metadata(place, &path)?.is_some() {
                owned::remove_entry(&path).map_err(|e| at(&path, e))?;
            }
            dirs.extend(
                path.ancestors()
                    .skip(1)
                    .take_while(|dir| *dir != self.0)
                    .map(Path::to_owned),
            );
        }
        for dir in dirs.into_iter().rev().chain([self.0.clone()]) {
            if physical_metadata(&dir, true)?.is_some() {
                owned::remove_empty_folder(&dir).map_err(|e| at(&dir, e))?;
            }
        }
        Ok(())
    }
}

fn fetch_files(
    place: &Path,
    entry: &Entry,
    phase_path: &Path,
    stage: &Stage,
    space: &impl Fn(&Path) -> io::Result<u64>,
    tool: &impl Fn() -> Option<PathBuf>,
    probe: impl FnOnce(&Path) -> Result<(), String>,
) -> FetchResult<(&'static str, Vec<Stamp>)> {
    let result = (|| {
        let mut changed = Vec::new();
        let mut staged = Vec::new();
        let mut unchanged = Vec::new();
        for (spec, target) in entry.files(place) {
            if let Some(metadata) = file_metadata(place, &target).map_err(refused)?
                && metadata.len() == spec.size
                && matches_pin(&mut open_regular(&target).map_err(refused)?, spec)
                    .map_err(|e| refused(at(&target, e)))?
            {
                unchanged.push((spec, target));
                continue;
            }
            let part = entry.partial(spec, &target);
            curl::download(place, entry, spec, &part, space, tool)?;
            if changed.is_empty() {
                owned::make_folder(&stage.0).map_err(|e| after_request(at(&stage.0, e)))?;
            }
            partial_metadata(&part).map_err(after_request)?;
            let source = owned::open_write(&part, true).map_err(|e| placement_error(&part, e))?;
            source.sync_all().map_err(|e| placement_error(&part, e))?;
            let snapshot = stage.0.join(&spec.name);
            let Some(sealed) = copy_pinned(place, &snapshot, source, spec, space)? else {
                remove_partial(&part).map_err(after_request)?;
                return Err(wrong(&part, "SHA-256 or size"));
            };
            staged.push((snapshot.clone(), sealed));
            changed.push((target, part, snapshot));
        }
        write_note_to(place, entry, phase_path, Phase::Checking).map_err(after_request)?;
        if changed.is_empty() {
            return verify_files(place, entry, probe).map(|files| ("already there", files));
        }
        for (spec, target) in unchanged {
            let source = open_regular(&target).map_err(after_request)?;
            let snapshot = stage.0.join(&spec.name);
            let Some(sealed) = copy_pinned(place, &snapshot, source, spec, space)? else {
                return Err(wrong(&target, "SHA-256 or size"));
            };
            staged.push((snapshot, sealed));
        }
        if !plant("fetch-publishes-wrong-file") {
            probe(&stage.0).map_err(probe_failed)?;
        }
        for (snapshot, sealed) in &staged {
            if !file_metadata(place, snapshot)
                .map_err(after_request)?
                .is_some_and(|current| {
                    current.len() == sealed.len()
                        && jsr_sys::file_stamp(&current) == jsr_sys::file_stamp(sealed)
                })
            {
                return Err(ModelCheck::failed(
                    13,
                    format!("{} changed during the probe", shown(snapshot)),
                ));
            }
        }
        for (target, part, snapshot) in &changed {
            check_parents(place, target, false).map_err(after_request)?;
            physical_metadata(target, false).map_err(after_request)?;
            partial_metadata(part).map_err(after_request)?;
            #[cfg(windows)]
            // Check delete sharing on the original partial as well as flush access.
            let _partial = owned::open_write(part, true).map_err(|e| placement_error(part, e))?;
            owned::rename(snapshot, target).map_err(|e| placement_error(target, e))?;
            remove_partial(part).map_err(after_request)?;
            if let Some(parent) = target.parent() {
                jsr_sys::flush_directory(parent).map_err(|e| after_request(at(parent, e)))?;
            }
        }
        if plant("fetch-publishes-wrong-file") {
            return Ok(("fetched", Vec::new()));
        }
        verify_files(place, entry, |_| Ok(())).map(|files| ("fetched", files))
    })();
    let cleanup = stage.clear(place, entry);
    result.and_then(|outcome| {
        cleanup.map_err(after_request)?;
        Ok(outcome)
    })
}

fn copy_pinned(
    place: &Path,
    snapshot: &Path,
    source: File,
    spec: &InputFile,
    space: &impl Fn(&Path) -> io::Result<u64>,
) -> FetchResult<Option<Metadata>> {
    check_parents(place, snapshot, true).map_err(after_request)?;
    require_room(place, spec.size, space).map_err(after_request)?;
    let mut copy = owned::create(snapshot).map_err(|e| after_request(at(snapshot, e)))?;
    // A curl left behind by a dead fetch could still have the partial open. Only
    // this private copy can be published, and only its bytes are judged by the probe.
    io::copy(&mut source.take(spec.size + 1), &mut copy)
        .map_err(|e| after_request(at(snapshot, e)))?;
    copy.rewind().map_err(|e| after_request(at(snapshot, e)))?;
    let valid = matches_pin(&mut copy, spec).map_err(|e| after_request(at(snapshot, e)))?;
    if valid || plant("fetch-publishes-wrong-file") {
        copy.sync_all()
            .map_err(|e| after_request(at(snapshot, e)))?;
        // Windows can defer the final write time until the writing handle closes.
        drop(copy);
        let metadata = file_metadata(place, snapshot)
            .map_err(after_request)?
            .ok_or_else(|| ModelCheck::failed(13, format!("{} disappeared", shown(snapshot))))?;
        Ok(Some(metadata))
    } else {
        Ok(None)
    }
}

fn partial_metadata(path: &Path) -> io::Result<Option<Metadata>> {
    let metadata = if plant("fetch-follows-partial-link") {
        match fs::metadata(path) {
            Ok(metadata) => Some(metadata),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(at(path, e)),
        }
    } else {
        physical_metadata(path, false)?
    };
    #[cfg(unix)]
    if metadata
        .as_ref()
        .is_some_and(|m| std::os::unix::fs::MetadataExt::nlink(m) != 1)
    {
        return Err(at(path, io::Error::other("partial file has another name")));
    }
    Ok(metadata)
}

fn prepare_partial(path: &Path) -> io::Result<()> {
    let file = if plant("fetch-follows-partial-link")
        && fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink())
    {
        return Ok(());
    } else if partial_metadata(path)?.is_some() {
        owned::open_write(path, false)
    } else {
        owned::create(path)
    }
    .map_err(|e| at(path, e))?;
    partial_metadata(path)?;
    if !jsr_sys::same_file(&file, path).map_err(|e| at(path, e))? {
        return Err(at(
            path,
            io::Error::other("partial file changed while opening"),
        ));
    }
    Ok(())
}

fn remove_partial(path: &Path) -> io::Result<()> {
    partial_metadata(path)?;
    owned::remove_entry(path).map_err(|e| at(path, e))
}

fn require_room(
    place: &Path,
    bytes: u64,
    space: &impl Fn(&Path) -> io::Result<u64>,
) -> io::Result<()> {
    let need = bytes.saturating_add(RESERVE);
    let free = space(place).map_err(|e| at(place, e))?;
    if free < need && !plant("fetch-ignores-free-space") {
        return Err(at(
            place,
            io::Error::other(format!(
                "need {need} bytes free (including the 512 MiB reserve), have {free} bytes free"
            )),
        ));
    }
    Ok(())
}

fn refused(error: io::Error) -> ModelCheck {
    ModelCheck::refused(error.to_string())
}

fn after_request(error: io::Error) -> ModelCheck {
    ModelCheck::failed(11, error.to_string())
}

fn placement_error(path: &Path, error: io::Error) -> ModelCheck {
    if cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33)) {
        ModelCheck::failed(
            16,
            format!(
                "fetched, not put in place: held by another program ({})",
                at(path, error)
            ),
        )
    } else {
        after_request(at(path, error))
    }
}

fn wrong(path: &Path, what: &str) -> ModelCheck {
    ModelCheck::failed(13, format!("{}: wrong {what}. Fetch again", shown(path)))
}
