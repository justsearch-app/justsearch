#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
static SEQ: AtomicU64 = AtomicU64::new(1);
#[cfg(target_os = "linux")]
const CLIENTS: [&str; 4] = ["claude-desktop", "claude", "codex", "copilot"];
#[cfg(not(target_os = "linux"))]
const CLIENTS: [&str; 3] = ["claude", "codex", "copilot"];
struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "jsr-invented-assistants-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        fs::create_dir(p.join("bin")).unwrap();
        for name in CLIENTS {
            #[cfg(windows)]
            let name = format!("{name}.cmd");
            let f = p.join("bin").join(name);
            fs::write(&f, b"not a runnable program; detection must not execute it").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(f, fs::Permissions::from_mode(0o700)).unwrap();
            }
        }
        Self(p)
    }
    fn config(&self, name: &str) -> PathBuf {
        self.0.join(match name {
            "claude" => ".claude.json",
            "claude-desktop" => ".config/Claude/claude_desktop_config.json",
            "codex" => ".codex/config.toml",
            _ => ".copilot/mcp-config.json",
        })
    }
    fn run(&self, args: &[&str]) -> Output {
        self.run_among(args, &[])
    }
    fn run_among(&self, args: &[&str], more: &[(String, String)]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_jsr"));
        c.env_clear()
            .env("HOME", &self.0)
            .env("USERPROFILE", &self.0)
            .env("APPDATA", self.0.join("roaming"))
            .env("LOCALAPPDATA", self.0.join("local"))
            .env("PATH", self.0.join("bin"))
            .current_dir(&self.0)
            .envs(more.iter().cloned())
            .args(args);
        planted(&mut c);
        #[cfg(windows)]
        for k in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(v) = std::env::var_os(k) {
                c.env(k, v);
            }
        }
        c.output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(
            o.status.success(),
            "{:?}: {}",
            args,
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    }
    fn list(&self) -> Value {
        serde_json::from_str(&self.ok(&["assistants", "list", "--json"])).unwrap()
    }
    fn no(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(!o.status.success());
        String::from_utf8(o.stderr).unwrap()
    }
}
/// The faults of these tests reach the program although it gets no other setting of ours.
fn planted(c: &mut Command) {
    #[cfg(feature = "planted")]
    if let Ok(plant) = std::env::var("JSR_PLANT")
        && [
            "assistants-omits-provider-disclosure",
            "desktop-connection-forgets-places",
            "connection-use-unnoted",
            "connection-used-from-the-start",
            "copilot-gets-three-tools",
            "copilot-earlier-entry-unknown",
            "copilot-app-not-seen",
        ]
        .contains(&plant.as_str())
    {
        c.env("JSR_PLANT", plant);
    }
    #[cfg(not(feature = "planted"))]
    let _ = c;
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const ACK: &str = "--share-paths-and-passages";
fn put(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}
#[test]
fn one_action_in_each_disposable_profile_leaves_other_settings_and_never_asks_an_assistant() {
    let h = Home::new();
    let json = r#"{ "theme" : "private test", "mcpServers" : { "weather" : {"args":[2.000e3],"command":"x"} }, "spare": [1,2] }"#;
    let toml = "# keep this comment\nmodel = \"invented\" # preserve too\n\n[mcp_servers.weather]\ncommand = \"weather-tool\"\n";
    put(&h.config("claude"), json);
    put(&h.config("copilot"), json);
    put(&h.config("claude-desktop"), json);
    put(&h.config("codex"), toml);
    let list = h.list();
    assert_eq!(list["window_required"], false);
    assert_eq!(list["role"], "read-only");
    assert!(list["disclosure"].as_str().unwrap().contains("provider"));
    assert!(
        list["assistants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"] == "available" && r["program_found"] == true)
    );
    for client in CLIENTS {
        let path = h.config(client);
        let before = fs::read(&path).unwrap();
        assert!(
            h.no(&["assistants", "connect", client])
                .contains("passages")
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(
            h.ok(&["assistants", "connect", client, ACK])
                .contains("Connected")
        );
        let connected = fs::read_to_string(&path).unwrap();
        let exe = Path::new(env!("CARGO_BIN_EXE_jsr")).canonicalize().unwrap();
        if client == "codex" {
            let d = connected.parse::<toml_edit::DocumentMut>().unwrap();
            assert_eq!(
                Path::new(d["mcp_servers"]["justsearch"]["command"].as_str().unwrap())
                    .canonicalize()
                    .unwrap(),
                exe
            );
            assert!(connected.contains("# preserve too"));
            assert!(connected.contains("[mcp_servers.weather]\ncommand = \"weather-tool\""));
        } else {
            let d: Value = serde_json::from_str(&connected).unwrap();
            let ours = &d["mcpServers"]["justsearch"];
            assert_eq!(
                Path::new(ours["command"].as_str().unwrap())
                    .canonicalize()
                    .unwrap(),
                exe
            );
            assert_eq!(ours["args"][0], "mcp");
            assert_eq!(ours["args"][1], "--connection");
            assert_eq!(ours["args"][2], client);
            assert_eq!(ours["args"][3].as_str().unwrap().len(), 32);
            assert_eq!(ours["env"], serde_json::json!({}));
            if client == "copilot" {
                assert_eq!(ours["tools"], serde_json::json!(["*"]));
            }
            assert!(connected.contains(r#""weather" : {"args":[2.000e3],"command":"x"}"#));
            assert!(connected.contains(r#""theme" : "private test""#));
        }
        assert!(h.ok(&["assistants", "connect", client, ACK]).contains(
            if client == "claude-desktop" {
                "Connected. Disconnect ends the access at once."
            } else {
                "Connected. Disconnect ends the access at once. A project"
            }
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), connected);
        assert!(
            h.ok(&["assistants", "disconnect", client])
                .contains("Disconnected")
        );
        assert!(
            h.ok(&["assistants", "disconnect", client])
                .contains("It was not connected")
        );
        let now = fs::read_to_string(path).unwrap();
        assert!(!now.contains("justsearch"));
        if client != "codex" {
            assert_eq!(now, json);
        } else {
            let d = now.parse::<toml_edit::DocumentMut>().unwrap();
            assert_eq!(d["model"].as_str(), Some("invented"));
            assert!(now.contains("# preserve too"));
        }
    }
}
/// An entry of an earlier version named three tools. It stays ours: listed, and taken out whole.
#[test]
fn an_earlier_copilot_entry_is_still_ours() {
    let h = Home::new();
    let path = h.config("copilot");
    put(&path, r#"{"mcpServers":{"weather":{"command":"x"}}}"#);
    let before = fs::read_to_string(&path).unwrap();
    h.ok(&["assistants", "connect", "copilot", ACK]);
    let now = fs::read_to_string(&path).unwrap();
    let earlier = now.replace(r#""tools":["*"]"#, r#""tools":["search","read","state"]"#);
    assert_ne!(now, earlier);
    fs::write(&path, &earlier).unwrap();
    assert!(
        h.ok(&["assistants", "list"])
            .contains("GitHub Copilot: Connected.")
    );
    // Tools the person chose themselves are not ours to take out.
    let chosen = now.replace(r#""tools":["*"]"#, r#""tools":["search"]"#);
    fs::write(&path, &chosen).unwrap();
    assert!(
        !h.ok(&["assistants", "list"])
            .contains("GitHub Copilot: Connected.")
    );
    fs::write(&path, &earlier).unwrap();
    h.ok(&["assistants", "disconnect", "copilot"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
}
#[test]
fn corrupt_ambiguous_or_foreign_settings_are_unchanged_without_printing_them() {
    let h = Home::new();
    for (c, b) in [
        ("claude", ""),
        ("copilot", "no JSON"),
        (
            "claude",
            r#"{"mcpServers":{},"mcpServers":{"owner_private":{}}}"#,
        ),
        (
            "copilot",
            r#"{"mcpServers":{"justsearch":{"command":"/owner_private","args":[]}}}"#,
        ),
        ("codex", "[[broken\"owner_private\n"),
        (
            "codex",
            "[mcp_servers.justsearch]\ncommand = '/owner_private'\nargs=['mcp']\n",
        ),
    ] {
        let p = h.config(c);
        put(&p, b);
        for args in [
            vec!["assistants", "connect", c, ACK],
            vec!["assistants", "disconnect", c],
        ] {
            let err = h.no(&args);
            assert!(!err.contains("owner_private"));
            assert_eq!(fs::read_to_string(&p).unwrap(), b);
        }
    }
}
#[test]
fn missing_program_is_not_installed_and_existing_connection_can_still_be_removed() {
    let h = Home::new();
    let c = "codex";
    let path = h.config(c);
    h.ok(&["assistants", "connect", c, ACK]);
    let ours = fs::read_to_string(&path).unwrap();
    assert!(ours.contains("mcp_servers"));
    let file = if cfg!(windows) { "codex.cmd" } else { "codex" };
    fs::remove_file(h.0.join("bin").join(file)).unwrap();
    let list = h.list();
    let row = list["assistants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "codex")
        .unwrap();
    assert_eq!(row["program_found"], false);
    assert_eq!(row["status"], "connected");
    h.ok(&["assistants", "disconnect", c]);
    assert!(
        h.no(&["assistants", "connect", c, ACK])
            .contains("not found")
    );
    assert!(!fs::read_to_string(path).unwrap().contains("justsearch"));
}
/// Who has only GitHub's desktop app has no `copilot` on PATH, and can connect all the same.
#[test]
fn the_copilot_app_alone_is_enough_to_connect() {
    let h = Home::new();
    let file = if cfg!(windows) {
        "copilot.cmd"
    } else {
        "copilot"
    };
    fs::remove_file(h.0.join("bin").join(file)).unwrap();
    let path = h.config("copilot");
    assert!(
        h.no(&["assistants", "connect", "copilot", ACK])
            .contains("GitHub Copilot was not found")
    );
    assert!(!path.exists());
    put(&path.with_file_name("data.db"), "the app's own");
    h.ok(&["assistants", "connect", "copilot", ACK]);
    assert!(fs::read_to_string(&path).unwrap().contains("justsearch"));
    h.ok(&["assistants", "disconnect", "copilot"]);
    assert!(!fs::read_to_string(&path).unwrap().contains("justsearch"));
}
#[cfg(unix)]
#[test]
fn a_linked_settings_file_is_not_edited_or_revealed() {
    use std::os::unix::fs::symlink;
    let h = Home::new();
    let original = h.0.join("unrelated.json");
    put(&original, r#"{"private":"not for the output"}"#);
    symlink(&original, h.config("claude")).unwrap();
    let err = h.no(&["assistants", "connect", "claude", ACK]);
    assert!(!err.contains("not for the output"));
    assert_eq!(
        fs::read_to_string(&original).unwrap(),
        r#"{"private":"not for the output"}"#
    );
}

struct OpenRole {
    child: std::process::Child,
    input: Option<std::process::ChildStdin>,
    out: std::io::BufReader<std::process::ChildStdout>,
}
impl OpenRole {
    fn open(h: &Home, path: &Path, words: &[String]) -> Self {
        Self::open_among(h, path, words, &[])
    }
    fn open_among(h: &Home, path: &Path, words: &[String], more: &[(String, String)]) -> Self {
        use std::process::Stdio;
        let mut c = Command::new(path);
        c.env_clear()
            .env("HOME", &h.0)
            .env("USERPROFILE", &h.0)
            .env("APPDATA", h.0.join("roaming"))
            .env("LOCALAPPDATA", h.0.join("local"))
            .env("PATH", h.0.join("bin"))
            .current_dir(&h.0)
            .args(words)
            .envs(more.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        planted(&mut c);
        #[cfg(windows)]
        for k in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(v) = std::env::var_os(k) {
                c.env(k, v);
            }
        }
        let mut child = c.spawn().unwrap();
        let input = child.stdin.take();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        Self { child, input, out }
    }
    fn ask(&mut self, method: &str, params: Value) -> Value {
        use std::io::{BufRead, Write};
        let w = self.input.as_mut().unwrap();
        writeln!(
            w,
            "{}",
            serde_json::json!({"jsonrpc":"2.0","id":75,"method":method,"params":params})
        )
        .unwrap();
        w.flush().unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
}
impl Drop for OpenRole {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.child.wait();
    }
}
fn cli_server(h: &Home) -> (PathBuf, Vec<String>) {
    let s = fs::read_to_string(h.config("codex")).unwrap();
    let d = s.parse::<toml_edit::DocumentMut>().unwrap();
    let r = &d["mcp_servers"]["justsearch"];
    (
        PathBuf::from(r["command"].as_str().unwrap()),
        r["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect(),
    )
}
#[test]
fn the_registered_server_searches_only_the_selected_index_and_even_an_open_session_loses_access() {
    let h = Home::new();
    for (tag, words) in [("installed", vec!["--installed"]), ("development", vec![])] {
        let folder = h.0.join(format!("{tag}-documents"));
        fs::create_dir(&folder).unwrap();
        fs::write(
            folder.join(format!("{tag}-marker.txt")),
            format!("The invented lavender register contains a {tag} edition."),
        )
        .unwrap();
        let mut setup = words.clone();
        setup.extend(["folders", "add", folder.to_str().unwrap()]);
        h.ok(&setup);
        let mut run = words;
        run.extend(["run", "--light"]);
        h.ok(&run);
    }
    let add = ["--installed", "assistants", "connect", "codex", ACK];
    let off = ["--installed", "assistants", "disconnect", "codex"];
    h.ok(&add);
    let (exe, args) = cli_server(&h);
    assert_eq!(&args[..4], ["--installed", "mcp", "--connection", "codex"]);
    let mut role = OpenRole::open(&h, &exe, &args);
    let search =
        serde_json::json!({"name":"search","arguments":{"question":"invented lavender register"}});
    let res = role.ask("tools/call", search.clone()).to_string();
    assert!(res.contains("installed-marker.txt"), "{res}");
    assert!(!res.contains("development-marker.txt"), "{res}");
    h.ok(&off);
    let denied = role.ask("tools/call", search.clone());
    assert_eq!(denied["error"]["code"], -32001);
    assert!(!denied.to_string().contains("installed-marker"));
    h.ok(&add);
    let (_, second) = cli_server(&h);
    assert_ne!(args.last(), second.last());
    assert_eq!(
        role.ask("tools/list", serde_json::json!({}))["error"]["code"],
        -32001
    );
    let mut new = OpenRole::open(&h, &exe, &second);
    assert!(
        new.ask("tools/call", search.clone())
            .to_string()
            .contains("installed-marker.txt")
    );
    // An unrelated editor breaks the provider file. Disconnect still revokes our own local grant, but must not overwrite those bytes.
    let p = h.config("codex");
    let foreign = "broken = [ invented-private";
    fs::write(&p, foreign).unwrap();
    let err = h.no(&off);
    assert!(err.contains("Access has ended"));
    assert!(!err.contains("invented-private"));
    assert_eq!(fs::read_to_string(p).unwrap(), foreign);
    assert_eq!(new.ask("tools/call", search)["error"]["code"], -32001);
}

#[test]
fn a_connection_says_when_it_was_last_asked_and_nothing_of_it_outlives_the_access() {
    let h = Home::new();
    let used = || {
        h.list()["assistants"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "codex")
            .unwrap()["last_used"]
            .clone()
    };
    let now = || {
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        since.unwrap().as_secs()
    };
    assert_eq!(used(), Value::Null);
    h.ok(&["assistants", "connect", "codex", ACK]);
    assert_eq!(used(), Value::Null, "connecting is no question");
    let private = h.0.join(".codex/.justsearch-codex-connection");
    let kept = |name: &str| fs::read(private.join(name)).ok();
    let (record, files) = (
        kept("access").unwrap(),
        fs::read_dir(&private).unwrap().count(),
    );
    let (exe, args) = cli_server(&h);
    let mut role = OpenRole::open(&h, &exe, &args);
    // A connection that is as old as one a person made a moment ago.
    std::thread::sleep(std::time::Duration::from_millis(1300));
    role.ask("tools/list", serde_json::json!({}));
    assert_eq!(
        used(),
        Value::Null,
        "an assistant that only starts it has not asked"
    );
    let state = serde_json::json!({"name":"state","arguments":{}});
    let from = now();
    role.ask("tools/call", state.clone());
    let at = used().as_u64().unwrap();
    assert!((from..=now()).contains(&at), "{from} {at}");
    // Only the date of what stands there already: no question, no file more.
    assert_eq!(kept("access").unwrap(), record);
    assert_eq!(fs::read_dir(&private).unwrap().count(), files);
    h.ok(&["assistants", "disconnect", "codex"]);
    assert_eq!(role.ask("tools/call", state)["error"]["code"], -32001);
    assert_eq!(used(), Value::Null);
    assert_eq!(
        kept("access"),
        None,
        "a refused question brings nothing back"
    );
}

#[test]
fn an_orphaned_managed_grant_remains_visible_and_revocable_without_touching_a_changed_provider() {
    let add = [
        "--installed",
        "assistants",
        "connect",
        "codex",
        "--share-paths-and-passages",
    ];
    let off = ["--installed", "assistants", "disconnect", "codex"];
    for (foreign, state) in [
        (None, "available"),
        (Some("bad = ["), "unavailable"),
        (
            Some("[mcp_servers.justsearch]\ncommand=\"another-saved-program\"\n"),
            "conflict",
        ),
    ] {
        let h = Home::new();
        let row = |installed| {
            let cmd = if installed {
                vec!["--installed", "assistants", "list", "--json"]
            } else {
                vec!["assistants", "list", "--json"]
            };
            let v: Value = serde_json::from_str(&h.ok(&cmd)).unwrap();
            v["assistants"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == "codex")
                .unwrap()
                .clone()
        };
        assert_eq!(row(true)["can_revoke"], false);
        h.ok(&add);
        let (exe, args) = cli_server(&h);
        let mut role = OpenRole::open(&h, &exe, &args);
        let path = h.config("codex");
        if let Some(text) = foreign {
            fs::write(&path, text).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        let before = row(true);
        assert_eq!(before["status"], state);
        assert_eq!(before["can_revoke"], true);
        assert!(
            before["message"]
                .as_str()
                .unwrap()
                .contains("still has access")
        );
        assert_eq!(row(false)["can_revoke"], false);
        assert!(role.ask("tools/list", serde_json::json!({}))["result"]["tools"].is_array());
        let reply = if foreign.is_some() {
            h.no(&off)
        } else {
            h.ok(&off)
        };
        assert!(reply.contains("ended"));
        assert!(!reply.to_lowercase().contains("nothing was changed"));
        assert_eq!(row(true)["can_revoke"], false);
        assert_eq!(
            role.ask("tools/list", serde_json::json!({}))["error"]["code"],
            -32001
        );
        if let Some(text) = foreign {
            assert_eq!(fs::read_to_string(path).unwrap(), text);
        } else {
            assert!(!path.exists());
        }
    }
}

/// Claude Desktop hands the program only the home and what the entry names, and writes its
/// settings anew in its own form.
#[cfg(target_os = "linux")]
#[test]
fn claude_desktop_reaches_the_index_wherever_the_person_keeps_it_and_loses_it_at_once() {
    for moved in [false, true] {
        let h = Home::new();
        let places: Vec<(String, String)> = ["CONFIG", "DATA", "STATE"]
            .into_iter()
            .filter(|_| moved)
            .map(|kind| {
                let folder = h.0.join(format!("my {kind}"));
                fs::create_dir(&folder).unwrap();
                (format!("XDG_{kind}_HOME"), folder.to_str().unwrap().into())
            })
            .collect();
        let ok = |args: &[&str]| {
            let mut all = vec!["--installed"];
            all.extend(args);
            let out = h.run_among(&all, &places);
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let documents = h.0.join("documents");
        fs::create_dir(&documents).unwrap();
        fs::write(documents.join("lavender.txt"), "The invented register.").unwrap();
        ok(&["folders", "add", documents.to_str().unwrap()]);
        ok(&["run", "--light"]);
        // The app has not been started yet: no folder and no settings of it.
        let told = ok(&["assistants", "connect", "claude-desktop", ACK]);
        assert!(
            told.contains("Quit Claude Desktop and open it again."),
            "{told}"
        );
        let base = if moved { "my CONFIG" } else { ".config" };
        let file = h.0.join(base).join("Claude/claude_desktop_config.json");
        let mut all: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        all["preferences"] = serde_json::json!({"theme": "dark"});
        fs::write(&file, serde_json::to_string_pretty(&all).unwrap()).unwrap();
        let entry = &all["mcpServers"]["justsearch"];
        let words: Vec<String> = serde_json::from_value(entry["args"].clone()).unwrap();
        let env: std::collections::BTreeMap<String, String> =
            serde_json::from_value(entry["env"].clone()).unwrap();
        assert_eq!(env.len(), places.len());
        let env: Vec<_> = env.into_iter().collect();
        let exe = PathBuf::from(entry["command"].as_str().unwrap());
        let mut role = OpenRole::open_among(&h, &exe, &words, &env);
        let search = serde_json::json!({"name":"search","arguments":{"question":"register"}});
        let found = role.ask("tools/call", search.clone()).to_string();
        assert!(found.contains("lavender.txt"), "{found}");
        assert!(ok(&["assistants", "list"]).contains("Claude Desktop: Connected."));
        let told = ok(&["assistants", "disconnect", "claude-desktop"]);
        assert!(told.contains("Disconnected."), "{told}");
        assert_eq!(role.ask("tools/call", search)["error"]["code"], -32001);
        let left: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(left["preferences"]["theme"], "dark");
        assert_eq!(left["mcpServers"], serde_json::json!({}));
    }
    // A word of the person's own in the entry makes it theirs.
    let h = Home::new();
    fs::create_dir(h.0.join(".config")).unwrap();
    h.ok(&["assistants", "connect", "claude-desktop", ACK]);
    let file = h.config("claude-desktop");
    let theirs = fs::read_to_string(&file)
        .unwrap()
        .replace("\"env\":{}", "\"env\":{\"MINE\":\"/1\"}");
    assert!(theirs.contains("MINE"));
    fs::write(&file, &theirs).unwrap();
    h.no(&["assistants", "disconnect", "claude-desktop"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
}
