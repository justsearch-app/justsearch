//! `jsr state`: the library's state, formatted (step 4).
use super::*;

pub(crate) fn show(args: &[OsString]) -> Result<u8> {
    let json_output = match args {
        [] => false,
        [arg] if arg == "--json" => true,
        [arg] if arg == "--help" || arg == "-h" => return help("state"),
        _ => return Err(usage("state [--json]")),
    };
    let state = mine()?.state();
    if json_output {
        println!("{}", state.json);
    } else {
        lines(
            &state.json,
            state.mains_only,
            &state.no_longer_here,
            |line| println!("{line}"),
        );
        if let Some(wait) = state.language_wait_note() {
            println!("{wait}");
        }
        if let Some(wait) = state.reader_wait_note() {
            println!("{wait}");
        }
    }
    Ok(0)
}

pub(super) fn display_text(text: &str) -> String {
    if plant("state-prints-control-characters") {
        return text.to_owned();
    }
    let mut displayed = String::new();
    for ch in text.chars() {
        if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
            displayed.extend(ch.escape_default());
        } else {
            displayed.push(ch);
        }
    }
    displayed
}

pub(crate) fn lines(
    state: &Value,
    mains_only: bool,
    no_longer_here: &std::collections::BTreeSet<PathBuf>,
    mut emit: impl FnMut(std::fmt::Arguments<'_>),
) {
    macro_rules! line {
        ($($args:tt)*) => { emit(format_args!($($args)*)) };
    }
    fn text(value: &Value) -> String {
        display_text(value.as_str().unwrap_or("not known"))
    }
    fn value(value: &Value) -> String {
        if value.is_null() {
            "not known".into()
        } else {
            value
                .as_str()
                .map_or_else(|| value.to_string(), display_text)
        }
    }
    line!(
        "Settings {}   Change {}   Last run used {}",
        text(&state["settings"]["found"]),
        value(&state["settings"]["change"]),
        value(&state["settings"]["last_run_change"])
    );
    line!(
        "Work {}   Pace {}",
        text(&state["settings"]["work"]),
        text(&state["settings"]["pace"])
    );
    line!(
        "Index {}   Commit {}   Last published {}",
        text(&state["index"]["found"]),
        value(&state["index"]["commit"]),
        text(&state["index"]["last_commit"])
    );
    if let Some(why) = state["index"]["made_again_because"].as_str() {
        line!("  Made again from your files: {}", display_text(why));
    }
    if let Some(folders) = state["index"]["unused_folders"].as_array()
        && !folders.is_empty()
    {
        line!("  Other index folders (not serving searches; a rebuild may still need one):");
        for folder in folders {
            line!("    {}", shown_path(folder));
        }
    }
    for folder in state["folders"].as_array().into_iter().flatten() {
        let path = folder["path"]
            .as_str()
            .or_else(|| folder["path_hex"].as_str())
            .unwrap_or("not known");
        let look = text(&folder["look"]);
        let gone = look == "complete"
            && !no_longer_here.is_empty()
            && decode_path(
                folder["path"].as_str().map(str::to_owned),
                folder["path_hex"].as_str().map(str::to_owned),
            )
            .is_ok_and(|p| no_longer_here.contains(&p));
        line!(
            "  {}   {}   Last complete look {}",
            display_text(path),
            if gone {
                "no longer there at the last check".to_owned()
            } else {
                look.replace('-', " ")
            },
            text(&folder["last_complete"])
        );
        if gone {
            line!(
                "    If it was moved or renamed, choose its new location. If it was deleted, remove it from your chosen folders."
            );
        } else if look == "not-seen" {
            line!("    Remove it from your chosen folders if it is gone for good.");
        }
        if !folder["inside"].is_null() {
            line!("    Inside {}", value(&folder["inside"]));
        }
        if let Some(rule) = folder["left_out_as_a_whole_by"].as_str() {
            line!("    Left out by {rule:?}");
        }
    }
    line!(
        "Files listed {}   Findable by words {}   Without text {}   Not on this machine {}",
        value(&state["files"]["listed"]),
        value(&state["files"]["findable_by_words"]),
        value(&state["files"]["without_text"]),
        value(&state["files"]["not_on_this_machine"])
    );
    line!(
        "Waiting to read {}   Recognition {}   Vectors {}   Share with vectors {}",
        value(&state["files"]["waiting"]["reading"]),
        value(&state["files"]["waiting"]["recognition"]),
        value(&state["files"]["waiting"]["vectors"]),
        value(&state["files"]["with_vectors_share"])
    );
    if let Some(again) = state["files"]["waiting"]["recognition_again"]
        .as_u64()
        .filter(|n| *n > 0)
    {
        line!(
            "Of those to recognise, {again} pages read by an earlier reader version are read again; they stay searchable as before meanwhile"
        );
    }
    line!(
        "Failed files by reason {}",
        value(&state["files"]["failed"])
    );
    for (kind, what) in [
        ("looks", "Pictures waiting to be looked at"),
        ("sounds", "Recordings waiting to be heard"),
        ("photos", "Photos waiting for a closer reading"),
        ("scenes", "Places in long videos waiting to be looked at"),
    ] {
        if let Some(n) = state["files"]["waiting"][kind].as_u64().filter(|n| *n > 0) {
            line!("{what} {n}");
        }
    }
    match state["run"]["lock_held"].as_bool() {
        Some(true) if state["run"]["run"].is_null() => line!("A run is starting or working."),
        Some(true) => line!(
            "Run {} {} since {}",
            value(&state["run"]["run"]),
            text(&state["run"]["work"]),
            text(&state["run"]["since"])
        ),
        Some(false) => line!("No run is working."),
        None => line!("Run lock status is not known."),
    }
    let schedule = state["schedule"]["on"].as_str();
    if let Some(since) = state["no_run_since"].as_str() {
        line!("No run has started since {since}.");
        match schedule {
            Some("no") => {
                line!("The schedule is off: jsr schedule on starts runs every five minutes.")
            }
            Some("yes") => {
                line!("The schedule is on: jsr schedule shows what the system's scheduler says.")
            }
            _ => {}
        }
    }
    line!(
        "Schedule {}   Full runs on battery {}",
        match schedule {
            Some("yes") => "on",
            Some("no") => "off",
            _ => "partly there: jsr schedule shows what differs",
        },
        match state["schedule"]["full_on_battery"].as_bool() {
            Some(true) => "yes",
            Some(false) => "no",
            None => "not known",
        }
    );
    if mains_only {
        line!(
            "Pages or files wait for a full run, and full runs are scheduled for mains power only: \
             jsr schedule on --on-battery lets them start on battery too."
        );
    }
    for run in state["runs"].as_array().into_iter().flatten() {
        line!(
            "  Run {} {}   Started {}   Ended {}   {}   Peak {} MiB",
            value(&run["run"]),
            text(&run["kind"]),
            text(&run["start"]),
            text(&run["end"]),
            text(&run["reason"]),
            value(&run["peak_mb"])
        );
        if let Some(why) = run["why"].as_str() {
            if why.starts_with("full ") && !plant("state-full-disk-unexplained") {
                line!("    {}", jsr_api::personal::FULL_DISK);
            }
            line!("    {}", display_text(why));
        }
    }
    for stage in state["stopped"].as_array().into_iter().flatten() {
        line!(
            "{} stopped   {}",
            text(&stage["stage"]),
            text(&stage["why"])
        );
    }
    line!(
        "Full run last started {}   Light runs since {}",
        text(&state["waiting_for_full_run"]["last_full_start"]),
        value(&state["waiting_for_full_run"]["light_runs_since"])
    );
    line!(
        "Last run found recogniser {}   Languages {}   Models {}",
        text(&state["found_by_last_run"]["recogniser"]),
        value(&state["found_by_last_run"]["languages"]),
        value(&state["found_by_last_run"]["models"])
    );
    line!(
        "OCR languages requested {}",
        value(&state["settings"]["ocr_languages"])
    );
    for change in state["settings"]["last_changes"]
        .as_array()
        .into_iter()
        .flatten()
    {
        line!(
            "  Change {}   {}   {}   {}",
            value(&change["change"]),
            text(&change["at"]),
            text(&change["who"]),
            text(&change["what"])
        );
    }
    line!("Oldest fingerprint check {}", text(&state["oldest_check"]));
    line!(
        "Bytes   Settings {}   Data {}   Models {}   Run {}",
        value(&state["places"]["settings"]),
        value(&state["places"]["data"]),
        value(&state["places"]["models"]),
        value(&state["places"]["run"])
    );
    for model in state["models"].as_array().into_iter().flatten() {
        if let Some(why) = model["why"].as_str() {
            line!(
                "  Model {} {} — {}",
                text(&model["name"]),
                text(&model["state"]),
                display_text(why)
            );
        } else {
            line!("  Model {} {}", text(&model["name"]), text(&model["state"]));
        }
    }
}

fn shown_path(value: &Value) -> String {
    if let Some(path) = value["path"].as_str() {
        display_text(path)
    } else {
        format!(
            "path_hex={}",
            value["path_hex"].as_str().unwrap_or_default()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn other_index_paths_are_noncurrent_not_disposable() {
        let render = |rows| {
            let state = json!({"index": {"unused_folders": rows}});
            let mut shown = vec![];
            lines(&state, false, &Default::default(), |line| {
                shown.push(line.to_string())
            });
            shown.join("\n")
        };
        let empty = render(json!([]));
        assert!(!empty.contains("Other index folders"));
        let shown = render(json!([{"path": "/shelf/index-2"}, {"path_hex":"99"}]));
        assert!(
            shown.contains(
                "Other index folders (not serving searches; a rebuild may still need one):"
            )
        );
        assert!(shown.contains("    /shelf/index-2\n    path_hex=99"));
        assert!(!shown.contains("no longer used"));
    }
}
