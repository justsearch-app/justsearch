//! `jsr schedule` on Windows (step 5, part two), against the real Task Scheduler, as the
//! account that runs the tests. Run only inside the Windows machine (tools/windows.sh), a
//! throwaway copy each time: these tests register the tasks `justsearch-full-<account>` and
//! `justsearch-light-<account>`, one test at a time, and delete them again, also when one fails.
//! Each command has a home of its own (APPDATA and LOCALAPPDATA), so the definition files lie in
//! a temporary run place; a scheduled run itself uses the account's own places.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::Home;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn system(name: &str) -> PathBuf {
    Path::new(&std::env::var_os("SystemRoot").unwrap())
        .join("System32")
        .join(name)
}

fn schtasks(args: &[&str]) -> Output {
    Command::new(system("schtasks.exe"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// The two tasks of this account; dropped, it deletes them, so that no test leaves one.
struct Tasks {
    names: [String; 2],
    _serial: MutexGuard<'static, ()>,
}

impl Tasks {
    fn new() -> Self {
        let serial = ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let account = std::env::var("USERNAME").unwrap();
        let tasks = Self {
            names: [
                format!("justsearch-light-{account}"),
                format!("justsearch-full-{account}"),
            ],
            _serial: serial,
        };
        tasks.remove();
        tasks
    }

    fn light(&self) -> &str {
        &self.names[0]
    }

    fn full(&self) -> &str {
        &self.names[1]
    }

    fn remove(&self) {
        for name in &self.names {
            schtasks(&["/Delete", "/TN", name, "/F"]);
        }
    }

    /// What `schtasks /Query /XML` gives for each task, or None where the query fails.
    fn query(&self) -> [Option<Vec<u8>>; 2] {
        self.names.clone().map(|name| {
            let output = schtasks(&["/Query", "/TN", &name, "/XML"]);
            output.status.success().then_some(output.stdout)
        })
    }
}

impl Drop for Tasks {
    fn drop(&mut self) {
        self.remove();
    }
}

fn ok(home: &Home, args: &[&str]) -> String {
    personal_support::success(home.jsr(args), args)
}

fn shown(home: &Home) -> Value {
    serde_json::from_str(&ok(home, &["schedule", "--json"])).unwrap()
}

fn kept(home: &Home) -> Value {
    let state: Value = serde_json::from_str(&ok(home, &["state", "--json"])).unwrap();
    state["schedule"].clone()
}

fn files(home: &Home) -> [Option<Vec<u8>>; 2] {
    ["justsearch-light.xml", "justsearch-full.xml"]
        .map(|name| fs::read(home.places.run.join(name)).ok())
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The program the entries start, as this `jsr` names it: `jsr-run.exe` beside it. (The path
/// compiled into the tests names the same file in another form.)
fn run_program(home: &Home) -> String {
    let named = shown(home)["this_program"].as_str().unwrap().to_owned();
    let beside = Path::new(env!("CARGO_BIN_EXE_jsr")).with_file_name("jsr-run.exe");
    assert_eq!(
        fs::canonicalize(&named).unwrap(),
        fs::canonicalize(beside).unwrap()
    );
    named
}

/// Everything of the schedule is there, as `on` writes it.
fn complete(home: &Home, tasks: &Tasks, on_battery: bool) {
    let shown = shown(home);
    assert_eq!(shown["on"], "yes", "{shown}");
    assert_eq!(shown["full_on_battery"], on_battery, "{shown}");
    let program = run_program(home);
    for (entry, name) in shown["entries"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&tasks.names)
    {
        assert_eq!(entry["task"], name.as_str());
        assert_eq!(entry["file"], "ok");
        assert_eq!(entry["differs"], serde_json::json!([]), "{shown}");
        assert_eq!(entry["program"], program.as_str());
        assert_eq!(entry["program_found"], true);
        assert_eq!(entry["enabled"], true);
        assert!(entry["next_start"].is_string(), "{shown}");
    }
    assert!(tasks.query().iter().all(Option::is_some));
    assert_eq!(
        kept(home),
        serde_json::json!({"on": "yes", "full_on_battery": on_battery})
    );
}

/// Nothing of the schedule is left: neither task, neither definition file.
fn nothing(home: &Home, tasks: &Tasks) {
    assert_eq!(tasks.query(), [None, None]);
    assert_eq!(files(home), [None, None]);
    assert_eq!(shown(home)["on"], "no");
    assert_eq!(
        kept(home),
        serde_json::json!({"on": "no", "full_on_battery": null})
    );
}

#[test]
fn on_twice_is_once_and_off_leaves_nothing_but_the_run_place() {
    let tasks = Tasks::new();
    let home = Home::new();
    nothing(&home, &tasks);
    assert!(!home.places.run.exists());
    let said = ok(&home, &["schedule", "on"]);
    assert!(said.starts_with("Schedule on:"), "{said}");
    complete(&home, &tasks, false);
    let place = names(&home.places.run);
    assert_eq!(
        place,
        [
            "justsearch-full.xml",
            "justsearch-light.xml",
            "justsearch-place"
        ]
    );
    let (registered, written) = (tasks.query(), files(&home));
    ok(&home, &["schedule", "on"]);
    assert_eq!(tasks.query(), registered, "a second on changed a task");
    assert_eq!(files(&home), written, "a second on changed a file");
    let said = ok(&home, &["schedule", "off"]);
    assert!(said.ends_with("Schedule off.\n"), "{said}");
    nothing(&home, &tasks);
    assert_eq!(names(&home.places.run), ["justsearch-place"]);
    ok(&home, &["schedule", "off"]);
    nothing(&home, &tasks);
    // On again after off works.
    ok(&home, &["schedule", "on"]);
    complete(&home, &tasks, false);
}

#[test]
fn the_battery_choice_changes_the_full_task_alone_and_back() {
    let tasks = Tasks::new();
    let home = Home::new();
    ok(&home, &["schedule", "on"]);
    let [light, full] = tasks.query();
    let full = String::from_utf8_lossy(&full.unwrap()).into_owned();
    assert!(full.contains("<DisallowStartIfOnBatteries>true<"), "{full}");
    ok(&home, &["schedule", "on", "--on-battery"]);
    complete(&home, &tasks, true);
    let [light_after, full_after] = tasks.query();
    assert_eq!(light_after, light);
    let full_after = String::from_utf8_lossy(&full_after.unwrap()).into_owned();
    assert_eq!(
        full_after,
        full.replace(
            "<DisallowStartIfOnBatteries>true<",
            "<DisallowStartIfOnBatteries>false<"
        )
    );
    for xml in [&full, &full_after] {
        assert!(xml.contains("<StopIfGoingOnBatteries>false<"), "{xml}");
    }
    let light = String::from_utf8_lossy(light.as_deref().unwrap()).into_owned();
    assert!(
        light.contains("<DisallowStartIfOnBatteries>false<"),
        "{light}"
    );
    ok(&home, &["schedule", "on"]);
    complete(&home, &tasks, false);
    assert_eq!(
        String::from_utf8_lossy(tasks.query()[1].as_deref().unwrap()),
        full
    );
}

fn differs(home: &Home, kind: usize) -> Vec<String> {
    let shown = shown(home);
    assert_eq!(shown["on"], "partly", "{shown}");
    shown["entries"][kind]["differs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap().to_owned())
        .collect()
}

/// Register the full task from this program's own definition, changed by `change`.
fn register_changed(home: &Home, tasks: &Tasks, change: impl Fn(&str) -> String) {
    let bytes = fs::read(home.places.run.join("justsearch-full.xml")).unwrap();
    let units: Vec<u16> = bytes[2..]
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let text = change(&String::from_utf16(&units).unwrap());
    let mut changed = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        changed.extend(unit.to_le_bytes());
    }
    let file = home.root.join("changed.xml");
    fs::write(&file, changed).unwrap();
    let output = schtasks(&[
        "/Create",
        "/XML",
        file.to_str().unwrap(),
        "/TN",
        tasks.full(),
        "/F",
    ]);
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn changes_made_with_the_systems_tools_are_shown_and_on_restores_them() {
    let tasks = Tasks::new();
    let home = Home::new();
    ok(&home, &["schedule", "on"]);

    let output = schtasks(&["/Delete", "/TN", tasks.light(), "/F"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(differs(&home, 0), ["the task is missing"]);
    // The state reads the files this program left, not the scheduler.
    assert_eq!(kept(&home)["on"], "yes");
    ok(&home, &["schedule", "on"]);
    complete(&home, &tasks, false);

    let output = schtasks(&["/Change", "/TN", tasks.full(), "/DISABLE"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(differs(&home, 1), ["not enabled"]);
    assert_eq!(shown(&home)["entries"][1]["enabled"], false);
    ok(&home, &["schedule", "on"]);
    complete(&home, &tasks, false);

    register_changed(&home, &tasks, |text| text.replace("PT5M", "PT10M"));
    assert_eq!(differs(&home, 1), ["another interval: PT10M"]);
    ok(&home, &["schedule", "on"]);
    complete(&home, &tasks, false);

    let gone = r"C:\nowhere at all\jsr-run.exe";
    register_changed(&home, &tasks, |text| {
        text.replace(&run_program(&home), gone)
    });
    assert_eq!(differs(&home, 1), [format!("another program: {gone}")]);
    let entry = &shown(&home)["entries"][1];
    assert_eq!(entry["program"], gone);
    assert_eq!(entry["program_found"], false);
    let printed = ok(&home, &["schedule"]);
    assert!(
        printed.contains(&format!("Program {gone} (missing)")),
        "{printed}"
    );
    ok(&home, &["schedule", "on"]);
    complete(&home, &tasks, false);

    // A definition file removed: the state says partly; on writes it and registers nothing.
    let registered = tasks.query();
    fs::remove_file(home.places.run.join("justsearch-light.xml")).unwrap();
    assert_eq!(
        differs(&home, 0),
        ["the definition file justsearch-light.xml: missing"]
    );
    assert_eq!(kept(&home)["on"], "partly");
    ok(&home, &["schedule", "on"]);
    complete(&home, &tasks, false);
    assert_eq!(tasks.query(), registered);
}

/// The time the Task Scheduler last started `name`, as its own interface gives it.
fn last_run(name: &str) -> String {
    let script = "$s = New-Object -ComObject Schedule.Service; $s.Connect(); \
        $s.GetFolder('\\').GetTask($env:JSR_TASK).LastRunTime.ToString('o')";
    let output = Command::new(system(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("JSR_TASK", name)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn look(home: &Home) -> Value {
    // The folder in the form this `jsr` names its own, so that the library writes and reads
    // the same program path.
    let program = run_program(home);
    let programs = Path::new(&program).parent().unwrap();
    let library = programs.join("examples").join("library.exe");
    assert!(
        library.is_file(),
        "{library:?}: built with the package's tests"
    );
    let template = home.command(&[]);
    let mut command = Command::new(library);
    for (key, value) in template.get_envs() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
    let output = command
        .current_dir(&home.root)
        .arg(programs)
        .arg("look")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn wait_for(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

#[test]
fn look_now_starts_the_full_task_when_on_and_a_child_run_when_off() {
    let tasks = Tasks::new();
    let home = Home::new();
    let journal = home.places.run.join("journal.log");
    assert_eq!(look(&home)["look"], "child");
    // The child run has no settings in this home: it writes its skip line and ends.
    assert!(wait_for(60, || fs::read_to_string(&journal)
        .is_ok_and(|text| text.contains("reason=no-settings"))));
    ok(&home, &["schedule", "on"]);
    let before = [last_run(tasks.light()), last_run(tasks.full())];
    assert_eq!(look(&home)["look"], "scheduler");
    assert!(
        wait_for(60, || last_run(tasks.full()) != before[1]),
        "the full task did not start"
    );
    assert_eq!(last_run(tasks.light()), before[0]);
}

fn started(home: &Home, args: &[&str]) -> std::process::Child {
    let mut command = home.command(args);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.spawn().unwrap()
}

#[test]
fn an_on_or_off_ended_from_outside_is_completed_by_repeating_it() {
    let tasks = Tasks::new();
    let home = Home::new();
    let begun = Instant::now();
    ok(&home, &["schedule", "on"]);
    let on_takes = begun.elapsed();
    let begun = Instant::now();
    ok(&home, &["schedule", "off"]);
    let off_takes = begun.elapsed();
    for step in 1..=6u32 {
        let mut on = started(&home, &["schedule", "on"]);
        std::thread::sleep(on_takes * step / 7);
        let _ = on.kill();
        let _ = on.wait();
        // The programs it started finish on their own.
        std::thread::sleep(Duration::from_secs(5));
        ok(&home, &["schedule", "on"]);
        complete(&home, &tasks, false);
        assert!(
            !names(&home.places.run)
                .iter()
                .any(|name| name.ends_with(".new")),
            "{:?}",
            names(&home.places.run)
        );
        let mut off = started(&home, &["schedule", "off"]);
        std::thread::sleep(off_takes * step / 7);
        let _ = off.kill();
        let _ = off.wait();
        std::thread::sleep(Duration::from_secs(5));
        ok(&home, &["schedule", "off"]);
        nothing(&home, &tasks);
    }
}
