//! KDE's normal desktop component and _launch action (the same mechanism as its menu editor).
use super::{Action, Info, absolute_utf8, target};
use jsr_settings::desktop_shortcut::{COMPONENT, file, known, publish, withdraw};
use std::{env, path::Path, process::Command};
const ID: &str =
    "['justsearch-keyboard-local.desktop','_launch','JustSearch Desktop','Open JustSearch']";
const CHORD: &str = "201326666"; // Qt::CTRL | Qt::ALT | Qt::Key_J
const GUIDE: &str = "In KDE System Settings → Keyboard → Shortcuts, add the JustSearch Desktop application and choose a free shortcut instead.";
fn dbus(method: &str, args: &[&str]) -> std::result::Result<String, String> {
    let out = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "4",
            "--dest",
            "org.kde.kglobalaccel",
            "--object-path",
            "/kglobalaccel",
            "--method",
            &format!("org.kde.KGlobalAccel.{method}"),
        ])
        .args(args)
        .output()
        .map_err(|e| format!("Cannot contact the KDE global shortcut service ({e}). {GUIDE}"))?;
    if !out.status.success() {
        let output = String::from_utf8_lossy(&out.stderr);
        let reason: String = output
            .lines()
            .next()
            .unwrap_or("no diagnostic")
            .chars()
            .take(280)
            .collect();
        return Err(format!(
            "KDE shortcut service {method}: {reason}. No substitute service was installed. {GUIDE}"
        ));
    }
    String::from_utf8(out.stdout)
        .map(|s| s.trim().into())
        .map_err(|_| format!("KDE returned an unreadable shortcut state. {GUIDE}"))
}
fn empty(s: &str) -> bool {
    matches!(s, "(@as [],)" | "(@ai [],)" | "([],)")
}
fn ours(s: &str) -> bool {
    s.starts_with("(['justsearch-keyboard-local.desktop', '_launch',")
}
fn descriptor(exe: &Path) -> std::result::Result<String, String> {
    let mut quoted = String::new();
    for c in absolute_utf8(exe)?.chars() {
        if matches!(c, '\\' | '"' | '$' | '`') {
            quoted.push('\\');
        }
        if c == '%' {
            quoted.push('%');
        }
        quoted.push(c);
    }
    let encoded = quoted.replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=JustSearch Desktop keyboard shortcut\nExec=\"{encoded}\" --installed\nTerminal=false\nX-KDE-Shortcuts=Ctrl+Alt+J\nX-JustSearch-Keyboard=1\n"
    ))
}
/// Whether the shortcut that opens this window program is set, by its file alone.
pub(super) fn present(exe: &Path) -> std::result::Result<bool, String> {
    let path = file()?;
    // Without the file there is no shortcut of ours, whatever the way to it looks like.
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => known(&path, &descriptor(exe)?),
    }
}
pub(super) fn run(a: Action, exe: Option<&Path>) -> std::result::Result<Info, String> {
    if env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        return Err(format!("No KDE session bus was found. {GUIDE}"));
    }
    let body = descriptor(&exe.map_or_else(target, |exe| Ok(exe.to_owned()))?)?;
    let path = file()?;
    let exists = known(&path, &body)?;
    let owner = dbus("action", &[CHORD])?;
    let key = dbus("shortcut", &[ID])?;
    let mine = ours(&owner) && key == "([201326666],)";
    if !empty(&key) && !mine {
        return Ok(Info::new(
            "kde",
            "custom",
            format!("KDE has a different shortcut for this entry. It was not changed. {GUIDE}"),
        ));
    }
    if a == Action::Status {
        return Ok(if exists && mine {
            Info::new("kde", "registered", "Ctrl+Alt+J opens JustSearch.")
        } else if !empty(&owner) && !ours(&owner) {
            Info::new(
                "kde",
                "occupied",
                format!("Ctrl+Alt+J is taken by another shortcut. {GUIDE}"),
            )
        } else {
            Info::new(
                "kde",
                "available",
                "Ctrl+Alt+J is not assigned to JustSearch. Use jsr shortcut enable to add it to KDE.",
            )
        });
    }
    if a == Action::Disable {
        if !exists {
            return Ok(Info::new(
                "kde",
                "absent",
                "No JustSearch-owned shortcut file was found. Nothing was changed.",
            ));
        }
        if exe.is_some() && jsr_engine::plant("removal-keeps-the-shortcut") {
            return Ok(Info::new("kde", "disabled", ""));
        }
        if mine {
            let r = dbus("unregister", &[COMPONENT, "_launch"])?;
            if r != "(true,)" {
                return Err(format!("KDE did not remove the JustSearch action. {GUIDE}"));
            }
        }
        if !known(&path, &body)? {
            return Err("The shortcut file changed during removal. It was kept.".into());
        }
        withdraw(&path, &body)?;
        if ours(&dbus("action", &[CHORD])?) {
            return Err("KDE still assigns the chord to JustSearch after the request.".into());
        }
        return Ok(Info::new("kde", "disabled", "Ctrl+Alt+J was removed."));
    }
    if exists && mine {
        return Ok(Info::new(
            "kde",
            "registered",
            "Ctrl+Alt+J opens JustSearch already.",
        ));
    }
    if !empty(&owner) {
        return Err(format!(
            "Ctrl+Alt+J is taken by another shortcut. Nothing was changed. {GUIDE}"
        ));
    }
    if !exists {
        publish(&path, &body)?;
    }
    let set = (|| {
        let current = dbus("action", &[CHORD])?;
        if ours(&current) && dbus("shortcut", &[ID])? == "([201326666],)" {
            return Ok(());
        }
        if !empty(&current) {
            return Err("Another shortcut was assigned while enabling this one.".to_owned());
        }
        dbus("doRegister", &[ID])?;
        let keys = dbus("setShortcut", &[ID, "[201326666]", "6"])?;
        if keys != "([201326666],)" || !ours(&dbus("action", &[CHORD])?) {
            return Err("KDE did not confirm the requested shortcut.".into());
        }
        Ok(())
    })();
    if let Err(e) = set {
        if !exists
            && known(&path, &body)?
            && dbus("shortcut", &[ID]).is_ok_and(|v| empty(&v) || v == "([201326666],)")
        {
            let _ = dbus("unregister", &[COMPONENT, "_launch"]);
            let _ = withdraw(&path, &body);
        }
        return Err(format!("{e} {GUIDE}"));
    }
    Ok(Info::new(
        "kde",
        "registered",
        "Ctrl+Alt+J opens JustSearch.",
    ))
}
