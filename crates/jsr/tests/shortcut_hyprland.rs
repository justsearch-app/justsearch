#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
use serde_json::Value;
use std::{fs, process::Command};

const LUA: &str = r#"hl.bind("CTRL + ALT + J", hl.dsp.exec_cmd("gtk-launch justsearch-desktop"))"#;
const CONF: &str = "bind = CTRL ALT, J, exec, gtk-launch justsearch-desktop";

/// A home of its own with these settings files of Hyprland, and what `jsr shortcut` says in it.
fn said(name: &str, files: &[(&str, &[u8])], scene: &str, args: &[&str]) -> std::process::Output {
    let home = std::env::temp_dir().join(format!("jsr-invented-{name}-{}", std::process::id()));
    let config = home.join(".config/hypr");
    fs::create_dir_all(&config).unwrap();
    for (file, bytes) in files {
        fs::write(config.join(file), bytes).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CURRENT_DESKTOP", scene)
        .envs(std::env::var_os("JSR_PLANT").map(|fault| ("JSR_PLANT", fault)))
        .args(["--installed", "shortcut"])
        .args(args)
        .output()
        .unwrap();
    for (file, bytes) in files {
        assert_eq!(fs::read(config.join(file)).unwrap(), *bytes);
    }
    assert_eq!(fs::read_dir(&config).unwrap().count(), files.len());
    fs::remove_dir_all(home).unwrap();
    out
}

#[test]
fn hyprland_is_manual_and_nothing_is_bound_or_removed() {
    let files: [(&str, &[u8]); 2] = [
        ("hyprland.lua", b"-- keep this existing personal binding\n"),
        (
            "hyprland.conf",
            b"# do not register or remove anything here\n",
        ),
    ];
    for scene in ["Hyprland", "hyPrLanD:KDE"] {
        let res = said("manual", &files, scene, &["status", "--json"]);
        assert!(res.status.success());
        let v: Value = serde_json::from_slice(&res.stdout).unwrap();
        assert_eq!(v["backend"], "hyprland");
        assert_eq!(v["status"], "instructions");
        assert_eq!(v["resident_justsearch_process"], false);
        for action in ["enable", "disable"] {
            let res = said("manual", &files, scene, &[action]);
            assert!(!res.status.success());
            assert!(String::from_utf8_lossy(&res.stderr).contains("No key was changed"));
        }
    }
}

#[test]
fn hyprland_gets_the_line_for_the_file_that_is_there() {
    let lua: (&str, &[u8]) = ("hyprland.lua", b"--\n");
    let conf: (&str, &[u8]) = ("hyprland.conf", b"#\n");
    for (name, files, lines) in [
        ("lua", &[lua][..], &[LUA][..]),
        ("conf", &[conf][..], &[CONF][..]),
        ("both", &[lua, conf][..], &[LUA, CONF][..]),
        ("neither", &[][..], &[LUA, CONF][..]),
    ] {
        let res = said(name, files, "Hyprland", &["status"]);
        let text = String::from_utf8(res.stdout).unwrap();
        // Each line stands alone in its paragraph, and its file is named before it.
        let found: Vec<&str> = text
            .split("\n\n")
            .filter(|p| [LUA, CONF].contains(p))
            .collect();
        assert_eq!(found, lines, "{name}: {text}");
        assert_eq!(
            text.contains("~/.config/hypr/hyprland.lua:"),
            lines.contains(&LUA)
        );
        assert_eq!(
            text.contains("~/.config/hypr/hyprland.conf:"),
            lines.contains(&CONF)
        );
    }
}
