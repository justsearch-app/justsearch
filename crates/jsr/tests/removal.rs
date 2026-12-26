//! Removing the programs, or deleting the data, takes away what JustSearch put into other
//! programs, and nothing that somebody else wrote there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, copy_program, name};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const JSR: &str = if cfg!(windows) { "jsr.exe" } else { "jsr" };
const LETTER: &str = if cfg!(windows) {
    "letter.exe"
} else {
    "letter"
};
#[cfg(target_os = "linux")]
const CLIENTS: [&str; 4] = ["claude-desktop", "claude", "codex", "copilot"];
#[cfg(not(target_os = "linux"))]
const CLIENTS: [&str; 3] = ["claude", "codex", "copilot"];
const JSON: &str = "{ \"theme\" : \"dark\",\n \"mcpServers\" : { \"weather\" : {\"args\":[2.000e3],\"command\":\"x\"} }, \"spare\": [1,2] }\n";
const TOML: &str = "# keep this comment\nz = 1 # and this\na = 2\n\n[mcp_servers]\n\n[mcp_servers.weather]\ncommand = \"weather-tool\"\n";
const SENTENCE: &str = "an entry named justsearch that JustSearch did not make";

struct Trial {
    home: Home,
    /// The installed programs.
    target: PathBuf,
    bin: PathBuf,
}

impl Trial {
    fn new() -> Self {
        let home = Home::new();
        let bin = home.folder("bin");
        for client in CLIENTS {
            let file = bin.join(if cfg!(windows) {
                format!("{client}.cmd")
            } else {
                client.to_owned()
            });
            fs::write(&file, "never started").unwrap();
            #[cfg(unix)]
            personal_support::runnable::make_runnable(&file, 0o700);
        }
        let target = home.root.join("Programme ä").join("JustSearch Desktop");
        let new = Self { home, target, bin };
        new.programs(&new.target);
        for client in CLIENTS {
            let config = new.config(client);
            fs::create_dir_all(config.parent().unwrap()).unwrap();
            fs::write(config, before(client)).unwrap();
        }
        new
    }

    /// A folder of installed programs: the real `jsr` and something under the window's name.
    fn programs(&self, folder: &Path) {
        fs::create_dir_all(folder).unwrap();
        copy_program(env!("CARGO_BIN_EXE_jsr"), folder.join(JSR));
        let loader = Path::new(env!("CARGO_BIN_EXE_jsr")).with_file_name("WebView2Loader.dll");
        if cfg!(windows) && loader.is_file() {
            fs::copy(loader, folder.join("WebView2Loader.dll")).unwrap();
        }
        fs::write(folder.join(LETTER), "window").unwrap();
        let hash = "0".repeat(64);
        fs::write(
            folder.join("programs.txt"),
            format!("{hash}  {JSR}\n{hash}  {LETTER}\n"),
        )
        .unwrap();
    }

    fn command(&self, program: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        for (key, value) in self.home.command(&[]).get_envs() {
            command.env(key, value.unwrap_or_default());
        }
        // No service manager and no real assistant or desktop.
        command
            .env("PATH", &self.bin)
            .env("XDG_CURRENT_DESKTOP", "KDE")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/invented/no-bus")
            .env("FIXTURE_STATE", self.home.root.join("bus"))
            .current_dir(&self.home.root)
            .args(args);
        command
    }

    #[track_caller]
    fn app(&self, args: &[&str]) -> String {
        good(self.command(&self.target.join(JSR), args).output().unwrap())
    }

    /// As the setup starts it: another copy of the program works on the folder.
    fn remove(&self, data: bool, stage: Option<&str>) -> Output {
        let mut args = vec!["programs", "remove", name(&self.target)];
        args.extend(data.then_some("--data"));
        args.extend(["--wait", "1"]);
        let mut command = self.command(Path::new(env!("CARGO_BIN_EXE_jsr")), &args);
        if let Some(stage) = stage {
            command.env("JSR_STOP_RUN", stage);
        }
        command.output().unwrap()
    }

    fn config(&self, client: &str) -> PathBuf {
        self.home.home().join(match client {
            "claude" => ".claude.json",
            "claude-desktop" => "config/Claude/claude_desktop_config.json",
            "codex" => ".codex/config.toml",
            _ => ".copilot/mcp-config.json",
        })
    }

    fn private(&self, client: &str) -> PathBuf {
        self.config(client)
            .with_file_name(format!(".justsearch-{client}-connection"))
    }

    fn read(&self, client: &str) -> String {
        fs::read_to_string(self.config(client)).unwrap()
    }

    fn connect(&self) {
        for client in CLIENTS {
            self.app(&[
                "assistants",
                "connect",
                client,
                "--share-paths-and-passages",
            ]);
            assert!(self.read(client).contains("justsearch"));
            assert!(self.private(client).join("access").is_file());
        }
    }

    /// The settings are byte for byte as before the connection, and our own folder is gone.
    #[track_caller]
    fn disconnected(&self, client: &str) {
        assert_eq!(self.read(client), before(client));
        assert!(!self.private(client).exists(), "{client}");
    }

    fn data(&self) {
        let documents = self.home.folder("Documents");
        fs::write(documents.join("letter.txt"), "a seaglass lantern").unwrap();
        self.app(&["folders", "add", name(&documents)]);
        self.app(&["run"]);
    }
}

fn before(client: &str) -> &'static str {
    if client == "codex" { TOML } else { JSON }
}

#[track_caller]
fn good(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn removal_disconnects_the_assistants_it_connected_and_leaves_their_other_settings() {
    let trial = Trial::new();
    trial.connect();
    assert_eq!(good(trial.remove(false, None)), "");
    assert!(!trial.target.join(JSR).exists());
    CLIENTS.iter().for_each(|client| trial.disconnected(client));

    // Settings that cannot be read are nobody's reason to keep the other connections.
    let trial = Trial::new();
    trial.connect();
    let broken = format!("{} broken", trial.read("claude"));
    fs::write(trial.config("claude"), &broken).unwrap();
    good(trial.remove(false, None));
    assert_eq!(trial.read("claude"), broken);
    // Its open session loses the access that JustSearch gave.
    assert!(!trial.private("claude").exists());
    trial.disconnected("codex");
    trial.disconnected("copilot");

    // Cut short on the way, a second removal finishes. No connection outlives a program.
    #[cfg(feature = "planted")]
    for stage in ["ties-assistants", "ties-taken", "programs-removing-0"] {
        let trial = Trial::new();
        trial.connect();
        assert_eq!(trial.remove(false, Some(stage)).status.code(), Some(99));
        CLIENTS.iter().for_each(|client| trial.disconnected(client));
        assert!(trial.target.join(JSR).exists());
        assert_eq!(good(trial.remove(false, None)), "");
        CLIENTS.iter().for_each(|client| trial.disconnected(client));
        assert!(!trial.target.exists());
    }
}

#[test]
fn removal_leaves_entries_somebody_else_wrote_and_says_which() {
    for data in [false, true] {
        let trial = Trial::new();
        if data {
            trial.data();
        }
        trial.connect();
        let (exe, managed) = (trial.target.join(JSR), trial.read("copilot"));
        // By hand, as the README describes for other clients; with a word of the person's own;
        // and broken.
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut theirs = vec![
            (
                "claude",
                serde_json::json!({"mcpServers": {"justsearch":
                    {"command": name(&exe), "args": ["--installed", "mcp"]}}})
                .to_string(),
                "Claude Code",
            ),
            (
                "codex",
                format!("{}x = [\n", trial.read("codex")),
                "Codex CLI",
            ),
            (
                "copilot",
                managed.replacen("\"env\":{}", "\"env\":{\"MINE\":\"1\"}", 1),
                "GitHub Copilot",
            ),
        ];
        assert_ne!(theirs[2].1, managed);
        #[cfg(target_os = "linux")]
        {
            let managed = trial.read("claude-desktop");
            let own = managed.replacen("\"env\":{", "\"env\":{\"MINE\":\"/1\",", 1);
            assert_ne!(own, managed);
            theirs.push(("claude-desktop", own, "Claude Desktop"));
        }
        for (client, text, _) in &theirs {
            fs::write(trial.config(client), text).unwrap();
        }
        let told = good(trial.remove(data, None));
        for (client, text, label) in &theirs {
            assert_eq!(&trial.read(client), text);
            assert!(told.contains(label), "{told}");
        }
        assert!(told.contains(SENTENCE), "{told}");
        assert!(told.contains("delete it yourself in "), "{told}");
        assert!(!trial.target.exists());
        assert_eq!(told.starts_with("Deleted"), data, "{told}");
        assert_eq!(told.lines().count(), 1 + usize::from(data), "{told}");
    }
}

/// Two copies share one profile. The one that stays keeps its connection, unless the data goes.
#[test]
fn removal_of_one_copy_leaves_the_connection_of_another() {
    let mut trial = Trial::new();
    trial.connect();
    let first = trial.target.clone();
    trial.target = trial.home.root.join("second");
    trial.programs(&trial.target);
    let connected = CLIENTS.map(|client| trial.read(client));
    good(trial.remove(false, None));
    assert_eq!(CLIENTS.map(|client| trial.read(client)), connected);
    trial.target = first;
    let list = trial.app(&["assistants", "list"]);
    assert_eq!(
        list.matches(": Connected.").count(),
        CLIENTS.len(),
        "{list}"
    );
}

#[test]
fn data_delete_takes_the_connections_too_also_when_nothing_else_is_left() {
    let trial = Trial::new();
    trial.data();
    trial.connect();
    let told = trial.app(&["data", "delete"]);
    assert!(told.starts_with("Deleted"), "{told}");
    assert!(
        told.contains(if cfg!(target_os = "linux") {
            "connection to Claude Desktop, Claude Code, Codex CLI and GitHub Copilot"
        } else {
            "connection to Claude Code, Codex CLI and GitHub Copilot"
        }),
        "{told}"
    );
    CLIENTS.iter().for_each(|client| trial.disconnected(client));
    // The programs are still there, and connecting again is an ordinary start.
    trial.connect();
    let told = trial.app(&["data", "delete"]);
    assert!(told.starts_with("Taken away"), "{told}");
    CLIENTS.iter().for_each(|client| trial.disconnected(client));
    assert!(trial.app(&["data", "delete"]).contains("keeps nothing"));

    #[cfg(feature = "planted")]
    for stage in ["ties-assistants", "ties-taken", "erase-1"] {
        let trial = Trial::new();
        trial.data();
        trial.connect();
        assert_eq!(trial.remove(true, Some(stage)).status.code(), Some(99));
        assert!(trial.target.join(JSR).exists());
        assert!(good(trial.remove(true, None)).starts_with("Deleted"));
        CLIENTS.iter().for_each(|client| trial.disconnected(client));
        assert!(!trial.target.exists());
    }
}

#[test]
fn data_names_the_connections_and_changes_nothing() {
    let trial = Trial::new();
    trial.connect();
    fs::write(
        trial.config("claude"),
        JSON.replace("weather", "justsearch"),
    )
    .unwrap();
    let all = CLIENTS.map(|client| trial.read(client));
    let told = trial.app(&["data"]);
    for client in ["codex", "copilot"] {
        assert!(told.contains(name(&trial.config(client))), "{told}");
    }
    assert!(told.contains("connection to Codex CLI: in "), "{told}");
    assert!(!told.contains("connection to Claude Code"), "{told}");
    assert_eq!(CLIENTS.map(|client| trial.read(client)), all);
    assert!(trial.private("codex").join("access").is_file());
}

fn update(trial: &Trial) {
    let unpacked = trial.home.folder("unpacked");
    let mut list = String::new();
    for file in [JSR, LETTER] {
        fs::write(unpacked.join(file), "the next version").unwrap();
        let sum = jsr_engine::hex(&Sha256::digest("the next version"));
        list.push_str(&format!("{sum}  {file}\n"));
    }
    fs::write(unpacked.join("programs.txt"), list).unwrap();
    let args = [
        "programs",
        "install",
        name(&unpacked),
        name(&trial.target),
        "--wait",
        "1",
    ];
    good(
        trial
            .command(Path::new(env!("CARGO_BIN_EXE_jsr")), &args)
            .output()
            .unwrap(),
    );
    assert_eq!(
        fs::read_to_string(trial.target.join(JSR)).unwrap(),
        "the next version"
    );
}

#[test]
fn an_update_keeps_the_connections_and_the_shortcut() {
    let trial = Trial::new();
    trial.connect();
    #[cfg(target_os = "linux")]
    let shortcut = keyboard::enable(&trial);
    let kept = |trial: &Trial| {
        CLIENTS.map(|client| {
            let access = trial.private(client).join("access");
            (trial.read(client), fs::read(access).unwrap())
        })
    };
    let before = kept(&trial);
    update(&trial);
    assert_eq!(kept(&trial), before);
    #[cfg(target_os = "linux")]
    assert_eq!(keyboard::file(&trial), Some(shortcut));
}

/// A stand-in for KDE's shortcut service; the real one is a check of its own.
#[cfg(target_os = "linux")]
mod keyboard {
    use super::*;

    const SERVICE: &str = r#"#!/bin/sh
set -eu
while [ "$1" != '--method' ];do shift;done
state=$(/bin/cat "$FIXTURE_STATE")
case "$2" in
*.action) case "$state" in ours) echo "(['justsearch-keyboard-local.desktop', '_launch', 'JustSearch', 'Open'],)";;*) echo '(@as [],)';;esac;;
*.shortcut) case "$state" in ours) echo '([201326666],)';;custom) echo '([1224],)';;*) echo '(@ai [],)';;esac;;
*.doRegister) echo '()';;
*.setShortcut) [ "$state" = free ];printf ours >"$FIXTURE_STATE";echo '([201326666],)';;
*.unregister) [ "$state" = ours ];printf free >"$FIXTURE_STATE";echo '(true,)';;
*) exit 7;;
esac
"#;
    const STAYS: &str = "The keyboard shortcut Ctrl+Alt+J was changed or is out of reach";

    fn state(trial: &Trial) -> PathBuf {
        trial.home.root.join("bus")
    }

    fn path(trial: &Trial) -> PathBuf {
        trial
            .home
            .home()
            .join("data/kglobalaccel/justsearch-keyboard-local.desktop")
    }

    pub fn file(trial: &Trial) -> Option<String> {
        fs::read_to_string(path(trial)).ok()
    }

    pub fn enable(trial: &Trial) -> String {
        let service = trial.bin.join("gdbus");
        fs::write(&service, SERVICE).unwrap();
        personal_support::runnable::make_runnable(&service, 0o700);
        fs::write(state(trial), "free").unwrap();
        trial.app(&["shortcut", "enable"]);
        assert_eq!(fs::read_to_string(state(trial)).unwrap(), "ours");
        file(trial).unwrap()
    }

    #[track_caller]
    fn gone(trial: &Trial) {
        assert_eq!(fs::read_to_string(state(trial)).unwrap(), "free");
        assert_eq!(file(trial), None);
    }

    #[test]
    fn removal_and_data_delete_take_the_shortcut_away() {
        let trial = Trial::new();
        enable(&trial);
        assert!(
            trial
                .app(&["data"])
                .contains("keyboard shortcut: Ctrl+Alt+J")
        );
        let told = trial.app(&["data", "delete"]);
        assert_eq!(told, "Taken away: the keyboard shortcut.\n");
        gone(&trial);
        enable(&trial);
        assert_eq!(good(trial.remove(false, None)), "");
        gone(&trial);

        #[cfg(feature = "planted")]
        for stage in ["ties-assistants", "ties-taken", "programs-removing-0"] {
            let trial = Trial::new();
            enable(&trial);
            assert_eq!(trial.remove(false, Some(stage)).status.code(), Some(99));
            assert_eq!(file(&trial).is_some(), stage == "ties-assistants");
            assert_eq!(good(trial.remove(false, None)), "");
            gone(&trial);
            assert!(!trial.target.exists());
        }
    }

    #[test]
    fn a_shortcut_somebody_changed_or_no_kde_can_forget_stays_and_is_named() {
        for case in ["another key", "another file", "not KDE"] {
            let trial = Trial::new();
            let mut text = enable(&trial);
            let mut wanted = "ours";
            match case {
                "another key" => {
                    wanted = "custom";
                    fs::write(state(&trial), wanted).unwrap();
                }
                "another file" => {
                    text.push_str("X-Mine=1\n");
                    fs::write(path(&trial), &text).unwrap();
                }
                _ => {}
            }
            let args = ["programs", "remove", name(&trial.target), "--wait", "1"];
            let mut remove = trial.command(Path::new(env!("CARGO_BIN_EXE_jsr")), &args);
            if case == "not KDE" {
                remove.env("XDG_CURRENT_DESKTOP", "GNOME");
            }
            let told = good(remove.output().unwrap());
            assert!(told.starts_with(STAYS), "{case}: {told}");
            assert_eq!(told.lines().count(), 1, "{case}: {told}");
            assert_eq!(file(&trial), Some(text), "{case}");
            assert_eq!(fs::read_to_string(state(&trial)).unwrap(), wanted, "{case}");
            assert!(!trial.target.exists(), "{case}");
        }
    }
}
