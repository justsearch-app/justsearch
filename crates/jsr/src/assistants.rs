//! Read-only assistant connections in the user's own assistant config. No agent or model is launched.
use jsr_settings::assistant_files::{self as files, CLIENTS, Client, valid_instance};
mod json;
mod toml;

use jsr_engine::{Error, Kind, Result};
use serde_json::{Value, json};
use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub(super) const USAGE: &str = "assistants list [--json] | assistants connect <claude|claude-desktop|codex|copilot> --share-paths-and-passages | assistants disconnect <claude|claude-desktop|codex|copilot>";
pub(super) const DISCLOSURE: &str = "Once connected, an assistant can search your files and read all the text JustSearch has read from them, also while this window is closed. That text and the names and places of your files can reach the assistant's provider, and what was shared cannot be taken back. The assistant can add Spaces of its own here, and files to a Space of yours, which you can undo. What a Space holds can reach the provider too. It cannot change your files through JustSearch, or take anything out of a Space you made or changed.";
/// The same in short, for the window: where it stands beside the buttons.
const NOTICE: &str = "A connected assistant can read the text, names and places of all files searched here, at any time, and pass them to its provider. That can’t be taken back.";
trait EditConfig: Sized {
    fn edit(
        self,
        src: Option<&str>,
        exe: &str,
        a: Action,
        new: Option<&str>,
    ) -> std::result::Result<Edit, String>;
}
impl EditConfig for Client {
    fn edit(
        self,
        src: Option<&str>,
        exe: &str,
        a: Action,
        new: Option<&str>,
    ) -> std::result::Result<Edit, String> {
        match self {
            Self::Codex => toml::edit(src.unwrap_or(""), exe, a, new),
            _ => json::edit(self, src.unwrap_or("{}\n"), exe, a, new),
        }
        .map_err(str::to_owned)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    List,
    Connect,
    Disconnect,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Available,
    Connected,
    Manual,
    Conflict,
}
struct Edit {
    state: State,
    text: Option<String>,
    instance: Option<String>,
}
fn role_arguments(c: Client, instance: Option<&str>) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(option) = jsr_sys::installed::arguments() {
        args.push(option.into());
    }
    args.push("mcp".into());
    if let Some(token) = instance {
        args.extend(["--connection".into(), c.id().into(), token.into()]);
    }
    args
}
fn recognise(c: Client, mut args: &[&str]) -> (State, Option<String>) {
    if jsr_sys::installed::active() {
        if let Some(rest) = args.strip_prefix(&["--installed"]) {
            args = rest;
        } else if !(jsr_sys::installed::beside_list() && args == ["mcp"]) {
            return (State::Conflict, None);
        }
    }
    match args {
        ["mcp"] => (State::Manual, None),
        ["mcp", "--connection", id, token] if *id == c.id() && valid_instance(token) => {
            (State::Connected, Some((*token).into()))
        }
        _ => (State::Conflict, None),
    }
}
fn new_instance() -> std::result::Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| {
        "This computer could not make a key for the connection. Nothing was changed.".to_owned()
    })?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 15)]));
    }
    Ok(out)
}
pub(super) struct Managed {
    path: PathBuf,
    client: Client,
    instance: String,
}
impl Managed {
    pub(super) fn from_args(args: &[OsString]) -> Result<Option<Self>> {
        if args.is_empty() {
            return Ok(None);
        }
        let [flag, name, id] = args else {
            return Err(crate::usage(
                "mcp [--connection <managed assistant> <registration>]",
            ));
        };
        let c = CLIENTS
            .into_iter()
            .find(|c| name == c.id())
            .ok_or_else(|| crate::usage("unknown managed assistant"))?;
        let token = id
            .to_str()
            .filter(|v| valid_instance(v))
            .ok_or_else(|| crate::usage("invalid managed registration"))?;
        if flag != "--connection" {
            return Err(crate::usage("invalid managed role"));
        }
        let path = c.file(&home()?).map_err(refuse)?;
        Ok(Some(Self {
            path,
            client: c,
            instance: token.into(),
        }))
    }
    pub(super) fn approved(&self) -> bool {
        files::allowed(&self.path, self.client, &self.instance)
    }
    pub(super) fn note_use(&self) {
        files::note_use(&self.path, self.client, &self.instance);
    }
}
fn home() -> Result<PathBuf> {
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| refuse("No absolute user home was found; nothing was changed."))
}
fn program(name: &str) -> bool {
    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    for d in env::split_paths(&path).filter(|p| p.is_absolute()) {
        #[cfg(not(windows))]
        let forms = vec![d.join(name)];
        #[cfg(windows)]
        let forms = ["exe", "cmd", "bat"].map(|ext| d.join(format!("{name}.{ext}")));
        for p in forms {
            if let Ok(m) = p.metadata()
                && m.is_file()
            {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if m.permissions().mode() & 0o111 == 0 {
                        continue;
                    }
                }
                return true;
            }
        }
    }
    false
}
/// GitHub's Copilot app brings its own copy of the CLI, which is not on PATH, and reads the same
/// settings. This file beside them is the app's; the CLI alone makes none (1.8.0 and 1.0.129).
fn copilot_app(settings: &Path) -> bool {
    !jsr_engine::plant("copilot-app-not-seen") && settings.with_file_name("data.db").is_file()
}
fn status(client: Client, found: bool, s: &str, detail: &str) -> Value {
    json!({"id":client.id(),"name":client.label(),"program_found":found,"status":s,"message":detail})
}
fn operation(home: &Path, exe: &str, c: Client, a: Action) -> std::result::Result<Value, String> {
    let p = c.file(home)?;
    let revoked =
        a == Action::Disconnect && files::revoke_current(&p, c).map_err(|e| e.to_string())?;
    operation_inner(home, exe, c, a, revoked).map_err(|e| {
        if revoked {
            format!("Access has ended. {e}")
        } else {
            e
        }
    })
}
fn operation_inner(
    home: &Path,
    exe: &str,
    c: Client,
    a: Action,
    revoked: bool,
) -> std::result::Result<Value, String> {
    let path = c.file(home)?;
    let found = program(c.id()) || c == Client::Copilot && copilot_app(&path);
    if a != Action::List {
        files::recover_if_needed(&path, c).map_err(|e| e.to_string())?;
    }
    let before = files::snapshot(&path).map_err(|e| e.to_string())?;
    let observed = c.edit(before.as_deref(), exe, Action::List, None)?;
    let live = observed
        .instance
        .as_deref()
        .is_some_and(|id| files::allowed(&path, c, id));
    let state = observed.state;
    if state == State::Conflict {
        let text =
            "Something else in its settings is already called justsearch. It was left alone.";
        if a == Action::List {
            return Ok(status(c, found, "conflict", text));
        }
        return Err(text.into());
    }
    if a == Action::List
        || (a == Action::Connect && (live || state == State::Manual))
        || (a == Action::Disconnect && state == State::Available)
    {
        let (s, m) = match state {
            State::Connected if live && c == Client::ClaudeDesktop => (
                "connected",
                "Connected. Disconnect ends the access at once.",
            ),
            State::Connected if live => (
                "connected",
                "Connected. Disconnect ends the access at once. A project's own settings can override this.",
            ),
            State::Connected => (
                "available",
                "An earlier connection has ended. Connect again to renew it.",
            ),
            State::Manual if files::can_revoke(&path, c) => (
                "connected",
                "Connected, also by an entry you made yourself. Disconnect ends both; close sessions that are still open yourself.",
            ),
            State::Manual => (
                "connected",
                "Connected by an entry you made yourself. Disconnect prevents new sessions; close those still open yourself.",
            ),
            State::Available if a == Action::Disconnect && revoked => {
                ("disconnected", "Access has ended.")
            }
            State::Available if a == Action::Disconnect => {
                ("disconnected", "It was not connected.")
            }
            State::Available if found => ("available", "Not connected."),
            _ => ("not-found", "Not found on this computer."),
        };
        return Ok(status(c, found, s, m));
    }
    if a == Action::Connect && !found {
        return Err(format!(
            "{} was not found on this computer. Nothing was changed.",
            c.label()
        ));
    }
    let fresh = if a == Action::Connect {
        Some(new_instance()?)
    } else {
        None
    };
    // An interrupted enable or prior revocation must rotate the generation rather than reauthorising a stale open process.
    let stripped = if a == Action::Connect && state == State::Connected {
        c.edit(before.as_deref(), exe, Action::Disconnect, None)?
            .text
    } else {
        None
    };
    let plan = c.edit(
        stripped.as_deref().or(before.as_deref()),
        exe,
        a,
        fresh.as_deref(),
    )?;
    let after = plan
        .text
        .ok_or_else(|| "No safe change was found.".to_owned())?;
    let access = if let Some(ref id) = fresh {
        files::Access::Grant(id)
    } else if let Some(ref id) = observed.instance {
        files::Access::Revoke(id)
    } else {
        files::Access::None
    };
    files::persist(&path, c, before.as_deref(), &after, access).map_err(|e| e.to_string())?;
    let actual = files::snapshot(&path).map_err(|e| e.to_string())?;
    let checked = c.edit(actual.as_deref(), exe, Action::List, None)?;
    if a == Action::Connect
        && (checked.instance != fresh
            || !fresh
                .as_deref()
                .is_some_and(|id| files::allowed(&path, c, id)))
        || a == Action::Disconnect && checked.state != State::Available
    {
        return Err("The connection was changed elsewhere meanwhile and left as it is.".into());
    }
    let (s, m) = if a == Action::Connect {
        (
            "connected",
            // It reads its settings only when it starts.
            if c == Client::ClaudeDesktop {
                "Connected. Quit Claude Desktop and open it again. Disconnect ends the access at once."
            } else {
                "Connected. Open a new session in the assistant. Disconnect ends the access at once."
            },
        )
    } else if state == State::Manual && revoked {
        (
            "disconnected",
            "Access has ended, also for the entry you made yourself. Close sessions of it that are still open.",
        )
    } else if state == State::Manual {
        (
            "disconnected",
            "The entry you made yourself was removed. Close sessions of it that are still open.",
        )
    } else {
        (
            "disconnected",
            "Disconnected. Access has ended; what was already shared cannot be taken back.",
        )
    };
    Ok(status(c, found, s, m))
}
/// What one assistant's own settings hold under JustSearch's name.
pub(super) enum Held {
    Nothing,
    /// Made by JustSearch for the program asked about.
    Ours(PathBuf),
    /// Made or changed by a person, of another program, or in settings that cannot be read or
    /// changed safely: in this file.
    Other(PathBuf),
}
/// The program that the entry starts, read without judging the entry.
fn command_of(c: Client, src: &str) -> Option<String> {
    let entry = match c {
        Client::Codex => {
            let doc = src.parse::<toml_edit::DocumentMut>().ok()?;
            let servers = doc.get("mcp_servers")?.as_table_like()?;
            let entry = servers.get("justsearch")?.as_table_like()?;
            entry.get("command")?.as_str()?.to_owned()
        }
        _ => {
            let all: Value = serde_json::from_str(src).ok()?;
            all["mcpServers"]["justsearch"]["command"]
                .as_str()?
                .to_owned()
        }
    };
    Some(entry)
}
/// The same file in the same folder, however the way to the folder is written.
fn same_program(command: &Path, program: &Path) -> bool {
    let real = |path: &Path| {
        let folder = path.parent()?.canonicalize().ok()?;
        Some(folder.join(path.file_name()?))
    };
    let (Some(a), Some(b)) = (real(command), real(program)) else {
        return command == program;
    };
    jsr_sys::path_within(&a, &b) && jsr_sys::path_within(&b, &a)
}
/// Whether settings that cannot be taken apart name an entry of ours at all.
fn mentions(c: Client, path: &Path) -> bool {
    match path.metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
        Ok(meta) if meta.is_file() => {}
        _ => return true,
    }
    let name: &[u8] = match c {
        Client::Codex => b"justsearch",
        _ => br#""justsearch""#,
    };
    std::fs::read(path).map_or(true, |text| text.windows(name.len()).any(|at| at == name))
}
/// The connections that start `program`, which need not be this program. Looking changes nothing.
/// Withdrawing takes away what JustSearch made, by the same steps and checks as `disconnect`, and
/// says `Ours` for it. With `keep_others`, the access of another copy that still stands stays too.
pub(super) fn installed(
    program: &Path,
    withdraw: bool,
    keep_others: bool,
) -> Vec<(&'static str, Held)> {
    let Ok(home) = home() else {
        return Vec::new();
    };
    CLIENTS
        .into_iter()
        .filter_map(|c| {
            // Such a setting never led to a connection.
            let path = c.file(&home).ok()?;
            let held = if withdraw {
                take(&home, &path, c, program, keep_others)
            } else {
                look(&path, c, program)
            };
            Some((c.label(), held))
        })
        .collect()
}
/// The program as the entry writes it, when it is this one; then the entry's state.
fn entry(path: &Path, c: Client, program: &Path) -> (String, bool, Option<State>) {
    let text = files::snapshot(path).ok();
    let command = text
        .as_ref()
        .and_then(|text| command_of(c, text.as_deref()?));
    let ours = command
        .as_ref()
        .is_none_or(|command| same_program(Path::new(command), program));
    let exe = match command {
        Some(command) if ours => command,
        _ => program.to_string_lossy().into_owned(),
    };
    let state = text
        .and_then(|text| c.edit(text.as_deref(), &exe, Action::List, None).ok())
        .map(|edit| edit.state);
    (exe, ours, state)
}
fn look(path: &Path, c: Client, program: &Path) -> Held {
    match entry(path, c, program).2 {
        Some(State::Connected) => Held::Ours(path.to_owned()),
        Some(State::Available) if files::can_revoke(path, c) => Held::Ours(path.to_owned()),
        Some(State::Available) => Held::Nothing,
        Some(State::Manual | State::Conflict) => Held::Other(path.to_owned()),
        None if mentions(c, path) => Held::Other(path.to_owned()),
        None => Held::Nothing,
    }
}
fn take(home: &Path, path: &Path, c: Client, program: &Path, keep_others: bool) -> Held {
    let (exe, ours, state) = entry(path, c, program);
    if !ours && keep_others && !jsr_engine::plant("removal-revokes-another-copy") {
        return Held::Other(path.to_owned());
    }
    let granted = files::can_revoke(path, c);
    let by_hand =
        state == Some(State::Manual) && !jsr_engine::plant("removal-takes-manual-entries");
    let done = if by_hand {
        // Written by the person: only the access that JustSearch gave ends.
        let _ = files::revoke_current(path, c);
        false
    } else {
        operation(home, &exe, c, Action::Disconnect).is_ok()
    };
    // What stays of the folder holds no access, and an empty one is taken by the next change.
    let _ = files::retire(path, c);
    if by_hand || !done && mentions(c, path) {
        Held::Other(path.to_owned())
    } else if granted || state == Some(State::Connected) {
        Held::Ours(path.to_owned())
    } else {
        Held::Nothing
    }
}
fn list_row(home: &Path, exe: &str, c: Client) -> Value {
    let mut row = operation(home, exe, c, Action::List)
        .unwrap_or_else(|e| status(c, program(c.id()), "unavailable", &e));
    let grant = c.file(home).is_ok_and(|p| files::can_revoke(&p, c));
    row["can_revoke"] = Value::Bool(grant);
    let used = c.file(home).ok().and_then(|p| files::last_use(&p, c));
    row["last_used"] = json!(
        used.and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
    );
    if grant && row["status"] != "connected" {
        let detail = row["message"].as_str().unwrap_or("");
        row["message"] = Value::String(format!(
            "{detail} An earlier session still has access. Disconnect ends it."
        ));
    }
    row
}
fn refuse(s: impl AsRef<str>) -> Error {
    Error::new(Kind::Refused, s.as_ref())
}
pub(super) fn command(args: &[OsString]) -> Result<u8> {
    let words: Vec<_> = args.iter().map(|s| s.to_str().unwrap_or("")).collect();
    let (a, id, machine) = match words.as_slice() {
        ["list"] | [] => (Action::List, None, false),
        ["list", "--json"] => (Action::List, None, true),
        ["connect", _] => {
            return Err(crate::usage(&format!(
                "{DISCLOSURE}\nTo connect, explicitly add --share-paths-and-passages."
            )));
        }
        ["connect", id, "--share-paths-and-passages"] => (Action::Connect, Some(*id), false),
        ["disconnect", id] => (Action::Disconnect, Some(*id), false),
        _ => return Err(crate::usage(USAGE)),
    };
    let home = home()?;
    let path = env::current_exe()?;
    let exe = path.to_str().ok_or_else(|| {
        refuse("The JustSearch executable path is not representable in the assistant's settings.")
    })?;
    if let Some(id) = id {
        let c = CLIENTS
            .into_iter()
            .find(|c| c.id() == id)
            .ok_or_else(|| crate::usage(USAGE))?;
        let out = operation(&home, exe, c, a).map_err(refuse)?;
        println!("{}", out["message"].as_str().unwrap_or(""));
        return Ok(0);
    }
    let rows: Vec<_> = CLIENTS
        .into_iter()
        .map(|c| list_row(&home, exe, c))
        .collect();
    let disclosure = if jsr_engine::plant("assistants-omits-provider-disclosure") {
        "Connect a local assistant."
    } else {
        DISCLOSURE
    };
    if machine {
        println!(
            "{}",
            json!({"assistants":rows,"disclosure":disclosure,"notice":NOTICE,"window_required":false,"role":"read-only"})
        );
    } else {
        println!("{disclosure}");
        for r in rows {
            println!(
                "{}: {}",
                r["name"].as_str().unwrap_or(""),
                r["message"].as_str().unwrap_or("")
            );
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' way of writing a path goes through both formats and back out without a trace.
    #[test]
    fn a_windows_program_is_entered_found_and_taken_out_of_both_formats() {
        let exe = r"C:\Users\Jörg M\AppData\Local\Programs\JustSearch Desktop\jsr.exe";
        let id = "0123456789abcdef0123456789abcdef";
        for (c, src) in [
            (
                Client::Claude,
                "{\r\n  \"theme\": \"dark\",\r\n  \"mcpServers\": {\"b\": {\"command\": \"b\"}}\r\n}\r\n",
            ),
            (Client::Copilot, "{\"mcpServers\": {}, \"z\": 1.50}"),
            (
                Client::Codex,
                "# mine\r\nz = 1\r\n\r\n[mcp_servers]\r\n\r\n[mcp_servers.b]\r\ncommand = 'C:\\b.exe'\r\n",
            ),
        ] {
            let edit = |src: &str, a, id| c.edit(Some(src), exe, a, id).unwrap();
            let on = edit(src, Action::Connect, Some(id)).text.unwrap();
            assert_eq!(command_of(c, &on).as_deref(), Some(exe));
            assert!(edit(&on, Action::List, None).state == State::Connected);
            let off = edit(&on, Action::Disconnect, None).text.unwrap();
            assert_eq!(off, src);
            assert_eq!(command_of(c, &off), None);
        }
    }

    #[test]
    fn a_program_is_the_same_in_its_folder_only() {
        let here = env::current_exe().unwrap();
        let (folder, name) = (here.parent().unwrap(), here.file_name().unwrap());
        let around = folder.join("..").join(folder.file_name().unwrap());
        assert!(same_program(&around.join(name), &here));
        assert!(!same_program(&around.join("another"), &here));
        assert!(!same_program(&folder.join("..").join(name), &here));
        // The folder can be gone already.
        assert!(same_program(Path::new("/gone/jsr"), Path::new("/gone/jsr")));
        assert!(!same_program(Path::new("/gone/jsr"), &here));
    }
}
