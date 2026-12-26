//! A click changes only a known assistant's local read-only connection.
//! Never launch an assistant, open a provider, accept a path or construct a shell command.
use crate::errand::Errand;
use jsr_api::Mine;
use jsr_settings::assistant_files::CLIENTS;
use jsr_sys::window::Port;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Connect,
    Disconnect,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    client: String,
    action: Action,
    seen: u32,
}
#[derive(Default)]
pub struct Panel {
    errand: Errand,
    /// The last answer that was shown and may still be acted on.
    offered: Arc<AtomicU32>,
}
impl Panel {
    pub fn call(&self, port: &Port, programs: &Path, id: u32, choice: Option<Choice>) {
        let seen = choice.as_ref().map(|c| c.seen);
        self.run(port, programs, ("assistants", id), seen, move |dir| {
            let (list, receipt, has_index) = operation(dir, choice)?;
            Ok(json!({"list":list,"receipt":receipt,"hasIndex":has_index}))
        });
    }
    pub fn shortcut(&self, port: &Port, programs: &Path, id: u32, choice: Option<ShortcutChoice>) {
        let seen = choice.as_ref().map(|c| c.seen);
        self.run(port, programs, ("shortcut", id), seen, move |dir| {
            let (status, receipt) = shortcut_operation(dir, choice)?;
            Ok(json!({"status":status,"receipt":receipt}))
        });
    }
    fn run(
        &self,
        port: &Port,
        programs: &Path,
        (kind, id): (&'static str, u32),
        seen: Option<u32>,
        work: impl FnOnce(&Path) -> Result<Value, String> + Send + 'static,
    ) {
        let (dir, offered) = (programs.to_owned(), self.offered.clone());
        let busy = "This is being checked already.";
        self.errand.run(port, (kind, id), busy, move || {
            if id == 0 || seen.is_some_and(|s| s == 0 || s != offered.load(Ordering::Acquire)) {
                return Err("This changed meanwhile. Check again.".into());
            }
            // A displayed state is consumed once, by a deliberate action on this panel only.
            offered.store(0, Ordering::Release);
            let shown = work(&dir)?;
            offered.store(id, Ordering::Release);
            Ok(shown)
        });
    }
}
fn matching_program(programs: &Path) -> Result<std::path::PathBuf, String> {
    if !jsr_sys::installed::active() {
        return Err("Only the installed JustSearch can do this. Nothing was changed.".into());
    }
    crate::support::program(programs).ok_or_else(|| {
        "A program file is missing. Install JustSearch again. Nothing was changed.".into()
    })
}
fn invoke(exe: &Path, topic: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut child = Command::new(exe);
    jsr_sys::no_window(&mut child)
        .args(jsr_sys::installed::arguments())
        .arg(topic)
        .args(args)
        .stdin(Stdio::null());
    let result = child
        .output()
        .map_err(|e| format!("This couldn’t be started: {e}"))?;
    if !result.status.success() {
        let text = String::from_utf8_lossy(&result.stderr);
        let message = text.trim().trim_start_matches("jsr: ");
        return Err(if message.is_empty() {
            "This did not finish. Check again to see what was saved.".into()
        } else {
            message.chars().take(1000).collect()
        });
    }
    if result.stdout.len() > 32 * 1024 {
        return Err("The local setting response was too large to display safely.".into());
    }
    Ok(result.stdout)
}
fn listing(exe: &Path) -> Result<Value, String> {
    let bytes = invoke(exe, "assistants", &["list", "--json"])?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| {
        "This version of jsr did not return assistant connection details.".to_owned()
    })?;
    if v["role"] != "read-only"
        || v["window_required"] != false
        || v["notice"].as_str().is_none_or(|t| t.trim().is_empty())
    {
        return Err(
            "JustSearch couldn’t confirm that assistants may only read. Nothing was changed."
                .into(),
        );
    }
    let rows = v["assistants"]
        .as_array()
        .ok_or("Missing assistant list.")?;
    for client in CLIENTS {
        if rows.iter().filter(|row| row["id"] == client.id()).count() != 1 {
            return Err("The local assistant list was not recognized.".into());
        }
    }
    if rows.len() != CLIENTS.len() {
        return Err("The local assistant list was not recognized.".into());
    }
    Ok(v)
}
fn operation(
    programs: &Path,
    choice: Option<Choice>,
) -> Result<(Value, Option<String>, bool), String> {
    let exe = matching_program(programs)?;
    // Missing or damaged library metadata must not prevent a person withdrawing access.
    let has_index =
        Mine::new(programs).is_ok_and(|mine| mine.state().json["index"]["found"] == "ok");
    let view = listing(&exe)?;
    let Some(c) = choice else {
        return Ok((view, None, has_index));
    };
    let id = CLIENTS
        .into_iter()
        .map(|client| client.id())
        .find(|id| *id == c.client)
        .ok_or("The selected assistant was not listed.")?;
    let row = view["assistants"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == id))
        .ok_or("The selected assistant was not listed.")?;
    let argv: Vec<&str> = match c.action {
        Action::Connect
            if has_index
                && row["status"] == "available"
                && row["program_found"] == true
                && row["can_revoke"] == false =>
        {
            vec!["connect", id, "--share-paths-and-passages"]
        }
        Action::Connect if !has_index => {
            return Err(
                "Choose a folder and let it be read before connecting an assistant.".into(),
            );
        }
        Action::Disconnect if row["status"] == "connected" || row["can_revoke"] == true => {
            vec!["disconnect", id]
        }
        _ => {
            return Err(row["message"]
                .as_str()
                .unwrap_or("The selected assistant changed. Check again.")
                .to_owned());
        }
    };
    let receipt = String::from_utf8_lossy(&invoke(&exe, "assistants", &argv)?)
        .trim()
        .chars()
        .take(1000)
        .collect();
    Ok((listing(&exe)?, Some(receipt), has_index))
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ShortcutAction {
    Enable,
    Disable,
    Settings,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShortcutChoice {
    action: ShortcutAction,
    seen: u32,
}
fn shortcut_state(exe: &Path) -> Result<Value, String> {
    let raw = invoke(exe, "shortcut", &["status", "--json"])?;
    let view: Value = serde_json::from_slice(&raw)
        .map_err(|_| "This version of jsr did not return shortcut details.")?;
    if view["resident_justsearch_process"] != false
        || view["status"].as_str().is_none()
        || view["message"].as_str().is_none_or(|m| m.trim().is_empty())
    {
        return Err(
            "This window could not confirm what would change. No shortcut was assigned.".into(),
        );
    }
    Ok(view)
}
fn shortcut_operation(
    programs: &Path,
    choice: Option<ShortcutChoice>,
) -> Result<(Value, Option<String>), String> {
    let exe = matching_program(programs)?;
    let view = shortcut_state(&exe)?;
    let Some(choice) = choice else {
        return Ok((view, None));
    };
    // An occupied or custom binding can be explained, never replaced through this control.
    let command = match (choice.action, view["status"].as_str()) {
        (ShortcutAction::Enable, Some("available")) => "enable",
        (ShortcutAction::Disable, Some("registered")) => "disable",
        (ShortcutAction::Settings, Some("instructions"))
            if matches!(view["backend"].as_str(), Some("gnome" | "xfce")) =>
        {
            "enable"
        } // Opens that desktop’s own settings; never assigns a chord.
        _ => {
            return Err(view["message"]
                .as_str()
                .unwrap_or("The keyboard shortcut changed. Check again.")
                .to_owned());
        }
    };
    let result = invoke(&exe, "shortcut", &[command])?;
    let receipt = String::from_utf8_lossy(&result)
        .trim()
        .chars()
        .take(600)
        .collect();
    Ok((shortcut_state(&exe)?, Some(receipt)))
}
