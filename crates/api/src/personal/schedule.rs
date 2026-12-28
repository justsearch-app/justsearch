//! The system's own scheduler starts the runs: on Linux the
//! person's own service manager, on Windows the Task Scheduler.
use super::*;
use std::path::PathBuf;

/// What `schedule_on` and `schedule_off` did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scheduled {
    /// Both entries are there and their timers started.
    On { on_battery: bool },
    /// The entries are gone; a run that works now (`run_working`) ends with its slice.
    Off { run_working: bool },
    /// No service manager of the person's own answers, in its words if it gave any; nothing
    /// was written or changed. With `on`, `timetable` is the line for the person's own timetable.
    NoManager {
        words: Option<String>,
        timetable: Option<String>,
    },
    /// The service manager refused, in its own words.
    Refused(String),
    /// The program's path cannot be written into an entry; nothing was written.
    Unschedulable(String),
    /// The service manager reads its units from another folder: what was written was removed.
    /// `units`: one line for each, saying what it reads instead.
    ReadElsewhere { units: Vec<String>, folder: PathBuf },
}

/// What `jsr schedule --json` shows, and why the program cannot be scheduled, if it cannot.
pub struct ScheduleView {
    pub json: Value,
    pub unschedulable: Option<String>,
}

#[cfg(windows)]
pub(super) use windows::{kept, kept_at, off, on, show, start_full};

// Built on every system, so that the texts and comparisons are tested everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
mod windows;

#[cfg(not(windows))]
pub(super) use linux::{kept, kept_at, off, on, show, start_full};

#[cfg(not(windows))]
mod linux {
    use super::*;
    use jsr_engine::plant;
    use std::process::{Command, Output, Stdio};

    struct Entry {
        kind: &'static str,
        timer: &'static str,
        service: &'static str,
        minute: u8,
    }
    fn unit_entries() -> &'static [Entry; 2] {
        if jsr_sys::installed::active() {
            &[
                Entry {
                    kind: "light",
                    timer: "justsearch-desktop-light.timer",
                    service: "justsearch-desktop-light.service",
                    minute: 0,
                },
                Entry {
                    kind: "full",
                    timer: "justsearch-desktop.timer",
                    service: "justsearch-desktop.service",
                    minute: 2,
                },
            ]
        } else {
            &[
                Entry {
                    kind: "light",
                    timer: "justsearch-light.timer",
                    service: "justsearch-light.service",
                    minute: 0,
                },
                Entry {
                    kind: "full",
                    timer: "justsearch.timer",
                    service: "justsearch.service",
                    minute: 2,
                },
            ]
        }
    }

    /// Services before timers: a timer is never there without the service it starts.
    fn names() -> [&'static str; 4] {
        let [light, full] = unit_entries();
        [light.service, full.service, light.timer, full.timer]
    }

    fn timers() -> [&'static str; 2] {
        unit_entries().each_ref().map(|entry| entry.timer)
    }

    fn run_command() -> &'static str {
        if jsr_sys::installed::active() && !plant("installed-schedule-omits-profile") {
            "--installed run"
        } else {
            "run"
        }
    }
    const VARIABLES: [&str; 3] = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"];
    const LIMIT: u64 = 64 * 1024;
    const CONDITION: &str = "ConditionACPower=true\n";
    const WORKING: [&str; 4] = ["active", "activating", "deactivating", "reloading"];

    /// What this program writes: its own path and the place variables of the command.
    struct Writer {
        program: String,
        variables: Vec<(&'static str, String)>,
    }

    fn quoted(text: &str) -> String {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%");
        format!("\"{escaped}\"")
    }

    impl Writer {
        fn new(mine: &Mine) -> std::result::Result<Self, String> {
            let program = mine.program("jsr");
            let program = program
                .to_str()
                .filter(|path| {
                    plant("schedule-accepts-any-path")
                        || !path.chars().any(|c| matches!(c, '"' | '\'' | '\\') || c.is_control())
                })
                .ok_or_else(|| {
                    format!(
                        "the service manager refuses a program path that is not text or holds \", ', \\ or a control character: {}",
                        program.display().to_string().escape_debug()
                    )
                })?
                .to_owned();
            let mut variables = Vec::new();
            for name in VARIABLES {
                if let Some(value) = std::env::var_os(name) {
                    let value = value
                        .to_str()
                        .filter(|value| !value.chars().any(char::is_control))
                        .ok_or_else(|| {
                            format!(
                                "{name} is not text or holds a control character; the service manager cannot carry it: {}",
                                value.to_string_lossy().escape_debug()
                            )
                        })?;
                    variables.push((name, value.to_owned()));
                }
            }
            Ok(Self { program, variables })
        }

        fn text(&self, name: &str, on_battery: bool) -> String {
            let Some(entry) = unit_entries()
                .iter()
                .find(|entry| entry.timer == name || entry.service == name)
            else {
                return String::new();
            };
            if entry.timer == name {
                return format!(
                    "[Unit]\nDescription=JustSearch: look at the chosen folders every five minutes\n\n\
                     [Timer]\nOnCalendar=*:{}/5\n\n[Install]\nWantedBy=timers.target\n",
                    entry.minute
                );
            }
            let condition = entry.kind == "full" && !on_battery
                || plant("schedule-light-on-mains") && entry.kind == "light";
            let program = if plant("schedule-percent-once") {
                format!("\"{}\"", self.program)
            } else {
                quoted(&self.program)
            };
            // A package takes its programs away without touching anybody's home: these entries then
            // rest, instead of failing every five minutes. Other copies keep the text they have.
            let there =
                if jsr_sys::installed::beside_list() && !plant("schedule-fails-without-programs") {
                    format!("ConditionPathExists={}\n", self.program.replace('%', "%%"))
                } else {
                    String::new()
                };
            let mut text = format!(
                "[Unit]\nDescription=JustSearch: one run\n{}{there}\n[Service]\nType=exec\nExecStart={program} {}{}\n",
                if condition { CONDITION } else { "" },
                run_command(),
                if entry.kind == "light" {
                    " --light"
                } else {
                    ""
                }
            );
            for (name, value) in &self.variables {
                text += &format!("Environment={}\n", quoted(&format!("{name}={value}")));
            }
            text += "Nice=19\nIOSchedulingClass=idle\nRuntimeMaxSec=30min\nSuccessExitStatus=3\n";
            text
        }
    }

    /// The line for the person's own timetable: `%` escaped for cron, the path quoted for the shell.
    fn timetable_line(program: &str) -> String {
        let shell = format!("'{}'", program.replace('\'', "'\\''"));
        format!(
            "*/5 * * * * {} {}",
            shell.replace('%', "\\%"),
            run_command()
        )
    }

    fn unit_folder(places: &Places) -> io::Result<PathBuf> {
        let config = places
            .settings
            .parent()
            .ok_or_else(|| io::Error::other("the settings place has no parent folder"))?;
        Ok(config.join("systemd").join("user"))
    }

    #[derive(PartialEq)]
    enum Found {
        Missing,
        Text(Vec<u8>),
        Link,
        Large,
        Unreadable,
    }

    fn found(path: &Path) -> Found {
        let metadata = match met::noted(fs::symlink_metadata(path)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Found::Missing,
            Err(_) => return Found::Unreadable,
            Ok(metadata) => metadata,
        };
        if metadata.file_type().is_symlink() && !plant("schedule-mask-read-through") {
            return Found::Link;
        }
        let mut bytes = Vec::new();
        let read = |file: fs::File| file.take(LIMIT + 1).read_to_end(&mut bytes);
        match met::noted(fs::File::open(path).and_then(read)) {
            Ok(_) if bytes.len() as u64 > LIMIT => Found::Large,
            Ok(_) => Found::Text(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Found::Missing,
            Err(_) => Found::Unreadable,
        }
    }

    fn word(found: &Found, expected: &[String]) -> &'static str {
        match found {
            Found::Missing => "missing",
            Found::Text(bytes) if expected.iter().any(|text| text.as_bytes() == bytes) => "same",
            Found::Text(_) => "other text",
            Found::Link => "masked",
            Found::Large => "too large",
            Found::Unreadable => "unreadable",
        }
    }

    fn full_on_battery(found: &Found) -> Option<bool> {
        match found {
            Found::Text(bytes) => Some(
                !String::from_utf8_lossy(bytes)
                    .lines()
                    .any(|line| line.trim() == CONDITION.trim()),
            ),
            _ => None,
        }
    }

    fn files(folder: &Path) -> BTreeMap<&'static str, Found> {
        names().map(|name| (name, found(&folder.join(name)))).into()
    }

    /// The folder and the files `kept` reads.
    pub fn kept_at(places: &Places) -> (PathBuf, Vec<PathBuf>) {
        let folder = unit_folder(places).unwrap_or_default();
        let files = names().map(|name| folder.join(name)).into();
        (folder, files)
    }

    pub fn kept(mine: &Mine) -> Value {
        let Ok(folder) = unit_folder(&mine.places) else {
            return json!({"on": "partly", "full_on_battery": null});
        };
        let files = files(&folder);
        let writer = Writer::new(mine).ok();
        let on = if files.values().all(|found| *found == Found::Missing) {
            "no"
        } else if writer.as_ref().is_some_and(|writer| {
            [false, true].into_iter().any(|on_battery| {
                files.iter().all(|(name, found)| {
                    *found == Found::Text(writer.text(name, on_battery).into_bytes())
                })
            })
        }) {
            "yes"
        } else {
            "partly"
        };
        json!({"on": on, "full_on_battery": full_on_battery(&files[unit_entries()[1].service])})
    }

    // ------------------------------------------------------------------ the service manager

    fn systemctl(args: &[&str]) -> io::Result<Output> {
        Command::new("systemctl")
            .arg("--user")
            .args(args)
            .stdin(Stdio::null())
            .output()
    }

    fn words(output: &Output) -> String {
        let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
        text += &String::from_utf8_lossy(&output.stdout);
        text.trim().to_owned()
    }

    /// A refusal of the system: its own words, passed on unread.
    struct Refused(String);

    fn ctl(args: &[&str]) -> std::result::Result<Output, Refused> {
        match systemctl(args) {
            Ok(output) if output.status.success() => Ok(output),
            Ok(output) => Err(Refused(format!(
                "systemctl --user {}: {}\n{}",
                args.join(" "),
                output.status,
                words(&output)
            ))),
            Err(e) => Err(Refused(format!("systemctl --user {}: {e}", args.join(" ")))),
        }
    }

    fn refused(refusal: Refused) -> Result<Scheduled> {
        Ok(Scheduled::Refused(refusal.0.trim_end().to_owned()))
    }

    enum Manager {
        NotFound,
        Unreachable(String),
        There,
    }

    /// Whether the person's own service manager answers (step 5, H10).
    fn manager() -> Manager {
        match systemctl(&["show-environment"]) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Manager::NotFound,
            Err(e) => Manager::Unreachable(e.to_string()),
            Ok(output) if output.status.success() => Manager::There,
            Ok(output) => Manager::Unreachable(words(&output)),
        }
    }

    #[derive(Default)]
    struct Unit {
        load: String,
        active: String,
        file_state: String,
        fragment: String,
        next: String,
    }

    fn query() -> std::result::Result<BTreeMap<String, Unit>, Refused> {
        let mut args = vec![
            "show",
            "--property=Id,LoadState,ActiveState,UnitFileState,FragmentPath,NextElapseUSecRealtime",
        ];
        args.extend(names());
        let output = ctl(&args)?;
        let mut units = BTreeMap::new();
        for block in String::from_utf8_lossy(&output.stdout).split("\n\n") {
            let mut id = String::new();
            let mut unit = Unit::default();
            for line in block.lines() {
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                let value = value.to_owned();
                match key {
                    "Id" => id = value,
                    "LoadState" => unit.load = value,
                    "ActiveState" => unit.active = value,
                    "UnitFileState" => unit.file_state = value,
                    "FragmentPath" => unit.fragment = value,
                    "NextElapseUSecRealtime" => unit.next = value,
                    _ => {}
                }
            }
            if !id.is_empty() {
                units.insert(id, unit);
            }
        }
        Ok(units)
    }

    fn unit<'a>(units: &'a BTreeMap<String, Unit>, name: &str) -> &'a Unit {
        static NONE: Unit = Unit {
            load: String::new(),
            active: String::new(),
            file_state: String::new(),
            fragment: String::new(),
            next: String::new(),
        };
        units.get(name).unwrap_or(&NONE)
    }

    /// Whether the service manager reads each unit from the file this command keeps (H15).
    fn read_from(units: &BTreeMap<String, Unit>, folder: &Path) -> bool {
        names().iter().all(|name| {
            let fragment = &unit(units, name).fragment;
            !fragment.is_empty()
                && fs::canonicalize(fragment).ok() == fs::canonicalize(folder.join(name)).ok()
        })
    }

    fn wants(folder: &Path, timer: &str) -> PathBuf {
        folder.join("timers.target.wants").join(timer)
    }

    fn nothing_of_ours(folder: &Path) -> bool {
        names()
            .iter()
            .all(|name| found(&folder.join(name)) == Found::Missing)
            && timers()
                .iter()
                .all(|timer| fs::symlink_metadata(wants(folder, timer)).is_err())
    }

    // ------------------------------------------------------------------ the three forms

    pub fn on(mine: &Mine, on_battery: bool) -> Result<Scheduled> {
        let writer = match Writer::new(mine) {
            Ok(writer) => writer,
            Err(line) => return Ok(Scheduled::Unschedulable(line)),
        };
        match manager() {
            Manager::There => {}
            Manager::NotFound | Manager::Unreachable(_)
                if plant("schedule-writes-without-manager") => {}
            Manager::NotFound => return Ok(timetable(&writer, None)),
            Manager::Unreachable(words) => return Ok(timetable(&writer, Some(words))),
        }
        let folder = unit_folder(&mine.places)?;
        jsr_sys::owned::make_folders(&folder)?;
        jsr_sys::owned::remove_pending(&folder, &names())?;
        let mut wrote = false;
        for name in names() {
            let text = writer.text(name, on_battery);
            let path = folder.join(name);
            if found(&path) != Found::Text(text.clone().into_bytes())
                || plant("schedule-on-rewrites")
            {
                jsr_sys::owned::replace(&path, text.as_bytes())?;
                wrote = true;
            }
            stop(&format!("schedule-on-{name}"));
        }
        let mut reloaded = false;
        if wrote {
            if let Err(refusal) = ctl(&["daemon-reload"]) {
                return refused(refusal);
            }
            reloaded = true;
        }
        stop("schedule-on-reloaded");
        let mut units = match query() {
            Ok(units) => units,
            Err(refusal) => return refused(refusal),
        };
        if !read_from(&units, &folder) && !reloaded {
            // An earlier `on` may have ended between writing and reloading.
            if plant("schedule-on-skips-late-reload") {
                return Ok(Scheduled::Refused(String::new()));
            }
            if let Err(refusal) = ctl(&["daemon-reload"]) {
                return refused(refusal);
            }
            units = match query() {
                Ok(units) => units,
                Err(refusal) => return refused(refusal),
            };
        }
        if !read_from(&units, &folder) && !plant("schedule-keeps-unread-files") {
            let mut lines = Vec::new();
            for name in names() {
                lines.push(format!(
                    "{name}: the service manager reads {:?} (load state {:?})",
                    unit(&units, name).fragment,
                    unit(&units, name).load
                ));
                jsr_sys::owned::remove_entry(&folder.join(name))?;
            }
            let _ = ctl(&["daemon-reload"]);
            return Ok(Scheduled::ReadElsewhere {
                units: lines,
                folder,
            });
        }
        let started = timers().iter().all(|timer| {
            let unit = unit(&units, timer);
            unit.file_state == "enabled" && unit.active == "active"
        });
        if wrote || !started {
            let mut args = vec!["enable", "--now"];
            args.extend(timers());
            if let Err(refusal) = ctl(&args) {
                // No timer of this schedule ran before and none runs now: leaving the
                // files would make `jsr state` and the window call the schedule on.
                if !started && !plant("schedule-keeps-refused-files") {
                    for name in names() {
                        jsr_sys::owned::remove_entry(&folder.join(name))?;
                    }
                    let _ = ctl(&["daemon-reload"]);
                }
                return refused(refusal);
            }
        }
        stop("schedule-on-enabled");
        Ok(Scheduled::On { on_battery })
    }

    fn timetable(writer: &Writer, words: Option<String>) -> Scheduled {
        Scheduled::NoManager {
            words,
            timetable: Some(timetable_line(&writer.program)),
        }
    }

    pub fn off(places: &Places) -> Result<Scheduled> {
        let folder = unit_folder(places)?;
        let off = Scheduled::Off { run_working: false };
        match manager() {
            Manager::There => {}
            Manager::NotFound => {
                // No manager on this machine could have loaded the entries: the files are all.
                remove_ours(&folder)?;
                return Ok(off);
            }
            Manager::Unreachable(_) if nothing_of_ours(&folder) => return Ok(off),
            Manager::Unreachable(words) => {
                return Ok(Scheduled::NoManager {
                    words: Some(words),
                    timetable: None,
                });
            }
        }
        if folder.is_dir() {
            jsr_sys::owned::remove_pending(&folder, &names())?;
        }
        let units = match query() {
            Ok(units) => units,
            Err(refusal) => return refused(refusal),
        };
        let present: Vec<&str> = timers()
            .into_iter()
            .filter(|timer| {
                fs::symlink_metadata(folder.join(timer)).is_ok()
                    || fs::symlink_metadata(wants(&folder, timer)).is_ok()
            })
            .collect();
        let mut changed = false;
        if !present.is_empty() && !plant("schedule-off-skips-disable") {
            let mut args = vec!["disable", "--now"];
            args.extend(&present);
            if let Err(refusal) = ctl(&args) {
                return refused(refusal);
            }
            changed = true;
        }
        stop("schedule-off-disabled");
        for timer in timers() {
            if !present.contains(&timer) && WORKING.contains(&unit(&units, timer).active.as_str()) {
                if let Err(refusal) = ctl(&["stop", timer]) {
                    return refused(refusal);
                }
                changed = true;
            }
        }
        let working = unit_entries()
            .iter()
            .any(|entry| WORKING.contains(&unit(&units, entry.service).active.as_str()));
        changed |= !nothing_of_ours(&folder);
        remove_ours(&folder)?;
        if changed && let Err(refusal) = ctl(&["daemon-reload"]) {
            return refused(refusal);
        }
        stop("schedule-off-reloaded");
        clear_failed();
        Ok(Scheduled::Off {
            run_working: working,
        })
    }

    fn remove_ours(folder: &Path) -> Result<()> {
        for timer in timers() {
            jsr_sys::owned::remove_entry(&wants(folder, timer))?;
        }
        for name in names() {
            jsr_sys::owned::remove_entry(&folder.join(name))?;
            stop(&format!("schedule-off-{name}"));
        }
        Ok(())
    }

    /// Clear failed units of these names; failing where nothing had failed is no error.
    fn clear_failed() {
        if let Ok(units) = query() {
            for name in names() {
                if unit(&units, name).active == "failed" {
                    let _ = systemctl(&["reset-failed", name]);
                }
            }
        }
    }

    /// The program path of an `ExecStart=` line as the service manager reads it.
    fn program_of(found: &Found) -> Option<String> {
        let Found::Text(bytes) = found else {
            return None;
        };
        let text = String::from_utf8_lossy(bytes);
        let line = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("ExecStart="))?;
        let line = line.trim_start_matches(['@', '-', ':', '+', '!']);
        let word = if let Some(rest) = line.strip_prefix('"') {
            let mut word = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => word.extend(chars.next()),
                    c => word.push(c),
                }
            }
            word
        } else {
            line.split_whitespace()
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        Some(word.replace("%%", "%"))
    }

    fn additions(folder: &Path, name: &str) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(folder.join(format!("{name}.d")))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| format!("{name}.d/{}", entry.file_name().to_string_lossy()))
            .collect();
        found.sort();
        found
    }

    pub fn show(mine: &Mine, clean: bool) -> Result<ScheduleView> {
        let folder = unit_folder(&mine.places)?;
        let writer = Writer::new(mine);
        let manager = manager();
        let units = match &manager {
            Manager::There => query().ok(),
            _ => None,
        };
        let files = files(&folder);
        let full_on_battery = full_on_battery(&files[unit_entries()[1].service]);
        let expected = |name: &str| -> Vec<String> {
            match &writer {
                Ok(writer) => match full_on_battery {
                    Some(choice) => vec![writer.text(name, choice)],
                    None => vec![writer.text(name, false), writer.text(name, true)],
                },
                Err(_) => Vec::new(),
            }
        };
        let mut entries = Vec::new();
        let mut all_same = true;
        let mut any_there = false;
        for entry in unit_entries() {
            let timer_word = word(&files[entry.timer], &expected(entry.timer));
            let service_word = word(&files[entry.service], &expected(entry.service));
            let program = program_of(&files[entry.service]);
            let timer = units.as_ref().map(|units| unit(units, entry.timer));
            let service = units.as_ref().map(|units| unit(units, entry.service));
            let enabled = timer.map(|unit| unit.file_state == "enabled");
            let active = timer.map(|unit| unit.active == "active");
            let failed = timer
                .zip(service)
                .map(|(timer, service)| timer.active == "failed" || service.active == "failed");
            let working = service.map(|unit| WORKING.contains(&unit.active.as_str()));
            let mut differs = Vec::new();
            for (name, word) in [(entry.timer, timer_word), (entry.service, service_word)] {
                if word != "same" {
                    differs.push(format!("{name}: {word}"));
                }
            }
            if let (Some(program), Ok(writer)) = (&program, &writer)
                && *program != writer.program
            {
                differs.push(format!("another program than {}", writer.program));
            }
            if timer_word == "other text"
                && let Found::Text(bytes) = &files[entry.timer]
                && !String::from_utf8_lossy(bytes)
                    .lines()
                    .any(|line| line == format!("OnCalendar=*:{}/5", entry.minute))
            {
                differs.push("another interval".into());
            }
            if enabled == Some(false) {
                differs.push(format!("{}: not enabled", entry.timer));
            }
            if active == Some(false) {
                differs.push(format!("{}: not active", entry.timer));
            }
            all_same &= differs.is_empty();
            any_there |= timer_word != "missing"
                || service_word != "missing"
                || enabled == Some(true)
                || active == Some(true);
            let mut added = additions(&folder, entry.timer);
            added.extend(additions(&folder, entry.service));
            let program_found = program.as_ref().map(|program| Path::new(program).is_file());
            entries.push(json!({
                "kind": entry.kind,
                "timer": entry.timer,
                "service": entry.service,
                "program": program,
                "program_found": program_found,
                "next_start": timer.map(|unit| &unit.next).filter(|next| !next.is_empty()),
                "enabled": enabled,
                "active": active,
                "working": working,
                "failed": failed,
                "files": {"timer": timer_word, "service": service_word},
                "differs": differs,
                "additions": added,
            }));
        }
        let on = if !any_there {
            "no"
        } else if all_same {
            "yes"
        } else {
            "partly"
        };
        if clean && on == "no" && entries.iter().any(|entry| entry["failed"] == true) {
            clear_failed();
        }
        if clean && folder.is_dir() {
            let _ = jsr_sys::owned::remove_pending(&folder, &names());
        }
        let result = json!({
            "on": on,
            "interval": "5min",
            "full_on_battery": full_on_battery,
            "manager": match &manager {
                Manager::There => "there",
                Manager::NotFound => "not found",
                Manager::Unreachable(_) => "not answering",
            },
            "folder": folder.to_string_lossy(),
            "this_program": writer.as_ref().ok().map(|writer| &writer.program),
            "entries": entries,
        });
        Ok(ScheduleView {
            json: result,
            unschedulable: writer.err(),
        })
    }

    /// Start the full entry's service when the schedule is on and the manager answers: None
    /// when it is not on, `Working` when one of the services works already.
    pub fn start_full(mine: &Mine) -> Result<Option<Look>> {
        if kept(mine)["on"] != "yes" || !matches!(manager(), Manager::There) {
            return Ok(None);
        }
        let units = query().map_err(|refusal| Error::new(Kind::Refused, refusal.0))?;
        if unit_entries()
            .iter()
            .any(|entry| WORKING.contains(&unit(&units, entry.service).active.as_str()))
        {
            return Ok(Some(Look::Working));
        }
        let full = if plant("look-starts-light-entry") {
            unit_entries()[0].service
        } else {
            unit_entries()[1].service
        };
        ctl(&["start", "--no-block", full])
            .map_err(|refusal| Error::new(Kind::Refused, refusal.0))?;
        Ok(Some(Look::Scheduler))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_timetable_line_escapes_cron_and_shell() {
            assert_eq!(
                timetable_line("/a b/50% it's/jsr"),
                "*/5 * * * * '/a b/50\\% it'\\''s/jsr' run"
            );
        }

        #[test]
        fn the_program_is_read_back_as_written() {
            let path = "/x y/100% $HOME & é/jsr";
            let line = format!("[Service]\nExecStart={} run\n", quoted(path));
            assert_eq!(
                program_of(&Found::Text(line.into_bytes())).as_deref(),
                Some(path)
            );
        }
    }
}
