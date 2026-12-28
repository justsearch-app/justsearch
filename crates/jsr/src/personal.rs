//! The settings commands, which format the library's settings calls, and the per-user run.
pub(super) mod data;
pub(super) mod models;
pub(super) mod programs;
mod renew;
mod replace;
pub(super) mod schedule;
pub(super) mod state;
mod ties;

use crate::{help, reading_engine, text, usage};
use jsr_api::personal::rebuild::{Mode, Pass};
use jsr_api::{
    Mine, SettingsView,
    personal::{
        CHECK_SCOPE_CHANGED, Forms, REGISTRY_FORM, Registered, Registry, ahead,
        check_compatibility, forgetting, index_marker_form, journal, newer_index, next, path_json,
        safe_index, scoped_check_stamp, stop, utc_now, whole_exclusions,
    },
};
use jsr_engine::{Error, Kind, Options, Result, RunFacts, Slice, SliceEnd, plant};
use jsr_settings::{
    Edit, Pace, Settings, Switch, Work, WorkingFolder, decode_path, display_path, path_fields,
    utc_time, working_set,
};
use jsr_sys::{PlaceKind, Places, owned};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    cell::Cell,
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

/// The library's view of the person's index, given the folder that holds this program.
pub(super) fn mine() -> Result<Mine> {
    Mine::new(own_folder()?)
}

pub(super) fn newer_refusal(error: &jsr_api::Error) -> bool {
    error.kind == jsr_api::ErrorKind::OtherForm
        && (error.message.contains(jsr_store::NEWER_DATA)
            || (!plant("unverified-repeats-json")
                && error.message == jsr_api::personal::UNVERIFIED_INDEX))
}

/// The folder that holds this program and the model programs.
pub(super) fn own_folder() -> Result<PathBuf> {
    let program = std::env::current_exe()?;
    program
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Error::new(Kind::Refused, "this program's folder is not known"))
}

pub(super) fn settings(command: &str, args: &[OsString]) -> Result<u8> {
    let json = args.iter().any(|arg| arg == "--json");
    let args: Vec<_> = args
        .iter()
        .filter(|arg| *arg != "--json")
        .map(OsString::as_os_str)
        .collect();
    let mine = mine()?;
    let snapshot = mine.settings()?;
    let exclusion = |mode: &OsStr, folder, entry| -> Result<_> {
        Ok(Edit::Exclusion {
            folder,
            entry: text(entry)?.to_owned(),
            leave_out: mode == "leave-out",
        })
    };
    let edit = match (command, args.as_slice()) {
        (_, []) => None,
        ("folders", [verb, folder]) if *verb == "first" => {
            Some(Edit::PrepareFirst(Some(folder.into())))
        }
        ("folders", [verb]) if *verb == "normal-order" => Some(Edit::PrepareFirst(None)),
        ("folders", [verb, folder]) if *verb == "add" => {
            Some(Edit::AddWithoutPrograms(folder.into()))
        }
        ("folders", [verb, folder]) if *verb == "with-programs" || *verb == "without-programs" => {
            Some(Edit::Programs {
                folder: folder.into(),
                leave_out: *verb == "without-programs",
            })
        }
        ("folders", [verb, from, to]) if *verb == "relocate" => Some(Edit::Relocate {
            from: from.into(),
            to: to.into(),
        }),
        ("folders", [verb, folder]) if *verb == "remove" => Some(Edit::Remove(folder.into())),
        ("folders", [verb, folder, entry]) if *verb == "leave-out" || *verb == "take-in" => {
            // Taken as the name of a file it would leave nothing out, and the person would not know.
            if *verb == "leave-out"
                && !text(entry)?.ends_with('/')
                && Path::new(folder).join(entry).is_dir()
                && !plant("leave-out-takes-a-folder-for-a-file")
            {
                return Err(Error::new(
                    Kind::Usage,
                    format!("{0} is a folder. To leave it out, write {0}/", text(entry)?),
                ));
            }
            Some(exclusion(verb, Some(folder.into()), entry)?)
        }
        ("settings", [verb, entry]) if *verb == "leave-out" || *verb == "take-in" => {
            let name = text(entry)?;
            if *verb == "leave-out" && !name.ends_with('/') && !name.contains('*') {
                eprintln!(
                    "This leaves out files named {name}. For folders of that name write {name}/"
                );
            }
            Some(exclusion(verb, None, entry)?)
        }
        ("settings", [verb, languages @ ..])
            if *verb == "ocr-languages" && !languages.is_empty() =>
        {
            Some(Edit::Languages(
                languages
                    .iter()
                    .map(|l| text(l).map(str::to_owned))
                    .collect::<Result<_>>()?,
            ))
        }
        ("settings", [verb, value]) if *verb == "work" => Some(Edit::Work(match text(value)? {
            "on" => Work::On,
            "paused" => Work::Paused,
            _ => return Err(usage("settings work on|paused")),
        })),
        ("settings", [verb, value]) if *verb == "pace" => Some(Edit::Pace(match text(value)? {
            "gentle" => Pace::Gentle,
            "full" => Pace::Full,
            _ => return Err(usage("settings pace gentle|full")),
        })),
        ("settings", [verb, value]) if *verb == "pictures" || *verb == "recordings" => {
            let switch = match text(value)? {
                "on" => Switch::On,
                "off" => Switch::Off,
                _ => return Err(usage("settings pictures|recordings on|off")),
            };
            Some(if *verb == "pictures" {
                Edit::Pictures(switch)
            } else {
                Edit::Recordings(switch)
            })
        }
        _ => return Err(usage(&format!("see jsr help {command}"))),
    };
    let view = match edit {
        Some(edit) => mine.change(snapshot.settings.change, edit)?,
        None => snapshot,
    };
    if command == "folders" {
        show_folders(&view, json);
    } else {
        show_settings(&view, json);
    }
    Ok(0)
}

fn show_folders(view: &SettingsView, json_output: bool) {
    if json_output {
        println!("{}", view.folders_json());
    } else {
        if let Some(warning) = view.warning {
            eprintln!("{warning}");
        }
        print_folders(&view.settings);
    }
}

fn print_folders(settings: &Settings) {
    let working = working_set(settings);
    let exclusions = whole_exclusions(&working);
    println!("Chosen folders");
    let first = settings.first_folder();
    for folder in &settings.folders {
        println!(
            "  {}",
            jsr_engine::format_path(folder.path.as_os_str().as_encoded_bytes())
        );
        if first == Some(folder.path.as_path()) {
            println!("    prepare first");
        }
        for entry in &folder.left_out {
            println!("    left out {entry:?}");
        }
        if !folder.homes_without_programs().is_empty() {
            println!(
                "    left out what programs store in it (AppData and names that begin with a dot); \
                 with-programs <folder> takes it in"
            );
        }
        if let Some(entry) = exclusions.get(folder.path.as_path()) {
            println!("    left out as a whole by {entry:?}");
        }
    }
    if settings.folders.is_empty() {
        println!("  none");
    }
    println!("Working set");
    if working.is_empty() {
        println!("  none");
    }
    for folder in working {
        println!(
            "  {}",
            jsr_engine::format_path(folder.path.as_os_str().as_encoded_bytes())
        );
    }
}

fn show_settings(view: &SettingsView, json_output: bool) {
    let languages = view.languages();
    if json_output {
        println!("{}", view.json_with(&languages));
    } else {
        let settings = &view.settings;
        let source = |key| view.source(key);
        let note = view.ocr_note();
        if let Some(warning) = view.warning {
            eprintln!("{warning}");
        }
        println!("Folders ({})", source("folders"));
        print_folders(settings);
        println!("Left out everywhere ({})", source("left_out_everywhere"));
        for entry in &settings.left_out_everywhere {
            println!("  {entry:?}");
        }
        println!("OCR languages ({})", source("ocr_languages"));
        for (language, status) in languages {
            println!("  {language} ({status})");
        }
        println!("  {note}");
        println!(
            "Work {} ({})",
            json!(settings.work).as_str().unwrap_or_default(),
            source("work.state")
        );
        println!(
            "Pace {} ({})",
            json!(settings.pace).as_str().unwrap_or_default(),
            source("work.pace")
        );
        println!(
            "Picture search {} ({})",
            json!(settings.pictures).as_str().unwrap_or_default(),
            source("work.pictures")
        );
        println!(
            "Speech search {} ({})",
            json!(settings.recordings).as_str().unwrap_or_default(),
            source("work.recordings")
        );
    }
}

fn register(places: &Places) -> Result<Registry> {
    for number in 1..=u64::MAX {
        let path = places.index(number);
        match fs::symlink_metadata(&path) {
            Ok(_) if !jsr_engine::plant("personal-adopts-stranger-slot") => continue,
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        return publish_registry(places, number, &path);
    }
    Err(Error::new(Kind::Refused, "no unused index slot"))
}

fn index_entry(number: u64, path: &Path) -> Registered {
    let (name, value) = path_fields(path);
    let (text, hex) = if name == "path" {
        (Some(value), None)
    } else {
        (None, Some(value))
    };
    Registered {
        number,
        path: text,
        path_hex: hex,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        forms: Forms {
            settings: jsr_settings::FORM,
            engine: jsr_engine::PERSONAL_ENGINE_FORM,
            commit: jsr_store::COMMIT_FORM,
            run_table: jsr_store::RUN_FORM,
            extensions: Default::default(),
        },
        because: None,
        extensions: Default::default(),
    }
}

fn publish_registry(places: &Places, number: u64, path: &Path) -> Result<Registry> {
    let registry = Registry {
        form: REGISTRY_FORM,
        indexes: vec![index_entry(number, path)],
        model_consents: Vec::new(),
        extensions: Default::default(),
    };
    if !plant("personal-first-index-unregistered") {
        registry.save(places)?;
    }
    stop("registered");
    Ok(registry)
}

fn recover_registry(places: &Places) -> Result<()> {
    if !fs::symlink_metadata(places.data.join("indexes.json"))
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        || plant("registry-lost-starts-new-index")
    {
        return Ok(());
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(&places.data)? {
        let entry = entry?;
        if entry.file_type()?.is_dir()
            && let Some(form) = index_marker_form(&entry.path())?
        {
            if form > jsr_store::SEARCH_FORM {
                return Err(newer_index());
            }
            found.push(entry.path());
        }
    }
    match found.as_slice() {
        [] => Ok(()),
        [path] => {
            let number = path
                .file_name()
                .and_then(OsStr::to_str)
                .and_then(|name| name.strip_prefix("index-"))
                .and_then(|name| name.parse::<u64>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(1);
            publish_registry(places, number, path).map(|_| ())
        }
        _ => {
            found.sort();
            Err(Error::new(
                Kind::Refused,
                format!(
                    "several index folders found: {}",
                    found
                        .iter()
                        .map(|path| jsr_engine::format_path(path.as_os_str().as_encoded_bytes()))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ))
        }
    }
}

pub(super) fn index_arg(path: &OsStr) -> Result<Cow<'_, Path>> {
    if path != "mine" {
        return Ok(Cow::Borrowed(Path::new(path)));
    }
    Ok(Cow::Owned(jsr_api::personal::index_path(&Places::find()?)?))
}

/// The index an argument names. The personal one has nothing to show before its first commit.
/// The personal one answers as the person's current choices say (`personal::leave_out`).
pub(super) fn open_index(path: &OsStr) -> Result<jsr_engine::Index> {
    let mut index = open_index_whole(path)?;
    if path == "mine" {
        jsr_api::personal::leave_out(&mut index, &Places::find()?, "")?;
    }
    Ok(index)
}

/// The index an argument names, with everything it holds: for checking it.
pub(super) fn open_index_whole(path: &OsStr) -> Result<jsr_engine::Index> {
    let index = jsr_engine::Index::open(&index_arg(path)?)?;
    if path == "mine" && index.reader.commit_number() == 0 {
        return Err(jsr_api::personal::no_index());
    }
    Ok(index)
}

pub(super) fn refuse_mine(path: &OsStr) -> Result<()> {
    if path == "mine" {
        return Err(usage(
            "use jsr run or jsr rebuild for the personal index. Use ./mine for a folder named mine.",
        ));
    }
    Ok(())
}

pub(super) const MODEL_USAGE: &str =
    "the model now comes from jsr models; omit model and library paths";

pub(super) fn model_path(arg: &OsStr) -> bool {
    matches!(
        arg.to_str(),
        Some("--models" | "--runner" | "--meaning-model" | "--meaning-runner" | "--runtime")
    )
}

/// Only the files asked for with "Read it next": the window starts it so on battery.
const ASKED_ONLY: &str = "--asked-files";

pub(super) fn run(args: &[OsString]) -> Result<u8> {
    if let Some((scope, rest)) = args.split_first().and_then(|(arg, rest)| {
        arg.to_str()?
            .strip_prefix("--window-scope=")
            .map(|scope| (scope, rest))
    }) {
        if scope.len() != 64 || !scope.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(usage("invalid Window folder scope"));
        }
        run_personal(rest, Mode::Check, Some(scope))
    } else {
        run_personal(args, Mode::Check, None)
    }
}

pub(super) fn rebuild(args: &[OsString]) -> Result<u8> {
    let (mode, args) = Mode::command(args)?;
    run_personal(&args, mode, None)
}

/// `jsr forget mine`: what has no file any more goes now. A run that reads stops for it, and
/// afterwards goes on where it was.
pub(super) fn forget() -> Result<u8> {
    let places = Places::find()?;
    match skip_reason(&Settings::read_for_run(&places)) {
        None | Some(("paused", _)) => {}
        // The run says what is missing.
        Some(_) => return run_personal(&[], Mode::Check, None),
    }
    let until = Instant::now() + FORGET_WAIT;
    let mut sent = false;
    let code = loop {
        // Another run may answer meanwhile, for somebody who asked before. That something was
        // left it told only them, so each request gets a run of its own.
        if !sent || !plant("a-second-request-trusts-the-first") {
            forgetting::ask(&places)?;
            sent = true;
        }
        match run_personal(&[], Mode::Forget, None)? {
            3 if !forgetting::asked(&places) && plant("a-second-request-trusts-the-first") => {
                break 0;
            }
            3 if Instant::now() < until => std::thread::sleep(Duration::from_millis(250)),
            code => break code,
        }
    };
    if code == 3 {
        println!("another run is still working; the next one does it");
    }
    Ok(code)
}

const FORGET_WAITS: [&str; 2] = [
    "not everything could go yet; the next runs try again",
    "there is not enough free space on the disk to write the index anew; the next runs try again",
];
/// How long to wait for a run that is ending to make room for this one.
const FORGET_WAIT: Duration = Duration::from_secs(60);
/// A window or an assistant holds an earlier state of the index only while it answers.
const LET_GO: Duration = Duration::from_secs(10);

fn has_scope(expected: Option<&str>, places: &Places, settings: Option<&Settings>) -> bool {
    expected.is_none_or(|expected| {
        settings.is_some_and(|settings| scoped_check_stamp(places, settings) == expected)
    })
}

fn run_personal(args: &[OsString], mode: Mode, expected_scope: Option<&str>) -> Result<u8> {
    if args.iter().any(|a| model_path(a)) {
        return Err(usage(MODEL_USAGE));
    }
    let only = args.iter().any(|arg| arg == ASKED_ONLY);
    let args: Vec<_> = args
        .iter()
        .filter(|arg| *arg != ASKED_ONLY)
        .cloned()
        .collect();
    let (mut options, paths, bounds, light) = Options::parse_run(&args)?;
    if options.help {
        return help(mode.help());
    }
    if !paths.is_empty() {
        return Err(usage("run takes no folder or index path"));
    }
    let places = Places::find()?;
    let journal = journal::Journal::new(&places.run);
    let initial = Settings::read_for_run(&places);
    if !has_scope(expected_scope, &places, initial.as_ref().ok()) {
        return Ok(CHECK_SCOPE_CHANGED);
    }
    if !plant("older-program-writes") {
        check_compatibility(&places, &initial)?;
    }
    if mode == Mode::Recover {
        replace::manual_allowed(&places)?;
    }
    let asked = mode == Mode::Forget || !mode.again() && forgetting::asked(&places);
    if let Some((reason, message)) = skip_unless_asked(&initial, asked) {
        prepare_run_place(&places, false)?;
        journal.skip(reason)?;
        if let Err(error) = initial {
            eprintln!("jsr: {error}");
            return Ok(1);
        }
        println!("{message}");
        return Ok(if mode.again() { 5 } else { 0 });
    }
    let initial = initial?;
    prepare_run_place(&places, true)?;
    let _hold = if plant("personal-run-without-lock") {
        None
    } else {
        match take_run_lock(&places.run.join("run-lock")).map_err(run_io) {
            Ok(hold) => Some(hold),
            Err(error) if error.kind == Kind::Locked => return Ok(3),
            Err(_) if !places.run.exists() => {
                return Err(Error::new(Kind::Refused, DELETED_NOW));
            }
            Err(error) => return Err(error),
        }
    };
    stop("run-locked");
    // Also what was asked for while this one waited for the lock, or done by the one before.
    let asked = mode == Mode::Forget || !mode.again() && forgetting::asked(&places);
    let started = Instant::now();
    let held = Settings::read_for_run(&places);
    if !has_scope(expected_scope, &places, held.as_ref().ok()) {
        return Ok(CHECK_SCOPE_CHANGED);
    }
    let settings_gone = initial.change.is_some()
        && held.as_ref().is_ok_and(|held| held.change.is_none())
        && !plant("run-goes-on-after-a-deletion");
    if settings_gone || place_gone(&places)? {
        drop(_hold);
        leave_deleted_places(&places);
        return Err(Error::new(Kind::Refused, DELETED_NOW));
    }
    if !plant("older-program-writes") {
        check_compatibility(&places, &held)?;
    }
    let settings = held.as_ref().unwrap_or(&initial);
    let change = held.as_ref().ok().and_then(|settings| settings.change);
    if !mode.again() && skip_unless_asked(&held, asked).is_none() {
        recover_registry(&places)?;
    }
    if mode == Mode::Recover {
        replace::manual_allowed(&places)?;
    }
    let choices = held.as_ref().ok().map(jsr_api::personal::choices_mark);
    // A light run reads no scans, one that makes the index anew has every file before it, and one
    // that only forgets reads nothing.
    let reads = !mode.again() && mode != Mode::Forget && settings.work != Work::Paused;
    let next = if light || !reads || asked && plant("forgetting-keeps-files-asked-for-waiting") {
        None
    } else {
        Some(next::Taken::take(&places))
    };
    // A run that only forgets has looked at no file, and must not pass for one that has.
    let purpose = match mode {
        Mode::Again(_) => Some("rebuild"),
        Mode::Forget if !plant("forgetting-passes-for-a-look") => Some("forget"),
        _ if asked && settings.work == Work::Paused => Some("forget"),
        _ => None,
    };
    let (number, stopped) = journal.start_with(change, choices.as_deref(), light, purpose)?;
    stop("started");
    let current_places = places.clone();
    let again = mode.again();
    let taken = next.clone();
    let progress = places.run.join("progress.json");
    let progress_warning = Cell::new(false);
    let slice = Slice::new(
        bounds,
        light,
        number,
        started,
        stopped,
        move || {
            Settings::read_for_run(&current_places).map_or(true, |settings| {
                settings.change != change || skip_unless_asked(&Ok(settings), asked).is_some()
            }) || !asked
                && !again
                && forgetting::asked(&current_places)
                && !plant("forget-now-waits-for-the-reading")
                || taken
                    .as_ref()
                    .is_some_and(|next| next.overtaken(&current_places))
        },
        move |note| {
            let saved = save_note(
                &progress,
                &json!({
                    "run": number, "work": note.work.name(), "since": utc_time(note.since),
                    "last_commit": note.last_commit.map(utc_time),
                }),
            );
            match saved {
                Ok(()) => stop("progress-written"),
                Err(error) if plant("run-fails-on-note") => return Err(error),
                Err(error) if !progress_warning.replace(true) => {
                    eprintln!("jsr: could not write progress.json: {error}");
                }
                Err(_) => {}
            }
            Ok(())
        },
    );
    if let Ok(slice) = &slice {
        if !again {
            let pace = json!(settings.pace);
            let (at, warned) = (places.clone(), Cell::new(false));
            slice.tell_ahead(ahead::learned(&places, &pace), move |note| {
                if let Err(error) = ahead::save(&at, note, &pace)
                    && !warned.replace(true)
                {
                    eprintln!("jsr: could not write {}: {error}", ahead::FILE);
                }
            });
        }
        if let Some(next) = next.filter(|next| only || !next.files.is_empty()) {
            let at = places.clone();
            slice.read_first(next.files.clone(), only, move |before, left| {
                if let Err(error) = next.answer(&at, before, left) {
                    eprintln!("jsr: could not say what became of the files asked for: {error}");
                }
            });
        }
    }
    let mut working = None;
    let mut opening = true;
    let mut replaced = None;
    let mut staged = Pass::default();
    let mut forgot = Forgot::default();
    let mut models = None;
    let default_reading = options.default_reading;
    let mut system_reader = !cfg!(windows);
    let result: Result<()> = (|| {
        if !plant("run-keeps-scratch") {
            owned::reset_scratch(&places.run.join("scratch"))?;
        }
        stop("scratch-emptied");
        owned::remove_pending(
            &places.run,
            &["journal.log", "looks.json", "progress.json", ahead::FILE],
        )?;
        owned::remove_pending(&places.data, &["indexes.json"])?;
        let slice = slice
            .as_ref()
            .map_err(|error| Error::new(error.kind, &error.message))?;
        if skip_unless_asked(&held, asked).is_some() {
            return Ok(());
        }
        let selected = working.insert(working_set(settings));
        let personal = mine()?;
        options.select_meaning(personal.meaning_options());
        options.look = personal.look_options();
        options.listen = personal.listen_options();
        if !light && default_reading {
            personal.select_reader(&mut options);
            system_reader = options.route != jsr_scans::Route::Heavy;
        }
        models = Some(
            options
                .models
                .iter()
                .chain(options.second.iter().map(|own| &own.models))
                .chain(options.meaning.model.iter())
                .chain(options.look.iter().map(|look| &look.model))
                .chain(options.listen.iter().map(|listen| &listen.model))
                .map(|path| display_path(path))
                .collect::<Vec<_>>(),
        );
        run_index(
            started
                .checked_add(Duration::from_millis(bounds.slice_ms))
                .unwrap_or(started),
            options,
            settings,
            selected,
            &places,
            slice.clone(),
            &mut opening,
            mode,
            &mut replaced,
            &mut staged,
            asked,
            &mut forgot,
        )
    })();
    let mut facts = slice
        .as_ref()
        .map_or_else(|_| RunFacts::default(), |slice| slice.facts());
    let mut installed = None;
    if !light && working.is_some() && system_reader {
        use jsr_scans::cheap;
        let budget = Duration::from_millis(bounds.slice_ms)
            .saturating_sub(started.elapsed())
            .min(Duration::from_millis(100));
        let deadline = Instant::now() + budget;
        if !budget.is_zero() {
            installed = cheap::installation(budget).ok();
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if default_reading
            && facts.recogniser.is_none()
            && !left.is_zero()
            && !plant("run-forgets-idle-recogniser")
            && let Some(reader) = &installed
            && let Ok((version, language)) = reader.default_identity(left)
        {
            facts.recogniser = Some(format!("tesseract {version}"));
            facts
                .languages
                .get_or_insert_with(|| language.split('+').map(str::to_owned).collect());
        }
    }
    let unseen = working.as_ref().map_or(settings.folders.len(), |working| {
        working
            .iter()
            .filter(|folder| {
                !facts
                    .walks
                    .get(folder.path.as_os_str().as_encoded_bytes())
                    .is_some_and(|(seen, _)| *seen)
            })
            .count()
    });
    let complete = working.as_ref().is_some_and(|working| {
        working.iter().all(|folder| {
            facts
                .walks
                .get(folder.path.as_os_str().as_encoded_bytes())
                .is_some_and(|(_, at)| at.is_some())
        })
    });
    // A staging run describes a different index until the registry is switched.
    let looks = save_looks(
        !mode.again() || replaced.is_some(),
        &places,
        number,
        settings,
        working.as_deref().unwrap_or(&[]),
        &facts,
        json!({
            "recogniser": facts.recogniser, "languages": facts.languages,
            "models": models, "installed_languages": if !facts.waiting_languages.is_empty() {
                facts.languages.clone()
            } else { installed.map(|reader| reader.languages) },
        }),
    );
    if looks.is_ok() && (!mode.again() || replaced.is_some()) {
        stop("looks-written");
    }
    let result = match looks {
        Err(error) if plant("run-fails-on-note") => result.and(Err(error)),
        Err(error) => {
            eprintln!("jsr: could not write looks.json: {error}");
            result
        }
        Ok(()) => result,
    };
    let (reason, exit) = match &result {
        Err(error)
            if opening
                && matches!(
                    error.kind,
                    Kind::Refused | Kind::AnotherForm | Kind::Damaged
                ) =>
        {
            (
                "index-refused",
                if error.kind == Kind::Damaged { 2 } else { 1 },
            )
        }
        Err(error) => (
            "failed",
            match error.kind {
                Kind::Damaged => 2,
                Kind::Locked if plant("run-confuses-index-lock-with-run-lock") => 3,
                _ => 1,
            },
        ),
        Ok(()) if mode.again() => staged.outcome(replaced.is_some()),
        Ok(()) => (
            match slice.as_ref().ok().and_then(|slice| slice.end()) {
                Some(SliceEnd::SliceOver) => "slice-over",
                Some(SliceEnd::SettingsChanged) => "settings-changed",
                None if facts.did_work => "done",
                None => "nothing-to-do",
            },
            0,
        ),
    };
    let mut line = format!(
        "end {} run={number} reason={reason} listed={} read={} failed={} peak_mb={} complete={} not_seen={unseen} waiting_pages={} waiting_vectors={} waiting_looks={} waiting_sounds={}",
        utc_now(),
        facts.listed,
        facts.read,
        facts.failed,
        crate::ALLOCATOR.max_allocated().div_ceil(1 << 20),
        if complete { "yes" } else { "no" },
        facts.waiting_pages,
        facts.waiting_vectors,
        facts.waiting_looks,
        facts.waiting_sounds,
    );
    if !light {
        line.push_str(&format!(
            " waiting_photos={} waiting_scenes={} waiting_reader_pages={} waiting_language_pages={} waiting_languages={}",
            facts.waiting_photos,
            facts.waiting_scenes,
            facts.waiting_reader_pages,
            facts.waiting_language_pages,
            facts.waiting_languages.join(",")
        ));
    }
    if let Err(error) = result {
        let mut why = error.to_string();
        if error.kind == Kind::Damaged {
            why.push_str(". To make it again from your files, run jsr rebuild.");
        }
        line.push_str(&format!(" why={}", json!(why)));
        eprintln!("jsr: {why}");
    }
    if mode.again() {
        line.push_str(&staged.journal(replaced.is_some()));
        if let Some(message) = staged.note {
            eprintln!("jsr: {message}");
        }
    }
    if let Some(why) = replaced {
        line.push_str(&format!(" new_index={}", json!(why)));
    }
    if forgot.contents != 0 {
        line.push_str(&format!(" forgotten={}", forgot.contents));
    }
    if forgot.indexes != 0 {
        line.push_str(&format!(" earlier_indexes_removed={}", forgot.indexes));
    }
    if let Some(why) = forgot.unfinished {
        line.push_str(&format!(" forget_waits={why}"));
    }
    if !facts.stopped.is_empty() {
        let stages: Vec<_> = facts.stopped.keys().map(|stage| stage.name()).collect();
        let reasons: Vec<_> = facts
            .stopped
            .values()
            .map(|reason| reason.replace(['\n', '\r'], " "))
            .collect();
        line.push_str(&format!(
            " stopped={} stopped_why={}",
            stages.join(","),
            json!(reasons.join("\n"))
        ));
    }
    let exit = match forgot.unfinished {
        Some(why) if mode == Mode::Forget && exit == 0 => {
            println!("{}", FORGET_WAITS[usize::from(why == "no-room")]);
            if why == "no-room" { 6 } else { 4 }
        }
        _ => exit,
    };
    line.push('\n');
    stop("before-end");
    if reason != "failed" || !plant("run-failure-unjournaled") {
        journal.append(line)?;
    }
    Ok(exit)
}

fn skip_reason(settings: &Result<Settings>) -> Option<(&'static str, &'static str)> {
    match settings {
        Err(_) => Some(("settings-unreadable", "")),
        Ok(settings) if settings.change.is_none() && !plant("personal-runs-without-settings") => {
            Some((
                "no-settings",
                "no settings yet; choose folders with jsr folders add",
            ))
        }
        Ok(settings)
            if settings.change.is_some()
                && !settings.has_own("folders")
                && !plant("personal-runs-without-folders-key") =>
        {
            Some((
                "no-settings",
                "no folders chosen yet; choose folders with jsr folders add",
            ))
        }
        Ok(settings) if settings.work == Work::Paused => Some(("paused", "work is paused")),
        Ok(_) => None,
    }
}

/// What was asked for by hand is done also while reading is paused.
fn skip_unless_asked(
    settings: &Result<Settings>,
    asked: bool,
) -> Option<(&'static str, &'static str)> {
    skip_reason(settings).filter(|(reason, _)| !asked || *reason != "paused")
}

#[derive(Default)]
struct Forgot {
    contents: u64,
    indexes: usize,
    /// Why something the person asked for is not done yet.
    unfinished: Option<&'static str>,
}

fn prepare_run_place(places: &Places, needs_index: bool) -> Result<()> {
    // On Windows the run place is inside the data place.
    if needs_index || places.run.starts_with(&places.data) {
        owned::ensure(&places.data, PlaceKind::Data).map_err(run_io)?;
        stop("data-marked");
    }
    owned::ensure(&places.run, PlaceKind::Run).map_err(run_io)?;
    Ok(())
}

fn save_note(path: &Path, note: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(note).map_err(io::Error::other)?;
    bytes.push(b'\n');
    owned::replace(path, &bytes)?;
    Ok(())
}

fn save_looks(
    live: bool,
    places: &Places,
    run: u64,
    settings: &Settings,
    working: &[WorkingFolder<'_>],
    facts: &RunFacts,
    found: Value,
) -> Result<()> {
    if !live {
        return Ok(());
    }
    let path = places.run.join("looks.json");
    let previous: BTreeMap<_, _> = owned::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|note| note["folders"].as_array().cloned())
        .into_iter()
        .flatten()
        .filter_map(|folder| {
            let path = decode_path(
                folder["path"].as_str().map(str::to_owned),
                folder["path_hex"].as_str().map(str::to_owned),
            )
            .ok()?;
            let time = folder["complete"].as_str()?;
            journal::seconds(time).map(|_| (path, time.to_owned()))
        })
        .collect();
    let times: BTreeMap<_, _> = working
        .iter()
        .flat_map(|folder| {
            let time = facts
                .walks
                .get(folder.path.as_os_str().as_encoded_bytes())
                .and_then(|(_, time)| time.map(utc_time))
                .or_else(|| previous.get(folder.path).cloned());
            folder.choices().map(move |choice| (choice, time.clone()))
        })
        .collect();
    let folders: Vec<_> = settings
        .folders
        .iter()
        .map(|folder| {
            let mut entry = path_json(&folder.path);
            if let Some((seen, complete)) = working
                .iter()
                .find(|root| root.choices().any(|choice| choice == folder.path))
                .and_then(|root| facts.walks.get(root.path.as_os_str().as_encoded_bytes()))
            {
                entry["look"] = json!(if !seen {
                    "not-seen"
                } else if complete.is_some() {
                    "complete"
                } else if facts
                    .gone
                    .contains(folder.path.as_os_str().as_encoded_bytes())
                {
                    "leaving"
                } else {
                    "incomplete"
                });
                if *seen
                    && complete.is_some()
                    && facts
                        .no_longer_here
                        .contains(folder.path.as_os_str().as_encoded_bytes())
                {
                    entry["absent_on_present_volume"] = json!(true);
                }
                if !seen {
                    let time = previous
                        .get(&folder.path)
                        .map_or("not known", String::as_str);
                    println!(
                        "not seen {} (last complete look: {time})",
                        jsr_engine::format_path(folder.path.as_os_str().as_encoded_bytes())
                    );
                }
            }
            entry["complete"] = json!(
                times
                    .get(folder.path.as_path())
                    .cloned()
                    .unwrap_or_else(|| previous.get(&folder.path).cloned())
            );
            entry
        })
        .collect();
    save_note(
        &path,
        &json!({
            "run": run, "folders": folders, "oldest_check": facts.oldest_check.map(utc_time),
            "found": found,
        }),
    )
}

/// At full pace: helpers that read scanned pages ahead and workers of the meaning model.
/// Half the processors leaves the machine usable. More than these gained nothing in trials.
fn full_pace() -> (usize, u32) {
    #[cfg(feature = "planted")]
    if let Ok(processors) = std::env::var("JSR_TEST_PROCESSORS") {
        return pace_for(processors.parse().unwrap_or(1));
    }
    pace_for(std::thread::available_parallelism().map_or(1, usize::from))
}

fn pace_for(processors: usize) -> (usize, u32) {
    let half = if plant("full-pace-ignores-processors") {
        1
    } else {
        (processors / 2).clamp(1, 8)
    };
    // One helper would only take turns with the run.
    (if half > 1 { half.min(6) } else { 0 }, half as u32)
}

#[allow(clippy::too_many_arguments)]
fn run_index(
    until: Instant,
    mut options: Options,
    settings: &Settings,
    working: &[WorkingFolder<'_>],
    places: &Places,
    slice: Rc<Slice>,
    opening: &mut bool,
    mode: Mode,
    replaced: &mut Option<&'static str>,
    staged: &mut Pass,
    asked: bool,
    forgot: &mut Forgot,
) -> Result<()> {
    let mut registry = match Registry::read(places)? {
        Some(registry) => registry,
        None if mode.again() => return Err(jsr_api::personal::no_index()),
        None => register(places)?,
    };
    let other = staged.open(mode, places, settings)?;
    if other.is_none() {
        *replaced = replace::prepare(&mut registry, places, mode == Mode::Recover)?;
    }

    let defaults = Options::default();
    let gentle = settings.pace == Pace::Gentle && !jsr_engine::plant("personal-gentle-runs-full");
    options.helpers = if gentle { 1 } else { defaults.helpers };
    options.recognize_threads = if gentle {
        1
    } else {
        defaults.recognize_threads
    };
    let (helpers, threads) = if gentle { (0, 1) } else { full_pace() };
    options.scan_helpers = helpers;
    options.meaning.threads = threads;
    if let Some(look) = &mut options.look {
        look.threads = threads;
    }
    if let Some(listen) = &mut options.listen {
        listen.threads = threads;
    }
    let full = !slice.light;
    let open = |index: &Path| {
        reading_engine(options.clone(), |options| {
            jsr_engine::Engine::open_personal(index, options, slice.clone())
        })
    };
    let open_live = |registry: &Registry| -> Result<_> {
        let index = registry.entry()?.path()?;
        safe_index(&index)?;
        open(&index)
    };
    let mut engine = if let Some(target) = &other {
        open(target.path())?
    } else {
        match open_live(&registry) {
            Err(error) => {
                *replaced = Some(replace::after_refusal(&mut registry, places, error)?);
                open_live(&registry)?
            }
            engine => engine?,
        }
    };
    stop("index-opened");
    #[cfg(not(windows))]
    if full && engine.options.default_reading && engine.options.route != jsr_scans::Route::Heavy {
        let mine = mine()?;
        let languages = settings.ocr_languages.clone();
        engine.wanted_languages = languages.clone();
        engine.previous_language_wait = journal::Journal::new(&places.run)
            .waits()
            .and_then(|(languages, _)| languages)
            .map(|w| (w.pages, w.languages));
        engine.choose_languages = Some(Box::new(move || mine.languages_for_run(&languages, until)));
    }
    #[cfg(windows)]
    let _ = (until, full);
    engine.readers = std::sync::Arc::new(jsr_engine::helper::stream::TwoLanes::for_slice(
        engine.options.helper.clone(),
    ));
    *opening = false;
    engine.forgetting = jsr_engine::Forgetting {
        only: asked && (mode == Mode::Forget || settings.work == Work::Paused),
        free: free(places),
        ..jsr_engine::Forgetting::default()
    };
    // Without the room for it a request can wait for weeks. The runs until then read as ever.
    engine.forgetting.now = asked
        && (mode == Mode::Forget
            || engine.room_to_clean()?
            || plant("forgetting-without-room-slows-every-run"));
    let mut out = io::stdout().lock();
    if !engine.reconcile_working_roots(working, places, &mut out)? {
        return Ok(());
    }
    let report = engine.reconcile(working, places, &mut out);
    let totals = engine.run_totals();
    let report = report?;
    totals?;
    let wait = slice.facts();
    if let Some(reader) = journal::ReaderWait::new(wait.waiting_reader_pages) {
        writeln!(out, "{reader}")?;
    }
    if wait.waiting_language_pages != 0 {
        writeln!(
            out,
            "{}",
            journal::LanguageWait {
                pages: wait.waiting_language_pages,
                languages: wait.waiting_languages
            }
        )?;
    }
    let mut left_out_folders = Vec::new();
    for (path, entry) in whole_exclusions(working) {
        writeln!(
            out,
            "{} left out as a whole by {entry:?}",
            jsr_engine::format_path(path.as_os_str().as_encoded_bytes())
        )?;
        let mut folder = path_json(path);
        folder["left_out_as_a_whole_by"] = json!(entry);
        left_out_folders.push(folder);
    }
    let pace = if settings.pace == Pace::Gentle {
        "gentle"
    } else {
        "full"
    };
    // Extend the same report that update prints, preserving its fields and line format.
    writeln!(
        out,
        "report {},\"pace\":{pace:?},\"helpers\":{},\"model_threads\":{},\"scan_helpers\":{},\"meaning_threads\":{},\"left_out_folders\":{}}}",
        report.strip_suffix('}').unwrap_or(&report),
        engine.options.helpers,
        engine.options.recognize_threads,
        engine.options.scan_helpers,
        engine.options.meaning.threads,
        json!(left_out_folders)
    )?;
    if let Some(build) = other {
        drop(engine);
        *replaced = build.finish(staged, places, working, slice.end())?;
        return Ok(());
    }
    forgot.contents = engine.forgetting.contents;
    // Without the room nobody looked for what else was asked for: a changed file's earlier text.
    let looked = engine.forgetting.now || plant("forgetting-answered-unlooked");
    let finished = engine.forgetting.finished && looked;
    let unread = engine.forgetting.unread != 0;
    if asked && finished && !let_go(&mut engine)? {
        forgot.unfinished = Some("open-elsewhere");
    } else if asked && unread && (finished || plant("forgetting-answered-without-room")) {
        forgot.unfinished = Some("unread-files");
    } else if asked && !finished {
        // Before what waits for a file: nothing is gone yet, and the request must stay.
        forgot.unfinished = Some(if slice.end().is_some() {
            "cut-short"
        } else {
            "no-room"
        });
    }
    drop(engine);
    if slice.light && !asked {
        return Ok(());
    }
    let live = registry.entry()?.path()?;
    let (indexes, stays) = forgetting::remove_replaced(places, &live, working, asked)?;
    forgot.indexes = indexes;
    if asked && stays {
        forgot.unfinished.get_or_insert("earlier-index");
    }
    // The rest needs no second request: opening the index removes what nobody holds any more, and
    // what has moved goes once the new files were read.
    if asked && !matches!(forgot.unfinished, Some("cut-short" | "no-room")) {
        forgetting::answered(places)?;
    }
    Ok(())
}

/// Free bytes where the index is.
fn free(places: &Places) -> Option<u64> {
    #[cfg(feature = "planted")]
    if let Ok(free) = std::env::var("JSR_TEST_FREE_BYTES") {
        return free.parse().ok();
    }
    jsr_sys::available_space(&places.data).ok()
}

/// Whether nobody holds an earlier state of the index any more, waiting a little for a search
/// that is being answered.
fn let_go(engine: &mut jsr_engine::Engine) -> Result<bool> {
    let until = Instant::now() + LET_GO;
    while !engine.let_go()? {
        if Instant::now() >= until {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(true)
}

const DELETED_NOW: &str = "JustSearch's data was deleted just now. Start again";

/// Whether a deletion took the run place between the look at it and the lock in it. The lock
/// file just made there would otherwise make the folder look like somebody else's.
fn place_gone(places: &Places) -> io::Result<bool> {
    if jsr_sys::place_marker(&places.run)?.is_some() || plant("run-locks-a-deleted-place") {
        return Ok(false);
    }
    owned::remove_entry(&places.run.join("run-lock"))?;
    let _ = owned::remove_empty_folder(&places.run);
    Ok(true)
}

/// What a run made again before it saw that everything had been deleted: places with nothing
/// in them but their marker.
fn leave_deleted_places(places: &Places) {
    let _ = owned::remove_entry(&places.run.join("run-lock"));
    for place in [&places.run, &places.data] {
        let marker = std::ffi::OsStr::new(jsr_sys::PLACE_MARKER);
        let empty = fs::read_dir(place).is_ok_and(|entries| {
            entries
                .into_iter()
                .all(|entry| entry.is_ok_and(|entry| entry.file_name() == marker))
        });
        if empty {
            let _ = owned::remove_entry(&place.join(marker));
            let _ = owned::remove_empty_folder(place);
        }
    }
}

/// `jsr state` holds the run lock shared for the instant in which it asks about it, so a
/// held lock is asked for again for up to one second.
pub(super) fn take_run_lock(path: &Path) -> io::Result<fs::File> {
    let asked = Instant::now();
    loop {
        match owned::lock(path, false) {
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    && asked.elapsed() < Duration::from_secs(1)
                    && !plant("run-asks-for-lock-once") =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            result => return result,
        }
    }
}

fn run_io(e: io::Error) -> Error {
    if e.kind() == io::ErrorKind::WouldBlock || jsr_sys::lock_violation(&e) {
        Error::new(Kind::Locked, "a run is already working")
    } else {
        e.into()
    }
}

#[cfg(test)]
mod deleted_place_tests {
    use super::*;

    /// A deletion can take the run place between a run's look at it and its lock in it.
    #[test]
    fn a_lock_in_a_deleted_run_place_leaves_no_folder_behind() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("jsr-deleted-place-{}", std::process::id()));
        let places = Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("data/models"),
            run: root.join("run"),
        };
        owned::ensure(&places.run, PlaceKind::Run)?;
        let hold = take_run_lock(&places.run.join("run-lock"))?;
        assert!(!place_gone(&places)?);
        drop(hold);
        owned::remove_entry(&places.run.join(jsr_sys::PLACE_MARKER))?;
        let gone = place_gone(&places)?;
        let left = places.run.exists();
        for (place, kind) in [
            (&places.run, PlaceKind::Run),
            (&places.data, PlaceKind::Data),
        ] {
            owned::ensure(place, kind)?;
        }
        drop(take_run_lock(&places.run.join("run-lock"))?);
        fs::write(places.data.join("mine.txt"), "mine")?;
        leave_deleted_places(&places);
        let (run, data) = (places.run.exists(), places.data.join("mine.txt").exists());
        let marked = jsr_sys::place_marker(&places.data)?.is_some();
        owned::remove_tree(&root)?;
        assert!(gone && !left);
        assert!(!run && data && marked);
        Ok(())
    }
}

#[cfg(test)]
mod pace_tests {
    #[test]
    fn full_pace_uses_half_the_processors_within_what_helps() {
        let pace = |processors| super::pace_for(processors);
        assert_eq!([1, 2, 3].map(pace), [(0, 1); 3]);
        assert_eq!([4, 8, 12].map(pace), [(2, 2), (4, 4), (6, 6)]);
        assert_eq!([16, 20, 128].map(pace), [(6, 8); 3]);
    }
}
