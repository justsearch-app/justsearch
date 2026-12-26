//! `jsr schedule` on Linux (step 5, part one), against a stand-in `systemctl`
//! (schedule_support/systemctl) first in PATH. Every call here also points XDG_RUNTIME_DIR at an
//! empty folder and drops the session bus address, so that no call can reach the person's own
//! service manager. The real private service manager is used by the acceptance checks.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, copy_program, name};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output},
};

const NAMES: [&str; 4] = [
    "justsearch-light.service",
    "justsearch.service",
    "justsearch-light.timer",
    "justsearch.timer",
];

struct Scheduled {
    home: Home,
    stand: PathBuf,
}

impl Scheduled {
    fn new() -> Self {
        let home = Home::new();
        let stand = home.root.join("stand");
        for folder in ["bin", "runtime", "empty"] {
            fs::create_dir_all(stand.join(folder)).unwrap();
        }
        let standin = stand.join("bin/systemctl");
        copy_program(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/schedule_support/systemctl"),
            &standin,
        );
        fs::set_permissions(&standin, fs::Permissions::from_mode(0o755)).unwrap();
        Self { home, stand }
    }

    /// `program` in this home, with the stand-in in `mode` ("missing": no systemctl at all).
    fn command(&self, program: &Path, args: &[&str], mode: &str) -> Command {
        let mut command = {
            let mut fresh = Command::new(program);
            for (key, value) in self.home.command(args).get_envs() {
                match value {
                    Some(value) => fresh.env(key, value),
                    None => fresh.env_remove(key),
                };
            }
            fresh.current_dir(&self.home.root).args(args);
            fresh
        };
        let path = if mode == "missing" {
            self.stand.join("empty").into_os_string()
        } else {
            let mut path = self.stand.join("bin").into_os_string();
            path.push(":");
            path.push(std::env::var_os("PATH").unwrap_or_default());
            path
        };
        command
            .env("PATH", path)
            .env("XDG_RUNTIME_DIR", self.stand.join("runtime"))
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env("STANDIN_DIR", &self.stand)
            .env("STANDIN_MODE", mode);
        command
    }

    fn run(&self, args: &[&str], mode: &str) -> Output {
        self.command(Path::new(env!("CARGO_BIN_EXE_jsr")), args, mode)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args, "normal");
        assert!(
            output.status.success(),
            "{args:?}: {}\n{}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn shown(&self) -> Value {
        serde_json::from_str(&self.ok(&["schedule", "--json"])).unwrap()
    }

    fn state(&self) -> Value {
        let state: Value = serde_json::from_str(&self.ok(&["state", "--json"])).unwrap();
        state["schedule"].clone()
    }

    fn units(&self) -> PathBuf {
        self.home.home().join("config/systemd/user")
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.stand.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn manager(&self) -> Value {
        serde_json::from_slice(&fs::read(self.stand.join("state.json")).unwrap()).unwrap()
    }

    /// A copy of this program at `folder/jsr` below the temporary root.
    fn program_at(&self, folder: &str) -> PathBuf {
        let folder = self.home.root.join(folder);
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("jsr");
        if fs::hard_link(env!("CARGO_BIN_EXE_jsr"), &program).is_err() {
            copy_program(env!("CARGO_BIN_EXE_jsr"), &program);
        }
        program
    }

    /// Whether everything of the schedule is there: the four files as `on` writes them, both
    /// timers linked, enabled and started.
    fn complete(&self) {
        assert_eq!(self.shown()["on"], "yes", "{}", self.shown());
        assert_eq!(self.state()["on"], "yes");
        let active = &self.manager()["active"];
        for timer in ["justsearch-light.timer", "justsearch.timer"] {
            assert!(active.get(timer).is_some(), "{timer} not started");
            assert!(self.wants(timer).symlink_metadata().is_ok());
        }
    }

    /// Whether nothing of the schedule is left: files, links, started or failed units.
    fn gone(&self) {
        for name in NAMES {
            assert!(
                self.units().join(name).symlink_metadata().is_err(),
                "{name}"
            );
        }
        for timer in ["justsearch-light.timer", "justsearch.timer"] {
            assert!(
                self.wants(timer).symlink_metadata().is_err(),
                "{timer} link"
            );
        }
        let manager = self.manager();
        assert_eq!(manager["active"], serde_json::json!({}));
        assert_eq!(manager["failed"], serde_json::json!([]));
        assert_eq!(self.shown()["on"], "no");
        assert_eq!(self.state()["on"], "no");
    }

    fn wants(&self, timer: &str) -> PathBuf {
        self.units().join("timers.target.wants").join(timer)
    }
}

fn timer(minute: u8) -> String {
    format!(
        "[Unit]\nDescription=JustSearch: look at the chosen folders every five minutes\n\n\
         [Timer]\nOnCalendar=*:{minute}/5\n\n[Install]\nWantedBy=timers.target\n"
    )
}

fn service(program: &str, light: bool, mains: bool, environment: &str) -> String {
    format!(
        "[Unit]\nDescription=JustSearch: one run\n{}\n[Service]\nType=exec\nExecStart=\"{program}\" run{}\n\
         {environment}Nice=19\nIOSchedulingClass=idle\nRuntimeMaxSec=30min\nSuccessExitStatus=3\n",
        if mains { "ConditionACPower=true\n" } else { "" },
        if light { " --light" } else { "" },
    )
}

fn read(folder: &Path) -> BTreeMap<&'static str, String> {
    NAMES
        .iter()
        .map(|name| (*name, fs::read_to_string(folder.join(name)).unwrap()))
        .collect()
}

fn expected(program: &str, mains: bool, environment: &str) -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        (
            "justsearch-light.service",
            service(program, true, false, environment),
        ),
        (
            "justsearch.service",
            service(program, false, mains, environment),
        ),
        ("justsearch-light.timer", timer(0)),
        ("justsearch.timer", timer(2)),
    ])
}

fn failed_with_one_line(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr.clone()).unwrap();
    assert_eq!(error.trim_end().lines().count(), 1, "{error}");
    error
}

#[test]
fn the_unit_files_are_the_forms_text_with_and_without_place_variables() {
    let s = Scheduled::new();
    let root = name(&s.home.root).to_owned();
    assert!(!root.contains(['%', '"', '\\', '\'']));
    // A home folder and a program path with what the service manager would read as its own.
    let odd = "home 50%$\"'\\&é";
    let odd_written = "home 50%%$\\\"'\\\\&é";
    let program = s.program_at("bin 50% $x & é");
    let program_written = format!("{root}/bin 50%% $x & é/jsr");
    let place = |kind: &str| format!("{root}/{odd}/{kind}");
    let call = |args: &[&str]| {
        let output = s
            .command(&program, args, "normal")
            .env("XDG_CONFIG_HOME", place("config"))
            .env("XDG_DATA_HOME", place("data"))
            .env("XDG_STATE_HOME", place("state"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    let environment = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"]
        .iter()
        .zip(["config", "data", "state"])
        .map(|(variable, kind)| format!("Environment=\"{variable}={root}/{odd_written}/{kind}\"\n"))
        .collect::<String>();
    let folder = PathBuf::from(place("config")).join("systemd/user");
    call(&["schedule", "on"]);
    assert_eq!(
        read(&folder),
        expected(&program_written, true, &environment)
    );
    call(&["schedule", "on", "--on-battery"]);
    assert_eq!(
        read(&folder),
        expected(&program_written, false, &environment)
    );

    // With none of the variables set, the files go below HOME and carry no Environment= line.
    let bare = |args: &[&str]| {
        let output = s
            .command(&program, args, "normal")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_STATE_HOME")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    bare(&["schedule", "on"]);
    let folder = s.home.home().join(".config/systemd/user");
    assert_eq!(read(&folder), expected(&program_written, true, ""));
    bare(&["schedule", "on", "--on-battery"]);
    assert_eq!(read(&folder), expected(&program_written, false, ""));
}

#[test]
fn a_program_path_the_manager_refuses_is_refused_and_nothing_is_written() {
    let s = Scheduled::new();
    for (number, folder) in ["q\"uote", "a'pos", "back\\slash", "line\nbreak"]
        .iter()
        .enumerate()
    {
        let program = s.program_at(&format!("{number} {folder}"));
        let output = s
            .command(&program, &["schedule", "on"], "normal")
            .output()
            .unwrap();
        failed_with_one_line(&output);
        assert!(!s.units().exists());
        assert!(s.calls().is_empty(), "{:?}", s.calls());
    }
    // A place variable with a control character cannot be carried either.
    let output = s
        .command(
            Path::new(env!("CARGO_BIN_EXE_jsr")),
            &["schedule", "on"],
            "normal",
        )
        .env("XDG_STATE_HOME", s.home.home().join("state\nx"))
        .output()
        .unwrap();
    failed_with_one_line(&output);
    assert!(!s.units().exists());
}

#[derive(Debug, PartialEq)]
struct Seen {
    bytes: Vec<u8>,
    inode: u64,
    modified: i64,
}

fn seen(folder: &Path) -> BTreeMap<String, Seen> {
    let mut paths: Vec<PathBuf> = NAMES.iter().map(|name| folder.join(name)).collect();
    paths.extend(
        ["justsearch-light.timer", "justsearch.timer"]
            .iter()
            .map(|timer| folder.join("timers.target.wants").join(timer)),
    );
    paths
        .into_iter()
        .map(|path| {
            let metadata = path.symlink_metadata().unwrap();
            let bytes = if metadata.file_type().is_symlink() {
                fs::read_link(&path)
                    .unwrap()
                    .into_os_string()
                    .into_encoded_bytes()
            } else {
                fs::read(&path).unwrap()
            };
            (
                path.to_string_lossy().into_owned(),
                Seen {
                    bytes,
                    inode: metadata.ino(),
                    modified: metadata.mtime_nsec() + metadata.mtime() * 1_000_000_000,
                },
            )
        })
        .collect()
}

#[test]
fn on_twice_changes_nothing() {
    let s = Scheduled::new();
    s.ok(&["schedule", "on"]);
    s.complete();
    let before = seen(&s.units());
    let started = s.manager()["active"].clone();
    let calls = s.calls().len();
    s.ok(&["schedule", "on"]);
    assert_eq!(seen(&s.units()), before);
    assert_eq!(s.manager()["active"], started);
    let later = &s.calls()[calls..];
    assert!(
        later
            .iter()
            .all(|call| call == "--user show-environment" || call.starts_with("--user show ")),
        "{later:?}"
    );
}

#[test]
fn the_battery_choice_changes_the_full_service_alone() {
    let s = Scheduled::new();
    s.ok(&["schedule", "on"]);
    let mains = seen(&s.units());
    let started = s.manager()["active"].clone();
    assert_eq!(s.state()["full_on_battery"], false);
    s.ok(&["schedule", "on", "--on-battery"]);
    let battery = seen(&s.units());
    for (path, before) in &mains {
        if path.ends_with("/justsearch.service") {
            assert_ne!(battery[path], *before);
        } else {
            assert_eq!(battery[path], *before, "{path}");
        }
    }
    assert_eq!(s.manager()["active"], started);
    let full = fs::read_to_string(s.units().join("justsearch.service")).unwrap();
    assert!(!full.contains("ConditionACPower"));
    assert_eq!(s.shown()["full_on_battery"], true);
    assert_eq!(
        s.state(),
        serde_json::json!({"on": "yes", "full_on_battery": true})
    );
    s.ok(&["schedule", "on"]);
    let full = fs::read_to_string(s.units().join("justsearch.service")).unwrap();
    assert!(full.contains("\nConditionACPower=true\n"));
    for light in ["justsearch-light.service", "justsearch-light.timer"] {
        let text = fs::read_to_string(s.units().join(light)).unwrap();
        assert!(!text.contains("ConditionACPower"), "{light}");
    }
    assert!(!full.contains("StopWhenUnneeded") && !full.contains("ConditionACPower=false"));
    assert_eq!(
        s.state(),
        serde_json::json!({"on": "yes", "full_on_battery": false})
    );
    s.complete();
}

#[test]
fn off_leaves_nothing_and_off_again_exits_0() {
    let s = Scheduled::new();
    let output = s.ok(&["schedule", "off"]);
    assert!(output.contains("Schedule off"));
    s.ok(&["schedule", "on"]);
    s.complete();
    // A run that the manager is running now: off says that it is not ended.
    let mut manager = s.manager();
    manager["active"]["justsearch.service"] = "a-run".into();
    fs::write(s.stand.join("state.json"), manager.to_string()).unwrap();
    let output = s.ok(&["schedule", "off"]);
    assert!(output.contains("is not ended"), "{output}");
    let mut manager = s.manager();
    manager["active"]
        .as_object_mut()
        .unwrap()
        .remove("justsearch.service");
    fs::write(s.stand.join("state.json"), manager.to_string()).unwrap();
    s.gone();
    s.ok(&["schedule", "off"]);
    s.gone();
    // After off, runs by hand and the reading commands work as before.
    let folder = s.home.folder("notes");
    fs::write(folder.join("a.txt"), "after off").unwrap();
    s.ok(&["folders", "add", name(&folder)]);
    s.ok(&["run", "--light"]);
    s.ok(&["state"]);
    s.ok(&["schedule"]);
    // On again after off.
    s.ok(&["schedule", "on"]);
    s.complete();
}

#[test]
fn schedule_and_state_report_each_change_and_on_restores_it() {
    let s = Scheduled::new();
    let nothing = s.shown();
    assert_eq!(nothing["on"], "no");
    assert_eq!(nothing["manager"], "there");
    assert_eq!(
        s.state(),
        serde_json::json!({"on": "no", "full_on_battery": null})
    );
    s.ok(&["schedule", "on"]);
    let all = s.shown();
    assert_eq!(all["on"], "yes");
    assert_eq!(all["full_on_battery"], false);
    assert_eq!(all["interval"], "5min");
    for entry in all["entries"].as_array().unwrap() {
        assert_eq!(entry["program"], env!("CARGO_BIN_EXE_jsr"));
        assert_eq!(entry["program_found"], true);
        assert_eq!(entry["next_start"], "Fri 2026-12-11 21:30:00 UTC");
        assert_eq!(entry["differs"], serde_json::json!([]));
    }
    let units = s.units();
    let entry = |shown: &Value, kind: &str| {
        shown["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["kind"] == kind)
            .unwrap()
            .clone()
    };
    type Change = Box<dyn Fn(&Path)>;
    let changes: Vec<(&str, Change, &str, &str, &str)> = vec![
        (
            "one file missing",
            Box::new(|units| fs::remove_file(units.join("justsearch-light.timer")).unwrap()),
            "light",
            "timer",
            "missing",
        ),
        (
            "other bytes",
            Box::new(|units| {
                let path = units.join("justsearch.service");
                let text = fs::read_to_string(&path).unwrap();
                fs::write(&path, text.replace("Nice=19", "Nice=0")).unwrap();
            }),
            "full",
            "service",
            "other text",
        ),
        (
            "masked",
            Box::new(|units| {
                let path = units.join("justsearch-light.service");
                fs::remove_file(&path).unwrap();
                std::os::unix::fs::symlink("/dev/null", &path).unwrap();
            }),
            "light",
            "service",
            "masked",
        ),
        (
            "larger than 64 KB",
            Box::new(|units| {
                let path = units.join("justsearch.timer");
                let mut text = fs::read_to_string(&path).unwrap();
                text += &"# padding\n".repeat(7000);
                fs::write(&path, text).unwrap();
            }),
            "full",
            "timer",
            "too large",
        ),
    ];
    for (case, change, kind, file, word) in &changes {
        change(&units);
        let shown = s.shown();
        assert_eq!(shown["on"], "partly", "{case}: {shown}");
        assert_eq!(entry(&shown, kind)["files"][file], *word, "{case}: {shown}");
        assert_eq!(s.state()["on"], "partly", "{case}");
        let text = s.ok(&["state"]);
        assert!(
            text.contains("jsr schedule shows what differs"),
            "{case}: {text}"
        );
        s.ok(&["schedule", "on"]);
        s.complete();
    }
    // Another program path in the entry is named, and so is a missing program.
    let path = units.join("justsearch.service");
    let text = fs::read_to_string(&path).unwrap();
    let gone = s.home.root.join("gone/jsr");
    fs::write(&path, text.replace(env!("CARGO_BIN_EXE_jsr"), name(&gone))).unwrap();
    let shown = entry(&s.shown(), "full");
    assert_eq!(shown["program"], name(&gone));
    assert_eq!(shown["program_found"], false);
    assert!(
        shown["differs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line.as_str().unwrap().starts_with("another program")),
        "{shown}"
    );
    assert!(s.ok(&["schedule"]).contains("(missing)"));
    s.ok(&["schedule", "on"]);
    s.complete();

    // A timer disabled from outside: the manager says so; the state reads only the files.
    fs::remove_file(s.wants("justsearch.timer")).unwrap();
    let shown = s.shown();
    assert_eq!(shown["on"], "partly");
    assert_eq!(entry(&shown, "full")["enabled"], false);
    assert_eq!(s.state()["on"], "yes");
    s.ok(&["schedule", "on"]);
    s.complete();

    // An addition from outside is shown and left alone by on and off.
    let addition = units.join("justsearch.service.d");
    fs::create_dir(&addition).unwrap();
    fs::write(addition.join("mine.conf"), "[Service]\nNice=5\n").unwrap();
    let shown = s.shown();
    assert_eq!(shown["on"], "yes");
    assert_eq!(
        entry(&shown, "full")["additions"],
        serde_json::json!(["justsearch.service.d/mine.conf"])
    );
    assert!(s.ok(&["schedule"]).contains("Added from outside"));
    s.ok(&["schedule", "on"]);
    s.ok(&["schedule", "off"]);
    assert_eq!(
        fs::read_to_string(addition.join("mine.conf")).unwrap(),
        "[Service]\nNice=5\n"
    );
}

#[test]
fn without_a_manager_on_writes_nothing_and_prints_the_timetable_line() {
    let s = Scheduled::new();
    let line = format!("*/5 * * * * '{}' run\n", env!("CARGO_BIN_EXE_jsr"));
    for mode in ["missing", "unreachable"] {
        let output = s.run(&["schedule", "on"], mode);
        assert_eq!(output.status.code(), Some(1), "{mode}: {output:?}");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), line, "{mode}");
        assert!(!s.units().exists(), "{mode}");
        let shown: Value =
            serde_json::from_slice(&s.run(&["schedule", "--json"], mode).stdout).unwrap();
        assert_eq!(shown["on"], "no", "{mode}");
        assert_eq!(s.run(&["schedule", "off"], mode).status.code(), Some(0));
    }
    let error = String::from_utf8(s.run(&["schedule", "on"], "unreachable").stderr).unwrap();
    assert!(
        error.contains("Failed to connect to user scope bus"),
        "the system's own words: {error}"
    );
    // Files of ours with a manager that does not answer: off changes nothing and says so.
    fs::create_dir_all(s.units()).unwrap();
    fs::write(s.units().join("justsearch.timer"), timer(2)).unwrap();
    assert_eq!(
        s.run(&["schedule", "off"], "unreachable").status.code(),
        Some(1)
    );
    assert!(s.units().join("justsearch.timer").exists());
    // With no systemctl at all no manager can hold them: off removes them.
    assert_eq!(
        s.run(&["schedule", "off"], "missing").status.code(),
        Some(0)
    );
    assert!(!s.units().join("justsearch.timer").exists());
    // A manager that calls itself degraded is there.
    let output = s.run(&["schedule", "on"], "degraded");
    assert!(output.status.success(), "{output:?}");
    s.complete();
}

#[test]
fn a_refusal_says_the_systems_words_and_a_repeated_on_completes() {
    let s = Scheduled::new();
    let output = s.run(&["schedule", "on"], "refuse");
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.contains("Failed to enable unit: Access denied"),
        "{error}"
    );
    // No timer runs, so neither the schedule view nor `jsr state` may call it on.
    assert_eq!(s.shown()["on"], "no", "{}", s.shown());
    assert_eq!(s.state()["on"], "no");
    for name in NAMES {
        assert!(!s.units().join(name).exists(), "{name}");
    }
    assert!(s.manager()["active"].as_object().unwrap().is_empty());
    s.ok(&["schedule", "on"]);
    s.complete();
}

#[test]
fn a_manager_that_reads_another_folder_gets_nothing_left_behind() {
    let s = Scheduled::new();
    let output = s.run(&["schedule", "on"], "elsewhere");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    // It says where the manager looks, and never asks it to start anything.
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("does not read its units from"), "{output:?}");
    for name in NAMES {
        assert!(!s.units().join(name).exists(), "{name}");
    }
    assert!(s.manager()["active"].as_object().unwrap().is_empty());
}

#[test]
fn an_on_or_off_ended_at_any_step_is_completed_by_repeating_it() {
    let s = Scheduled::new();
    // A temporary file of an earlier, interrupted write.
    fs::create_dir_all(s.units()).unwrap();
    let leftover = s.units().join(".justsearch.timer.4242-123456.new");
    fs::write(&leftover, "half").unwrap();
    let ended = |args: &[&str], kill: Option<&str>, stop: Option<&str>| {
        let mut command = s.command(Path::new(env!("CARGO_BIN_EXE_jsr")), args, "normal");
        if let Some(kill) = kill {
            command.env("STANDIN_KILL", kill);
        }
        if let Some(stop) = stop {
            command.env("JSR_STOP_RUN", stop);
        }
        let output = command.output().unwrap();
        assert!(
            !output.status.success(),
            "{args:?} {kill:?} {stop:?}: {output:?}"
        );
    };
    let mut on_steps: Vec<(Option<&str>, Option<String>)> = [
        "show-environment:before",
        "daemon-reload:before",
        "daemon-reload:after",
        "show:before",
        "enable:before",
        "enable:after",
    ]
    .iter()
    .map(|kill| (Some(*kill), None))
    .collect();
    let mut off_steps = on_steps.clone();
    off_steps.retain(|(kill, _)| !kill.unwrap().starts_with("enable"));
    off_steps.extend([
        (Some("disable:before"), None),
        (Some("disable:after"), None),
    ]);
    if cfg!(feature = "planted") {
        for name in NAMES {
            on_steps.push((None, Some(format!("schedule-on-{name}"))));
            off_steps.push((None, Some(format!("schedule-off-{name}"))));
        }
        on_steps.extend([
            (None, Some("schedule-on-reloaded".into())),
            (None, Some("schedule-on-enabled".into())),
        ]);
        off_steps.extend([
            (None, Some("schedule-off-disabled".into())),
            (None, Some("schedule-off-reloaded".into())),
        ]);
    }
    for (kill, stop) in &on_steps {
        ended(&["schedule", "on"], *kill, stop.as_deref());
        s.ok(&["schedule", "on"]);
        s.complete();
        assert!(!leftover.exists());
        s.ok(&["schedule", "off"]);
        s.gone();
    }
    for (kill, stop) in &off_steps {
        s.ok(&["schedule", "on"]);
        ended(&["schedule", "off"], *kill, stop.as_deref());
        s.ok(&["schedule", "off"]);
        s.gone();
    }
}

#[test]
fn the_state_names_the_schedule_where_runs_do_not_start() {
    let s = Scheduled::new();
    let folder = s.home.folder("notes");
    fs::write(folder.join("a.txt"), "waits for meaning").unwrap();
    s.ok(&["folders", "add", name(&folder)]);
    s.ok(&["run", "--light"]);
    let state: Value = serde_json::from_str(&s.ok(&["state", "--json"])).unwrap();
    assert!(state["waiting_for_full_run"]["files_for_vectors"].as_u64() > Some(0));
    let hint = "jsr schedule on --on-battery";
    // Off: the state does not know of a mains condition.
    assert!(!s.ok(&["state"]).contains(hint));
    s.ok(&["schedule", "on"]);
    let text = s.ok(&["state"]);
    assert!(text.contains(hint), "{text}");
    assert!(text.contains("Schedule on"), "{text}");
    s.ok(&["schedule", "on", "--on-battery"]);
    assert!(!s.ok(&["state"]).contains(hint));
    s.ok(&["schedule", "on"]);
    // A full run started meanwhile: the hint goes.
    let journal = s.home.places.run.join("journal.log");
    let mut lines = fs::read_to_string(&journal).unwrap();
    let start = lines
        .lines()
        .find(|line| line.starts_with("start "))
        .unwrap()
        .replace("kind=light", "kind=full")
        .replace("run=1", "run=7");
    lines += &format!("{start}\n");
    fs::write(&journal, &lines).unwrap();
    assert!(!s.ok(&["state"]).contains(hint));

    // No run for three intervals: the state names the schedule beside it.
    fs::write(
        &journal,
        "start 2026-12-09T01:00:00Z run=4 version=0.1.0 settings=1 kind=light\n\
         end 2026-12-09T01:00:01Z run=4 reason=done listed=1 read=1 failed=0 peak_mb=4\n",
    )
    .unwrap();
    let text = s.ok(&["state"]);
    assert!(text.contains("No run has started since"), "{text}");
    assert!(
        text.contains("jsr schedule shows what the system's scheduler says"),
        "{text}"
    );
    s.ok(&["schedule", "off"]);
    let text = s.ok(&["state"]);
    assert!(
        text.contains("The schedule is off: jsr schedule on"),
        "{text}"
    );
}

// ---------------------------------------------------------------------- look now (W3, W1b)

/// The workspace's example program, which calls the library directly (crates/jsr/examples).
fn library() -> PathBuf {
    let program = Path::new(env!("CARGO_BIN_EXE_jsr"))
        .parent()
        .unwrap()
        .join("examples/library");
    assert!(
        program.is_file(),
        "{program:?}: the example is built with the package's tests (cargo test -p jsr)"
    );
    program
}

/// A folder of programs whose `jsr` only notes that it was started, and with what.
fn noting_programs(s: &Scheduled) -> PathBuf {
    let folder = s.home.root.join("programs");
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("jsr");
    fs::write(
        &program,
        "#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/started\"\n",
    )
    .unwrap();
    personal_support::runnable::make_runnable(&program, 0o755);
    folder
}

fn look(s: &Scheduled, programs: &Path) -> Value {
    let output = s
        .command(&library(), &[name(programs), "look"], "normal")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn look_now_starts_the_full_entry_when_the_schedule_is_on() {
    let s = Scheduled::new();
    s.ok(&["schedule", "on"]);
    let programs = Path::new(env!("CARGO_BIN_EXE_jsr")).parent().unwrap();
    assert_eq!(look(&s, programs)["look"], "scheduler");
    let starts: Vec<_> = s
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("--user start"))
        .collect();
    assert_eq!(starts, ["--user start --no-block justsearch.service"]);
    // The service it started is seen working: a second look starts nothing.
    assert_eq!(look(&s, programs)["look"], "working");
    assert_eq!(
        s.calls()
            .iter()
            .filter(|call| call.starts_with("--user start"))
            .count(),
        1
    );
}

#[test]
fn look_now_starts_a_child_run_from_the_given_folder_when_the_schedule_is_off() {
    let s = Scheduled::new();
    let programs = noting_programs(&s);
    assert_eq!(look(&s, &programs)["look"], "child");
    let started = programs.join("started");
    for _ in 0..500 {
        if fs::read_to_string(&started).is_ok_and(|text| text.ends_with('\n')) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(fs::read_to_string(&started).unwrap(), "run\n");
    assert!(
        !s.calls()
            .iter()
            .any(|call| call.starts_with("--user start")),
        "{:?}",
        s.calls()
    );
}

#[test]
fn look_now_starts_nothing_while_a_run_works() {
    let s = Scheduled::new();
    let programs = noting_programs(&s);
    // A run with no settings still makes its place, where the run lock lies.
    s.ok(&["run"]);
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(s.home.places.run.join("run-lock"))
        .unwrap();
    lock.lock().unwrap();
    assert_eq!(look(&s, &programs)["look"], "working");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!programs.join("started").exists());
    // Closing alone could leave it held for a moment, by a program a test beside this one starts.
    lock.unlock().unwrap();
    assert_eq!(look(&s, &programs)["look"], "child");
}
