//! Open JustSearch with the desktop's own shortcut. No listener or JustSearch application stays running.
#[cfg(target_os = "linux")]
mod kde;
#[cfg(windows)]
mod windows;
use jsr_engine::{Error, Kind, Result};
use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

pub(super) const USAGE: &str = "shortcut [status [--json] | enable | disable]";
pub(super) const HELP: &str = "Open the installed JustSearch window with Ctrl+Alt+J using the desktop's own shortcut, not a resident JustSearch helper. Status explains conflicts and alternative native keyboard controls.";
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Status,
    Enable,
    Disable,
}
struct Info {
    backend: &'static str,
    state: &'static str,
    detail: String,
}
impl Info {
    fn new(backend: &'static str, state: &'static str, detail: impl Into<String>) -> Self {
        Self {
            backend,
            state,
            detail: detail.into(),
        }
    }
}
fn target() -> std::result::Result<PathBuf, String> {
    let current = env::current_exe().map_err(|e| e.to_string())?;
    let p = current.with_file_name(if cfg!(windows) {
        "letter.exe"
    } else {
        "letter"
    });
    if !jsr_sys::installed::active() {
        return Err("Use the installed JustSearch application, or jsr --installed shortcut. A development or portable profile was not registered.".into());
    }
    if !p.is_file() {
        return Err(
            "The installed window program was not found beside jsr; no shortcut was changed."
                .into(),
        );
    }
    Ok(p)
}
#[cfg(target_os = "linux")]
fn desktop(key: &str) -> bool {
    let d = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    d.split(':').any(|v| v.eq_ignore_ascii_case(key))
}
#[cfg(target_os = "linux")]
fn on_kde() -> bool {
    desktop("KDE") && !desktop("Hyprland")
}
/// How to give the command a shortcut in the desktop's own settings.
#[cfg(target_os = "linux")]
fn by_hand(way: &str) -> String {
    format!(
        "{way}\n\ngtk-launch justsearch-desktop\n\nChoose keys that are free, for example Ctrl+Alt+J."
    )
}
/// The line for Hyprland, in the one of its two kinds of settings file that is there. With neither
/// or both of them, both lines: which one it reads can't be told from here.
#[cfg(target_os = "linux")]
fn hyprland() -> String {
    const LINES: [(&str, &str); 2] = [
        (
            "hyprland.lua",
            r#"hl.bind("CTRL + ALT + J", hl.dsp.exec_cmd("gtk-launch justsearch-desktop"))"#,
        ),
        (
            "hyprland.conf",
            "bind = CTRL ALT, J, exec, gtk-launch justsearch-desktop",
        ),
    ];
    let home = env::var_os("HOME").map(PathBuf::from);
    let place = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home.as_ref().map(|h| h.join(".config")))
        .unwrap_or_default()
        .join("hypr");
    let there = LINES.map(|(name, _)| place.join(name).is_file());
    let one = there[0] != there[1] && !jsr_engine::plant("shortcut-both-hyprland-files");
    let mut said = String::new();
    for ((name, line), _) in LINES.iter().zip(there).filter(|(_, is)| !one || *is) {
        let file = place.join(name);
        let short = home
            .as_ref()
            .and_then(|h| file.strip_prefix(h).ok())
            .map_or_else(
                || file.display().to_string(),
                |p| format!("~/{}", p.display()),
            );
        said += &format!(
            "{} {short}:\n\n{line}\n\n",
            if said.is_empty() {
                "Add this line to"
            } else {
                "Or, if you use that file, this one to"
            }
        );
    }
    said + "If Ctrl+Alt+J is taken, change the keys in the line. To undo it, take the line out again."
}
/// What stands under the shortcut's name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    Nothing,
    /// Set by JustSearch for the window program in this folder.
    Ours,
    /// Changed, of another program, or out of reach.
    Other,
}
/// How a person takes out a shortcut that `withdraw` left.
pub(super) const BY_HAND: &str = if cfg!(windows) {
    "delete JustSearch Keyboard in the Start menu yourself"
} else {
    "take it out yourself in KDE's System Settings, Keyboard, Shortcuts"
};
/// The shortcut for the installed window in `programs`, which need not be the folder of this
/// program. Looking changes nothing; withdrawing says `Ours` when it was taken away.
pub(super) fn installed(programs: &Path, withdraw: bool) -> Held {
    if !jsr_sys::installed::active() {
        return Held::Nothing;
    }
    #[cfg(target_os = "linux")]
    {
        // It was set with the path the system gives a running program: without links.
        let programs = programs
            .canonicalize()
            .unwrap_or_else(|_| programs.to_owned());
        let exe = programs.join("letter");
        match kde::present(&exe) {
            Ok(false) => Held::Nothing,
            Ok(true) if !withdraw => Held::Ours,
            // Only KDE itself forgets the key.
            Ok(true) if on_kde() => match kde::run(Action::Disable, Some(&exe)) {
                Ok(info) if matches!(info.state, "disabled" | "absent") => Held::Ours,
                _ => Held::Other,
            },
            _ => Held::Other,
        }
    }
    #[cfg(windows)]
    {
        let action = if withdraw {
            Action::Disable
        } else {
            Action::Status
        };
        match windows::run(action, Some(&programs.join("letter.exe"))) {
            Ok(info) => match info.state {
                "registered" | "disabled" => Held::Ours,
                "available" | "absent" => Held::Nothing,
                _ => Held::Other,
            },
            // Windows' own shortcut service made the link, so without it there is a link only
            // where one is seen.
            Err(_) => {
                let link = env::var_os("APPDATA").map(|roaming| {
                    Path::new(&roaming)
                        .join("Microsoft/Windows/Start Menu/Programs/JustSearch Keyboard.lnk")
                });
                if link.is_some_and(|link| link.symlink_metadata().is_ok()) {
                    Held::Other
                } else {
                    Held::Nothing
                }
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (programs, withdraw);
        Held::Nothing
    }
}
fn run(a: Action) -> std::result::Result<Info, String> {
    #[cfg(target_os = "linux")]
    {
        if on_kde() {
            return kde::run(a, None);
        }
        // Paragraphs, a command alone in one: the window gives it a button to copy (assistants.js).
        let (detail, backend) = if desktop("Hyprland") {
            (hyprland(), "hyprland")
        } else if desktop("GNOME") || desktop("Unity") {
            (
                by_hand(
                    "In Keyboard Settings, open “View and Customize Shortcuts”, then “Custom Shortcuts”. Add JustSearch with this command:",
                ),
                "gnome",
            )
        } else if desktop("XFCE") {
            (
                by_hand("In Keyboard Settings, open “Application Shortcuts”. Add this command:"),
                "xfce",
            )
        } else {
            (
                by_hand(
                    "If your desktop allows shortcuts for commands, add one with this command:",
                ),
                "other",
            )
        };
        if a == Action::Status {
            return Ok(Info::new(backend, "instructions", detail));
        }
        if (env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some())
            && matches!(backend, "gnome" | "xfce")
        {
            use std::process::{Command, Stdio};
            let mut ctl = if backend == "gnome" {
                let mut p = Command::new("gnome-control-center");
                p.arg("keyboard");
                p
            } else {
                Command::new("xfce4-keyboard-settings")
            };
            return match ctl
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(_) => Ok(Info::new(
                    backend,
                    "instructions",
                    format!("Your keyboard settings are opening. No key was changed. {detail}"),
                )),
                Err(e) => Err(format!(
                    "The keyboard settings could not be opened ({e}). No key was changed. {detail}"
                )),
            };
        }
        Err(format!("No key was changed. {detail}"))
    }
    #[cfg(windows)]
    {
        windows::run(a, None)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = a;
        Ok(Info::new(
            "other",
            "instructions",
            "Set a shortcut in this computer's keyboard settings.",
        ))
    }
}
pub(super) fn command(args: &[OsString]) -> Result<u8> {
    let words: Vec<_> = args.iter().map(|w| w.to_str().unwrap_or("")).collect();
    let (a, json) = match words.as_slice() {
        [] | ["status"] => (Action::Status, false),
        ["status", "--json"] | ["--json"] => (Action::Status, true),
        ["enable"] => (Action::Enable, false),
        ["disable"] => (Action::Disable, false),
        _ => return Err(crate::usage(USAGE)),
    };
    let out = run(a).map_err(|e| Error::new(Kind::Refused, &e))?;
    if json {
        println!(
            "{}",
            serde_json::json!({"backend":out.backend,"status":out.state,"message":out.detail,"resident_justsearch_process":false})
        );
    } else {
        println!("{}", out.detail);
    }
    Ok(0)
}
fn absolute_utf8(path: &Path) -> std::result::Result<&str, String> {
    path.to_str()
        .filter(|v| path.is_absolute() && !v.chars().any(char::is_control))
        .ok_or_else(|| {
            "The installed window's path cannot be safely represented in a desktop shortcut.".into()
        })
}
