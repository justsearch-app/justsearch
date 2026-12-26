//! Separate installed and ordinary invocations of the very same executables.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, copy_program};
use std::{fs, path::Path, process::Command};

fn app(h: &Home, args: &[&str]) -> String {
    let output = h.command(&["--installed"]).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn separate(h: &Home, kind: &str) -> std::path::PathBuf {
    h.home().join(kind).join(if cfg!(windows) {
        "JustSearch Desktop"
    } else {
        "justsearch-desktop"
    })
}

fn copy_command(h: &Home, program: &Path) -> Command {
    let mut command = Command::new(program);
    for (key, value) in h.command(&[]).get_envs() {
        command.env(key, value.unwrap());
    }
    command.current_dir(&h.root).arg("--installed");
    command
}

#[test]
fn installed_profile_survives_program_replacement_and_keeps_old_files_out() {
    let h = Home::new();
    let data = separate(&h, "data");
    let settings = separate(&h, "config");
    let run = if cfg!(windows) {
        data.join("run")
    } else {
        separate(&h, "state")
    };
    let legacy = h.home().join("data/io.justsearch.shell");
    for path in [&h.places.settings, &h.places.data, &legacy] {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join("old.txt"), "neverincludequartz").unwrap();
    }
    fs::create_dir_all(&h.places.run).unwrap();
    let docs = h.home().join("data");
    fs::write(docs.join("note.txt"), "seaglass").unwrap();
    app(&h, &["folders", "add", docs.to_str().unwrap()]);
    assert!(settings.join("settings.json").is_file());
    app(&h, &["run", "--light"]);
    assert!(data.join("indexes.json").is_file());
    assert!(run.join("run-lock").is_file());
    assert!(app(&h, &["search", "mine", "seaglass", "--json"]).contains("note.txt"));
    assert!(!app(&h, &["search", "mine", "neverincludequartz", "--json"]).contains("old.txt"));
    assert!(
        !h.command(&["--installed", "folders", "add", legacy.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    let bin = h.root.join("New install path");
    fs::create_dir(&bin).unwrap();
    let other = bin.join(if cfg!(windows) { "jsr.exe" } else { "jsr" });
    copy_program(env!("CARGO_BIN_EXE_jsr"), &other);
    // A Windows build with the window feature also needs its webview loader.
    let loader = Path::new(env!("CARGO_BIN_EXE_jsr")).with_file_name("WebView2Loader.dll");
    let shipped = if cfg!(windows) && loader.is_file() {
        fs::copy(&loader, bin.join("WebView2Loader.dll")).unwrap();
        2
    } else {
        1
    };
    let result = copy_command(&h, &other)
        .args(["search", "mine", "seaglass", "--json"])
        .output()
        .unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("note.txt")
    );
    assert_eq!(fs::read_dir(&bin).unwrap().count(), shipped);
    fs::write(docs.join("next.txt"), "nightjar").unwrap();
    assert!(
        copy_command(&h, Path::new(env!("CARGO_BIN_EXE_jsr-run")))
            .arg("--light")
            .status()
            .unwrap()
            .success()
    );
    assert!(app(&h, &["search", "mine", "nightjar", "--json"]).contains("next.txt"));
    for path in [&h.places.settings, &h.places.data, &legacy] {
        assert_eq!(
            fs::read(path.join("old.txt")).unwrap(),
            b"neverincludequartz"
        );
        assert!(!path.join("justsearch-place").exists());
    }
    assert!(fs::read_dir(&h.places.run).unwrap().next().is_none());
}

#[test]
fn installed_does_not_import_an_existing_development_profile() {
    let h = Home::new();
    let docs = h.folder("documents");
    fs::write(docs.join("kept.txt"), "october").unwrap();
    h.ok(&["folders", "add", docs.to_str().unwrap()]);
    h.ok(&["run", "--light"]);
    let old = fs::read(h.places.settings.join("settings.json")).unwrap();
    assert!(!app(&h, &["folders", "--json"]).contains("documents"));
    app(&h, &["settings", "work", "paused"]);
    assert!(app(&h, &["settings", "--json"]).contains("paused"));
    assert_eq!(
        old,
        fs::read(h.places.settings.join("settings.json")).unwrap()
    );
    assert!(
        h.ok(&["search", "mine", "october", "--json"])
            .contains("kept.txt")
    );
}

#[test]
fn installed_refuses_a_foreign_data_folder() {
    for kind in ["data", "config", "state"] {
        let h = Home::new();
        let foreign = match kind {
            "state" if cfg!(windows) => separate(&h, "data").join("run"),
            _ => separate(&h, kind),
        };
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("unrelated"), "keep").unwrap();
        let output = h.jsr(&["--installed", "run", "--light"]);
        assert_eq!(output.status.code(), Some(1), "{kind}");
        assert_eq!(fs::read_dir(&foreign).unwrap().count(), 1, "{kind}");
        assert!(!h.places.settings.exists());
        assert!(!h.places.data.exists());
    }
}

#[test]
fn installed_needs_its_user_folders_and_keeps_models_in_its_data() {
    let h = Home::new();
    let output = h
        .command(&["--installed", "folders"])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(fs::read_dir(h.home()).unwrap().next().is_none());
    let models = app(&h, &["models", "--json"]);
    let folder = separate(&h, "data").join("models");
    assert!(
        models.contains(&serde_json::to_string(&folder).unwrap()),
        "{models}"
    );
}

#[test]
fn an_ordinary_run_over_a_parent_skips_the_installed_profile() {
    let h = Home::new();
    let docs = h.folder("zephyrine documents");
    fs::write(docs.join("plain.txt"), "kestrel").unwrap();
    app(&h, &["folders", "add", docs.to_str().unwrap()]);
    app(&h, &["run", "--light"]);
    app(&h, &["settings", "work", "paused"]);
    h.ok(&["folders", "add", h.home().to_str().unwrap()]);
    h.ok(&["run", "--light"]);
    let found = h.ok(&["search", "mine", "zephyrine", "--json"]);
    assert!(
        !found.contains("justsearch-desktop") && !found.contains("JustSearch Desktop"),
        "{found}"
    );
    assert!(h.ok(&["folders", "--json"]).contains("home"));
}

#[test]
#[cfg(unix)]
fn installed_schedule_preserves_the_development_units() {
    use std::os::unix::fs::PermissionsExt;
    let h = Home::new();
    let stand = h.folder("stand");
    let ctl = stand.join("systemctl");
    copy_program(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/schedule_support/systemctl"),
        &ctl,
    );
    fs::set_permissions(&ctl, fs::Permissions::from_mode(0o755)).unwrap();
    let units = h.home().join("config/systemd/user");
    let bin = h.folder("bin");
    let packaged = bin.join("jsr");
    copy_program(env!("CARGO_BIN_EXE_jsr"), &packaged);
    let asked = |command: &mut Command| {
        let output = command
            .env("STANDIN_DIR", &stand)
            .env("STANDIN_MODE", "normal")
            .env("XDG_RUNTIME_DIR", &stand)
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env(
                "PATH",
                std::env::join_paths([stand.as_path(), Path::new("/usr/bin")]).unwrap(),
            )
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{command:?} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let schedule = |args: &[&str]| asked(&mut h.command(args));
    schedule(&["schedule", "on"]);
    let old = fs::read(units.join("justsearch.service")).unwrap();
    schedule(&["--installed", "schedule", "on"]);
    for (suffix, args) in [("", " run"), ("-light", " run --light")] {
        let new = units.join(format!("justsearch-desktop{suffix}.service"));
        let text = fs::read_to_string(new).unwrap();
        assert!(text.contains(&format!(" --installed{args}\n")), "{text}");
        // The text of copies nobody packaged stays, or their schedule would read as changed.
        assert!(!text.contains("ConditionPathExists"), "{text}");
    }
    assert!(schedule(&["--installed", "schedule", "--json"]).contains("\"on\":\"yes\""));
    schedule(&["--installed", "schedule", "off"]);
    assert!(!units.join("justsearch-desktop.service").exists());
    assert_eq!(fs::read(units.join("justsearch.service")).unwrap(), old);
    assert!(schedule(&["schedule", "--json"]).contains("\"on\":\"yes\""));
    // Beside a package's list the entries rest once the programs are gone.
    fs::write(bin.join("programs.txt"), "any").unwrap();
    let packaged = |args: &[&str]| asked(copy_command(&h, &packaged).args(args));
    packaged(&["schedule", "on"]);
    for suffix in ["", "-light"] {
        let new = units.join(format!("justsearch-desktop{suffix}.service"));
        let text = fs::read_to_string(new).unwrap();
        let line = format!("\nConditionPathExists={}\n", bin.join("jsr").display());
        assert!(text.contains(&line), "{text}");
    }
    assert!(packaged(&["schedule", "--json"]).contains("\"on\":\"yes\""));
}
