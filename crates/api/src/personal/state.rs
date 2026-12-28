use super::{
    journal::{Event, History, seconds},
    standing::{Indexes, Trust},
    *,
};
use jsr_engine::{Folder, Index, RunBounds, Summary, WorkStage, plant};
use jsr_settings::{Settings, Switch, Work, decode_path};
use std::{
    io::{BufRead, BufReader},
    sync::Arc,
};

/// What `jsr state` shows: its JSON (step 4, T6), and whether pages or files wait for a full
/// run that is scheduled for mains power only.
#[derive(Default)]
pub struct RebuildView {
    pub number: Option<u64>,
    pub in_progress: bool,
    pub result: Option<String>,
    pub note: Option<String>,
}
pub struct StateView {
    pub json: Value,
    /// Human-facing distinction; the stable machine-readable look still means
    /// whether that pass was complete, not whether the directory now exists.
    pub no_longer_here: std::collections::BTreeSet<PathBuf>,
    /// Window-only live rebuild details, not a change to the stable CLI JSON.
    pub rebuild: RebuildView,
    pub mains_only: bool,
    pub waiting_for_languages: Option<journal::LanguageWait>,
    pub(super) language_choice: journal::LanguageChoice,
    pub waiting_for_reader: Option<journal::ReaderWait>,
    pub full_look: FullLook,
}

impl StateView {
    pub fn reader_wait_note(&self) -> Option<String> {
        self.waiting_for_reader
            .as_ref()
            .map(|w| w.reported(self.json["files"]["waiting"]["recognition"].as_u64()))
    }

    pub fn language_wait_note(&self) -> Option<String> {
        self.waiting_for_languages.as_ref().map(|w| {
            w.reported(
                self.json["files"]["waiting"]["recognition"].as_u64(),
                &self.language_choice,
            )
        })
    }
}

/// What was read from the profile. Everything the state says follows from it and from the time.
pub(super) struct Inputs<'a> {
    pub places: &'a Places,
    /// As a run reads them.
    pub settings: &'a Result<Arc<Settings>>,
    pub note: &'a Value,
    pub progress: &'a Value,
    /// What a run left about how long the rest takes.
    pub ahead: Option<&'a jsr_engine::ahead::Note>,
    pub history: Option<&'a History>,
    pub lock: Option<bool>,
    pub working: Vec<WorkingFolder<'a>>,
    pub indexes: &'a Indexes,
    pub index: &'a Recorded,
    pub changes: Option<&'a Vec<Value>>,
    pub schedule: &'a Value,
    pub models: &'a [super::models::StateEntry],
    /// Whether the size of each place is asked for: a walk over everything it holds.
    pub sizes: bool,
}

pub(super) fn state(mine: &Mine) -> StateView {
    Standing::once().view(mine, true)
}

pub(super) fn derive(inputs: Inputs<'_>) -> StateView {
    let Inputs {
        places,
        settings,
        note,
        progress,
        ahead,
        history,
        lock,
        working,
        ..
    } = inputs;
    let now = utc_now();
    let setting_status = match settings {
        Ok(settings) if settings.change.is_some() => "ok",
        Ok(_) => "none",
        Err(error) if error.kind == Kind::AnotherForm => "newer",
        Err(_) => "unreadable",
    };
    let settings = settings
        .as_ref()
        .ok()
        .map(|s| &**s)
        .filter(|s| s.change.is_some());
    let events = history.map_or(&[][..], |h| h.events.as_slice());
    let starts: Vec<_> = events
        .iter()
        .filter(|event| event.name == "start")
        .collect();
    let ends: BTreeMap<_, _> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| matches!(event.name.as_str(), "end" | "died"))
        .map(|(position, event)| (event.run, (position, event)))
        .collect();
    let last_start = starts.last().copied();
    let live_starts: Vec<_> = starts
        .iter()
        .copied()
        .filter(|start| {
            start.text("purpose") != Some("rebuild")
                || ends
                    .get(&start.run)
                    .is_some_and(|(_, end)| end.text("rebuild") == Some("published"))
        })
        .collect();
    let last_full = live_starts.iter().rposition(|event| looked(event, "full"));
    let last_end = events.iter().rev().find(|event| {
        event.name == "end"
            && event
                .text("rebuild")
                .is_none_or(|outcome| outcome == "published")
    });
    let last_run_change = live_starts
        .last()
        .and_then(|event| event.number("settings"));
    let latest_is_open = last_start
        .is_some_and(|start| !ends.contains_key(&start.run) || plant("state-shows-finished-run"));
    let matching_note = last_start.is_some_and(|start| {
        progress["run"].as_u64() == Some(start.run)
            && time_field(&progress["since"])
                .is_some_and(|since| start.time.as_str() <= since && since <= now.as_str())
    });
    let current = if lock == Some(true)
        && latest_is_open
        && (matching_note || plant("state-shows-old-progress"))
        && progress["work"].as_str().is_some_and(|work| {
            matches!(
                work,
                "walking"
                    | "reading"
                    | "recognition"
                    | "vectors"
                    | "looks"
                    | "listening"
                    | "photos"
                    | "scenes"
                    | "removing"
            )
        })
        && progress["since"].as_str().and_then(seconds).is_some()
    {
        progress
    } else {
        &Value::Null
    };
    let known: std::collections::BTreeSet<_> = starts.iter().map(|event| event.run).collect();
    let mut recent: Vec<_> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| {
            event.name == "start" || (event.name == "end" && !known.contains(&event.run))
        })
        .rev()
        .take(10)
        .map(|(position, event)| {
            if event.name == "end" {
                run_json(event.run, None, Some(event), false)
            } else {
                let end = ends
                    .get(&event.run)
                    .filter(|(index, _)| *index > position)
                    .map(|(_, end)| *end);
                let died = end.is_some_and(|end| end.name == "died")
                    || (end.is_none() && lock == Some(false));
                run_json(
                    event.run,
                    Some(event),
                    end.filter(|end| end.name == "end"),
                    died,
                )
            }
        })
        .collect();
    recent.reverse();
    let no_run_since = settings
        .filter(|s| s.work == Work::On)
        .and(last_start)
        .filter(|start| {
            seconds(&now)
                .zip(seconds(&start.time))
                .is_some_and(|(now, start)| {
                    (now - start).saturating_mul(1000)
                        >= (3 * RunBounds::default().interval_ms) as i64
                })
        })
        .map(|start| start.time.as_str());

    let registry = inputs.indexes.registry.as_ref();
    let waiting_for_languages = history.and_then(|h| h.waiting.clone());
    let language_choice = waiting_for_languages
        .as_ref()
        .map(|w| {
            journal::LanguageChoice::for_wait(w, history.and_then(|h| h.wait_settings), settings)
        })
        .unwrap_or_default();
    let (index, folders, mut files, waiting) = index_state(
        inputs.index,
        settings,
        &working,
        note,
        registry,
        &inputs.indexes.unused,
        waiting_for_languages
            .as_ref()
            .filter(|_| !language_choice.superseded()),
    );
    // Pictures and recordings are counted by the runs that have a model for them; the index has
    // no such count. A run that only forgets counts nothing.
    if !files["waiting"].is_null() {
        let counted = |event: &&Event| {
            event.name == "end"
                && event
                    .text("rebuild")
                    .is_none_or(|outcome| outcome == "published")
                && (!starts
                    .iter()
                    .any(|start| start.run == event.run && forgets(start))
                    || plant("state-counts-by-forgetting"))
        };
        let last = |field, on: fn(&Settings) -> Switch| {
            events
                .iter()
                .rev()
                .find(counted)
                .filter(|_| settings.is_none_or(|s| on(s) == Switch::On))
                .and_then(|event| event.number(field))
                .unwrap_or(0)
        };
        files["waiting"]["looks"] = json!(last("waiting_looks", |s| s.pictures));
        // Named only while some wait: who never took the speech model sees no change.
        let sounds = last("waiting_sounds", |s| s.recordings);
        if sounds > 0 {
            files["waiting"]["sounds"] = json!(sounds);
        }
        // Counted by full runs only, and named only while some wait: a light one knows of none.
        let full =
            |field| (events.iter().rev().filter(counted)).find_map(|event| event.number(field));
        let looks = settings.as_ref().is_none_or(|s| s.pictures == Switch::On);
        for (kind, n) in [
            ("photos", full("waiting_photos")),
            ("scenes", full("waiting_scenes").filter(|_| looks)),
        ] {
            if let Some(n) = n.filter(|n| *n > 0) {
                files["waiting"][kind] = json!(n);
            }
        }
    }
    let schedule = inputs.schedule;
    // Step 5, H19: work waits for a full run, light runs go on and full runs do not, and the
    // full entry carries the mains condition. Whether the machine is on battery is not read.
    let within = |event: &&&Event| {
        seconds(&now)
            .zip(seconds(&event.time))
            .is_some_and(|(now, start)| {
                (now - start).saturating_mul(1000) < (3 * RunBounds::default().interval_ms) as i64
            })
    };
    let recent_kind = |kind: &str| {
        live_starts
            .iter()
            .filter(within)
            .any(|event| looked(event, kind))
    };
    let mains_only = waiting.is_some_and(|(pages, vectors)| pages + vectors > 0)
        && recent_kind("light")
        && !recent_kind("full")
        && schedule["full_on_battery"] == false
        && !plant("state-forgets-mains-hint");
    let found = if plant("state-forgets-recogniser-note") {
        &Value::Null
    } else {
        &note["found"]
    };
    let result = json!({
        "at": now,
        "version": env!("CARGO_PKG_VERSION"),
        "settings": {
            "found": setting_status,
            "change": settings.and_then(|s| s.change),
            "last_run_change": settings.and(last_run_change),
            "work": settings.map(|s| s.work),
            "pace": settings.map(|s| s.pace),
            "ocr_languages": settings.map(|s| {
                s.ocr_languages.iter().map(|name| {
                    let listed = |value: &Value| strings(value).map(|values| values.contains(&name.as_str()));
                    let installed = if listed(&found["languages"]) == Some(true) {
                        Some(true)
                    } else {
                        listed(&found["installed_languages"])
                    };
                    json!({"name": name, "installed": installed})
                }).collect::<Vec<_>>()
            }),
            "last_changes": settings.and(inputs.changes),
        },
        "index": index,
        "folders": folders,
        "files": files,
        "run": {
            "lock_held": lock, "run": current["run"], "work": current["work"], "since": current["since"],
        },
        "ahead": super::ahead::state(ahead, current["run"].as_u64()),
        "runs": recent,
        "no_run_since": no_run_since,
        "waiting_for_full_run": {
            "pages": waiting.map(|(pages, _)| pages),
            "files_for_vectors": waiting.map(|(_, vectors)| vectors),
            "last_full_start": last_full.map(|position| &live_starts[position].time),
            "light_runs_since": history.as_ref().map(|_| {
                let since = live_starts.iter().skip(last_full.map_or(0, |n| n + 1));
                since.filter(|event| looked(event, "light")).count()
            }),
        },
        "stopped": last_end.and_then(stopped),
        "found_by_last_run": {
            "recogniser": found["recogniser"].as_str(),
            "languages": strings(&found["languages"]),
            "models": strings(&found["models"]),
        },
        "models": inputs.models,
        "oldest_check": time_field(&note["oldest_check"]),
        "places": inputs.sizes.then(|| json!({
            "settings": size(&places.settings, &[]),
            "data": size(&places.data, &[&places.models, &places.run]),
            "models": if fs::symlink_metadata(&places.data).is_ok_and(|m| !physical_directory(&m)) {
                None
            } else {
                size(&places.models, &[])
            },
            "run": size(&places.run, &[]),
        })),
        "schedule": schedule,
    });
    // Never infer deletion from a failed stat. Use only a positive observation
    // of absence on the same filesystem from the most recent completed run.
    // If the path has returned or another run began, withhold the old label.
    let no_longer_here = if let Some(run) = note["run"].as_u64()
        && last_start.is_some_and(|s| s.run == run)
        && last_end.is_some_and(|e| e.run == run)
    {
        note["folders"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f["absent_on_present_volume"] == true && f["look"] == "complete")
            .filter_map(|f| {
                decode_path(
                    f["path"].as_str().map(str::to_owned),
                    f["path_hex"].as_str().map(str::to_owned),
                )
                .ok()
            })
            .filter(|path| {
                working
                    .iter()
                    .any(|root| root.path == path && root.resolved.is_none())
            })
            .collect()
    } else {
        Default::default()
    };
    let stage_start = last_start.filter(|s| s.text("purpose") == Some("rebuild"));
    let stage_end = stage_start.and_then(|s| ends.get(&s.run).map(|(_, e)| *e));
    StateView {
        json: result,
        no_longer_here,
        rebuild: RebuildView {
            number: registry.and_then(|r| r.entry().ok()).map(|e| e.number),
            in_progress: lock == Some(true) && latest_is_open && stage_start.is_some(),
            result: stage_start.map(|_| {
                stage_end
                    .and_then(|e| e.text("rebuild"))
                    .unwrap_or("preparing")
                    .into()
            }),
            note: stage_end
                .and_then(|e| e.text("rebuild_note"))
                .map(str::to_owned),
        },
        mains_only,
        waiting_for_languages,
        language_choice,
        waiting_for_reader: history.and_then(|h| h.reader.clone()),
        full_look: full_look(
            live_starts
                .iter()
                .filter(|start| looked(start, "full"))
                .map(|start| (*start, ends.get(&start.run).map(|(_, end)| *end))),
        ),
    }
}

/// Whether this run was one of this kind that goes through the files; one that only forgets isn't.
fn looked(start: &Event, kind: &str) -> bool {
    start.text("kind") == Some(kind) && !forgets(start)
}

fn forgets(start: &Event) -> bool {
    start.text("purpose") == Some("forget")
}

/// When full runs last looked at everything, to tell whether another is due.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FullLook {
    /// The start of the last full run that came to its end. One cut short by its time or by
    /// changed settings may have left files an earlier program read less well.
    pub finished: Option<String>,
    /// The start of the last full run, if it died or failed.
    pub broke: Option<String>,
    /// How many of the last full runs in a row died or failed.
    pub breaks: u32,
    /// The last full run that ended did so before its time, for changed settings or for
    /// something somebody asked for: it says nothing about the work that is left.
    pub gave_way: bool,
}

fn full_look<'a>(
    mut full: impl DoubleEndedIterator<Item = (&'a Event, Option<&'a Event>)>,
) -> FullLook {
    let ended = |end: Option<&Event>| {
        end.filter(|end| end.name == "end")
            .and_then(|end| end.text("reason").map(str::to_owned))
    };
    let mut look = FullLook::default();
    let mut unbroken = false;
    let mut last = None;
    while let Some((start, end)) = full.next_back() {
        let reason = ended(end);
        let reason = reason.as_deref();
        if let Some(reason) = reason {
            look.gave_way = *last.get_or_insert(reason == "settings-changed");
        }
        unbroken |= !matches!(reason, None | Some("failed" | "index-refused"));
        if !unbroken {
            look.broke.get_or_insert_with(|| start.time.clone());
            look.breaks += 1;
        }
        if matches!(reason, Some("done" | "nothing-to-do")) || plant("full-look-counts-any-run") {
            look.finished = Some(start.time.clone());
            break;
        }
    }
    look
}

/// The journal and whether a run holds the run lock. A run that starts or ends between the
/// two readings must not pass for a dead one: with the lock free, the journal is read again,
/// and a `start` without its `end` counts only if it was there before the lock was asked for.
///
/// `read` gives the journal; asked with `true`, as it is after the lock was looked at.
pub(super) fn journal_and_lock(
    places: &Places,
    mut read: impl FnMut(bool) -> Arc<Option<History>>,
) -> (Arc<Option<History>>, Option<bool>) {
    let mut history = read(false);
    let mut lock = run_lock(&places.run.join("run-lock"));
    for _ in 0..8 {
        let open = Option::as_ref(&history).and_then(open_start);
        if lock != Some(false) || open.is_none() || plant("state-reads-journal-once") {
            break;
        }
        let again = read(true);
        let later = Option::as_ref(&again).and_then(open_start);
        let same = later.is_none() || later == open;
        history = again;
        if same {
            break;
        }
        lock = run_lock(&places.run.join("run-lock"));
    }
    (history, lock)
}

/// The number and time of the journal's last `start`, if neither `end` nor `died` follows.
fn open_start(history: &History) -> Option<(u64, String)> {
    let events = &history.events;
    let at = events.iter().rposition(|event| event.name == "start")?;
    let start = &events[at];
    events[at + 1..]
        .iter()
        .all(|event| event.run != start.run || !matches!(event.name.as_str(), "end" | "died"))
        .then(|| (start.run, start.time.clone()))
}

fn run_lock(path: &Path) -> Option<bool> {
    let held = owned::lock_held(path).ok();
    if cfg!(feature = "planted") && std::env::var_os("JSR_TEST_STATE_WAIT_AFTER_LOCK").is_some() {
        println!("run lock observed");
        let _ = io::stdin().read(&mut [0]);
    }
    held
}

pub(super) fn read_note(path: &Path) -> Value {
    // A damaged or missing note does not invalidate the commit or journal.
    owned::open_read(path)
        .ok()
        .and_then(|file| serde_json::from_reader(BufReader::new(file.take(16 << 20))).ok())
        .unwrap_or(Value::Null)
}

fn time_field(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| seconds(text).is_some())
}

fn strings(value: &Value) -> Option<Vec<&str>> {
    value.as_array()?.iter().map(Value::as_str).collect()
}

fn run_json(number: u64, start: Option<&Event>, end: Option<&Event>, died: bool) -> Value {
    json!({
        "run": number,
        "start": start.map(|event| &event.time),
        "end": end.map(|event| &event.time),
        "kind": start.and_then(|event| event.text("kind")),
        "reason": if died { Some("died") } else { end.and_then(|event| event.text("reason")) },
        "why": end.and_then(|event| event.text("why")),
        "complete": end.and_then(|event| event.text("complete")).map(|c| c == "yes"),
        "not_seen": end.and_then(|event| event.number("not_seen")),
        "read": end.and_then(|event| event.number("read")),
        "failed": end.and_then(|event| event.number("failed")),
        "peak_mb": end.and_then(|event| event.number("peak_mb")),
    })
}

fn stopped(event: &Event) -> Option<Vec<Value>> {
    let stages: Vec<_> = event.text("stopped")?.split(',').collect();
    let mut reasons = event.text("stopped_why")?.splitn(stages.len(), '\n');
    Some(
        stages
            .into_iter()
            .zip(&mut reasons)
            .filter(|(stage, _)| WorkStage::named(stage).is_some())
            .map(|(stage, why)| json!({"stage": stage, "why": why}))
            .collect(),
    )
}

pub(super) fn last_changes(places: &Places) -> Option<Vec<Value>> {
    let file = match owned::open_read(&places.settings.join("changes.log")) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut recent = std::collections::VecDeque::with_capacity(10);
    let read = |line| jsr_sys::met::noted(line).ok();
    for line in BufReader::new(file).lines().map_while(read) {
        let mut fields = line.splitn(4, ' ');
        let (Some(change), Some(at), Some(who @ ("command" | "window")), Some(what)) = (
            fields.next().and_then(|value| value.parse::<u64>().ok()),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        if seconds(at).is_none() {
            continue;
        }
        if recent.len() == 10 {
            recent.pop_front();
        }
        recent.push_back(json!({"change": change, "at": at, "who": who, "what": what}));
    }
    Some(recent.into())
}

/// What the state needs of the index. The index itself is closed again: held open it would keep
/// the files of its commit from being cleaned up.
#[derive(Default)]
pub(super) struct Recorded {
    found: &'static str,
    /// The folder of the index in use.
    pub path: Option<PathBuf>,
    commit: Option<u64>,
    time: Option<String>,
    summary: Option<Summary>,
    /// Each with whether it was looked at before, where that is asked.
    folders: Vec<(Folder, bool)>,
}

impl Recorded {
    pub fn read(places: &Places) -> (Self, Trust) {
        let mut path = None;
        let mut open = || -> Result<Option<Self>> {
            owned::check(&places.data, PlaceKind::Data)?;
            let Some(registered) = registered(places)? else {
                return Ok(None);
            };
            let slot = path.insert(registered);
            if !safe_index(slot)? {
                return Ok(None);
            }
            let index = Index::open_personal(slot)?;
            let Some(commit) = index.reader.commit_file() else {
                return Ok(None);
            };
            let time = fs::symlink_metadata(slot.join(commit)).and_then(|meta| meta.modified());
            let time = jsr_sys::met::noted(time).ok().map(utc_time);
            let looked =
                |folder: &Folder| !folder.complete && !folder.seen && index.was_looked_at(folder);
            let folders = index.folders.iter();
            Ok(Some(Self {
                found: "ok",
                path: None,
                commit: Some(index.reader.commit_number()),
                time,
                folders: folders.map(|f| (f.clone(), looked(f))).collect(),
                summary: Some(index.summary.clone()),
            }))
        };
        let read = open();
        let trust = match &read {
            Ok(_) => Trust::Kept,
            Err(error) if error.kind == Kind::Locked => Trust::No,
            Err(_) => Trust::Briefly,
        };
        let without = |found| Self {
            found,
            ..Self::default()
        };
        let mut recorded = match read {
            Ok(Some(recorded)) => recorded,
            Ok(None) => without("none"),
            // On Windows the marker cannot be read while the index is being created.
            Err(error) if error.kind == Kind::Locked => without("none"),
            Err(error) if error.kind == Kind::AnotherForm => without("other-form"),
            Err(_) => without("damaged"),
        };
        recorded.path = path;
        (recorded, trust)
    }

    /// The recorded folder with exactly these path bytes.
    fn folder(&self, path: &[u8]) -> Option<&(Folder, bool)> {
        self.folders.iter().find(|(folder, _)| folder.path == path)
    }
}

fn index_state(
    index: &Recorded,
    settings: Option<&Settings>,
    working: &[WorkingFolder<'_>],
    note: &Value,
    registry: Option<&Registry>,
    unused: &[PathBuf],
    last_language_wait: Option<&journal::LanguageWait>,
) -> (Value, Vec<Value>, Value, Option<(u64, u64)>) {
    let unused: Vec<_> = unused.iter().map(|path| path_json(path)).collect();
    let index_json = json!({
        "found": index.found, "commit": index.commit, "last_commit": index.time,
        "made_again_because": registry.and_then(|r| r.entry().ok()).and_then(|e| e.because.as_deref()),
        "unused_folders": unused,
    });
    let folders = settings.map_or_else(Vec::new, |s| folder_state(s, working, index, note));
    let (files, waiting) = file_state(index.summary.as_ref(), last_language_wait);
    (index_json, folders, files, waiting)
}

fn folder_state(
    settings: &Settings,
    working: &[WorkingFolder<'_>],
    index: &Recorded,
    note: &Value,
) -> Vec<Value> {
    let excluded = whole_exclusions(working);
    let observations: BTreeMap<_, _> = note["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = decode_path(
                entry["path"].as_str().map(str::to_owned),
                entry["path_hex"].as_str().map(str::to_owned),
            )
            .ok()?;
            Some((path, entry))
        })
        .collect();
    let mut folders: Vec<_> = settings
        .folders
        .iter()
        .map(|choice| {
            let path = choice.path.as_path();
            let root = working
                .iter()
                .find(|root| root.choices().any(|choice| choice == path))
                .map_or(path, |root| root.path);
            let row = index.folder(root.as_os_str().as_encoded_bytes());
            let note = observations.get(root).copied().unwrap_or(&Value::Null);
            let left_out = excluded.get(path);
            let complete = time_field(&note["complete"]);
            let look = if left_out.is_some() {
                "left-out"
            } else {
                match row {
                    Some((row, _)) if row.complete => "complete",
                    Some((row, _)) if row.seen && note["look"] == "leaving" => "leaving",
                    Some((row, _)) if row.seen => "incomplete",
                    Some((_, looked))
                        if complete.is_some() || note["look"] == "not-seen" || *looked =>
                    {
                        "not-seen"
                    }
                    None => match note["look"].as_str() {
                        Some(look @ ("complete" | "not-seen" | "incomplete" | "leaving")) => look,
                        _ if complete.is_some() => "complete",
                        _ => "never",
                    },
                    _ => "never",
                }
            };
            let mut entry = path_json(path);
            entry["inside"] = if root == path {
                Value::Null
            } else {
                let (field, value) = path_fields(root);
                if field == "path" {
                    json!(value)
                } else {
                    json!({"path_hex": value})
                }
            };
            entry["look"] = json!(look);
            entry["last_complete"] = json!(complete);
            entry["left_out_as_a_whole_by"] = json!(left_out);
            entry
        })
        .collect();
    for (row, _) in &index.folders {
        let Ok(path) = jsr_sys::os_string(&row.path).map(PathBuf::from) else {
            continue;
        };
        let chosen = if plant("state-duplicates-nested-folder") {
            working.iter().any(|choice| choice.path == path)
        } else {
            settings
                .folders
                .iter()
                .any(|choice| jsr_sys::choice_bytes(&choice.path) == jsr_sys::choice_bytes(&path))
        };
        if chosen {
            continue;
        }
        let mut entry = path_json(&path);
        entry["inside"] = Value::Null;
        entry["look"] = json!("leaving");
        entry["last_complete"] = json!(
            observations
                .get(&path)
                .and_then(|entry| time_field(&entry["complete"]))
        );
        entry["left_out_as_a_whole_by"] = Value::Null;
        folders.push(entry);
    }
    folders
}

/// Why nothing of a file could be read, by what the listing says of it; none for any other file.
pub fn failed_reason(outcome: &str) -> Option<&str> {
    outcome.strip_prefix("failed ").or_else(|| {
        (outcome == "died"
            || outcome.starts_with("unopened ")
            || outcome.starts_with("over ")
            || outcome == "unknown-record")
            .then_some(outcome)
    })
}

fn file_state(
    summary: Option<&Summary>,
    last_language_wait: Option<&journal::LanguageWait>,
) -> (Value, Option<(u64, u64)>) {
    let meaning = summary.map(Summary::meaning_coverage);
    let get = |outcome| summary.map(|s| s.outcomes.get(outcome).copied().unwrap_or(0));
    let failed = summary.map(|s| {
        let mut failed = BTreeMap::new();
        for (outcome, count) in &s.outcomes {
            if let Some(reason) = failed_reason(outcome) {
                *failed.entry(reason.to_owned()).or_insert(0u64) += count;
            }
        }
        failed
    });
    // Pages an earlier version of the cheap reader's steps read: searchable as they are, and
    // read once more by the next full runs (`jsr_scans::earlier_steps`).
    let again = summary.map(|s| {
        s.recognition
            .served
            .iter()
            .filter(|(maker, _)| {
                jsr_scans::earlier_steps(maker) && !plant("state-earlier-steps-uncounted")
            })
            .fold(0u64, |n, (_, pages)| n.saturating_add(*pages))
    });
    let waiting = summary.zip(meaning.as_ref()).map(|(s, m)| {
        let from_full = last_language_wait.map_or(0, |w| w.retained_pages(s));
        let again = again.unwrap_or(0);
        (
            s.recognition
                .waiting
                .max(from_full)
                .max(s.recognition.waiting.saturating_add(again)),
            m.waiting(),
        )
    });
    (
        json!({
            "listed": summary.map(|s| s.places),
            "findable_by_words": summary.map(Summary::findable),
            "waiting": {
                "reading": get("waiting"),
                "recognition": waiting.map(|(pages, _)| pages),
                "recognition_again": again,
                "vectors": waiting.map(|(_, vectors)| vectors),
            },
            "failed": failed,
            "without_text": get("no-text"),
            // Of a kind that no reader reads: found by name only.
            "unread_kind": get("unread-kind").filter(|_| !plant("state-unread-kinds-untold")),
            "not_on_this_machine": get("not on this machine"),
            "with_vectors_share": meaning.map(|m| if m.eligible == 0 { 0.0 } else { m.served as f64 / m.eligible as f64 }),
        }),
        waiting,
    )
}

fn size(path: &Path, excluded: &[&Path]) -> Option<u64> {
    match fs::symlink_metadata(path) {
        Ok(meta) if physical_directory(&meta) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(0),
        _ => return None,
    }
    let roots = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(0),
        Err(_) => return None,
    };
    let mut pending = vec![roots];
    let mut bytes = 0u64;
    while let Some(entries) = pending.last_mut() {
        let Some(entry) = entries.next() else {
            pending.pop();
            continue;
        };
        let entry = entry.ok()?;
        let path = entry.path();
        if excluded.contains(&path.as_path()) {
            continue;
        }
        let metadata = entry.metadata().ok()?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        if metadata.is_file() {
            bytes = bytes.checked_add(metadata.len())?;
        } else if physical_directory(&metadata) {
            pending.push(fs::read_dir(path).ok()?);
        }
    }
    Some(bytes)
}

pub(super) fn physical_directory(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    metadata.is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_run_has_looked_only_when_it_came_to_its_end() {
        let event = |name: &str, hour: u64, fields: &[(&str, &str)]| Event {
            name: name.into(),
            time: format!("2026-12-22T{hour:02}:00:00Z"),
            run: hour,
            fields: fields
                .iter()
                .map(|(key, value)| ((*key).into(), (*value).into()))
                .collect(),
        };
        let start = |hour| event("start", hour, &[]);
        let end = |hour, reason: &str| event("end", hour, &[("reason", reason)]);
        let look = |runs: &[(Event, Option<Event>)]| {
            let look = full_look(runs.iter().map(|(start, end)| (start, end.as_ref())));
            let hour = |time: Option<String>| time.map(|time| time[11..13].to_owned());
            (hour(look.finished), hour(look.broke))
        };
        let some = |hour: &str| Some(hour.to_owned());
        let done = || (start(1), Some(end(1, "done")));
        assert_eq!(look(&[]), (None, None));
        assert_eq!(look(&[done()]), (some("01"), None));
        // Cut short by its time or by changed settings: nothing broke, the look isn't over.
        for reason in ["slice-over", "settings-changed"] {
            let cut = (start(2), Some(end(2, reason)));
            assert_eq!(look(&[done(), cut]), (some("01"), None), "{reason}");
        }
        // Stopped with the window, noted as died by the next run or not yet.
        let died = event("died", 3, &[]);
        assert_eq!(look(&[(start(2), Some(died))]), (None, some("02")));
        assert_eq!(look(&[(start(2), None)]), (None, some("02")));
        let failed = |hour| (start(hour), Some(end(hour, "failed")));
        assert_eq!(look(&[done(), failed(2)]), (some("01"), some("02")));
        // Only the last ones in a row count, and the last one's start is the one named.
        let breaks = |runs: &[(Event, Option<Event>)]| {
            full_look(runs.iter().map(|(start, end)| (start, end.as_ref()))).breaks
        };
        let cut = (start(3), Some(end(3, "slice-over")));
        let runs = [failed(1), failed(2), cut, failed(4), (start(5), None)];
        assert_eq!(look(&runs), (None, some("05")));
        assert_eq!(breaks(&runs), 2);
        assert_eq!(breaks(&runs[..3]), 0);
        // The last one that ended says whether it made room, not one before or after it.
        let gave_way = |reasons: &[&str]| {
            let runs = reasons.iter().zip(1..).map(|(reason, hour)| {
                let ended = !reason.is_empty();
                (start(hour), ended.then(|| end(hour, reason)))
            });
            let runs: Vec<_> = runs.collect();
            full_look(runs.iter().map(|(start, end)| (start, end.as_ref()))).gave_way
        };
        assert!(gave_way(&["done", "settings-changed"]));
        assert!(gave_way(&["settings-changed", ""]));
        assert!(!gave_way(&["settings-changed", "slice-over"]));
        assert!(!gave_way(&["settings-changed", "done"]));
        assert!(!gave_way(&[]));
    }

    #[test]
    fn a_run_that_only_forgets_has_looked_at_nothing() {
        let run = |purpose: &[(&str, &str)]| Event {
            name: "start".into(),
            time: "2026-12-22T01:00:00Z".into(),
            run: 1,
            fields: (purpose.iter().chain(&[("kind", "full")]))
                .map(|(key, value)| ((*key).into(), (*value).into()))
                .collect(),
        };
        assert!(looked(&run(&[]), "full"));
        assert!(looked(&run(&[("purpose", "rebuild")]), "full"));
        assert!(!looked(&run(&[("purpose", "forget")]), "full"));
        assert!(!looked(&run(&[]), "light"));
    }

    #[test]
    fn pages_an_earlier_reader_read_wait_to_be_read_again() {
        let data = "data=7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2";
        let maker = |steps: &str| {
            format!("tesseract {steps};program=5.5.0;language=eng;{data};oem=1;psm=3")
        };
        let mut summary = Summary::default();
        summary.recognition.waiting = 4;
        summary.recognition.served.insert(maker("2"), 900);
        summary
            .recognition
            .served
            .insert(maker(jsr_scans::cheap::VERSION), 100);
        summary
            .recognition
            .served
            .insert("ppocr6-small;line-finder=x".into(), 7);
        let (files, waiting) = file_state(Some(&summary), None);
        assert_eq!(files["waiting"]["recognition"], 904, "{files}");
        assert_eq!(files["waiting"]["recognition_again"], 900, "{files}");
        assert_eq!(waiting.map(|w| w.0), Some(904));
        // All read again: only the present steps serve, and nothing waits.
        summary.recognition.waiting = 0;
        summary.recognition.served.clear();
        summary
            .recognition
            .served
            .insert(maker(jsr_scans::cheap::VERSION), 1000);
        let (files, waiting) = file_state(Some(&summary), None);
        assert_eq!(files["waiting"]["recognition"], 0, "{files}");
        assert_eq!(files["waiting"]["recognition_again"], 0);
        assert_eq!(waiting.map(|w| w.0), Some(0));
    }
}
