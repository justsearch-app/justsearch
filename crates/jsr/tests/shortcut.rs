#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
#[path = "personal_support/runnable.rs"]
mod runnable;

static SEQ: AtomicU64 = AtomicU64::new(1);
struct Desk {
    root: PathBuf,
}
impl Desk {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "jsr-invented-keyboard-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let app = root.join("Programs 50%");
        fs::create_dir(&app).unwrap();
        fs::hard_link(env!("CARGO_BIN_EXE_jsr"), app.join("jsr"))
            .or_else(|_| fs::copy(env!("CARGO_BIN_EXE_jsr"), app.join("jsr")).map(|_| ()))
            .unwrap();
        fs::write(
            app.join("letter"),
            "fixture; not executed in the protocol-unit test",
        )
        .unwrap();
        let bus = app.join("gdbus");
        fs::write(&bus,r#"#!/bin/sh
set -eu
while [ "$1" != '--method' ];do shift;done
state=$(/bin/cat "$FIXTURE_STATE")
case "$2" in
*.action) case "$state" in ours) echo "(['justsearch-keyboard-local.desktop', '_launch', 'JustSearch', 'Open'],)";;other) echo "(['ordinary-other.desktop', '_launch', 'Other', 'Open'],)";;*) echo '(@as [],)';;esac;;
*.shortcut) case "$state" in ours) echo '([201326666],)';;custom) echo '([1224],)';;*) echo '(@ai [],)';;esac;;
*.doRegister) echo '()';;
*.setShortcut) [ "$state" = free ];printf ours >"$FIXTURE_STATE";echo '([201326666],)';;
*.unregister) [ "$state" = ours ];printf free >"$FIXTURE_STATE";echo '(true,)';;
*) exit 7;;
esac
"#).unwrap();
        runnable::make_runnable(bus, 0o700);
        fs::write(root.join("bus"), "free").unwrap();
        Self { root }
    }
    fn run(&self, d: &str, args: &[&str]) -> Output {
        self.run_display(d, args, None)
    }
    fn run_display(&self, d: &str, args: &[&str], display: Option<&str>) -> Output {
        let app = self.root.join("Programs 50%");
        let mut cmd = Command::new(app.join("jsr"));
        cmd.env_clear()
            .env("PATH", &app)
            .env("HOME", &self.root)
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_CURRENT_DESKTOP", d)
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                "unix:path=/invented/no-real-bus",
            )
            .env("FIXTURE_STATE", self.root.join("bus"))
            .args(["--installed", "shortcut"])
            .args(args);
        if let Some(val) = display {
            cmd.env("DISPLAY", val);
        }
        cmd.output().unwrap()
    }
    fn say(&self, d: &str, a: &[&str]) -> String {
        let o = self.run(d, a);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    }
    fn no(&self, d: &str, a: &[&str]) -> String {
        let o = self.run(d, a);
        assert!(!o.status.success());
        String::from_utf8(o.stderr).unwrap()
    }
    fn deskfile(&self) -> PathBuf {
        self.root
            .join("data/kglobalaccel/justsearch-keyboard-local.desktop")
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
#[test]
fn setup_and_removal_touch_only_the_exact_desktop_action_and_understand_the_kde_launch_marker() {
    let d = Desk::new();
    let h = d.say("KDE", &["status", "--json"]);
    let j: Value = serde_json::from_str(&h).unwrap();
    assert_eq!(j["status"], "available");
    assert_eq!(j["resident_justsearch_process"], false);
    assert!(d.say("KDE", &["enable"]).contains("Ctrl+Alt+J"));
    let p = d.deskfile();
    let original = fs::read_to_string(&p).unwrap();
    assert!(original.contains("50%%/letter\" --installed"));
    assert!(d.say("KDE", &["enable"]).contains("already"));
    fs::write(&p, format!("#!/usr/bin/env xdg-open\n{original}")).unwrap();
    assert!(d.say("KDE", &["disable"]).contains("removed"));
    assert!(!p.exists());
    d.say("KDE", &["enable"]);
    let custom = format!("{original}X-Other-User-Choice=kept\n");
    fs::write(&p, &custom).unwrap();
    assert!(d.no("KDE", &["disable"]).contains("changed by hand"));
    assert_eq!(fs::read_to_string(&p).unwrap(), custom);
}
#[test]
fn competing_key_is_reported_without_registering_and_native_fallbacks_dont_write() {
    let d = Desk::new();
    fs::write(d.root.join("bus"), "other").unwrap();
    assert!(
        d.no("KDE", &["enable"])
            .contains("is taken by another shortcut")
    );
    assert!(!d.deskfile().exists());
    assert_eq!(fs::read_to_string(d.root.join("bus")).unwrap(), "other");
    assert!(d.say("KDE", &["disable"]).contains("Nothing was changed"));
    for ui in ["ubuntu:GNOME", "XFCE", "invented"] {
        let r: Value = serde_json::from_str(&d.say(ui, &["status", "--json"])).unwrap();
        assert_eq!(r["status"], "instructions");
        assert!(
            r["message"]
                .as_str()
                .unwrap()
                .contains("gtk-launch justsearch-desktop")
        );
        assert!(!d.deskfile().exists());
    }
}

#[test]
fn desktop_keyboard_settings_are_offered_but_never_reported_as_an_assigned_key() {
    let d = Desk::new();
    for (backend, exe, arg) in [
        ("GNOME", "gnome-control-center", "keyboard"),
        ("XFCE", "xfce4-keyboard-settings", ""),
    ] {
        assert!(d.no(backend, &["enable"]).contains("No key was changed"));
        let tool = d.root.join("Programs 50%").join(exe);
        let write = d.root.join(format!("received-{exe}"));
        let done = d.root.join(format!("closed-{exe}"));
        fs::write(
            &tool,
            // A file becomes visible before printf has finished writing. The second marker
            // can only exist after the shell has closed the complete first file.
            format!(
                "#!/bin/sh\nprintf '%s' \"$*\" > '{}' || exit 1\n: > '{}'\n",
                write.display(),
                done.display()
            ),
        )
        .unwrap();
        runnable::make_runnable(&tool, 0o700);
        let reply = d.run_display(backend, &["enable"], Some(":fixture-only"));
        assert!(
            reply.status.success(),
            "{}",
            String::from_utf8_lossy(&reply.stderr)
        );
        assert!(String::from_utf8_lossy(&reply.stdout).contains("No key was changed"));
        let finish = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !done.exists() && std::time::Instant::now() < finish {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            done.exists(),
            "settings fixture did not finish its invocation"
        );
        assert_eq!(fs::read_to_string(write).unwrap(), arg);
        assert!(!d.deskfile().exists());
    }
}
