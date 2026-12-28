//! Plain descriptions for the window. Detailed reader reasons stay available through the CLI.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(super) const MISSING: &str = "A program file is missing. Install JustSearch again.";

/// The program that reads and checks, beside this one: a plain file, never a link.
pub(super) fn program(programs: &Path) -> Option<PathBuf> {
    let exe = programs.join(format!("jsr{}", std::env::consts::EXE_SUFFIX));
    let own = exe.symlink_metadata();
    own.is_ok_and(|m| m.is_file() && !jsr_sys::window::linked(&m))
        .then_some(exe)
}

pub(super) fn reading_reason(reason: &str) -> &'static str {
    let reason = reason.to_ascii_lowercase();
    if reason == "encrypted with a password" {
        "Locked with a password"
    } else if reason == "died" || reason.contains("helper died") {
        "Reading stopped before the end"
    } else if reason.contains("time-out") || reason.contains("time limit") || reason == "timeout" {
        "Took too long"
    } else if reason.contains("permission denied") || reason.contains("access denied") {
        "No permission to open"
    } else if ["not a ", "damaged ", "invalid ", "cannot read notebook "]
        .iter()
        .any(|start| {
            reason.starts_with(start) && !jsr_engine::plant("desktop-broken-file-unexplained")
        })
        || matches!(reason.as_str(), "unsupported" | "binary content")
    {
        "Damaged or in an unknown format"
    } else if reason.starts_with("over ") || reason.starts_with("cut ") {
        "Too large"
    } else {
        "Another reason"
    }
}

/// Only the grouped wording changes. Neither raw backend keys nor unexpected values
/// become visible prose; two distinct causes in the same group retain their total.
pub(super) fn display_files(files: &Value) -> Value {
    let mut shown = files.clone();
    let Some(map) = shown.as_object_mut() else {
        return Value::Null;
    };
    let mut groups = BTreeMap::<&str, u64>::new();
    if let Some(raw) = map.get("failed").and_then(Value::as_object) {
        for (reason, count) in raw {
            if let Some(n) = count.as_u64().filter(|n| *n > 0) {
                let sum = groups.entry(reading_reason(reason)).or_default();
                *sum = sum.saturating_add(n);
            }
        }
    }
    map.insert("failed".into(), json!(groups));
    shown
}

/// What went wrong with a check: the whole sentence, and a short code by which the window
/// picks its few words (CAUSES in look/shell.js). Without a code the general line stands there.
pub(super) struct Trouble {
    pub cause: &'static str,
    pub words: String,
}

pub(super) fn trouble(cause: &'static str, words: impl Into<String>) -> Trouble {
    Trouble {
        cause,
        words: words.into(),
    }
}

impl From<String> for Trouble {
    fn from(words: String) -> Self {
        trouble("", words)
    }
}

/// Whether the run that is going is a full or a light one. Null while none is.
pub(super) fn going_kind(runs: &Value) -> Value {
    let last = runs.as_array().and_then(|runs| runs.last());
    last.filter(|run| run["end"].is_null() && run["reason"].is_null())
        .map_or(Value::Null, |run| run["kind"].clone())
}

/// The web view needs the last outcome, not the journal's backend error or paths.
pub(super) fn last_run(runs: &Value) -> Option<Value> {
    let last = runs.as_array()?.last()?;
    let reason = last["reason"].as_str()?;
    if matches!(reason, "done" | "nothing-to-do")
        && last["kind"] == "light"
        && last["complete"] == true
    {
        return Some(json!({"reason": reason, "completedLight": true}));
    }
    if reason != "failed" {
        return Some(json!({"reason": reason}));
    }
    let raw = last["why"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let denied = raw.strip_prefix("io ").is_some_and(|detail| {
        detail.starts_with("permission denied") || detail.starts_with("access is denied")
    });
    let full = raw.starts_with("full ") && !jsr_engine::plant("desktop-full-disk-unexplained");
    let hint = if full {
        trouble("disk-full", jsr_api::personal::FULL_DISK)
    } else if denied {
        trouble(
            "denied",
            "File permissions blocked the last check. Make sure JustSearch can read your folders and write to its own, then choose Check now.",
        )
    } else {
        trouble(
            "unfinished",
            "The last check couldn't finish. Make sure your folders are available and the disk has free space, then choose Check now.",
        )
    };
    Some(json!({"reason": reason, "why": hint.words, "cause": hint.cause}))
}

pub(super) const SYSTEM: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "linux") {
    "Linux"
} else {
    "Other"
};

/// The packaging names the build, so a report says which programs it came from.
pub(super) fn build() -> &'static str {
    option_env!("JUSTSEARCH_BUILD").unwrap_or("not a packaged build")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_counts_do_not_repeat_raw_reader_messages() {
        let files = json!({"listed":9,"failed":{
            "died":1,"not a readable doc: machine_code":2,"family/birthday.pdf":2,
            "work/secret.pdf":3,"ignored":"private","zero":0,
            "encrypted with a password":2,"private/Formerly encrypted with a password.pdf":1
        }});
        let shown = display_files(&files);
        assert_eq!(shown["listed"], 9);
        assert_eq!(
            shown["failed"],
            json!({
                "Reading stopped before the end":1,
                "Damaged or in an unknown format":2,
                "Another reason":6,
                "Locked with a password":2
            })
        );
        assert!(files["failed"]["family/birthday.pdf"].is_number());
    }
    #[test]
    fn each_way_a_file_can_be_broken_is_told_as_that() {
        for reason in [
            "not a PDF",
            "not a readable docx",
            "not a mailbox: first line must begin From ",
            "damaged ZIP directory",
            "damaged OneNote section: its texts lie inside each other",
            "invalid UTF-8",
            "invalid PNG header",
            "cannot read notebook structure: expected value at line 1 column 1",
            "binary content",
        ] {
            let told = reading_reason(reason);
            assert_eq!(told, "Damaged or in an unknown format", "{reason}");
        }
        assert_eq!(reading_reason("notes/invalid.pdf"), "Another reason");
    }

    #[test]
    fn failed_checks_show_an_action_without_journal_codes_or_source_paths() {
        for error in [
            "io Permission denied (os error 13)",
            "io Access is denied. (os error 5)",
        ] {
            let runs = json!([{"reason":"failed","why":error,"path":"private-dir"}]);
            let shown = last_run(&runs).unwrap_or(Value::Null);
            assert_eq!(shown["reason"], "failed");
            let hint = shown["why"].as_str().unwrap_or_default();
            assert!(hint.contains("File permissions") && hint.contains("Check now"));
            assert!(!shown.to_string().contains("os error") && shown.get("path").is_none());
            assert_eq!(runs[0]["why"], error);
        }
        let runs = json!([{"reason":"failed","why":"unexpected internal-724 /private-dir/permission denied"}]);
        let shown = last_run(&runs).unwrap_or(Value::Null);
        assert!(
            shown["why"]
                .as_str()
                .unwrap_or_default()
                .contains("couldn't finish")
        );
        assert!(!shown.to_string().contains("private-dir"));
        assert_eq!(
            last_run(&json!([{"reason":"died","why":"private-dir"}])),
            Some(json!({"reason":"died"}))
        );
        assert_eq!(last_run(&json!([])), None);
    }

    #[test]
    fn the_kind_of_the_run_that_is_going_is_known_and_of_an_ended_one_not() {
        let ended = json!({"run":1,"kind":"full","end":"2026-12-28T04:00:00Z","reason":"done"});
        let light = json!({"run":2,"kind":"light","end":null,"reason":null});
        let died = json!({"run":3,"kind":"light","end":null,"reason":"died"});
        assert_eq!(going_kind(&json!([ended, light])), "light");
        assert_eq!(going_kind(&json!([light, ended])), Value::Null);
        assert_eq!(going_kind(&json!([ended, died])), Value::Null);
        assert_eq!(going_kind(&Value::Null), Value::Null);
    }

    #[test]
    fn a_full_disk_says_so_in_plain_words() {
        let runs = json!([{"reason":"failed","why":"full No space left on device (os error 28)"}]);
        let shown = last_run(&runs).unwrap_or(Value::Null);
        let hint = shown["why"].as_str().unwrap_or_default();
        assert!(
            hint.contains("The disk is full") && hint.contains("Check now"),
            "{hint}"
        );
        assert!(!shown.to_string().contains("os error"));
    }

    #[test]
    fn only_a_completed_light_pass_marks_waiting_pages_recheckable() {
        for (kind, reason, complete, expected) in [
            ("light", "done", true, true),
            ("light", "nothing-to-do", true, true),
            ("full", "done", true, false),
            ("full", "nothing-to-do", true, false),
            ("light", "done", false, false),
            ("light", "nothing-to-do", false, false),
            ("light", "died", true, false),
            ("light", "failed", false, false),
        ] {
            let last =
                last_run(&json!([{"kind":kind,"reason":reason,"complete":complete}])).unwrap();
            assert_eq!(
                last["completedLight"] == true,
                expected,
                "{kind} {reason} {complete}"
            );
        }
    }
}
