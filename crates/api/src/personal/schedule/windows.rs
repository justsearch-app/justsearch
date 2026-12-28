//! Windows: two tasks of the Task Scheduler, each registered with `schtasks` from a definition
//! file kept in the run place.
//!
//! The texts and the comparison are built on every system, so that their tests run everywhere;
//! only Windows calls the rest. The tasks are read through the Task Scheduler's own interface in
//! PowerShell, because `schtasks /Query /XML` into a pipe gives the definition in the console's
//! code page and loses every letter outside it (seen: `é` as byte 0x82, `Ł` as `L`, `中` as `?`).
use super::*;
use jsr_engine::plant;
use std::{
    ffi::{OsStr, OsString},
    process::{Command, Output, Stdio},
};

pub(super) struct Entry {
    pub(super) kind: &'static str,
    boundary: &'static str,
    arguments: Option<&'static str>,
    pub(super) file: &'static str,
}

impl Entry {
    fn arguments(&self) -> Option<&'static str> {
        match (jsr_sys::installed::active(), self.arguments) {
            (true, Some("--light")) => Some("--installed --light"),
            (true, None) => Some("--installed"),
            _ => self.arguments,
        }
    }
}

pub(super) const ENTRIES: [Entry; 2] = [
    Entry {
        kind: "light",
        boundary: "2020-01-01T00:00:00",
        arguments: Some("--light"),
        file: "justsearch-light.xml",
    },
    Entry {
        kind: "full",
        boundary: "2020-01-01T00:02:00",
        arguments: None,
        file: "justsearch-full.xml",
    },
];
const FILES: [&str; 2] = ["justsearch-light.xml", "justsearch-full.xml"];
const LIMIT: u64 = 64 * 1024;
/// `TASK_STATE_RUNNING` of the Task Scheduler's interface.
const RUNNING: &str = "4";
/// Characters Windows refuses in a task's name (it is a file name there) and in an account name.
const NOT_IN_NAMES: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// The account the tasks are named for and run as: `%USERDOMAIN%\%USERNAME%`.
pub(super) struct Account {
    domain: String,
    name: String,
}

impl Account {
    pub(super) fn new(
        domain: Option<OsString>,
        name: Option<OsString>,
    ) -> std::result::Result<Self, String> {
        let text = |variable: &str, value: Option<OsString>| {
            let value = value.ok_or_else(|| format!("{variable} is not set"))?;
            value
                .to_str()
                .filter(|text| {
                    !text.is_empty()
                        && !text
                            .chars()
                            .any(|c| c.is_control() || NOT_IN_NAMES.contains(&c))
                })
                .map(str::to_owned)
                .ok_or_else(|| {
                    format!(
                        "{variable} cannot name a task: {}",
                        value.to_string_lossy().escape_debug()
                    )
                })
        };
        Ok(Self {
            domain: text("USERDOMAIN", domain)?,
            name: text("USERNAME", name)?,
        })
    }

    fn of_process() -> std::result::Result<Self, String> {
        Self::new(std::env::var_os("USERDOMAIN"), std::env::var_os("USERNAME"))
    }

    pub(super) fn task(&self, entry: &Entry) -> String {
        let prefix = if jsr_sys::installed::active() {
            "justsearch-desktop"
        } else {
            "justsearch"
        };
        format!("{prefix}-{}-{}", entry.kind, self.name)
    }
}

/// What this program writes into a definition: the account and the full path of `jsr-run.exe`.
pub(super) struct Writer {
    pub(super) account: Account,
    pub(super) program: String,
}

impl Writer {
    /// `expands` says whether a variable of that name is set: the Task Scheduler replaces
    /// `%name%` in the program's path by its value, so such a path would start another program.
    pub(super) fn new(
        account: Account,
        program: &Path,
        expands: impl Fn(&str) -> bool,
    ) -> std::result::Result<Self, String> {
        let refused = || {
            format!(
                "the Task Scheduler cannot be given this program path: {}",
                program.display().to_string().escape_debug()
            )
        };
        let text = program.to_str().ok_or_else(refused)?;
        if text.chars().any(|c| c.is_control() || c == '"') {
            return Err(refused());
        }
        // As the system expands them: a `%` that closes a name no variable has opens the next.
        let mut rest = text;
        while let Some(open) = rest.find('%') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('%') else { break };
            let name = &after[..close];
            if !name.is_empty() && expands(name) && !plant("schedule-task-expands-path") {
                return Err(format!(
                    "the Task Scheduler would read %{name}% in this program path as the variable of that name: {}",
                    text.escape_debug()
                ));
            }
            rest = &after[close..];
        }
        Ok(Self {
            account,
            program: text.to_owned(),
        })
    }

    fn of(mine: &Mine) -> std::result::Result<Self, String> {
        Self::new(Account::of_process()?, &mine.program("jsr-run"), |name| {
            std::env::var_os(name).is_some()
        })
    }

    /// The definition of `entry`.
    pub(super) fn text(&self, entry: &Entry, on_battery: bool) -> String {
        let disallow = entry.kind == "full" && !on_battery
            || plant("schedule-light-task-on-mains") && entry.kind == "light";
        let arguments = entry
            .arguments()
            .map(|arguments| format!("\r\n      <Arguments>{}</Arguments>", escape(arguments)))
            .unwrap_or_default();
        let user = format!("{}\\{}", self.account.domain, self.account.name);
        let program = if plant("schedule-task-unescaped") {
            self.program.clone()
        } else {
            escape(&self.program)
        };
        let lines = [
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>",
            "<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">",
            "  <RegistrationInfo>",
            "    <Description>JustSearch: look at the chosen folders every five minutes</Description>",
            "  </RegistrationInfo>",
            "  <Triggers>",
            "    <TimeTrigger>",
            &format!("      <StartBoundary>{}</StartBoundary>", entry.boundary),
            "      <Enabled>true</Enabled>",
            "      <Repetition>",
            "        <Interval>PT5M</Interval>",
            "        <StopAtDurationEnd>false</StopAtDurationEnd>",
            "      </Repetition>",
            "    </TimeTrigger>",
            "  </Triggers>",
            "  <Principals>",
            "    <Principal id=\"Author\">",
            &format!("      <UserId>{}</UserId>", escape(&user)),
            "      <LogonType>InteractiveToken</LogonType>",
            "      <RunLevel>LeastPrivilege</RunLevel>",
            "    </Principal>",
            "  </Principals>",
            "  <Settings>",
            "    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            &format!("    <DisallowStartIfOnBatteries>{disallow}</DisallowStartIfOnBatteries>"),
            "    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "    <StartWhenAvailable>false</StartWhenAvailable>",
            "    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>",
            "    <Priority>7</Priority>",
            "    <IdleSettings>",
            "      <StopOnIdleEnd>false</StopOnIdleEnd>",
            "      <RestartOnIdle>false</RestartOnIdle>",
            "    </IdleSettings>",
            "    <Enabled>true</Enabled>",
            "  </Settings>",
            "  <Actions Context=\"Author\">",
            "    <Exec>",
            &format!("      <Command>{program}</Command>{arguments}"),
            "    </Exec>",
            "  </Actions>",
            "</Task>",
            "",
        ];
        lines.join("\r\n")
    }

    /// The definition file's bytes: UTF-16, little end first, after its byte order mark.
    pub(super) fn bytes(&self, entry: &Entry, on_battery: bool) -> Vec<u8> {
        utf16(&self.text(entry, on_battery))
    }
}

pub(super) fn utf16(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend(unit.to_le_bytes());
    }
    bytes
}

fn from_utf16(bytes: &[u8]) -> Option<String> {
    let rest = bytes.strip_prefix(&[0xFF, 0xFE])?;
    let units: Vec<u16> = rest
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], *pair.get(1).unwrap_or(&0)]))
        .collect();
    String::from_utf16(&units).ok()
}

/// The text of an XML element, with what XML needs escaped.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';') else { break };
        let name = &rest[1..end];
        let character = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match character {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The content of the first element `name` in `xml`: "" for an empty one.
fn inner<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let mut from = 0;
    loop {
        let at = from + xml[from..].find(&open)?;
        let rest = &xml[at + open.len()..];
        let tag_end = rest.find('>')?;
        match rest.chars().next() {
            Some('>') => {}
            Some(c) if c.is_whitespace() || c == '/' => {
                if rest[..tag_end].ends_with('/') {
                    return Some("");
                }
            }
            _ => {
                from = at + open.len();
                continue;
            }
        }
        let body = &rest[tag_end + 1..];
        let end = body.find(&format!("</{name}>"))?;
        return Some(&body[..end]);
    }
}

fn element<'a>(xml: &'a str, path: &[&str]) -> Option<&'a str> {
    path.iter().try_fold(xml, |xml, name| inner(xml, name))
}

/// The names of the closing tags in `xml`, outermost first where they nest.
fn closing(xml: &str) -> Vec<&str> {
    xml.match_indices("</")
        .filter_map(|(at, _)| {
            let name = &xml[at + 2..];
            name.find('>').map(|end| &name[..end])
        })
        .collect()
}

/// The fields this program sets, read from a definition as the Task Scheduler gives it back
/// (with an added URI, the account as its identifier, defaults left out), each against what
/// this program writes; one plain line for each that differs.
pub(super) fn differences(
    xml: &str,
    writer: &Writer,
    entry: &Entry,
    on_battery: bool,
) -> Vec<String> {
    let disallow = if entry.kind == "full" && !on_battery {
        "true"
    } else {
        "false"
    };
    let fields: [(&str, &[&str], Option<&str>, &str); 13] = [
        (
            "another program",
            &["Actions", "Exec", "Command"],
            None,
            &writer.program,
        ),
        (
            "other arguments",
            &["Actions", "Exec", "Arguments"],
            Some(""),
            entry.arguments().unwrap_or_default(),
        ),
        (
            "another start",
            &["Triggers", "TimeTrigger", "StartBoundary"],
            None,
            entry.boundary,
        ),
        (
            "another interval",
            &["Triggers", "TimeTrigger", "Repetition", "Interval"],
            None,
            "PT5M",
        ),
        (
            "another battery condition",
            &["Settings", "DisallowStartIfOnBatteries"],
            Some("true"),
            disallow,
        ),
        (
            "stops when going on battery",
            &["Settings", "StopIfGoingOnBatteries"],
            Some("true"),
            "false",
        ),
        (
            "another time limit",
            &["Settings", "ExecutionTimeLimit"],
            Some("PT72H"),
            "PT30M",
        ),
        (
            "another priority",
            &["Settings", "Priority"],
            Some("7"),
            "7",
        ),
        (
            "another policy for a second copy",
            &["Settings", "MultipleInstancesPolicy"],
            Some("IgnoreNew"),
            "IgnoreNew",
        ),
        (
            "another logon type",
            &["Principals", "Principal", "LogonType"],
            None,
            "InteractiveToken",
        ),
        (
            "another run level",
            &["Principals", "Principal", "RunLevel"],
            Some("LeastPrivilege"),
            "LeastPrivilege",
        ),
        (
            "not enabled",
            &["Settings", "Enabled"],
            Some("true"),
            "true",
        ),
        (
            "its start is not enabled",
            &["Triggers", "TimeTrigger", "Enabled"],
            Some("true"),
            "true",
        ),
    ];
    let mut differs = Vec::new();
    for (line, path, default, expected) in fields {
        let found = element(xml, path).map(|text| unescape(text.trim()));
        let value = match (found.as_deref(), default) {
            (Some("1"), _) if expected == "true" || expected == "false" => "true".to_owned(),
            (Some("0"), _) if expected == "true" || expected == "false" => "false".to_owned(),
            (Some(found), _) => found.to_owned(),
            (None, Some(default)) => default.to_owned(),
            (None, None) => {
                differs.push(format!("{line}: not given"));
                continue;
            }
        };
        if value != expected
            && !(plant("schedule-task-ignores-program") && path.last() == Some(&"Command"))
        {
            differs.push(match line {
                "not enabled" | "its start is not enabled" | "stops when going on battery" => {
                    line.to_owned()
                }
                _ => format!("{line}: {value}"),
            });
        }
    }
    let triggers = element(xml, &["Triggers"]).map(closing).unwrap_or_default();
    if triggers
        .iter()
        .filter(|name| name.ends_with("Trigger"))
        .count()
        != 1
        || inner(xml, "TimeTrigger").is_none()
    {
        differs.push("another start or a second one".into());
    }
    let actions = element(xml, &["Actions"]).map(closing).unwrap_or_default();
    if actions
        .iter()
        .filter(|name| matches!(**name, "Exec" | "ComHandler" | "SendEmail" | "ShowMessage"))
        .count()
        != 1
    {
        differs.push("another action or a second one".into());
    }
    differs
}

/// Whether the full entry's definition lets it start on battery.
fn starts_on_battery(xml: &str) -> bool {
    element(xml, &["Settings", "DisallowStartIfOnBatteries"])
        .is_some_and(|value| matches!(value.trim(), "false" | "0"))
}

// ------------------------------------------------------------------ the two files

#[derive(PartialEq)]
pub(super) enum Found {
    Missing,
    Bytes(Vec<u8>),
    Large,
    Unreadable,
}

pub(super) fn found(path: &Path) -> Found {
    let mut bytes = Vec::new();
    let read = |file: fs::File| file.take(LIMIT + 1).read_to_end(&mut bytes);
    match jsr_sys::met::noted(fs::File::open(path).and_then(read)) {
        Ok(_) if bytes.len() as u64 > LIMIT && !plant("schedule-task-file-unbounded") => {
            Found::Large
        }
        Ok(_) => Found::Bytes(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Found::Missing,
        Err(_) => Found::Unreadable,
    }
}

fn full_on_battery_kept(found: &Found) -> Option<bool> {
    match found {
        Found::Bytes(bytes) => from_utf16(bytes).map(|text| starts_on_battery(&text)),
        _ => None,
    }
}

/// The state's field `schedule`, from the two definition files alone (step 5, H19).
pub(super) fn kept_in(run: &Path, writer: Option<&Writer>) -> Value {
    let files = ENTRIES.each_ref().map(|entry| found(&run.join(entry.file)));
    let on = if files.iter().all(|found| *found == Found::Missing) {
        "no"
    } else if writer.is_some_and(|writer| {
        [false, true].into_iter().any(|on_battery| {
            ENTRIES
                .iter()
                .zip(&files)
                .all(|(entry, found)| *found == Found::Bytes(writer.bytes(entry, on_battery)))
        })
    }) {
        "yes"
    } else {
        "partly"
    };
    json!({"on": on, "full_on_battery": full_on_battery_kept(&files[1])})
}

/// The folder and the files `kept` reads.
pub fn kept_at(places: &Places) -> (PathBuf, Vec<PathBuf>) {
    let files = ENTRIES.each_ref().map(|entry| places.run.join(entry.file));
    (places.run.clone(), files.into())
}

pub fn kept(mine: &Mine) -> Value {
    kept_in(&mine.places.run, Writer::of(mine).ok().as_ref())
}

// ------------------------------------------------------------------ the Task Scheduler

/// A refusal of the system: its own words, passed on unread.
struct Refused(String);

fn system_program(name: &str) -> PathBuf {
    match std::env::var_os("SystemRoot") {
        Some(root) => Path::new(&root).join("System32").join(name),
        None => PathBuf::from(name),
    }
}

fn words(output: &Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
    text += &String::from_utf8_lossy(&output.stdout);
    text.trim().to_owned()
}

fn spawn(program: &Path, args: &[&OsStr], env: &[(&str, &str)]) -> io::Result<Output> {
    let mut command = Command::new(program);
    jsr_sys::no_window(&mut command)
        .args(args)
        .stdin(Stdio::null());
    for (name, value) in env {
        command.env(name, value);
    }
    command.output()
}

fn schtasks(args: &[&OsStr]) -> std::result::Result<Output, Refused> {
    let program = system_program("schtasks.exe");
    let shown = || {
        args.iter()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ")
    };
    match spawn(&program, args, &[]) {
        Ok(output) if output.status.success() => Ok(output),
        Ok(output) => Err(Refused(format!(
            "schtasks {}: {}\n{}",
            shown(),
            output.status,
            words(&output)
        ))),
        Err(e) => Err(Refused(format!("schtasks {}: {e}", shown()))),
    }
}

/// A task as the Task Scheduler holds it.
struct Task {
    xml: String,
    state: String,
    next: Option<String>,
}

/// Each task by its name through the Task Scheduler's interface; None where none of that name
/// can be read. The names travel in variables, so no character of theirs is read as code.
const QUERY: &str = concat!(
    "$ProgressPreference = 'SilentlyContinue'; $ErrorActionPreference = 'Stop'; ",
    "[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false; ",
    "$s = New-Object -ComObject Schedule.Service; $s.Connect(); $f = $s.GetFolder('\\'); ",
    "foreach ($n in @($env:JSR_TASK_1, $env:JSR_TASK_2)) { ",
    "try { $t = $f.GetTask($n) } catch { [Console]::Out.Write('none' + [char]10); continue }; ",
    "$x = [BitConverter]::ToString([Text.Encoding]::UTF8.GetBytes($t.Xml)) -replace '-', ''; ",
    "$r = $t.NextRunTime; $r = if ($r.Year -lt 2000) { '-' } else { $r.ToString('s') }; ",
    "[Console]::Out.Write('found ' + $x + ' ' + $t.State + ' ' + $r + [char]10) }",
);

enum Asked {
    Tasks([Option<Task>; 2]),
    NotFound(String),
    Refused(String),
}

fn query(account: &Account) -> Asked {
    let names = ENTRIES.each_ref().map(|entry| account.task(entry));
    let program = system_program("WindowsPowerShell\\v1.0\\powershell.exe");
    let args = ["-NoProfile", "-NonInteractive", "-Command", QUERY].map(OsStr::new);
    let output = match spawn(
        &program,
        &args,
        &[("JSR_TASK_1", &names[0]), ("JSR_TASK_2", &names[1])],
    ) {
        Ok(output) => output,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Asked::NotFound(format!("{}: {e}", program.display()));
        }
        Err(e) => return Asked::Refused(format!("{}: {e}", program.display())),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let tasks: Vec<Option<Task>> = text.lines().map(task).collect();
    match <[Option<Task>; 2]>::try_from(tasks) {
        Ok(tasks) if output.status.success() => Asked::Tasks(tasks),
        _ => Asked::Refused(format!(
            "the Task Scheduler could not be asked ({}): {}\n{}",
            program.display(),
            output.status,
            words(&output)
        )),
    }
}

fn task(line: &str) -> Option<Task> {
    let mut fields = line.split(' ');
    if fields.next()? != "found" {
        return None;
    }
    let hex = fields.next()?;
    let bytes: Option<Vec<u8>> = (0..hex.len() / 2)
        .map(|at| u8::from_str_radix(hex.get(2 * at..2 * at + 2)?, 16).ok())
        .collect();
    Some(Task {
        xml: String::from_utf8_lossy(&bytes?).into_owned(),
        state: fields.next()?.to_owned(),
        next: fields.next().filter(|next| *next != "-").map(str::to_owned),
    })
}

fn refused(refusal: Refused) -> Result<Scheduled> {
    Ok(Scheduled::Refused(refusal.0.trim_end().to_owned()))
}

fn asked(account: &Account) -> std::result::Result<[Option<Task>; 2], Refused> {
    match query(account) {
        Asked::Tasks(tasks) => Ok(tasks),
        Asked::NotFound(words) | Asked::Refused(words) => Err(Refused(words)),
    }
}

// ------------------------------------------------------------------ the three forms

pub fn on(mine: &Mine, on_battery: bool) -> Result<Scheduled> {
    let writer = match Writer::of(mine) {
        Ok(writer) => writer,
        Err(line) => return Ok(Scheduled::Unschedulable(line)),
    };
    let places = &mine.places;
    // The first `on` makes the run place as a run does, and refuses one that is not this
    // program's; on Windows the run place lies inside the data place.
    if places.run.starts_with(&places.data) {
        owned::ensure(&places.data, PlaceKind::Data)?;
    }
    owned::ensure(&places.run, PlaceKind::Run)?;
    owned::remove_pending(&places.run, &FILES)?;
    let tasks = match asked(&writer.account) {
        Ok(tasks) => tasks,
        Err(refusal) => return refused(refusal),
    };
    for (entry, task) in ENTRIES.iter().zip(tasks) {
        let path = places.run.join(entry.file);
        let bytes = writer.bytes(entry, on_battery);
        if found(&path) != Found::Bytes(bytes.clone()) {
            owned::replace(&path, &bytes)?;
        }
        let name = writer.account.task(entry);
        let replace = match task {
            Some(task) if differences(&task.xml, &writer, entry, on_battery).is_empty() => None,
            Some(_) => Some(true),
            None => Some(false),
        };
        if let Some(replace) = replace {
            let mut args = vec![
                OsStr::new("/Create"),
                OsStr::new("/XML"),
                path.as_os_str(),
                OsStr::new("/TN"),
                OsStr::new(&name),
            ];
            if replace {
                args.push(OsStr::new("/F"));
            }
            if let Err(refusal) = schtasks(&args) {
                return refused(refusal);
            }
        }
    }
    Ok(Scheduled::On { on_battery })
}

pub fn off(places: &Places) -> Result<Scheduled> {
    let account = match Account::of_process() {
        Ok(account) => account,
        Err(line) => return Ok(Scheduled::Unschedulable(line)),
    };
    let run = &places.run;
    // The definition files are only tidied in a run place of ours; the tasks go by name.
    let ours = !fs::symlink_metadata(&places.data).is_ok_and(|m| jsr_sys::linked(&m))
        && matches!(jsr_sys::place_marker(run), Ok(Some(PlaceKind::Run)));
    let working = run_working(places);
    let tasks = match asked(&account) {
        Ok(tasks) => tasks,
        Err(refusal) => return refused(refusal),
    };
    if ours {
        owned::remove_pending(run, &FILES)?;
    }
    for (entry, task) in ENTRIES.iter().zip(tasks) {
        if task.is_some() {
            let name = account.task(entry);
            let args = ["/Delete", "/TN", &name, "/F"].map(OsStr::new);
            if let Err(refusal) = schtasks(&args) {
                return refused(refusal);
            }
        }
        if ours {
            owned::remove_entry(&run.join(entry.file))?;
        }
    }
    Ok(Scheduled::Off {
        run_working: working,
    })
}

pub fn show(mine: &Mine, clean: bool) -> Result<ScheduleView> {
    let account = Account::of_process().map_err(|line| Error::new(Kind::Refused, line))?;
    let writer = Writer::of(mine);
    let run = &mine.places.run;
    let (manager, tasks) = match query(&account) {
        Asked::Tasks(tasks) => ("there", tasks),
        Asked::NotFound(_) => ("not found", [None, None]),
        Asked::Refused(_) => ("not answering", [None, None]),
    };
    let files = ENTRIES.each_ref().map(|entry| found(&run.join(entry.file)));
    let full_on_battery = match &tasks[1] {
        Some(task) => Some(starts_on_battery(&task.xml)),
        None => full_on_battery_kept(&files[1]),
    };
    let mut entries = Vec::new();
    let mut all_same = manager == "there";
    let mut any_there = false;
    for ((entry, task), file) in ENTRIES.iter().zip(&tasks).zip(&files) {
        let choices: Vec<bool> = match full_on_battery {
            Some(choice) => vec![choice],
            None => vec![false, true],
        };
        let file_word = match file {
            Found::Missing => "missing",
            Found::Bytes(bytes)
                if writer.as_ref().is_ok_and(|writer| {
                    choices
                        .iter()
                        .any(|choice| writer.bytes(entry, *choice) == *bytes)
                }) =>
            {
                "ok"
            }
            _ => "differs",
        };
        let mut differs = Vec::new();
        if manager == "there" {
            match (task, &writer) {
                (None, _) => differs.push("the task is missing".to_owned()),
                (Some(task), Ok(writer)) => differs.extend(differences(
                    &task.xml,
                    writer,
                    entry,
                    full_on_battery.unwrap_or(false),
                )),
                (Some(_), Err(_)) => {}
            }
        }
        if file_word != "ok" {
            differs.push(format!("the definition file {}: {file_word}", entry.file));
        }
        let program = task.as_ref().and_then(|task| {
            element(&task.xml, &["Actions", "Exec", "Command"]).map(|text| unescape(text.trim()))
        });
        all_same &= differs.is_empty();
        any_there |= task.is_some() || file_word != "missing";
        entries.push(json!({
            "kind": entry.kind,
            "task": account.task(entry),
            "file": file_word,
            "program": program,
            "program_found": program.as_ref().map(|program| Path::new(program).is_file()),
            "next_start": task.as_ref().and_then(|task| task.next.as_ref()),
            "enabled": task.as_ref().map(|task| {
                element(&task.xml, &["Settings", "Enabled"]).is_none_or(|value| value.trim() == "true")
                    && element(&task.xml, &["Triggers", "TimeTrigger", "Enabled"])
                        .is_none_or(|value| value.trim() == "true")
            }),
            "working": task.as_ref().map(|task| task.state == RUNNING),
            "differs": differs,
        }));
    }
    if clean && run.is_dir() {
        let _ = owned::remove_pending(run, &FILES);
    }
    let on = if !any_there {
        "no"
    } else if all_same {
        "yes"
    } else {
        "partly"
    };
    Ok(ScheduleView {
        json: json!({
            "on": on,
            "interval": "5min",
            "full_on_battery": full_on_battery,
            "manager": manager,
            "this_program": writer.as_ref().ok().map(|writer| &writer.program),
            "entries": entries,
        }),
        unschedulable: writer.err(),
    })
}

/// With the schedule on, start the full task, so that its priority, bound and single copy hold.
pub fn start_full(mine: &Mine) -> Result<Option<Look>> {
    if kept(mine)["on"] != "yes" {
        return Ok(None);
    }
    let account = Account::of_process().map_err(|line| Error::new(Kind::Refused, line))?;
    let name = account.task(&ENTRIES[1]);
    let args = ["/Run", "/TN", &name].map(OsStr::new);
    schtasks(&args).map_err(|refusal| Error::new(Kind::Refused, refusal.0))?;
    Ok(Some(Look::Scheduler))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program path and an account name with what XML, the shell and the scheduler read
    /// as their own; `<` is not allowed in either by Windows, and is escaped all the same.
    fn odd() -> Writer {
        Writer {
            account: Account {
                domain: "D&M".into(),
                name: "a&b 'c' 50% <é>".into(),
            },
            program: r"C:\Users\a&b 'c' 50% <é>\J $x\jsr-run.exe".into(),
        }
    }

    const FULL: &str = "<?xml version=\"1.0\" encoding=\"UTF-16\"?>
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">
  <RegistrationInfo>
    <Description>JustSearch: look at the chosen folders every five minutes</Description>
  </RegistrationInfo>
  <Triggers>
    <TimeTrigger>
      <StartBoundary>2020-01-01T00:02:00</StartBoundary>
      <Enabled>true</Enabled>
      <Repetition>
        <Interval>PT5M</Interval>
        <StopAtDurationEnd>false</StopAtDurationEnd>
      </Repetition>
    </TimeTrigger>
  </Triggers>
  <Principals>
    <Principal id=\"Author\">
      <UserId>D&amp;M\\a&amp;b 'c' 50% &lt;é&gt;</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>false</StartWhenAvailable>
    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
    <Priority>7</Priority>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context=\"Author\">
    <Exec>
      <Command>C:\\Users\\a&amp;b 'c' 50% &lt;é&gt;\\J $x\\jsr-run.exe</Command>
    </Exec>
  </Actions>
</Task>
";

    fn crlf(text: &str) -> String {
        text.replace('\n', "\r\n")
    }

    #[test]
    fn the_definitions_are_the_forms_text_for_both_battery_choices() {
        let writer = odd();
        let [light, full] = &ENTRIES;
        assert_eq!(writer.text(full, false), crlf(FULL));
        let on_battery = FULL.replace(
            "<DisallowStartIfOnBatteries>true",
            "<DisallowStartIfOnBatteries>false",
        );
        assert_eq!(writer.text(full, true), crlf(&on_battery));
        let light_text = on_battery.replace("T00:02:00", "T00:00:00").replace(
            "jsr-run.exe</Command>",
            "jsr-run.exe</Command>\n      <Arguments>--light</Arguments>",
        );
        // The light entry never waits for mains power, whatever the choice.
        assert_eq!(writer.text(light, false), crlf(&light_text));
        assert_eq!(writer.text(light, true), crlf(&light_text));
        let bytes = writer.bytes(full, false);
        assert_eq!(bytes[..2], [0xFF, 0xFE]);
        assert_eq!(from_utf16(&bytes).unwrap(), crlf(FULL));
        assert_eq!(
            [light, full].map(|entry| writer.account.task(entry)),
            [
                "justsearch-light-a&b 'c' 50% <é>",
                "justsearch-full-a&b 'c' 50% <é>"
            ]
        );
        // What this program writes is what it reads back as its own.
        for (entry, on_battery) in [(light, false), (full, false), (full, true)] {
            assert_eq!(
                differences(&writer.text(entry, on_battery), &writer, entry, on_battery),
                Vec::<String>::new()
            );
        }
    }

    #[test]
    fn a_program_path_or_account_the_scheduler_would_read_otherwise_is_refused() {
        let account = || Account::new(Some("DOM".into()), Some("tester".into())).unwrap();
        let set = |name: &str| name.eq_ignore_ascii_case("LOCALAPPDATA");
        for path in [
            r"C:\a\50% done\jsr-run.exe",
            r"C:\a\%unset%\jsr-run.exe",
            r"C:\a\% & é $x\jsr-run.exe",
            r"C:\a\%%\jsr-run.exe",
        ] {
            assert!(
                Writer::new(account(), Path::new(path), set).is_ok(),
                "{path}"
            );
        }
        for path in [
            r"C:\a\%LOCALAPPDATA%\jsr-run.exe",
            r"C:\a\50%x%LOCALAPPDATA%\jsr-run.exe",
            "C:\\a\\line\nbreak\\jsr-run.exe",
        ] {
            assert!(
                Writer::new(account(), Path::new(path), set).is_err(),
                "{path}"
            );
        }
        assert!(Account::new(Some("DOM".into()), Some("a&b 'c' 50% é".into())).is_ok());
        for name in ["", "a/b", "a\\b", "a:b", "a\tb"] {
            assert!(
                Account::new(Some("DOM".into()), Some(name.into())).is_err(),
                "{name:?}"
            );
        }
        assert!(Account::new(None, Some("tester".into())).is_err());
    }

    /// Definitions as the Task Scheduler gave them back in the Windows machine (registered/).
    #[test]
    fn registered_definitions_are_compared_by_the_fields_this_program_sets() {
        let writer = Writer::new(
            Account::new(Some("JSRTEST".into()), Some("tester".into())).unwrap(),
            Path::new(r"C:\Users\tester\AppData\Local\Programs\J $x 50% & é\jsr-run.exe"),
            |_| false,
        )
        .unwrap();
        let [light, full] = &ENTRIES;
        let compare = |xml: &str, entry, on_battery| differences(xml, &writer, entry, on_battery);
        let none = Vec::<String>::new();
        assert_eq!(
            compare(include_str!("registered/light.xml"), light, false),
            none
        );
        assert_eq!(
            compare(include_str!("registered/full.xml"), full, false),
            none
        );
        assert_eq!(
            compare(include_str!("registered/full-battery.xml"), full, true),
            none
        );
        assert!(starts_on_battery(include_str!(
            "registered/full-battery.xml"
        )));
        assert!(!starts_on_battery(include_str!("registered/full.xml")));
        // The battery choice is the full entry's own; the light one never carries it.
        assert_eq!(
            compare(include_str!("registered/full-battery.xml"), full, false),
            ["another battery condition: false"]
        );
        assert_eq!(
            compare(include_str!("registered/full.xml"), light, false),
            [
                "other arguments: ",
                "another start: 2020-01-01T00:02:00",
                "another battery condition: true"
            ]
        );
        assert_eq!(
            compare(include_str!("registered/light-disabled.xml"), light, false),
            ["not enabled"]
        );
        assert_eq!(
            compare(include_str!("registered/full-interval.xml"), full, false),
            ["another interval: PT10M"]
        );
        assert_eq!(
            compare(include_str!("registered/full-program.xml"), full, false),
            [r"another program: C:\Windows\System32\whoami.exe"]
        );
        // Fields left out are the Task Scheduler's defaults, which are not all this program's.
        let full_xml = include_str!("registered/full.xml");
        let without_limit = full_xml.replace("<ExecutionTimeLimit>PT30M</ExecutionTimeLimit>", "");
        assert_eq!(
            compare(&without_limit, full, false),
            ["another time limit: PT72H"]
        );
        let stops = full_xml.replace("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>", "");
        assert_eq!(
            compare(&stops, full, false),
            ["stops when going on battery"]
        );
        let second = full_xml.replace("</Exec>", "</Exec><Exec><Command>x.exe</Command></Exec>");
        assert_eq!(
            compare(&second, full, false),
            ["another action or a second one"]
        );
        let logon = full_xml.replace(
            "</TimeTrigger>",
            "</TimeTrigger><LogonTrigger></LogonTrigger>",
        );
        assert_eq!(
            compare(&logon, full, false),
            ["another start or a second one"]
        );
        let elevated = full_xml.replace(
            "</LogonType>",
            "</LogonType><RunLevel>HighestAvailable</RunLevel>",
        );
        assert_eq!(
            compare(&elevated, full, false),
            ["another run level: HighestAvailable"]
        );
    }

    /// The state reads the two files alone: none, both, one missing, one with other bytes,
    /// one larger than 64 KB.
    #[test]
    fn the_state_reads_the_two_definition_files() {
        let run = std::env::temp_dir().join(format!("jsr-schedule-windows-{}", std::process::id()));
        fs::create_dir_all(&run).unwrap();
        let writer = odd();
        let [light, full] = &ENTRIES;
        let state = |writer: Option<&Writer>| kept_in(&run, writer);
        assert_eq!(
            state(Some(&writer)),
            json!({"on": "no", "full_on_battery": null})
        );
        for on_battery in [false, true] {
            fs::write(run.join(light.file), writer.bytes(light, on_battery)).unwrap();
            fs::write(run.join(full.file), writer.bytes(full, on_battery)).unwrap();
            assert_eq!(
                state(Some(&writer)),
                json!({"on": "yes", "full_on_battery": on_battery})
            );
        }
        // Without a program path this program could write, nothing is its own.
        assert_eq!(state(None)["on"], "partly");
        fs::remove_file(run.join(light.file)).unwrap();
        assert_eq!(
            state(Some(&writer)),
            json!({"on": "partly", "full_on_battery": true})
        );
        fs::write(run.join(light.file), writer.bytes(light, false)).unwrap();
        fs::write(
            run.join(full.file),
            utf16(&writer.text(full, false).replace("PT5M", "PT10M")),
        )
        .unwrap();
        assert_eq!(
            state(Some(&writer)),
            json!({"on": "partly", "full_on_battery": false})
        );
        // A file over 64 KB is not read, even where it begins as this program's own.
        let mut large = writer.bytes(full, true);
        large.extend(utf16(&" ".repeat(40 * 1024))[2..].iter());
        fs::write(run.join(full.file), large).unwrap();
        assert_eq!(
            state(Some(&writer)),
            json!({"on": "partly", "full_on_battery": null})
        );
        fs::remove_file(run.join(light.file)).unwrap();
        fs::remove_file(run.join(full.file)).unwrap();
        assert_eq!(state(Some(&writer))["on"], "no");
        fs::remove_dir(&run).unwrap();
    }
}
