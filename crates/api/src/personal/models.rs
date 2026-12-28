//! The pinned catalogue and the notes shared by `models` and `state`.
mod fetch;
pub use fetch::{allowed, curl, stop_download};
#[cfg(not(windows))]
mod languages;
#[path = "models_tests.rs"]
#[cfg(test)]
mod models_tests;
mod probe;

use super::Mine;
use jsr_engine::plant;
use jsr_settings::{Settings, Switch};
use jsr_sys::{PLACE_MARKER, PlaceKind, Places, met, owned};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::UNIX_EPOCH,
};

pub(super) const READER_ENTRY: &str = "ppocr6-small";
const MEANING_ENTRY: &str = "bekko-a8m";
pub(super) const LOOK_ENTRY: &str = "embeddinggemma-2";
pub(super) const LISTEN_ENTRY: &str = "granite-speech-5";

#[derive(Debug, Serialize)]
pub struct ModelListing {
    pub place: PathBuf,
    pub models: Vec<ModelEntry>,
}

#[derive(Debug, Serialize)]
pub struct ModelEntry {
    pub name: &'static str,
    #[serde(rename = "for")]
    pub purpose: &'static str,
    pub licence: &'static str,
    pub hosts: &'static [String],
    pub size: u64,
    pub digest: &'static str,
    #[serde(flatten)]
    pub status: ModelStatus,
    pub bytes: Option<u64>,
    pub files: Vec<ModelFile>,
    pub old: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ModelFile {
    pub name: &'static str,
    pub path: PathBuf,
    pub size: u64,
    pub sha256: &'static str,
    pub url: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ModelStatus {
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl ModelStatus {
    fn new(state: &'static str) -> Self {
        Self { state, why: None }
    }

    fn because(state: &'static str, why: impl Into<String>) -> Self {
        Self {
            state,
            why: Some(why.into()),
        }
    }
}

/// The result of checking or fetching a listed model.
#[derive(Debug)]
pub struct ModelCheck {
    pub status: ModelStatus,
    pub exit_code: u8,
}

impl ModelCheck {
    fn refused(why: impl Into<String>) -> Self {
        Self::failed(1, why)
    }

    fn failed(exit_code: u8, why: impl Into<String>) -> Self {
        Self {
            status: ModelStatus::because("failed", why),
            exit_code,
        }
    }
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    #[serde(rename = "for")]
    purpose: String,
    licence: String,
    hosts: Vec<String>,
    files: Vec<InputFile>,
    total_size: u64,
    #[serde(skip)]
    digest: String,
}

#[derive(Deserialize)]
struct InputFile {
    name: String,
    size: u64,
    sha256: String,
    url: String,
}

impl Entry {
    fn named(name: &str) -> Result<&'static Self, String> {
        catalogue()
            .map_err(|error| error.to_string())?
            .iter()
            .find(|entry| entry.name == name)
            .ok_or_else(|| format!("unknown model {name:?}"))
    }

    fn language(&self) -> bool {
        self.files.len() == 1
    }

    fn folder(&self, place: &Path) -> PathBuf {
        if self.language() {
            place.join("tessdata")
        } else {
            place.join(format!("{}-{}", self.name, &self.digest[..8]))
        }
    }

    fn files(&self, place: &Path) -> impl Iterator<Item = (&InputFile, PathBuf)> {
        let folder = self.folder(place);
        self.files
            .iter()
            .map(move |file| (file, folder.join(&file.name)))
    }

    fn note(&self, place: &Path) -> PathBuf {
        place.join(format!("{}.json", self.name))
    }

    fn fetch_note(&self, place: &Path) -> PathBuf {
        place.join(format!("{}.fetch.json", self.name))
    }

    fn lock(&self, place: &Path) -> PathBuf {
        place.join(format!("{}.lock", self.name))
    }

    fn take_lock(&self, place: &Path) -> io::Result<ModelLock> {
        let path = self.lock(place);
        physical_metadata(&path, false)?;
        owned::lock(&path, false)
            .map(ModelLock)
            .map_err(|e| at(&path, e))
    }

    fn partial(&self, file: &InputFile, path: &Path) -> PathBuf {
        if self.language() {
            path.with_file_name(format!("{}.{}.part", file.name, &file.sha256[..8]))
        } else {
            let mut name = path.as_os_str().to_os_string();
            name.push(".part");
            PathBuf::from(name)
        }
    }

    /// `<name>-<the first eight digits of a digest>`, of this catalogue or another one.
    fn revision(&self, folder: &str) -> bool {
        !self.language()
            && folder
                .strip_prefix(&self.name)
                .and_then(|rest| rest.strip_prefix('-'))
                .is_some_and(|digest| {
                    digest.len() == 8 && digest.bytes().all(|b| b.is_ascii_hexdigit())
                })
    }

    /// A path in this model's folder: its files, their unfinished downloads and a probe's copy.
    fn part(&self, path: &str) -> Part {
        let probe = format!(".{}-probe", self.name);
        let path = match path.strip_prefix(&probe) {
            Some("") => return Part::Folder,
            Some(rest) => rest.strip_prefix('/').unwrap_or(path),
            None => path,
        };
        let file = path.strip_suffix(".part").map_or(path, |file| {
            let digest = file.rsplit_once('.').filter(|(_, digest)| {
                self.language()
                    && digest.len() == 8
                    && digest.bytes().all(|b| b.is_ascii_hexdigit())
            });
            digest.map_or(file, |(file, _)| file)
        });
        if self.files.iter().any(|known| known.name == file) {
            Part::File
        } else if self.files.iter().any(|known| {
            known
                .name
                .strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
        }) {
            Part::Folder
        } else {
            Part::No
        }
    }

    /// Nothing in an earlier revision's folder but what this program put there.
    fn only_ours(&self, folder: &Path, below: &str) -> bool {
        let Ok(entries) = fs::read_dir(folder) else {
            return false;
        };
        entries.into_iter().all(|entry| {
            let Ok(entry) = entry else { return false };
            let Ok(name) = entry.file_name().into_string() else {
                return false;
            };
            let path = format!("{below}{name}");
            let kind = entry.path().symlink_metadata();
            match (self.part(&path), kind) {
                (Part::File, Ok(meta)) => meta.is_file(),
                (Part::Folder, Ok(meta)) => {
                    meta.is_dir()
                        && !jsr_sys::linked(&meta)
                        && self.only_ours(&entry.path(), &format!("{path}/"))
                }
                _ => false,
            }
        })
    }

    fn old(&self, place: &Path) -> Vec<String> {
        if self.language() {
            return Vec::new();
        }
        let prefix = format!("{}-", self.name);
        let mut names: Vec<_> = fs::read_dir(place)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|item| {
                let name = item.file_name().into_string().ok()?;
                let suffix = name.strip_prefix(&prefix)?;
                (suffix.len() == 8
                    && suffix.bytes().all(|b| b.is_ascii_hexdigit())
                    && !suffix.eq_ignore_ascii_case(&self.digest[..8])
                    && physical_metadata(&item.path(), true)
                        .ok()
                        .flatten()
                        .is_some())
                .then_some(name)
            })
            .collect();
        names.sort();
        names
    }

    fn remove_old(&self, place: &Path) {
        if check_model_directory(place).is_ok() {
            for name in self.old(place) {
                // A person's own file in it keeps the whole folder.
                if !self.only_ours(&place.join(&name), "") && !plant("fetch-clears-foreign") {
                    continue;
                }
                // If removal is refused, leave it visible and try again after the next probe.
                let _ = owned::remove_tree(&place.join(name));
            }
        }
    }

    fn digest(&self) -> String {
        // Length-prefix strings to preserve field boundaries. All integers are little-endian u64.
        fn field(hash: &mut Sha256, text: &str) {
            hash.update((text.len() as u64).to_le_bytes());
            hash.update(text.as_bytes());
        }
        let mut hash = Sha256::new();
        for file in &self.files {
            field(&mut hash, &file.name);
            hash.update(file.size.to_le_bytes());
            field(&mut hash, &file.sha256);
            field(&mut hash, &file.url);
        }
        for host in &self.hosts {
            field(&mut hash, host);
        }
        format!("{:x}", hash.finalize())
    }
}

struct ModelLock(File);

impl Drop for ModelLock {
    fn drop(&mut self) {
        // A concurrent fork can still hold a copy of the descriptor until exec.
        // Unlock the file description now, even if a copy is briefly alive.
        let _ = self.0.unlock();
    }
}

fn catalogue() -> io::Result<&'static [Entry]> {
    static ENTRIES: OnceLock<Result<Vec<Entry>, String>> = OnceLock::new();
    ENTRIES
        .get_or_init(|| {
            let load =
                |source| serde_json::from_str::<Vec<Entry>>(source).map_err(|e| e.to_string());
            let models = load(include_str!("models/model-entries.json"))?.into_iter();
            #[cfg(not(windows))]
            let models = models.chain(load(include_str!("models/language-entries.json"))?);
            Ok(models
                .map(|mut entry| {
                    entry.digest = entry.digest();
                    // Same tiny pinned pair as MeaningOptions::model in planted builds.
                    #[cfg(feature = "planted")]
                    if entry.name == MEANING_ENTRY
                        && std::env::var("JSR_TEST_MEANING_FIXTURE").as_deref() == Ok("1")
                    {
                        for (file, size) in entry.files.iter_mut().zip([21, 18]) {
                            file.size = size;
                        }
                    }
                    entry
                })
                .collect())
        })
        .as_deref()
        .map_err(|why| io::Error::other(format!("model catalogue: {why}")))
}

/// What a path inside the models place is to this program.
pub(super) enum Part {
    /// Somebody else's.
    No,
    File,
    Folder,
}

/// Language codes whose data was copied from the system: their notes say so.
pub(super) fn copied(place: &Path) -> Vec<String> {
    fs::read_dir(place)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let note = read_json::<BTreeMap<String, serde::de::IgnoredAny>>(&entry.path());
            let keys: Vec<_> = note.ok()??.into_keys().collect();
            (keys == ["local", "source"])
                .then(|| name.strip_suffix(".system.json").map(str::to_owned))?
        })
        .collect()
}

/// `path` is written with `/`, below the models place. Only names this program writes itself.
pub(super) fn part(path: &str, copied: &[String]) -> Part {
    let entries = catalogue().unwrap_or_default();
    let code = |code: &str| copied.iter().any(|known| known == code);
    let file = |ours| if ours { Part::File } else { Part::No };
    match path.split_once('/') {
        None if path == "tessdata" || entries.iter().any(|e| e.revision(path)) => Part::Folder,
        None => file(
            ["agreed.json", "agreed.lock"].contains(&path)
                || [".json", ".lock", ".fetch.json", ".system.json"]
                    .iter()
                    .filter_map(|ending| path.strip_suffix(ending))
                    .any(|name| code(name) || entries.iter().any(|entry| entry.name == name)),
        ),
        Some(("tessdata", below)) if below.strip_suffix(".traineddata").is_some_and(code) => {
            Part::File
        }
        Some((folder, below)) => entries
            .iter()
            .filter(|entry| {
                if entry.language() {
                    folder == "tessdata"
                } else {
                    entry.revision(folder)
                }
            })
            .map(|entry| entry.part(below))
            .find(|part| !matches!(part, Part::No))
            .unwrap_or(Part::No),
    }
}

pub(super) fn language_entry(code: &str) -> bool {
    catalogue().is_ok_and(|entries| entries.iter().any(|e| e.language() && e.name == code))
}

impl Mine {
    pub(super) fn own_reader(&self) -> Option<PathBuf> {
        let entry = Entry::named(READER_ENTRY).ok()?;
        let view = Observation::new(self.places());
        (view.status(entry).0.state == "usable").then(|| entry.folder(view.place))
    }

    /// The run owns this snapshot: the system's Tesseract, else the program's own reader. No
    /// new reader is selected during a walk, even if a model check completes while a long
    /// document is being read.
    pub fn select_reader(&self, options: &mut jsr_engine::Options) {
        self.reader_from(jsr_scans::cheap::on_path(), options);
    }

    fn reader_from(&self, system: bool, options: &mut jsr_engine::Options) {
        hand_reader(system, self.own_program(), options);
    }

    fn own_program(&self) -> Option<jsr_engine::SecondReader> {
        let runtime = self.programs().join(probe::RUNTIME);
        let models = self.own_reader()?;
        probe::admitted_runtime(&runtime).ok()?;
        Some(jsr_engine::SecondReader {
            models,
            runtime,
            runner: self.program("jsr-ocr"),
        })
    }

    /// Only the current revision, admitted with the same files, is eligible.
    /// No hashing or launching here: even a long-lived reader checks this per question.
    pub fn meaning_options(&self) -> Option<jsr_engine::MeaningOptions> {
        let entry = Entry::named(MEANING_ENTRY).ok()?;
        let view = Observation::new(self.places());
        let status = view.status(entry).0.state;
        if status != "usable" && !(status == "not checked" && plant("personal-stale-model")) {
            return None;
        }
        Some(jsr_engine::MeaningOptions {
            model: Some(entry.folder(view.place)),
            runner: Some(self.program("jsr-embed")),
            runtime: Some(self.programs().join(probe::RUNTIME)),
            threads: 1,
        })
    }

    /// The picture model, as `meaning_options` has the text one: only where the person took it,
    /// and not once they turned picture search off.
    pub fn look_options(&self) -> Option<jsr_engine::LookOptions> {
        let entry = Entry::named(LOOK_ENTRY).ok()?;
        let view = Observation::new(self.places());
        let off = |settings: Settings| settings.pictures == Switch::Off;
        if Settings::read(self.places()).is_ok_and(off) && !plant("looks-though-turned-off") {
            return None;
        }
        (view.status(entry).0.state == "usable" || plant("looks-without-the-model")).then(|| {
            jsr_engine::LookOptions {
                model: entry.folder(view.place),
                runner: self.program("jsr-embed"),
                runtime: self.programs().join(probe::RUNTIME),
                threads: 1,
            }
        })
    }

    /// The speech model, in the same way.
    pub fn listen_options(&self) -> Option<jsr_engine::ListenOptions> {
        let off = |settings: Settings| settings.recordings == Switch::Off;
        if Settings::read(self.places()).is_ok_and(off) && !plant("listens-though-turned-off") {
            return None;
        }
        let entry = Entry::named(LISTEN_ENTRY).ok()?;
        let view = Observation::new(self.places());
        (view.status(entry).0.state == "usable" || plant("listens-without-the-model")).then(|| {
            jsr_engine::ListenOptions {
                model: entry.folder(view.place),
                runner: self.program("jsr-embed"),
                runtime: self.programs().join(probe::RUNTIME),
                threads: 1,
            }
        })
    }

    /// List this platform's model files and observe their notes without changing the places.
    pub fn models(&self) -> io::Result<ModelListing> {
        super::refuse_newer(self.places()).map_err(io::Error::other)?;
        let place = self.places().models.clone();
        let view = Observation::new(self.places());
        if plant("fetch-starts-from-listing") {
            for (name, digest) in &view.agreed {
                let _ = self.fetch_model(name, digest);
            }
        }
        let models = catalogue()?
            .iter()
            .map(|entry| {
                let (status, bytes) = view.status(entry);
                ModelEntry {
                    name: &entry.name,
                    purpose: &entry.purpose,
                    licence: &entry.licence,
                    hosts: &entry.hosts,
                    size: entry.total_size,
                    digest: &entry.digest,
                    status,
                    bytes,
                    old: if view.refused.is_none() {
                        entry.old(&place)
                    } else {
                        Vec::new()
                    },
                    files: entry
                        .files(&place)
                        .map(|(file, path)| ModelFile {
                            name: &file.name,
                            path,
                            size: file.size,
                            sha256: &file.sha256,
                            url: &file.url,
                        })
                        .collect(),
                }
            })
            .collect();
        if plant("models-list-creates-place") {
            ensure_place(self.places())?;
        }
        Ok(ModelListing { place, models })
    }

    /// A cheap desktop preflight before offering a large download. The fetch still
    /// checks the pinned files and runs the real admission probe; this is not admission.
    pub fn model_prerequisite(&self, name: &str, system_ocr: bool) -> Option<String> {
        let helper = match name {
            MEANING_ENTRY | LOOK_ENTRY | LISTEN_ENTRY => "jsr-embed",
            READER_ENTRY => "jsr-ocr",
            _ if system_ocr => return None,
            _ => return Some("These language packs require Tesseract on this computer.".into()),
        };
        let here = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.is_file());
        let mut missing = Vec::new();
        if !here(&self.program(helper)) {
            missing.push(format!("{helper}{}", std::env::consts::EXE_SUFFIX));
        }
        if !here(&self.programs().join(probe::RUNTIME)) {
            missing.push(probe::RUNTIME.to_owned());
        }
        if cfg!(windows) {
            let system = std::env::var_os("SystemRoot")
                .map(|root| Path::new(&root).join("System32"))
                .unwrap_or_default();
            missing.extend(absent_msvc(self.programs(), &system));
        }
        (!missing.is_empty()).then(|| {
            format!(
                "This copy needs {} beside JustSearch before it can use this download.",
                missing.join(" and ")
            )
        })
    }

    /// Check an entry supplied in the models place and try it with its consumer, offline.
    pub fn check_model(&self, name: &str) -> ModelCheck {
        if let Err(error) = super::refuse_newer(self.places()) {
            return ModelCheck::refused(error.to_string());
        }
        Entry::named(name).map_or_else(ModelCheck::refused, |entry| {
            check(self.places(), entry, |folder| {
                probe::run(self, entry, folder)
            })
        })
    }

    /// Fetch only the listed entry whose digest the caller has explicitly agreed to.
    pub fn fetch_model(&self, name: &str, agreed_digest: &str) -> ModelCheck {
        if let Err(error) = super::refuse_newer(self.places()) {
            return ModelCheck::refused(error.to_string());
        }
        Entry::named(name).map_or_else(ModelCheck::refused, |entry| {
            fetch::run(self.places(), entry, agreed_digest, |folder| {
                probe::run(self, entry, folder)
            })
        })
    }
}

#[derive(Serialize)]
pub(super) struct StateEntry {
    name: &'static str,
    #[serde(flatten)]
    status: ModelStatus,
}

impl StateEntry {
    /// Whether another program works on it, which only its lock tells.
    pub(super) fn going(&self) -> bool {
        ["fetching", "checking"].contains(&self.status.state)
    }
}

/// How each download stands, and the files that tells it beside the folder itself.
pub(super) fn observed(places: &Places) -> (Vec<StateEntry>, Vec<PathBuf>) {
    let view = Observation::new(places);
    let mut files = Vec::new();
    let mut states = Vec::new();
    for entry in catalogue().unwrap_or_default() {
        let status = view.status(entry).0;
        let notes = [entry.note(view.place), entry.fetch_note(view.place)];
        files.extend(notes.into_iter().filter(|note| view.may_hold(note)));
        if ["usable", "not checked"].contains(&status.state) {
            files.extend(entry.files(view.place).map(|(_, path)| path));
        }
        states.push(StateEntry {
            name: &entry.name,
            status,
        });
    }
    (states, files)
}

const FORM: u32 = 1;
const NOTE_LIMIT: u64 = 65_536;

#[derive(Deserialize, Serialize)]
struct Consent {
    form: u32,
    agreed: BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize)]
struct Note {
    form: u32,
    digest: String,
    result: Phase,
}

impl Note {
    fn usable_revision_before(&self, entry: &Entry) -> bool {
        self.form == FORM
            && self.digest != entry.digest
            && matches!(self.result, Phase::Usable { .. })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Phase {
    Fetching,
    Checking,
    Usable { files: Vec<Stamp> },
    Failed { why: String },
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: [i64; 2],
}

impl Stamp {
    fn read(metadata: &Metadata) -> io::Result<Self> {
        let modified = match metadata.modified()?.duration_since(UNIX_EPOCH) {
            Ok(t) => [t.as_secs() as i64, i64::from(t.subsec_nanos())],
            Err(e) => [
                -(e.duration().as_secs() as i64),
                -i64::from(e.duration().subsec_nanos()),
            ],
        };
        Ok(Self {
            size: metadata.len(),
            modified,
        })
    }
}

struct Observation<'a> {
    place: &'a Path,
    /// The names in the place, in small letters; none where they can't be listed. Of about 120
    /// downloads most have no note: asking the system for each was most of what a status cost.
    there: Option<std::collections::HashSet<String>>,
    refused: Option<String>,
    agreed: BTreeMap<String, String>,
}

impl<'a> Observation<'a> {
    fn new(places: &'a Places) -> Self {
        let place = &places.models;
        let refused = check_place(places).err().map(|e| e.to_string());
        let agreed = if refused.is_none() {
            read_json::<Consent>(&place.join("agreed.json"))
                .ok()
                .flatten()
                .filter(|consent| consent.form == FORM)
                .map(|consent| consent.agreed)
                .unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        let listed = || -> io::Result<_> {
            let entries = match met::noted(fs::read_dir(place)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Ok(Default::default());
                }
                entries => entries?,
            };
            entries
                .map(|entry| Ok(entry?.file_name().to_string_lossy().to_lowercase()))
                .collect()
        };
        Self {
            place,
            there: (!plant("state-asks-for-every-note"))
                .then(|| listed().ok())
                .flatten(),
            refused,
            agreed,
        }
    }

    /// Whether a file of this name may be there.
    fn may_hold(&self, path: &Path) -> bool {
        self.there.as_ref().is_none_or(|names| {
            path.file_name()
                .is_none_or(|name| names.contains(&name.to_string_lossy().to_lowercase()))
        })
    }

    fn status(&self, entry: &Entry) -> (ModelStatus, Option<u64>) {
        let failed = |why: String| (ModelStatus::because("failed", why), None);
        if let Some(why) = &self.refused {
            return failed(why.clone());
        }
        let never_asked = || {
            let agreed = self.agreed.get(&entry.name) == Some(&entry.digest);
            (
                ModelStatus::new(if agreed { "agreed" } else { "not asked" }),
                None,
            )
        };
        if !self.may_hold(&entry.note(self.place)) && !self.may_hold(&entry.fetch_note(self.place))
        {
            return never_asked();
        }
        if newer_note(&entry.note(self.place)) || newer_note(&entry.fetch_note(self.place)) {
            return (ModelStatus::new("not checked"), None);
        }
        let read = || {
            let note = read_json::<Note>(&entry.note(self.place))?;
            if note
                .as_ref()
                .is_some_and(|note| note.usable_revision_before(entry))
            {
                read_json::<Note>(&entry.fetch_note(self.place))
            } else {
                Ok(note)
            }
        };
        let note = match read() {
            Ok(note) => note,
            Err(error) => return failed(error.to_string()),
        };
        let Some(mut note) = note.filter(|note| note.digest == entry.digest) else {
            return never_asked();
        };
        if note.form != FORM {
            return failed("unknown model check note form".into());
        }
        if matches!(note.result, Phase::Fetching | Phase::Checking) {
            match owned::lock_held(&entry.lock(self.place)) {
                Ok(true) if matches!(note.result, Phase::Fetching) => {
                    return (
                        ModelStatus::new("fetching"),
                        Some(bytes_so_far(self.place, entry)),
                    );
                }
                Ok(true) => return (ModelStatus::new("checking"), None),
                // The writer may have published its result before releasing the lock.
                Ok(false) => match read() {
                    Ok(Some(latest)) if latest.digest == entry.digest && latest.form == FORM => {
                        note = latest;
                    }
                    Ok(_) => return failed("interrupted".into()),
                    Err(error) => return failed(error.to_string()),
                },
                Err(error) => return failed(error.to_string()),
            }
        }
        let status = match note.result {
            Phase::Fetching | Phase::Checking => ModelStatus::because("failed", "interrupted"),
            Phase::Failed { why } if why.is_empty() => {
                ModelStatus::because("failed", "invalid model check note")
            }
            Phase::Failed { why } => ModelStatus::because("failed", why),
            Phase::Usable { files } => match unchanged(self.place, entry, &files) {
                Ok(()) => ModelStatus::new("usable"),
                Err(why) => ModelStatus::because("not checked", why),
            },
        };
        (status, None)
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let file = match open_regular(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    met::noted(file.take(NOTE_LIMIT + 1).read_to_end(&mut bytes)).map_err(|e| at(path, e))?;
    if bytes.len() as u64 > NOTE_LIMIT {
        return Err(at(path, io::Error::other("model note is too large")));
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| at(path, io::Error::other(e)))
}

fn newer_note(path: &Path) -> bool {
    read_json::<serde_json::Value>(path)
        .ok()
        .flatten()
        .and_then(|note| note["form"].as_u64())
        .is_some_and(|form| form > u64::from(FORM))
}

fn refuse_newer_notes(place: &Path, entry: &Entry) -> io::Result<()> {
    for path in [
        entry.note(place),
        entry.fetch_note(place),
        place.join("agreed.json"),
    ] {
        if newer_note(&path) {
            return Err(at(&path, io::Error::other(jsr_store::NEWER_DATA)));
        }
    }
    Ok(())
}

fn write_note(place: &Path, entry: &Entry, result: Phase) -> io::Result<()> {
    write_note_to(place, entry, &entry.note(place), result)
}

fn write_note_to(place: &Path, entry: &Entry, path: &Path, result: Phase) -> io::Result<()> {
    check_model_directory(place)?;
    let note = Note {
        form: FORM,
        digest: entry.digest.clone(),
        result,
    };
    owned::replace(path, &serde_json::to_vec(&note)?).map_err(|e| at(path, e))
}

fn bytes_so_far(place: &Path, entry: &Entry) -> u64 {
    entry
        .files(place)
        .flat_map(|(file, path)| {
            let partial = entry.partial(file, &path);
            [path, partial]
        })
        .filter_map(|path| file_metadata(place, &path).ok().flatten())
        .fold(0u64, |total, file| total.saturating_add(file.len()))
}

fn unchanged(place: &Path, entry: &Entry, files: &[Stamp]) -> Result<(), String> {
    if files.len() != entry.files.len() {
        return Err("invalid model check note".into());
    }
    for ((file, path), stamp) in entry.files(place).zip(files) {
        let current = file_metadata(place, &path)
            .ok()
            .flatten()
            .and_then(|metadata| Stamp::read(&metadata).ok());
        if (stamp.size != file.size || current.as_ref() != Some(stamp))
            && !plant("models-keeps-replaced-file")
        {
            return Err(format!("{} was removed, replaced or changed", shown(&path)));
        }
    }
    Ok(())
}

fn check(
    places: &Places,
    entry: &Entry,
    probe: impl FnOnce(&Path) -> Result<(), String>,
) -> ModelCheck {
    let result = (|| {
        check_place(places)?;
        refuse_newer_notes(&places.models, entry)?;
        ensure_place(places)?;
        let place = &places.models;
        check_model_directory(place)?;
        let _held = entry.take_lock(place)?;
        refuse_newer_notes(place, entry)?;
        write_note(place, entry, Phase::Checking)?;
        let result = verify_files(place, entry, probe);
        match result {
            Ok(files) => {
                write_note(place, entry, Phase::Usable { files })?;
                entry.remove_old(place);
                Ok(ModelCheck {
                    status: ModelStatus::new("usable"),
                    exit_code: 0,
                })
            }
            Err(result) => {
                let why = result.status.why.as_deref().unwrap_or_default();
                write_note(place, entry, Phase::Failed { why: why.into() })?;
                Ok(result)
            }
        }
    })();
    result.unwrap_or_else(|e: io::Error| ModelCheck::refused(e.to_string()))
}

fn verify_files(
    place: &Path,
    entry: &Entry,
    probe: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Vec<Stamp>, ModelCheck> {
    let refused = |e: io::Error| ModelCheck::refused(e.to_string());
    let mut missing = Vec::new();
    let mut inputs = Vec::new();
    for (spec, path) in entry.files(place) {
        check_parents(place, &path, true).map_err(refused)?;
        match physical_metadata(&path, false).map_err(refused)? {
            Some(metadata) => inputs.push((spec, path, metadata)),
            None => missing.push(shown(&path)),
        }
    }
    if !missing.is_empty() {
        return Err(ModelCheck::refused(format!(
            "missing files; expected:\n{}",
            missing.join("\n")
        )));
    }
    // Open every input before reading any. All sizes and hashes are judged in catalogue order.
    let mut opened = Vec::new();
    for (_, path, _) in &inputs {
        check_parents(place, path, false).map_err(refused)?;
        let file = open_regular(path).map_err(refused)?;
        #[cfg(target_os = "linux")]
        if !plant("models-follows-folder-link") {
            // Only the configured XDG base may resolve through an ancestor link.
            let base = place
                .parent()
                .and_then(Path::parent)
                .ok_or_else(|| ModelCheck::refused("the models place has no data base"))?;
            let relative = path
                .strip_prefix(base)
                .map_err(|e| ModelCheck::refused(e.to_string()))?;
            let expected = base.canonicalize().map_err(refused)?.join(relative);
            jsr_sys::opened_without_links(&file, &expected).map_err(|e| refused(at(path, e)))?;
        }
        opened.push(file);
    }
    let mut stamps = Vec::new();
    for ((spec, path, metadata), file) in inputs.iter().zip(&mut opened) {
        let wrong = |what| {
            if plant("models-deletes-wrong-file") {
                let _ = owned::remove_entry(path);
            }
            ModelCheck::failed(13, format!("{}: wrong {what}", shown(path)))
        };
        let start = file.metadata().map_err(|e| refused(at(path, e)))?;
        if jsr_sys::file_stamp(&start) != jsr_sys::file_stamp(metadata) {
            return Err(ModelCheck::refused(format!(
                "{} changed before reading",
                shown(path)
            )));
        }
        if start.len() != spec.size {
            return Err(wrong("size"));
        }
        if !matches_pin(file, spec).map_err(|e| refused(at(path, e)))? {
            return Err(wrong("SHA-256"));
        }
        stamps.push(Stamp::read(&start).map_err(|e| refused(at(path, e)))?);
    }
    let stable = || {
        for (_, path, before) in &inputs {
            let current = file_metadata(place, path).ok().flatten();
            if !current.is_some_and(|m| {
                m.len() == before.len() && jsr_sys::file_stamp(&m) == jsr_sys::file_stamp(before)
            }) {
                return Err(ModelCheck::refused(format!(
                    "{} changed during the check",
                    shown(path)
                )));
            }
        }
        Ok(())
    };
    stable()?;
    if !plant("models-usable-without-probe") {
        probe(&entry.folder(place)).map_err(probe_failed)?;
    }
    stable()?;
    Ok(stamps)
}

fn matches_pin(file: &mut File, spec: &InputFile) -> io::Result<bool> {
    let mut hash = Sha256::new();
    let bytes = io::copy(&mut file.take(spec.size + 1), &mut hash)?;
    Ok(bytes == spec.size && format!("{:x}", hash.finalize()) == spec.sha256)
}

fn probe_failed(mut why: String) -> ModelCheck {
    why.truncate(why.floor_char_boundary(8192));
    ModelCheck::failed(14, why)
}

fn check_place(places: &Places) -> io::Result<()> {
    for path in [&places.data, &places.models] {
        physical_metadata(path, true)?;
        physical_metadata(&path.join(PLACE_MARKER), false)?;
    }
    owned::check(&places.models, PlaceKind::Models)
        .map_err(|e| place_error(PlaceKind::Models, e))?;
    owned::check(&places.data, PlaceKind::Data)?;
    Ok(())
}

fn ensure_place(places: &Places) -> io::Result<()> {
    check_place(places)?;
    for (path, kind) in [
        (&places.data, PlaceKind::Data),
        (&places.models, PlaceKind::Models),
    ] {
        owned::ensure(path, kind).map_err(|e| place_error(kind, e))?;
    }
    Ok(())
}

fn place_error(kind: PlaceKind, error: io::Error) -> io::Error {
    if kind == PlaceKind::Models {
        let parent_recovery = if plant("models-recovery-ignores-unmarked-data") {
            ""
        } else {
            " If the parent data folder also has no marker, move the empty models folder out of it too and make sure the data folder is empty."
        };
        io::Error::other(format!(
            "{error}. If the models folder has files but no marker, move the files out to a safe location outside the data folder.{parent_recovery} Then run check once, put them back at the reported paths, and check again."
        ))
    } else {
        error
    }
}

fn check_parents(place: &Path, path: &Path, create: bool) -> io::Result<()> {
    check_model_directory(place)?;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("model file has no folder"))?;
    let relative = parent.strip_prefix(place).map_err(io::Error::other)?;
    let mut folder = place.to_owned();
    for part in relative.components() {
        folder.push(part);
        if plant("models-follows-folder-link") && folder.is_dir() {
            continue;
        }
        if physical_metadata(&folder, true)?.is_none() && create {
            owned::make_folders(&folder).map_err(|e| at(&folder, e))?;
            physical_metadata(&folder, true)?;
        }
    }
    Ok(())
}

fn check_model_directory(place: &Path) -> io::Result<()> {
    if let Some(data) = place.parent() {
        physical_metadata(data, true)?;
    }
    physical_metadata(place, true)?;
    Ok(())
}

fn file_metadata(place: &Path, path: &Path) -> io::Result<Option<Metadata>> {
    check_parents(place, path, false)?;
    physical_metadata(path, false)
}

fn open_regular(path: &Path) -> io::Result<File> {
    physical_metadata(path, false)?;
    owned::open_read(path).map_err(|e| at(path, e))
}

fn physical_metadata(path: &Path, directory: bool) -> io::Result<Option<Metadata>> {
    let metadata = match met::noted(fs::symlink_metadata(path)) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(at(path, e)),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0
            || jsr_sys::windows_file_unavailable(metadata.file_attributes())
        {
            return Err(at(
                path,
                io::Error::other("a link or unavailable path is in the way"),
            ));
        }
    }
    if (directory && metadata.is_dir()) || (!directory && metadata.is_file()) {
        Ok(Some(metadata))
    } else {
        Err(at(
            path,
            io::Error::other(if directory {
                "expected a directory without links"
            } else {
                "expected a regular file without links"
            }),
        ))
    }
}

fn shown(path: &Path) -> String {
    let mut displayed = String::new();
    for ch in path.to_string_lossy().chars() {
        if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
            displayed.extend(ch.escape_default());
        } else {
            displayed.push(ch);
        }
    }
    displayed
}

fn at(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", shown(path)))
}

/// The model library loads four Microsoft runtime files that a fresh Windows does
/// not have. They count beside the programs or in the system folder.
fn absent_msvc(programs: &Path, system: &Path) -> Vec<String> {
    if plant("models-ignore-msvc") {
        return Vec::new();
    }
    [
        "msvcp140.dll",
        "msvcp140_1.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
    ]
    .into_iter()
    .filter(|name| !programs.join(name).is_file() && !system.join(name).is_file())
    .map(str::to_owned)
    .collect()
}

/// Tesseract reads every scan where the system has it; the own reader is then for photographed pages.
fn hand_reader(
    system: bool,
    own: Option<jsr_engine::SecondReader>,
    options: &mut jsr_engine::Options,
) {
    if system && !plant("reader-ignores-system") {
        options.route = jsr_scans::Route::Cheap;
        options.second = own.filter(|_| !plant("photo-pages-own-reader-forgotten"));
        return;
    }
    options.route = jsr_scans::Route::Heavy;
    if let Some(own) = own {
        options.models = Some(own.models);
        options.runtime = Some(own.runtime);
        options.runner = Some(own.runner);
    }
}
