//! Only a dedicated, current-user Start Menu link is created; Explorer handles the key.
use super::{Action, Info, absolute_utf8, target};
use std::{
    env,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};
pub(super) fn run(a: Action, exe: Option<&Path>) -> std::result::Result<Info, String> {
    let program = exe.map_or_else(target, |exe| Ok(exe.to_owned()))?;
    let app = absolute_utf8(&program)?;
    let root=env::var_os("SystemRoot").ok_or("SystemRoot is missing. In the Start Menu, open the JustSearch shortcut's Properties to choose a key yourself.")?;
    let ps = Path::new(&root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut c = Command::new(ps);
    c.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        include_str!("windows-link.ps1"),
    ])
    .env_clear()
    .env("SystemRoot", &root)
    .env("JSR_SHORTCUT_TARGET", app)
    .env(
        "JSR_SHORTCUT_ACTION",
        match a {
            Action::Status => "status",
            Action::Enable => "enable",
            Action::Disable => "disable",
        },
    )
    .stdin(Stdio::null())
    .creation_flags(0x0800_0000);
    for k in [
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
        "TEMP",
        "TMP",
        "ProgramFiles",
    ] {
        if let Some(v) = env::var_os(k) {
            c.env(k, v);
        }
    }
    let out = c
        .output()
        .map_err(|e| format!("Windows could not open its local shortcut service: {e}"))?;
    let v:serde_json::Value=serde_json::from_slice(&out.stdout).map_err(|_|"Windows did not return a usable shortcut result. Use JustSearch Desktop's Start Menu shortcut Properties → Shortcut key.".to_owned())?;
    let detail = v["message"]
        .as_str()
        .ok_or("The Windows result has no explanation.")?;
    if !out.status.success() {
        return Err(detail.to_owned());
    }
    let state = match v["status"].as_str() {
        Some("registered") => "registered",
        Some("available") => "available",
        Some("disabled") => "disabled",
        Some("absent") => "absent",
        Some("custom") => "custom",
        _ => return Err("Unknown Windows shortcut result.".into()),
    };
    Ok(Info::new("windows", state, detail))
}
