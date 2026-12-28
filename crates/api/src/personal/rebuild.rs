//! Preparing another personal index does not grant permission to publish it.
//! The live registry is the one publication point. The old index stays here; `forgetting` removes
//! it once the new one has worked for a week.
use super::{Registry, check_compatibility, no_index};
use jsr_engine::{Error, Index, Kind, Result, plant};
use jsr_settings::{Settings, Work, WorkingFolder, path_fields};
use jsr_store::{Options, Writer, disk::RealDisk};
use jsr_sys::{PlaceKind, Places, owned};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

const RESERVATION: &str = "rebuild-stage.json";
fn refused(message: &str) -> Error {
    Error::new(Kind::Refused, message)
}
// A long rebuild must keep writing to the directory it actually identified.
// Linux uses a held directory path. On Windows, hold the physical directory
// without delete sharing so its name cannot be replaced until the handle closes.
struct Directory {
    _handle: fs::File,
    path: PathBuf,
}
impl Directory {
    #[cfg(target_os = "linux")]
    fn open(path: &Path) -> Result<Self> {
        let (handle, path) = jsr_sys::open_bound_directory(path)?;
        Ok(Self {
            _handle: handle,
            path,
        })
    }
    #[cfg(windows)]
    fn open(path: &Path) -> Result<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        const BACKUP: u32 = 0x0200_0000;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .custom_flags(BACKUP | OPEN_REPARSE_POINT)
            .open(path)?;
        if !super::state::physical_directory(&handle.metadata()?) {
            return Err(refused(
                "Expected a physical index directory. Nothing was switched.",
            ));
        }
        Ok(Self {
            _handle: handle,
            path: path.into(),
        })
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    fn open(_: &Path) -> Result<Self> {
        Err(refused(
            "This system cannot keep the rebuild directory open safely. Your current index still answers.",
        ))
    }
}
pub struct Target {
    child: Directory,
    _parent: Directory,
}
impl Target {
    fn open(parent: Directory, actual: &Path) -> Result<Self> {
        let name = actual
            .file_name()
            .ok_or_else(|| refused("Missing index name."))?;
        let child = Directory::open(&parent.path.join(name))?;
        Ok(Self {
            child,
            _parent: parent,
        })
    }
    pub fn path(&self) -> &Path {
        &self.child.path
    }
    fn id(&self) -> Result<String> {
        let stamp = RealDisk::new(self.path()).marker_stamp()?.ok_or_else(|| {
            refused("The reserved index marker is missing; the current index was kept.")
        })?;
        Ok(jsr_engine::hex(&stamp))
    }
}
fn target(path: &Path) -> Result<Target> {
    let parent = path
        .parent()
        .ok_or_else(|| refused("Missing index directory."))?;
    Target::open(Directory::open(parent)?, path)
}
fn identity(path: &Path) -> Result<String> {
    target(path)?.id()
}
fn settings_identity(places: &Places) -> Result<String> {
    Ok(jsr_engine::hex(&Sha256::digest(owned::read(
        &places.settings.join("settings.json"),
    )?)))
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    form: u8,
    from: u64,
    to: u64,
    from_id: String,
    to_id: String,
    settings: String,
}
fn load(places: &Places) -> Result<Option<Stage>> {
    let path = places.run.join(RESERVATION);
    match jsr_sys::met::noted(fs::symlink_metadata(&path)) {
        Ok(meta) if !meta.is_file() || meta.len() > 4096 => {
            return Err(refused(
                "The saved rebuild reservation is not a small regular file. The current index was kept.",
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let f = owned::open_read(&path)?;
    let mut bytes = Vec::new();
    f.take(4097).read_to_end(&mut bytes)?;
    if bytes.len() > 4096 {
        return Err(refused(
            "The saved rebuild reservation is too large. Your current index was kept.",
        ));
    }
    let stage: Stage = serde_json::from_slice(&bytes).map_err(|_| {
        refused("The saved rebuild reservation could not be read. The current index was kept.")
    })?;
    if stage.form != 1
        || stage.from == 0
        || stage.to <= stage.from
        || stage.from_id.is_empty()
        || stage.to_id.is_empty()
        || stage.settings.len() != 64
    {
        return Err(refused(
            "The saved rebuild reservation is not recognized. The current index was kept.",
        ));
    }
    Ok(Some(stage))
}

/// A personal run never chooses a staging path from command-line text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Check,
    /// Nothing is read: only what the person asked to forget goes.
    Forget,
    Recover,
    Again(Option<u64>),
}
impl Mode {
    pub fn again(self) -> bool {
        matches!(self, Self::Again(_))
    }
    pub fn help(self) -> &'static str {
        if self == Self::Check {
            "run"
        } else {
            "rebuild"
        }
    }
    pub fn command(
        args: &[std::ffi::OsString],
    ) -> Result<(Self, std::borrow::Cow<'_, [std::ffi::OsString]>)> {
        use std::{borrow::Cow, ffi::OsString};
        if !args.iter().any(|a| a == "--keep-serving") {
            return Ok((Self::Recover, Cow::Borrowed(args)));
        }
        let mut rest = Vec::<OsString>::new();
        let mut seen = None;
        let mut explicit = false;
        for a in args {
            if a == "--keep-serving" {
                if explicit {
                    return Err(refused("Choose the rebuild once."));
                }
                explicit = true;
            } else if let Some(number) = a.to_str().and_then(|n| n.strip_prefix("--saved-choices="))
            {
                if seen.is_some() {
                    return Err(refused("Expected one saved folder revision."));
                }
                seen = Some(
                    number
                        .parse::<u64>()
                        .map_err(|_| refused("Invalid saved folder revision."))?,
                );
            } else {
                rest.push(a.clone());
            }
        }
        Ok((Self::Again(seen), Cow::Owned(rest)))
    }
}
/// Increasing measurable coverage, not just another journal/commit number.
/// It is the only signal the window uses to continue an unfinished slice.
fn progress(index: &Index) -> [u64; 4] {
    let s = &index.summary;
    [
        s.places,
        s.documents,
        s.recognition.recognized,
        s.meaning
            .values()
            .map(|m| m.passages)
            .fold(0u64, u64::saturating_add),
    ]
}
#[derive(Default)]
pub struct Pass {
    pub note: Option<&'static str>,
    again: bool,
}
pub struct Build {
    stage: Stage,
    target: Target,
    prior: [u64; 4],
}
impl Pass {
    pub fn open(
        &mut self,
        mode: Mode,
        places: &Places,
        settings: &Settings,
    ) -> Result<Option<Build>> {
        let Mode::Again(expected) = mode else {
            return Ok(None);
        };
        self.note = Some("The new index was not finished. Your current index still answers.");
        let stage = Stage::reserve(places, settings, expected)?;
        let target = stage.writing_target(places)?;
        let prior = progress(&Index::open_personal(target.path())?);
        Ok(Some(Build {
            stage,
            target,
            prior,
        }))
    }
    pub fn outcome(&self, published: bool) -> (&'static str, u8) {
        if published {
            ("done", 0)
        } else if self.again {
            ("slice-over", 4)
        } else {
            ("nothing-to-do", 5)
        }
    }
    pub fn journal(&self, published: bool) -> String {
        let result = if published {
            "published"
        } else if self.again {
            "incomplete"
        } else {
            "kept"
        };
        let mut value = format!(" rebuild={result}");
        if let Some(note) = self.note {
            value.push_str(&format!(" rebuild_note={}", serde_json::json!(note)));
        }
        value
    }
}
impl Build {
    pub fn path(&self) -> &Path {
        self.target.path()
    }
    pub fn finish(
        self,
        pass: &mut Pass,
        places: &Places,
        working: &[WorkingFolder<'_>],
        stopped: Option<jsr_engine::SliceEnd>,
    ) -> Result<Option<&'static str>> {
        if stopped == Some(jsr_engine::SliceEnd::SettingsChanged) {
            pass.note = Some("The folder choices changed. Your previous index still answers.");
            return Ok(None);
        }
        let outcome = if stopped.is_none() {
            self.stage.publish(places, working)?
        } else {
            Some("The reading pass reached its time limit. Your current index still answers.")
        };
        if let Some(note) = outcome {
            let after = progress(&Index::open_personal(self.target.path())?);
            pass.again = (stopped.is_some() || note == CATCHING_UP)
                && after.iter().zip(self.prior).any(|(a, b)| *a > b);
            pass.note = Some(note);
            Ok(None)
        } else {
            pass.note = None;
            Ok(Some("requested rebuild; previous index kept"))
        }
    }
}
const CATCHING_UP: &str =
    "The new index has not caught up with the current readings. Your current index still answers.";

/// What was reserved, unless its index is gone.
fn reserved(places: &Places) -> Result<Option<Stage>> {
    let stage = load(places)?;
    Ok(stage.filter(|stage| {
        plant("rebuild-waits-for-an-index-that-went")
            || !fs::symlink_metadata(stage.path(places))
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    }))
}

/// For display only. Launch and publication check every identity again under the run lock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reservation {
    pub can_continue: bool,
    pub already_published: bool,
}
pub fn status(places: &Places) -> Result<Reservation> {
    if !places.run.exists() {
        return Ok(Reservation::default());
    }
    owned::check(&places.run, PlaceKind::Run)?;
    let Some(s) = reserved(places)? else {
        return Ok(Reservation::default());
    };
    let registry = Registry::read(places)?.ok_or_else(no_index)?;
    let entry = registry.entry()?;
    Ok(Reservation {
        can_continue: entry.number == s.from
            && identity(&entry.path()?)? == s.from_id
            && s.settings == settings_identity(places)?
            && s.matches_target(places)?,
        already_published: entry.number == s.to && identity(&entry.path()?)? == s.to_id,
    })
}
/// The index a rebuild still fills, which its next slice goes on with.
pub(super) fn being_filled(places: &Places) -> Result<Option<u64>> {
    if !status(places)?.can_continue {
        return Ok(None);
    }
    Ok(load(places)?.map(|stage| stage.to))
}
/// What the answer of `status` rests on beside the registry, the settings and the index in use.
pub(super) fn rests_on(places: &Places) -> Vec<PathBuf> {
    let mut all = vec![places.run.join(RESERVATION)];
    if let Ok(Some(stage)) = load(places) {
        let target = stage.path(places);
        all.extend([target.join(jsr_store::MARKER_NAME), target]);
    }
    all
}
impl Stage {
    pub fn path(&self, places: &Places) -> PathBuf {
        places.index(self.to)
    }
    pub fn writing_target(&self, places: &Places) -> Result<Target> {
        let directory = target(&self.path(places))?;
        if directory.id()? != self.to_id {
            return Err(refused(
                "The reserved rebuild index changed. It was not opened for writing.",
            ));
        }
        Ok(directory)
    }
    fn matches_target(&self, places: &Places) -> Result<bool> {
        Ok(identity(&self.path(places))? == self.to_id)
    }
    /// Called only from the personal runner, with its normal exclusive run
    /// lock held. Reserve a fresh, empty direct child, not an arbitrary path.
    fn reserve(places: &Places, settings: &Settings, expected: Option<u64>) -> Result<Self> {
        owned::check(&places.run, PlaceKind::Run)?;
        owned::check(&places.data, PlaceKind::Data)?;
        owned::check(&places.settings, PlaceKind::Settings)?;
        if settings.work == Work::Paused || settings.folders.is_empty() {
            return Err(refused(
                "Choose folders and resume folder checks before rebuilding.",
            ));
        }
        let registry = Registry::read(places)?.ok_or_else(no_index)?;
        let base = registry.entry()?;
        let live = base.path()?;
        let from_id = identity(&live)?;
        let initial = Index::open_personal(&live)?;
        if initial.reader.commit_number() == 0 {
            return Err(refused(
                "Check your folders to build the first index before building it again.",
            ));
        }
        let settings = {
            let _guard = owned::lock(&places.settings.join("settings-lock"), true)?;
            let now = Settings::read_for_run(places)?;
            if now.change != settings.change || expected.is_some_and(|n| now.change != Some(n)) {
                return Err(refused(
                    "Saved folder choices changed. Open Settings again before reading everything again.",
                ));
            }
            settings_identity(places)?
        };
        let old = reserved(places)?;
        if old.is_none() {
            // Its index went as one nobody went on with. The next may get the same number.
            owned::remove_entry(&places.run.join(RESERVATION))?;
        }
        if let Some(old) = old {
            if !old.matches_target(places)? {
                return Err(refused(
                    "The reserved rebuild index changed. It was not opened for writing.",
                ));
            }
            if old.from == base.number && old.from_id == from_id && old.settings == settings {
                return Ok(old);
            }
            // Different saved choices or an already-published stage: leave its
            // files intact. A new explicit request starts with an empty slot.
        }
        let mut to = base.number;
        let parent = Directory::open(&places.data)?;
        let target = loop {
            to = to
                .checked_add(1)
                .ok_or_else(|| refused("No unused index slot number remains."))?;
            let path = places.index(to);
            let name = path
                .file_name()
                .ok_or_else(|| refused("Missing index name."))?;
            match owned::make_folder(&parent.path.join(name)) {
                Ok(()) => break Target::open(parent, &path)?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        // Open only the directory this call has just created. Its immutable
        // store marker binds all later writes; no receipt is placed among the user's files.
        drop(Writer::open(
            Arc::new(RealDisk::new(target.path())),
            Options::default(),
        )?);
        let stage = Self {
            form: 1,
            from: base.number,
            to,
            from_id,
            to_id: target.id()?,
            settings,
        };
        owned::replace(
            &places.run.join(RESERVATION),
            &serde_json::to_vec(&stage).map_err(io::Error::other)?,
        )?;
        Ok(stage)
    }
    /// Return a plain reason when waiting, not a fictional successful switch.
    pub fn publish(
        &self,
        places: &Places,
        working: &[WorkingFolder<'_>],
    ) -> Result<Option<&'static str>> {
        let current = Registry::read(places)?.ok_or_else(no_index)?;
        let current = current.entry()?;
        if current.number != self.from
            || identity(&current.path()?)? != self.from_id
            || !self.matches_target(places)?
        {
            return Err(refused(
                "The current or reserved index changed. Nothing was switched.",
            ));
        }
        let source = target(&current.path()?)?;
        let destination = self.writing_target(places)?;
        let old = Index::open_personal(source.path())?;
        let next = Index::open_personal(destination.path())?;
        if next.reader.commit_number() == 0
            || working.iter().filter(|w| !w.entire_excluded()).any(|w| {
                !next
                    .recorded_folder(w.path.as_os_str().as_encoded_bytes())
                    .is_some_and(|f| f.seen && f.complete)
            })
        {
            return Ok(Some(
                "Not every chosen folder could be completely checked. Your current index still answers.",
            ));
        }
        if old.summary.documents > 0 && next.summary.documents == 0 {
            return Ok(Some(
                "The new index has no searchable text yet. Your current index still answers.",
            ));
        }
        if let Some(gap) = next.missing_readings_from(&old, working)? {
            return Ok(Some(if gap.needs_more_reading() {
                CATCHING_UP
            } else {
                "Some previously searchable files are missing on an unconfirmed drive. Reconnect it and continue; your current index still answers."
            }));
        }
        if next.summary.outcomes.get("waiting").copied().unwrap_or(0) > 0 {
            return Ok(Some(CATCHING_UP));
        }
        if jsr_engine::plant("desktop-rebuild-never-releases-ready-copy") {
            return Ok(Some(
                "The new index was held back. The previous index still answers.",
            ));
        }
        next.check()?;
        super::stop("rebuild-before-publication");
        // This is the lock also taken by Edit. No folder/consent snapshot is
        // silently replaced by the one held during the long reading pass.
        let _settings = owned::lock(&places.settings.join("settings-lock"), true)?;
        let snapshot = Settings::read_for_run(places);
        check_compatibility(places, &snapshot)?;
        if snapshot?.work == Work::Paused || settings_identity(places)? != self.settings {
            return Ok(Some(
                "Your saved choices changed. The previous index still answers.",
            ));
        }
        let mut registry = Registry::read(places)?.ok_or_else(no_index)?;
        let entry = registry.indexes.first_mut().ok_or_else(no_index)?;
        if entry.number != self.from
            || identity(&entry.path()?)? != self.from_id
            || load(places)?.as_ref() != Some(self)
            || !self.matches_target(places)?
        {
            return Err(refused(
                "The rebuild no longer matches the current index. Nothing was switched.",
            ));
        }
        let target = self.path(places);
        let (field, value) = path_fields(&target);
        entry.number = self.to;
        entry.path = (field == "path").then(|| value.clone());
        entry.path_hex = (field == "path_hex").then_some(value);
        entry.version = env!("CARGO_PKG_VERSION").into();
        entry.because = Some("you asked to build the index again".into());
        entry.forms.settings = jsr_settings::FORM;
        entry.forms.engine = jsr_engine::PERSONAL_ENGINE_FORM;
        entry.forms.commit = jsr_store::COMMIT_FORM;
        entry.forms.run_table = jsr_store::RUN_FORM;
        super::forgetting::replaced(places, self.from)?;
        registry.save(places)?;
        super::stop("rebuild-after-publication");
        // The atomic switch has already succeeded. An interrupted/unavailable
        // cleanup is harmless: an already published reservation is never resumed.
        let _ = owned::remove_entry(&places.run.join(RESERVATION));
        Ok(None)
    }
}
