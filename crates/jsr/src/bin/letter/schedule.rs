//! The panel observes the actual service manager without cleaning it. Starting
//! timers or removing their registrations requires a new, explicit choice.
use crate::errand::Errand;
use jsr_api::{Mine, personal::Scheduled};
use jsr_sys::window::Port;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    seen: String,
    enabled: bool,
}

#[derive(Default)]
pub struct Scheduler(Errand);

impl Scheduler {
    pub fn call(&self, port: &Port, programs: &Path, id: u32, change: Option<Change>) {
        let folder = programs.to_owned();
        let busy = "This is being checked already. Try again in a moment.";
        self.0.run(port, ("schedule", id), busy, move || {
            operation(folder, change)
        });
    }
}

fn observe(mine: &Mine) -> Result<Value, String> {
    let result = mine.observe_schedule().map_err(|e| e.to_string())?;
    Ok(summary(&result.json, result.unschedulable))
}

fn summary(v: &Value, blocked: Option<String>) -> Value {
    let on = &v["on"];
    let manager = &v["manager"];
    let entries = v["entries"].as_array();
    let failed = entries.is_some_and(|rows| rows.iter().any(|r| r["failed"] == true));
    let enabled =
        entries.is_some_and(|rows| !rows.is_empty() && rows.iter().all(|r| r["enabled"] == true));
    // A manager can answer yet refuse the Linux unit query. Never call that off.
    // On Windows a successfully queried, absent task instead has enabled=null.
    let observed = entries.is_some_and(|rows| {
        !rows.is_empty()
            && rows
                .iter()
                .all(|r| r["timer"].is_null() || !r["enabled"].is_null())
    });
    let state = if manager != "there" || !observed {
        "unavailable"
    } else if on == "no" {
        "off"
    } else if on == "yes" && enabled && !failed {
        "on"
    } else {
        "partial"
    };
    json!({"state":state,"fullOnBattery":v["full_on_battery"],"blocked":blocked})
}

fn operation(folder: PathBuf, change: Option<Change>) -> Result<Value, String> {
    if !jsr_sys::installed::active() {
        return Ok(json!({"state":"portable"}));
    }
    let mine = Mine::new(folder).map_err(|e| e.to_string())?;
    let original = observe(&mine)?;
    let Some(change) = change else {
        return Ok(original);
    };
    if original["state"] != change.seen {
        return Err("This was changed elsewhere. Try again.".into());
    }
    if original["state"] == "unavailable" {
        return Err("This computer did not answer. Nothing was changed.".into());
    }
    if change.enabled
        && let Some(why) = original["blocked"].as_str()
    {
        return Err(why.to_owned());
    }
    let action = if change.enabled {
        mine.schedule_on(original["fullOnBattery"].as_bool().unwrap_or(false))
    } else {
        mine.schedule_off()
    }
    .map_err(|e| e.to_string())?;
    // The switch itself says that it is on or off.
    let (note, done) = match action {
        Scheduled::On { .. } => (String::new(), true),
        Scheduled::Off { run_working: true } => {
            ("What is being read now may still finish.".into(), true)
        }
        Scheduled::Off { .. } => (String::new(), true),
        Scheduled::NoManager { .. } => (
            "This computer did not answer. Nothing was changed.".into(),
            false,
        ),
        Scheduled::Refused(s) | Scheduled::Unschedulable(s) => (s, false),
        Scheduled::ReadElsewhere { .. } => (
            "Something else on this computer controls this. Nothing was changed.".into(),
            false,
        ),
    };
    let mut verified = observe(&mine)?;
    let note = if change.enabled && done && verified["state"] != "on" {
        "It can’t be confirmed that this is on. Try again.".into()
    } else if !change.enabled && done && verified["state"] != "off" {
        "It can’t be confirmed that this is off. Try again.".into()
    } else {
        note
    };
    verified["note"] = json!(note);
    Ok(verified)
}

#[cfg(test)]
mod tests {
    use super::summary;
    use serde_json::json;
    #[test]
    fn desktop_schedule_reports_the_manager_not_just_the_definition_files() {
        let classify = |manager: &str, on: &str, entries: serde_json::Value| {
            summary(&json!({"manager":manager,"on":on,"entries":entries}), None)["state"].clone()
        };
        assert_eq!(classify("not answering", "yes", json!([])), "unavailable");
        assert_eq!(
            classify("there", "no", json!([{"timer":"t","enabled":null}])),
            "unavailable"
        );
        assert_eq!(
            classify("there", "no", json!([{"task":"t","enabled":null}])),
            "off"
        );
        assert_eq!(
            classify("there", "yes", json!([{"timer":"t","enabled":false}])),
            "partial"
        );
        assert_eq!(
            classify(
                "there",
                "yes",
                json!([{"timer":"t","enabled":true,"failed":true}])
            ),
            "partial"
        );
        assert_eq!(
            classify(
                "there",
                "yes",
                json!([{"timer":"t","enabled":true},{"timer":"u","enabled":true}])
            ),
            "on"
        );
    }
}
