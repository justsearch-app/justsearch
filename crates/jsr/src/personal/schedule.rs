//! `jsr schedule`: the library's schedule calls, formatted.
use super::*;
use jsr_api::Scheduled;

pub(crate) const USAGE: &str = "schedule [on [--on-battery] | off | --json]";

pub(crate) fn command(args: &[OsString]) -> Result<u8> {
    if let [arg] = args
        && (arg == "--help" || arg == "-h")
    {
        return help("schedule");
    }
    let words: Vec<_> = args.iter().map(|arg| arg.to_str()).collect();
    let mine = mine()?;
    match words.as_slice() {
        [] | [Some("--json")] => {
            let view = mine.schedule()?;
            if words.is_empty() {
                print(&view.json, view.unschedulable.as_ref());
            } else {
                println!("{}", view.json);
            }
            Ok(0)
        }
        [Some("on")] => Ok(said(mine.schedule_on(false)?)),
        [Some("on"), Some("--on-battery")] => Ok(said(mine.schedule_on(true)?)),
        [Some("off")] => Ok(said(mine.schedule_off()?)),
        _ => Err(usage(USAGE)),
    }
}

/// What `on` and `off` did, in words; the exit status.
fn said(done: Scheduled) -> u8 {
    match done {
        Scheduled::On { on_battery } => {
            println!(
                "Schedule on: a light run every five minutes, and a full run two minutes after it{}.",
                if on_battery {
                    ", also on battery"
                } else {
                    " on mains power only"
                }
            );
            0
        }
        Scheduled::Off { run_working } => {
            if run_working {
                println!(
                    "A run that is working now is not ended: it stops at the end of its slice. \
                     Pausing work in the settings (jsr settings work paused) stops it at its next commit."
                );
            }
            println!("Schedule off.");
            0
        }
        Scheduled::NoManager { words, timetable } => {
            if let Some(words) = words.filter(|words| !words.is_empty()) {
                eprintln!("{words}");
            }
            eprintln!("jsr: no service manager of your own answers (systemctl --user)");
            match timetable {
                Some(line) => {
                    eprintln!(
                        "jsr: nothing was written. To start full runs every five minutes yourself, add this line with crontab -e:"
                    );
                    println!("{line}");
                }
                None => eprintln!("jsr: nothing was changed"),
            }
            1
        }
        Scheduled::Refused(words) => {
            if !words.is_empty() {
                eprintln!("{words}");
            }
            1
        }
        Scheduled::Unschedulable(line) => {
            eprintln!("jsr: {line}; nothing was written");
            1
        }
        Scheduled::ReadElsewhere { units, folder } => {
            for line in units {
                eprintln!("{line}");
            }
            eprintln!(
                "jsr: your service manager does not read its units from {}; what this command wrote there was removed",
                folder.display().to_string().escape_debug()
            );
            1
        }
    }
}

fn print(result: &Value, refused: Option<&String>) {
    let text = |value: &Value| match value {
        Value::Null => "not known".to_owned(),
        Value::Bool(true) => "yes".to_owned(),
        Value::Bool(false) => "no".to_owned(),
        // A Windows path is shown as it is; only control characters are escaped there.
        Value::String(text) if cfg!(windows) => text
            .chars()
            .map(|c| {
                if c.is_control() {
                    c.escape_debug().to_string()
                } else {
                    c.to_string()
                }
            })
            .collect(),
        Value::String(text) => text.escape_debug().to_string(),
        other => other.to_string(),
    };
    let on = match result["on"].as_str() {
        Some("yes") => "on",
        Some("no") => "off",
        _ => "partly there",
    };
    println!(
        "Schedule {on}   Every five minutes   Full runs on battery {}",
        text(&result["full_on_battery"])
    );
    let tasks = cfg!(windows);
    match result["manager"].as_str() {
        Some("there") => {}
        _ if tasks => println!(
            "The Task Scheduler is {}: what it holds is not known.",
            text(&result["manager"])
        ),
        _ => println!(
            "Your service manager is {}: what it holds is not known.",
            text(&result["manager"])
        ),
    }
    if let Some(line) = refused {
        println!("This program cannot be scheduled: {line}");
    }
    for entry in result["entries"].as_array().into_iter().flatten() {
        println!(
            "{} run   {}   Program {}{}   Next start {}",
            text(&entry["kind"]),
            text(&entry[if tasks { "task" } else { "timer" }]),
            text(&entry["program"]),
            if entry["program_found"] == false {
                " (missing)"
            } else {
                ""
            },
            text(&entry["next_start"]),
        );
        for line in entry["differs"].as_array().into_iter().flatten() {
            if on != "off" {
                println!("    Differs: {}", text(line));
            }
        }
        for line in entry["additions"].as_array().into_iter().flatten() {
            println!("    Added from outside: {}", text(line));
        }
        if entry["working"] == true {
            println!("    A run is working now.");
        }
    }
    if on == "partly there" {
        println!("jsr schedule on puts back what differs; jsr schedule off removes it all.");
    }
}
