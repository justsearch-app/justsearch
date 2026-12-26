//! A program that uses the person's index through the library alone (W2): each call is made
//! directly, and its value written as the matching command writes it as JSON.
//!
//! `library <programs-folder> <call> [<json>]`, the call one of:
//! - `search <options>`: one question per line of standard input, answered from one index
//!   kept open for the whole input; options as `jsr_api::Request` takes them, without
//!   `question`. Each answer without `ms`.
//! - `read <request>`: `{"folder", "path", "hex", "around", "lines": [a, b], "from_byte",
//!   "version"}`, all but `path` optional.
//! - `state`, `settings`, `folders`, `schedule`, `look`.
//! - `change <edit>`: `{"add": folder}`, `{"remove": folder}`, `{"work": "on"|"paused"}` or
//!   `{"pace": "gentle"|"full"}`.
//! - `schedule-on`, `schedule-on-battery`, `schedule-off`.
//!
//! An error is written as `{"error": {"kind", "message"}}` and ends the program with the
//! command's exit status.
use jsr_api::{
    Edit, Error, ErrorKind, Mine, Name, Pace, ReadRequest, Request, Scheduled, Window, Work, read,
    search,
};
use jsr_engine::json::Obj;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [programs, call, rest @ ..] => match (call.to_str(), rest) {
            (Some(call), []) => run(PathBuf::from(programs), call, Value::Null),
            (Some(call), [given]) => given
                .to_str()
                .and_then(|given| serde_json::from_str(given).ok())
                .ok_or_else(|| Error::new(ErrorKind::Usage, "expected one JSON argument"))
                .and_then(|given| run(PathBuf::from(programs), call, given)),
            _ => Err(Error::new(ErrorKind::Usage, "expected a call")),
        },
        _ => Err(Error::new(
            ErrorKind::Usage,
            "library <programs-folder> <call> [<json>]",
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            println!("{}", error.json());
            ExitCode::from(error.kind.exit())
        }
    }
}

fn run(programs: PathBuf, call: &str, given: Value) -> Result<(), Error> {
    let mine = Mine::new(programs).map_err(Error::from)?;
    let value = match call {
        "search" => return questions(&mine, given),
        "read" => {
            let index = mine.open()?;
            let reading = read(&index, &read_request(&given)?)?;
            println!("{}", reading.json());
            return Ok(());
        }
        "state" => mine.state().json,
        "settings" => mine.settings()?.json(),
        "folders" => mine.settings()?.folders_json(),
        "change" => {
            let change = mine.settings()?.settings.change;
            mine.change(change, edit(&given)?)?.json()
        }
        "schedule" => mine.schedule()?.json,
        "schedule-on" => scheduled(mine.schedule_on(false)?),
        "schedule-on-battery" => scheduled(mine.schedule_on(true)?),
        "schedule-off" => scheduled(mine.schedule_off()?),
        "look" => json!({"look": mine.look_now()?.name()}),
        _ => return Err(Error::new(ErrorKind::Usage, "unknown call")),
    };
    println!("{value}");
    Ok(())
}

fn usage(message: &str) -> Error {
    Error::new(ErrorKind::Usage, message)
}

fn questions(mine: &Mine, given: Value) -> Result<(), Error> {
    let mut options = if given.is_null() { json!({}) } else { given };
    options["question"] = json!("");
    let mut request: Request =
        serde_json::from_value(options).map_err(|e| usage(&e.to_string()))?;
    // One index for all questions and portions (W4).
    let index = mine.open()?;
    let mut session = mine.session(jsr_api::SearchSession::default());
    let mut out = io::stdout().lock();
    for question in io::stdin().lock().lines() {
        request.question = question?;
        let line = match search(&index, &request, &mut session) {
            Ok(answer) => answer.batch_json(&request.question, None),
            Err(error) => Error::from(error)
                .json_obj(Obj::new().str("query", &request.question))
                .finish(),
        };
        writeln!(out, "{line}")?;
    }
    Ok(())
}

fn read_request(given: &Value) -> Result<ReadRequest, Error> {
    let hex = given["hex"] == true;
    let name = |value: &Value| -> Result<Option<Name>, Error> {
        let Some(text) = value.as_str() else {
            return Ok(None);
        };
        Ok(Some(if hex {
            Name::from_hex(text)?
        } else {
            Name::Text(text.into())
        }))
    };
    let number = |value: &Value| value.as_u64().map(|n| n as usize);
    let window = match (number(&given["around"]), &given["lines"]) {
        (Some(line), _) => Some(Window::Around(line)),
        (None, Value::Array(lines)) => match lines.as_slice() {
            [start, end] => Some(Window::Lines(
                number(start).ok_or_else(|| usage("lines"))?,
                number(end).ok_or_else(|| usage("lines"))?,
            )),
            _ => return Err(usage("lines takes [start, end]")),
        },
        _ => None,
    };
    Ok(ReadRequest {
        folder: name(&given["folder"])?,
        path: name(&given["path"])?.ok_or_else(|| usage("read takes a path"))?,
        window,
        from_byte: number(&given["from_byte"]).unwrap_or(0),
        version: given["version"].as_str().map(str::to_owned),
    })
}

fn edit(given: &Value) -> Result<Edit, Error> {
    let text = |key: &str| given[key].as_str();
    Ok(if let Some(folder) = text("add") {
        Edit::Add(folder.into())
    } else if let Some(folder) = text("remove") {
        Edit::Remove(folder.into())
    } else if let Some(work) = text("work") {
        Edit::Work(if work == "paused" {
            Work::Paused
        } else {
            Work::On
        })
    } else if let Some(pace) = text("pace") {
        Edit::Pace(if pace == "full" {
            Pace::Full
        } else {
            Pace::Gentle
        })
    } else {
        return Err(usage("unknown change"));
    })
}

fn scheduled(done: Scheduled) -> Value {
    json!({"scheduled": format!("{done:?}")})
}
