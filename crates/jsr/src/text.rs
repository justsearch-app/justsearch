//! `jsr text`: the library's read, formatted. Plain output is as before the promised form;
//! with `--json` it is the promised read form.
use crate::usage;
use jsr_api::{
    ErrorKind, FOLDER_NOT_RECORDED, Name, ReadRequest, SearchIndex, Window, find_folder, read,
};
use jsr_engine::{Folder, Index, Result, format_path, plant};
use std::{
    ffi::{OsStr, OsString},
    io::{IsTerminal, Write},
};

pub(super) const USAGE: &str = "text [--jump PASSAGE | --around LINE | --lines START:END] [--json [--from-byte N] [--version V]] [--hex] <index> [<folder>] <path>";

/// The words that are options wherever they stand, unless after `--`.
const OPTIONS: [&str; 8] = [
    "--jump",
    "--",
    "--around",
    "--lines",
    "--json",
    "--hex",
    "--from-byte",
    "--version",
];

struct Asked {
    jump: Option<String>,
    window: Option<Window>,
    json: bool,
    hex: bool,
    from_byte: usize,
    version: Option<String>,
}

pub(super) fn command(args: &[OsString]) -> Result<u8> {
    if let [dir] = args {
        return stream(dir);
    }
    let json = args
        .iter()
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == "--json");
    match parse(args) {
        Ok((asked, positionals)) => match positionals.as_slice() {
            [dir]
                if asked.window.is_none() && asked.jump.is_none() && !asked.json && !asked.hex =>
            {
                stream(dir)
            }
            [dir, path] => text_one(dir, None, path, &asked),
            [dir, folder, path] => text_one(dir, Some(folder), path, &asked),
            _ if json => Ok(json_error(&jsr_api::Error::new(ErrorKind::Usage, USAGE))),
            _ => Err(usage(USAGE)),
        },
        Err(error) if json => Ok(json_error(&error)),
        Err(error) => Err(error.into_engine()),
    }
}

fn parse(args: &[OsString]) -> std::result::Result<(Asked, Vec<&OsStr>), jsr_api::Error> {
    let mut asked = Asked {
        jump: None,
        window: None,
        json: false,
        hex: false,
        from_byte: 0,
        version: None,
    };
    // The three positional arguments can be literal names outside separator and option syntax.
    if let [_, _, _] = args
        && !args
            .iter()
            .any(|arg| arg.to_str().is_some_and(|arg| OPTIONS.contains(&arg)))
    {
        return Ok((asked, args.iter().map(OsString::as_os_str).collect()));
    }
    let usage = |message: &str| jsr_api::Error::new(ErrorKind::Usage, message);
    let mut args = args.iter().map(OsString::as_os_str);
    let mut positionals = Vec::new();
    let mut from_byte = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--") => {
                positionals.extend(args);
                break;
            }
            Some("--json") => asked.json = true,
            Some("--hex") => asked.hex = true,
            Some("--around" | "--lines") => {
                if asked.window.is_some() {
                    return Err(usage("use --around or --lines once"));
                }
                let value = args.next().and_then(OsStr::to_str).unwrap_or_default();
                asked.window = Some(if arg == "--around" {
                    Window::Around(
                        positive(value)
                            .ok_or_else(|| usage("--around takes a positive line number"))?,
                    )
                } else {
                    let range = value.split_once(':').and_then(|(start, end)| {
                        let (start, end) = (positive(start)?, positive(end)?);
                        (start <= end).then_some(Window::Lines(start, end))
                    });
                    range
                        .ok_or_else(|| usage("--lines takes 1-based START:END with START <= END"))?
                });
            }
            Some("--from-byte") => {
                let value = args.next().and_then(OsStr::to_str).unwrap_or_default();
                if from_byte.is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(usage("--from-byte takes a byte count, once"));
                }
                from_byte = Some(
                    value
                        .parse()
                        .map_err(|_| usage("--from-byte takes a byte count, once"))?,
                );
            }
            Some("--jump") => {
                if asked.jump.is_some() {
                    return Err(usage("use --jump once"));
                }
                asked.jump = Some(
                    args.next()
                        .and_then(OsStr::to_str)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| usage("--jump needs a passage"))?
                        .to_owned(),
                );
            }
            Some("--version") => {
                let value = args.next().and_then(OsStr::to_str);
                if asked.version.is_some() {
                    return Err(usage("use --version once"));
                }
                asked.version = Some(
                    value
                        .filter(|value| !value.is_empty())
                        .ok_or_else(|| usage("--version takes a hit's version"))?
                        .to_owned(),
                );
            }
            _ if arg.as_encoded_bytes().starts_with(b"-") => return Err(usage(USAGE)),
            _ => positionals.push(arg),
        }
    }
    if (from_byte.is_some() || asked.version.is_some()) && !asked.json {
        return Err(usage("--from-byte and --version belong to --json"));
    }
    if asked.jump.is_some()
        && (asked.window.is_some() || from_byte.is_some() || asked.version.is_some())
    {
        return Err(usage("--jump already specifies the version and range"));
    }
    asked.from_byte = from_byte.unwrap_or(0);
    Ok((asked, positionals))
}

pub(super) fn positive(value: &str) -> Option<usize> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|&n| n > 0)
}

fn stream(dir: &OsStr) -> Result<u8> {
    crate::personal::open_index(dir)?.texts(&mut std::io::stdout().lock())?;
    Ok(0)
}

/// The promised error line on standard output, its words on standard error; the exit status.
fn json_error(error: &jsr_api::Error) -> u8 {
    if !crate::personal::newer_refusal(error) {
        eprintln!("jsr: {}", error.message);
    }
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", error.json()).and_then(|()| out.flush());
    error.kind.exit()
}

fn open(dir: &OsStr) -> std::result::Result<SearchIndex, jsr_api::Error> {
    if dir == "mine" {
        Ok(crate::personal::mine()?.open()?)
    } else {
        Ok(SearchIndex::open(&crate::personal::index_arg(dir)?)?)
    }
}

fn name(given: &OsStr, hex: bool) -> std::result::Result<Name, jsr_api::Error> {
    if hex {
        let text = given.to_str().unwrap_or_default();
        Name::from_hex(text)
    } else {
        Ok(Name::Text(given.to_owned()))
    }
}

fn text_one(dir: &OsStr, folder: Option<&OsStr>, path: &OsStr, asked: &Asked) -> Result<u8> {
    if let Some(token) = &asked.jump {
        let result = (|| {
            let passage = jsr_api::jump(
                &open(dir)?,
                folder.map(|f| name(f, asked.hex)).transpose()?,
                name(path, asked.hex)?,
                token,
            )?;
            let mut out = std::io::stdout().lock();
            if asked.json {
                let row = jsr_engine::json::Obj::new()
                    .str("jump", token)
                    .str("text", &passage)
                    .finish();
                writeln!(out, "{}", row_for_reader(row, out.is_terminal()))?;
            } else {
                out.write_all(for_reader(&passage, out.is_terminal()).as_bytes())?;
            }
            out.flush()?;
            Ok::<_, jsr_api::Error>(0)
        })();
        return match result {
            Err(e) if asked.json => Ok(json_error(&e)),
            other => other.map_err(jsr_api::Error::into_engine),
        };
    }
    if asked.json {
        return Ok(match text_json(dir, folder, path, asked) {
            Ok(code) => code,
            Err(error) => json_error(&error),
        });
    }
    text_plain(dir, folder, path, asked)
}

fn text_json(
    dir: &OsStr,
    folder: Option<&OsStr>,
    path: &OsStr,
    asked: &Asked,
) -> std::result::Result<u8, jsr_api::Error> {
    let request = ReadRequest {
        folder: folder.map(|folder| name(folder, asked.hex)).transpose()?,
        path: name(path, asked.hex)?,
        window: asked.window,
        from_byte: asked.from_byte,
        version: asked.version.clone(),
    };
    let index = open(dir)?;
    let reading = read(&index, &request)?;
    let mut out = std::io::stdout().lock();
    let row = row_for_reader(reading.json(), out.is_terminal());
    writeln!(out, "{row}")?;
    out.flush()?;
    Ok(if reading.text.is_none() { 5 } else { 0 })
}

/// Today's plain form: the text on standard output, the place's row and any slice summary on
/// standard error.
fn text_plain(dir: &OsStr, folder: Option<&OsStr>, path: &OsStr, asked: &Asked) -> Result<u8> {
    let engine_error = jsr_api::Error::into_engine;
    let path = name(path, asked.hex).map_err(engine_error)?;
    // The path is checked before the index is opened, as before.
    jsr_api::inside_path(&path).map_err(engine_error)?;
    let index = open(dir).map_err(engine_error)?;
    let engine = index.index();
    let folder = match folder {
        // An empty name names no folder; the resolver cannot make it absolute.
        Some(folder) if folder.is_empty() => return Err(unrecorded_folder(engine)),
        Some(folder) => {
            let given = name(folder, asked.hex).map_err(engine_error)?;
            let found = find_folder(engine, &given, dir == "mine").map_err(engine_error)?;
            found.ok_or_else(|| {
                member_refusal(&index, dir, folder, asked.window)
                    .unwrap_or_else(|| unrecorded_folder(engine))
            })?
        }
        None => only_folder(engine)?,
    };
    let request = ReadRequest::new(Some(Name::Bytes(folder.path.clone())), path);
    let reading = match read(&index, &request) {
        Ok(reading) => reading,
        Err(error) if error.kind == ErrorKind::NoSuchFile => {
            eprintln!("jsr: not indexed");
            return Ok(1);
        }
        Err(error) => return Err(error.into_engine()),
    };
    eprintln!(
        "{}",
        row_for_reader(reading.row.clone(), std::io::stderr().is_terminal())
    );
    if let Some(m) = &reading.mails_from {
        // A mailbox with more text than the bound keeps its newest mails.
        match &m.since {
            Some(day) => eprintln!(
                "mails: {} read, the newest, from {day} on; older mails were left out for the text bound",
                m.count
            ),
            None => eprintln!(
                "mails: {} read, numbers {} to {}; the others were left out for the text bound",
                m.count, m.first, m.last
            ),
        }
    }
    let Some(text) = &reading.text else {
        eprintln!("jsr: no served text");
        return Ok(5);
    };
    let mut out = std::io::stdout().lock();
    match asked.window {
        Some(window) => {
            let slice = window.engine().select(text);
            let clipped = if slice.clipped {
                "; clipped at 65536 bytes"
            } else {
                ""
            };
            eprintln!(
                "slice: lines {}..{} of {} ({} bytes{clipped})",
                slice.first,
                slice.last,
                slice.total,
                slice.text.len()
            );
            out.write_all(for_reader(&slice.text, out.is_terminal()).as_bytes())?;
        }
        None => out.write_all(for_reader(text, out.is_terminal()).as_bytes())?,
    }
    out.flush()?;
    Ok(0)
}

/// The text as it is for a program or a file. A terminal acts on control characters, so there
/// they are shown instead.
fn for_reader(text: &str, terminal: bool) -> std::borrow::Cow<'_, str> {
    let acts = |ch| crate::mcp::output::control(ch) && !matches!(ch, '\n' | '\t');
    if !terminal || !text.contains(acts) || plant("text-acts-on-the-terminal") {
        return text.into();
    }
    let mut shown = String::with_capacity(text.len());
    for ch in text.chars() {
        if acts(ch) {
            shown.extend(ch.escape_default());
        } else {
            shown.push(ch);
        }
    }
    shown.into()
}

/// The same for a row of JSON, which stays the same JSON.
fn row_for_reader(row: String, terminal: bool) -> String {
    if !terminal || plant("text-acts-on-the-terminal") {
        return row;
    }
    crate::mcp::output::json_shown(&row)
}

fn only_folder(index: &Index) -> Result<&Folder> {
    if let [folder] = index.folders.as_slice() {
        return Ok(folder);
    }
    if plant("text-infers-ambiguous-folder")
        && let Some(folder) = index.folders.first()
    {
        return Ok(folder);
    }
    let count = index.folders.len();
    let mut message =
        format!("the index records {count} folders; use jsr text <index> <folder> <path>");
    append_recorded_folders(index, &mut message);
    Err(usage(&message))
}

fn member_refusal(
    index: &SearchIndex,
    dir: &OsStr,
    file: &OsStr,
    window: Option<Window>,
) -> Option<jsr_engine::Error> {
    let [folder] = index.index().folders.as_slice() else {
        return None;
    };
    // Keep the original refusal if the suggested file lookup cannot serve text.
    let request = ReadRequest::new(
        Some(Name::Bytes(folder.path.clone())),
        Name::Text(file.to_owned()),
    );
    if !read(index, &request).is_ok_and(|reading| reading.text.is_some()) {
        return None;
    }
    let (instruction, window) = match window {
        Some(window) if !plant("text-member-omits-windowed-retry") => {
            let window = match window {
                Window::Around(line) => format!("--around {line}"),
                Window::Lines(start, end) => format!("--lines {start}:{end}"),
            };
            (
                "Run this instead (a name inside the file is not an argument; read it at the line a search cites):",
                window,
            )
        }
        None if !plant("text-member-omits-line-retry") => (
            "Run this instead, with a line number the search cites for LINE (a name inside the file is not an argument):",
            "--around LINE".to_owned(),
        ),
        _ => return None,
    };
    Some(usage(&format!(
        "{FOLDER_NOT_RECORDED}\n{instruction}\n  jsr text {window} -- {} {}",
        format_path(dir.as_encoded_bytes()),
        format_path(file.as_encoded_bytes())
    )))
}

fn unrecorded_folder(index: &Index) -> jsr_engine::Error {
    let mut message = String::from(FOLDER_NOT_RECORDED);
    if !plant("text-unrecorded-folder-omits-next-step") {
        message.push_str(
            "\nUse jsr text [--around LINE] <index> [<folder>] <path>.\nFor a name inside an archive or mailbox, give the archive or mailbox path and read the line a search cites."
        );
    }
    message.push_str("\nRecorded folders:");
    append_recorded_folders(index, &mut message);
    usage(&message)
}

fn append_recorded_folders(index: &Index, message: &mut String) {
    for folder in index.folders.iter().take(10) {
        message.push_str("\n  ");
        message.push_str(&format_path(&folder.path));
    }
    let count = index.folders.len();
    if count > 10 {
        message.push_str(&format!("\n  ({} more)", count - 10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_is_shown_control_characters_and_a_file_gets_them_as_they_are() {
        let text = "one\ttab\n\u{1b}]0;x\u{7}two\u{9b}2J\u{202e}drei é";
        assert_eq!(for_reader(text, false), text);
        let shown = for_reader(text, true);
        assert_eq!(
            shown,
            "one\ttab\n\\u{1b}]0;x\\u{7}two\\u{9b}2J\\u{202e}drei é"
        );
        assert_eq!(for_reader("plain\n", true), "plain\n");
        let row = "{\"why\":\"a\u{7f}b\u{9b}c\u{202e}é\"}";
        assert_eq!(row_for_reader(row.into(), false), row);
        let shown = row_for_reader(row.into(), true);
        assert_eq!(shown, r#"{"why":"a\u007fb\u009bc\u202eé"}"#);
        let same = |text| serde_json::from_str::<serde_json::Value>(text).unwrap();
        assert_eq!(same(&shown), same(row));
    }
}
