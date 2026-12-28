//! The person's own index, settings, state and schedule, and "look now". Nothing here prints,
//! reads the command line or ends the process; the environment is read only for the places' own variables.
pub mod ahead;
pub mod erase;
pub mod forgetting;
pub mod guide;
pub mod journal;
mod models;
pub mod newest;
pub mod next;
pub mod one_window;
pub mod rebuild;
mod registry;
mod schedule;
mod standing;
mod state;
pub mod update;
pub mod window_log;

pub use models::{
    ModelCheck, ModelEntry, ModelFile, ModelListing, ModelStatus, allowed, curl, stop_download,
};
pub use registry::*;
pub use schedule::{ScheduleView, Scheduled};
pub use standing::{Standing, Stands, WindowKept};
pub use state::{FullLook, StateView, failed_reason};

use crate::{SearchError, SearchIndex, SearchSession};
use jsr_engine::{Error, Kind, Result};
use jsr_settings::{Edit, Settings, WorkingFolder, path_fields, utc_time, working_set};
use jsr_sys::{PlaceKind, Places, met, owned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

/// Take this profile's entries out of the system's schedule by their names alone, so data that
/// is newer, damaged or somewhere else never keeps them there.
pub fn schedule_off_by_name() -> Result<Scheduled> {
    schedule::off(&Places::find()?)
}

pub const NO_INDEX: &str = "no personal index yet; run jsr run";

// A check explicitly attached to a displayed set of folders may not start
// checking a different set, including when settings change during launch.
pub const CHECK_SCOPE_CHANGED: u8 = 5;
pub const CHECK_SCOPE_MESSAGE: &str = "Your folder choices changed. Search again before checking.";
/// A run stopped by a full disk, in plain words for the window and `jsr state`.
pub const FULL_DISK: &str = "The disk is full: the last check stopped because there was no room left to save the index. Free some space, then choose Check now. Everything found so far stays searchable, and the next check goes on from there.";

/// Identity of the selected roots and exclusions, shared by the Window and
/// its guarded folder-check child. No folder path is passed on the command line.
pub fn folder_scope(settings: &Settings) -> String {
    let mut sha = Sha256::new();
    let mut part = |bytes: &[u8]| {
        sha.update((bytes.len() as u64).to_le_bytes());
        sha.update(bytes);
    };
    for entry in &settings.left_out_everywhere {
        part(entry.as_bytes())
    }
    for folder in &settings.folders {
        part(&[]);
        part(folder.path.as_os_str().as_encoded_bytes());
        for entry in &folder.left_out {
            part(entry.as_bytes())
        }
    }
    jsr_engine::hex(&sha.finalize())
}

/// A Window recovery is for a specific resolved profile as well as its
/// selected roots and exclusions. This identifier only narrows admission.
pub fn scoped_check_stamp(places: &Places, settings: &Settings) -> String {
    let mut sha = Sha256::new();
    sha.update(b"justsearch-window-check-v1");
    for place in [&places.settings, &places.data, &places.run, &places.models] {
        let bytes = place.as_os_str().as_encoded_bytes();
        sha.update((bytes.len() as u64).to_le_bytes());
        sha.update(bytes);
    }
    sha.update(folder_scope(settings).as_bytes());
    jsr_engine::hex(&sha.finalize())
}

/// The person's own index and settings, and the folder that holds `jsr` and the model
/// programs: the only folder children are started from (W1b).
#[derive(Clone)]
pub struct Mine {
    programs: PathBuf,
    places: Places,
}

impl Mine {
    /// `programs` holds `jsr` and the model programs; the places come from their variables.
    pub fn new(programs: impl Into<PathBuf>) -> Result<Self> {
        let places = Places::find()?;
        refuse_newer(&places)?;
        Ok(Self {
            programs: programs.into(),
            places,
        })
    }

    pub fn programs(&self) -> &Path {
        &self.programs
    }

    pub fn places(&self) -> &Places {
        &self.places
    }

    /// The program `name` (`jsr`, `jsr-embed`) in the programs folder.
    pub fn program(&self, name: &str) -> PathBuf {
        self.programs
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    /// The registered index's folder.
    pub fn index_path(&self) -> Result<PathBuf> {
        index_path(&self.places)
    }

    /// The person's index at its newest commit, pinned for as long as the value is kept (W4).
    pub fn open(&self) -> std::result::Result<SearchIndex, SearchError> {
        let mut index = SearchIndex::open(&self.index_path()?)?;
        // Until its first commit a new index knows no file: an empty answer would mislead.
        if index.index.reader.commit_number() == 0
            && !jsr_engine::plant("uncommitted-answers-empty")
        {
            return Err(no_index().into());
        }
        index.leave_out(&self.places)?;
        index.mine = Some(self.clone());
        Ok(index)
    }

    /// Open the newest commit for a caller whose folder and path inputs must only name
    /// recorded places. In particular, do not follow a link supplied by that caller.
    pub fn open_recorded(&self) -> std::result::Result<SearchIndex, SearchError> {
        let mut index = self.open()?;
        index.recorded_names = true;
        Ok(index)
    }

    /// The session, whose model program, unless its options name one, is this folder's.
    pub fn session(&self, mut session: SearchSession) -> SearchSession {
        session.set_programs(&self.programs);
        session
    }

    /// What `jsr state --json` shows (step 4, T6).
    pub fn state(&self) -> StateView {
        if let Err(error) = refuse_newer(&self.places) {
            let error = crate::Error::from(error);
            return StateView {
                rebuild: Default::default(),
                no_longer_here: Default::default(),
                json: json!({"error": {"kind": error.kind.name(), "message": error.message}}),
                mains_only: false,
                waiting_for_languages: None,
                language_choice: Default::default(),
                waiting_for_reader: None,
                full_look: Default::default(),
            };
        }
        state::state(self)
    }

    /// The settings as saved, or their defaults.
    pub fn settings(&self) -> Result<SettingsView> {
        refuse_newer(&self.places)?;
        Ok(SettingsView {
            own_reader: !jsr_scans::cheap::on_path() && self.own_reader().is_some(),
            settings: Settings::read(&self.places)?,
            warning: None,
        })
    }

    /// The settings as they are saved this moment, for one who asked a short while ago whether a
    /// newer program wrote here. A deletion of everything that began since is still refused.
    pub fn choices_now(&self) -> Result<Settings> {
        if erase::unfinished(&self.places) && !jsr_engine::plant("choices-during-a-deletion") {
            return Err(Error::new(Kind::Refused, erase::UNFINISHED));
        }
        Settings::read(&self.places)
    }

    /// Change the settings; `change` is the change number the caller last saw (step 3).
    pub fn change(&self, change: Option<u64>, edit: Edit) -> Result<SettingsView> {
        refuse_newer(&self.places)?;
        let saved = jsr_settings::edit(&self.places, change, edit)?;
        Ok(SettingsView {
            own_reader: !jsr_scans::cheap::on_path() && self.own_reader().is_some(),
            settings: saved.settings,
            warning: saved.warning,
        })
    }

    /// The scheduler's entries as this program keeps them and as the service manager holds them.
    pub fn schedule(&self) -> Result<ScheduleView> {
        refuse_newer(&self.places)?;
        schedule::show(self, true)
    }

    /// Inspect the service manager and its definitions without cleaning pending
    /// files or resetting a failed entry merely because a window was opened.
    pub fn observe_schedule(&self) -> Result<ScheduleView> {
        refuse_newer(&self.places)?;
        schedule::show(self, false)
    }

    /// Put the two entries into the person's own service manager (step 5).
    pub fn schedule_on(&self, on_battery: bool) -> Result<Scheduled> {
        refuse_newer(&self.places)?;
        schedule::on(self, on_battery)
    }

    /// Take the entries out again; a run that works ends with its slice.
    pub fn schedule_off(&self) -> Result<Scheduled> {
        refuse_newer(&self.places)?;
        schedule::off(&self.places)
    }

    /// Start one run and return at once (W3): through the scheduler's full entry when the
    /// schedule is on, otherwise as a child `jsr run` from the programs folder. A run seen
    /// working starts nothing.
    pub fn look_now(&self) -> Result<Look> {
        refuse_newer(&self.places)?;
        if run_working(&self.places) {
            return Ok(Look::Working);
        }
        if let Some(look) = schedule::start_full(self)? {
            return Ok(look);
        }
        let mut child = jsr_sys::no_window(&mut Command::new(self.program("jsr")))
            .args(jsr_sys::installed::arguments())
            .arg("run")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // A caller that stays does not keep the ended run as a zombie.
        std::thread::spawn(move || child.wait());
        Ok(Look::Child)
    }
}

/// What "look now" did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The scheduler's full entry was started.
    Scheduler,
    /// A child `jsr run` was started.
    Child,
    /// A run is working; nothing was started.
    Working,
}

impl Look {
    pub fn name(self) -> &'static str {
        match self {
            Self::Scheduler => "scheduler",
            Self::Child => "child",
            Self::Working => "working",
        }
    }
}

/// Whether a run holds the run lock now.
fn run_working(places: &Places) -> bool {
    owned::check(&places.run, PlaceKind::Run).is_ok()
        && owned::lock_held(&places.run.join("run-lock")).unwrap_or(false)
}

/// The settings and a warning of the change that saved them.
pub struct SettingsView {
    own_reader: bool,
    pub settings: Settings,
    pub warning: Option<&'static str>,
}

pub const OCR_NOTE: &str = if cfg!(windows) {
    "OCR language selection does not apply on Windows."
} else {
    "Full runs use available chosen languages. Use jsr models to check or add a language."
};

impl SettingsView {
    pub fn ocr_note(&self) -> &'static str {
        if self.own_reader {
            "Chosen languages are not used on this system. The reader reads languages in Latin and Cyrillic script, Chinese, Japanese and Korean."
        } else {
            OCR_NOTE
        }
    }

    /// Each OCR language asked for and whether tesseract has it installed.
    pub fn languages(&self) -> Vec<(String, &'static str)> {
        let installed = if self.own_reader || cfg!(windows) {
            Vec::new()
        } else {
            jsr_scans::cheap::installed_languages(Duration::from_secs(2)).unwrap_or_default()
        };
        self.settings
            .ocr_languages
            .iter()
            .map(|language| {
                (
                    language.clone(),
                    if self.own_reader {
                        "not used"
                    } else if installed.contains(language) {
                        "installed"
                    } else {
                        "not installed"
                    },
                )
            })
            .collect()
    }

    /// Where a setting comes from: `own` or `default`.
    pub fn source(&self, key: &str) -> &'static str {
        if self.settings.has_own(key) {
            "own"
        } else {
            "default"
        }
    }

    /// What `jsr folders --json` shows.
    pub fn folders_json(&self) -> Value {
        let (folders, working) = folder_values(&self.settings);
        let mut result =
            json!({"folders": folders, "working_set": working, "change": self.settings.change});
        if let Some(warning) = self.warning {
            result["warning"] = json!(warning);
        }
        result
    }

    /// What `jsr settings --json` shows.
    pub fn json(&self) -> Value {
        self.json_with(&self.languages())
    }

    pub fn json_with(&self, languages: &[(String, &'static str)]) -> Value {
        let settings = &self.settings;
        let (folders, working) = folder_values(settings);
        let status: Vec<_> = languages
            .iter()
            .map(|(name, status)| json!({"language": name, "status": status}))
            .collect();
        let source = |key| self.source(key);
        let mut result = json!({
            "form": jsr_settings::FORM, "change": settings.change, "folders": folders,
            "working_set": working, "left_out_everywhere": settings.left_out_everywhere,
            "ocr_languages": settings.ocr_languages, "ocr_language_status": status,
            "ocr_languages_used": !cfg!(windows) && languages.iter().any(|(_,status)|*status=="installed"), "ocr_languages_note": self.ocr_note(),
            "work": {"state": settings.work, "pace": settings.pace, "pictures": settings.pictures,
                "recordings": settings.recordings},
            "sources": {
                "folders": source("folders"), "left_out_everywhere": source("left_out_everywhere"),
                "ocr_languages": source("ocr_languages"),
                "work": {"state": source("work.state"), "pace": source("work.pace"),
                    "pictures": source("work.pictures"),
                    "recordings": source("work.recordings")}
            }
        });
        if let Some(warning) = self.warning {
            result["warning"] = json!(warning);
        }
        result
    }
}

pub fn path_json(path: &Path) -> Value {
    let (key, value) = path_fields(path);
    json!({key: value})
}

fn folder_values(settings: &Settings) -> (Vec<Value>, Vec<Value>) {
    let priority = settings.first_folder();
    let working = working_set(settings);
    let exclusions = whole_exclusions(&working);
    let folders = settings
        .folders
        .iter()
        .map(|choice| {
            let mut folder = path_json(&choice.path);
            if priority == Some(choice.path.as_path()) {
                folder["prepare_first"] = Value::Bool(true);
            }
            folder["left_out"] = json!(choice.left_out);
            if !choice.homes_without_programs().is_empty() {
                folder["without_programs"] = Value::Bool(true);
            }
            if let Some(entry) = exclusions.get(choice.path.as_path()) {
                folder["left_out_as_a_whole_by"] = json!(entry);
            }
            folder
        })
        .collect();
    let working = working
        .iter()
        .map(|choice| path_json(choice.path))
        .collect();
    (folders, working)
}

pub fn whole_exclusions<'a>(working: &[WorkingFolder<'a>]) -> BTreeMap<&'a Path, &'a str> {
    working
        .iter()
        .flat_map(WorkingFolder::whole_exclusions)
        .collect()
}

// ---------------------------------------------------------------------- the index record

pub fn no_index() -> Error {
    Error::new(Kind::Refused, NO_INDEX)
}

/// Whether the index folder is there; a file or link in its place is refused.
pub fn safe_index(path: &Path) -> Result<bool> {
    match met::noted(fs::symlink_metadata(path)) {
        Ok(meta) if state::physical_directory(&meta) => Ok(true),
        Ok(_) => Err(Error::new(
            Kind::Refused,
            format!(
                "{}: expected an index folder",
                jsr_settings::display_path(path)
            ),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// The person's index folder: registered, there and marked.
pub fn index_path(places: &Places) -> Result<PathBuf> {
    refuse_newer(places)?;
    owned::check(&places.data, PlaceKind::Data)?;
    let index = registered(places)?.ok_or_else(no_index)?;
    if !safe_index(&index)? || !index.join(jsr_store::MARKER_NAME).is_file() {
        return Err(no_index());
    }
    Ok(index)
}

pub fn utc_now() -> String {
    utc_time(SystemTime::now())
}

/// Tests end a planted build at a named stage; nothing else ends the process.
pub fn stop(stage: &str) {
    if cfg!(feature = "planted") && std::env::var("JSR_STOP_RUN").as_deref() == Ok(stage) {
        std::process::exit(99);
    }
}

/// Answer from `index` as the person's current choices say, before a run has acted on them:
/// files they leave out, and everything in folders no longer chosen, are not found, listed or
/// read (`Index::leave_out`). Nothing on the disk is looked at but the settings. Settings that
/// cannot be read change nothing here; the run reports them. `at` names the opened commit, so
/// that the window, which opens the index for every search, looks once per commit and choice;
/// empty, nothing is kept. Some((settings change, how many)) when anything is left out.
pub fn leave_out(
    index: &mut jsr_engine::Index,
    places: &Places,
    at: &str,
) -> Result<Option<(Option<u64>, usize)>> {
    use std::sync::{Arc, Mutex};
    type Found = (
        String,
        Option<u64>,
        Arc<std::collections::BTreeSet<Vec<u8>>>,
    );
    static FOUND: Mutex<Option<Found>> = Mutex::new(None);
    // Where a run would not walk (no settings saved yet, no folders key), it changes nothing.
    let Ok(settings) = Settings::read_for_run(places) else {
        return Ok(None);
    };
    if settings.change.is_none() || !settings.has_own("folders") {
        return Ok(None);
    }
    let working = jsr_settings::answer_set(&settings);
    // By recorded folder: its current choice, or none when a run looked at it as a choice
    // that is gone now. A folder put in by hand (`jsr index ... mine`) stays as it is.
    let choices: BTreeMap<u64, Option<(&WorkingFolder<'_>, Vec<u8>)>> = index
        .folders
        .iter()
        .filter_map(|folder| {
            match jsr_settings::chosen_for_answer(&working, &folder.path, |moved| {
                // A relocated choice answers from its earlier place until its new one is walked.
                index.folders.iter().any(|other| {
                    other.complete
                        && jsr_sys::os_string(&other.path).is_ok_and(|other| {
                            jsr_sys::choice_bytes(Path::new(&other)) == jsr_sys::choice_bytes(moved)
                        })
                })
            }) {
                Some(choice) => Some((folder.id, Some(choice))),
                None => index.was_looked_at(folder).then_some((folder.id, None)),
            }
        })
        .collect();
    // A walk with these very choices, by this program, already took out all they leave out.
    let placed = std::env::current_exe()
        .ok()
        .and_then(|program| placed(&program))
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|at| i64::try_from(at.as_secs()).ok());
    let walked = jsr_sys::owned::check(&places.run, PlaceKind::Run)
        .ok()
        .and_then(|()| journal::Journal::new(&places.run).walked());
    if walked_with(walked, &choices_mark(&settings), placed)
        && choices.values().all(Option::is_some)
    {
        return Ok(None);
    }
    let kept = FOUND.lock().ok().and_then(|found| {
        found
            .as_ref()
            .filter(|(was, change, _)| {
                !at.is_empty()
                    && was == at
                    && (*change == settings.change
                        || jsr_engine::plant("left-out-kept-across-choices"))
            })
            .map(|(_, _, keys)| keys.clone())
    });
    let keys = match kept {
        Some(keys) => keys,
        None => {
            let keys = Arc::new(index.find_left_out(|folder, path, listed| {
                choices.get(&folder.id).is_some_and(|choice| {
                    choice.as_ref().is_none_or(|(choice, inside)| {
                        choice.leaves_out_at_answer(inside, path, || listed.read_as("keynote"))
                    })
                })
            })?);
            if !at.is_empty()
                && let Ok(mut found) = FOUND.lock()
            {
                *found = Some((at.to_owned(), settings.change, keys.clone()));
            }
            keys
        }
    };
    let left = keys.len();
    index.leave_out(keys);
    Ok((left != 0).then_some((settings.change, left)))
}

/// When this program came to where it is: an update puts a new file here, whatever day the
/// file was built.
pub fn placed(program: &Path) -> Option<SystemTime> {
    let meta = fs::metadata(program).ok()?;
    #[cfg(unix)]
    let put = {
        use std::os::unix::fs::MetadataExt;
        SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(meta.ctime()).ok()?)
    };
    #[cfg(not(unix))]
    let put = meta.created().ok()?;
    Some(put.max(meta.modified().unwrap_or(put)))
}

/// What of the settings decides which files a walk takes in: the chosen folders, what each
/// leaves out and what is left out everywhere. A run's journal entry names it, so that answers
/// can tell when the index already holds nothing these choices leave out.
pub fn choices_mark(settings: &Settings) -> String {
    let mut state = Sha256::new();
    for folder in &settings.folders {
        state.update(b"f");
        state.update(folder.path.as_os_str().as_encoded_bytes());
        state.update([0]);
        for entry in &folder.left_out {
            state.update(entry.as_bytes());
            state.update([0]);
        }
    }
    state.update(b"e");
    for entry in &settings.left_out_everywhere {
        state.update(entry.as_bytes());
        state.update([0]);
    }
    jsr_engine::hex(&state.finalize()[..8])
}

/// Whether the last complete walk started with these choices and ended after this program
/// was put in place, so that the index holds nothing they leave out.
fn walked_with(walked: Option<(String, i64)>, choices: &str, placed: Option<i64>) -> bool {
    walked.is_some_and(|(walked, end)| {
        walked == choices
            && (placed.is_some_and(|placed| end >= placed)
                || jsr_engine::plant("left-out-trusts-older-walks"))
    })
}

#[cfg(test)]
mod leave_out_tests {
    use super::walked_with;

    #[test]
    fn only_a_complete_walk_with_these_choices_by_this_program_spares_looking() {
        let walked = || Some(("c4".to_owned(), 2_000));
        assert!(walked_with(walked(), "c4", Some(1_000)));
        assert!(
            !walked_with(walked(), "c5", Some(1_000)),
            "choices changed since"
        );
        assert!(!walked_with(walked(), "c4", Some(3_000)), "a newer program");
        assert!(!walked_with(walked(), "c4", None), "program time unknown");
        assert!(!walked_with(None, "c4", Some(1_000)), "no complete walk");
    }
}
