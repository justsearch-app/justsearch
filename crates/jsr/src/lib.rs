//! The command-line program and its helper roles. See README.md.
mod assistants;
mod drawing;
mod mcp;
mod names;
mod personal;
mod reader_rights;
mod search;
mod shortcut;
mod sound;
mod stream;
mod text;

use jsr_engine::{
    Bounds, Engine, Error, FolderSource, Index, Kind, Options, Result,
    helper::{Answer, HelperResult},
    json::{self, Obj},
    plant,
};
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};
#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);
fn usage(message: &str) -> Error {
    Error::new(Kind::Usage, message)
}
fn text(s: &OsStr) -> Result<&str> {
    s.to_str().ok_or_else(|| usage("expected text argument"))
}
#[cfg(all(feature = "planted", windows))]
#[doc(hidden)]
pub use reader_rights::walls;

/// `jsr`: the command line.
pub fn main() -> ExitCode {
    std::panic::set_hook(Box::new(|_| {}));
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    with_profile(&args, |rest| finish(command(rest)))
}

/// Helpers get their work from the program that started them, and `programs` works on a
/// folder of programs: neither selects a profile here.
fn with_profile(args: &[OsString], run: impl FnOnce(&[OsString]) -> ExitCode) -> ExitCode {
    let told = match args.split_first() {
        Some((flag, rest)) if flag == jsr_sys::installed::OPTION => Some(rest),
        Some((word, _)) if word == "helper" || word == "programs" => None,
        _ => jsr_sys::installed::beside_list().then_some(args),
    };
    if let Some(rest) = told {
        if plant("installed-uses-development") {
            return run(rest);
        }
        if let Err(e) = jsr_sys::installed::enter() {
            if plant("installed-ignores-refusal") {
                return run(rest);
            }
            eprintln!("jsr: {e}");
            return ExitCode::FAILURE;
        }
        run(rest)
    } else {
        run(args)
    }
}
/// `jsr-run`: the run without a console, started by the system's scheduler. After optional `--installed`, accept nothing or exactly `--light`; anything else ends with
/// status 64 and writes nothing. The run's own helpers start it again with the inner word
/// `helper`, as they start `jsr`.
pub fn scheduled() -> ExitCode {
    std::panic::set_hook(Box::new(|_| {}));
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    with_profile(&args, scheduled_command)
}

fn scheduled_command(args: &[OsString]) -> ExitCode {
    let words: Vec<_> = args.iter().map(|arg| arg.to_str()).collect();
    match words.as_slice() {
        [] | [Some("--light")] => finish(personal::run(args)),
        [Some("helper"), ..] => finish(helper(&args[1..])),
        _ if plant("run-program-takes-any-word") => finish(command(args)),
        _ => ExitCode::from(64),
    }
}
fn finish(result: Result<u8>) -> ExitCode {
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("jsr: {e}");
            ExitCode::from(match e.kind {
                Kind::Damaged => 2,
                Kind::Locked => 3,
                Kind::Usage => 64,
                _ => 1,
            })
        }
    }
}
/// What `index` and `update` say of recognition (crates/jsr/README.md, "Routes").
const RECOGNITION: &str = "recognition: --route heavy|cheap, --models, --runtime, \
--runner, --tesseract, --tessdata, --language; given none, PDF pages without native words are \
read by the tesseract on PATH (eng and the locale's language, where installed); --route heavy \
keeps the earlier behaviour";
const INDEX_USAGE: &str = "index <folder>... <index-dir> [options]";
const UPDATE_USAGE: &str = "update <index-dir> [options]";
const MAIN_HELP: &str = "Use jsr --installed <command> for the installed desktop profile.\nSearch an index, then read the cited lines:
  jsr search <index> <query> [-n N] [--json]
    Find filenames and content together. --json includes folder and lines for content.
    Use --all --json for mixed JSON.
  jsr names <index> <clues> [-n N] [--json]
    Find files by name, extension or folder, even without indexed text.
  jsr mail-scan-label <index> <label fragment>
    List recorded scan-page labels inside standalone mail, not body mentions.
  jsr mail-from <index> <label fragment>
    List standalone mail locations by the From label in their saved reading.
  jsr text [--jump PASSAGE | --around LINE | --lines START:END] <index> [<folder>] <path>
    Omit <folder> if the index records one folder. Use --jump PASSAGE from a mixed search to read the exact excerpt while its stored version still matches. Raw lines go to stdout,
    JSON place metadata and any slice summary to stderr.
    Put -- before positional names to pass literal --, --around, or --lines.
    For sliced or plain single-folder lookups, put -- before dash-prefixed names.
  jsr text <index>            Stream all indexed text.

Other commands:
  list       List indexed places
  index      Index folders
  update     Refresh recorded folders
  run        Update your index from settings
  rebuild    Make a damaged personal index again from your files
  state      Show your index and background runs
  models     List models and check files you supply
  assistants  Connect or disconnect an assistant
  mcp        Let an assistant search, read, and collect files in a Space over standard I/O
  shortcut   Set up the desktop’s keyboard shortcut to open JustSearch
  schedule   Start runs every five minutes, or stop them
  folders    Show or change the folders you chose
  settings   Show or change settings
  data       Show what is kept about you, or delete all of it
  check      Check an index
  dump       Dump index contents
  forget     Compact an index and remove unheld data
  drop       Remove a recorded folder
  read       Read unindexed raw file paths from stdin
  tokens     Tokenize lines from stdin

Use jsr help <command> for help on the commands listed above.";

const SEARCH_USAGE: &str = "search <index> <query>|- [--all] [--related] [--locations] [-n N] [--from P --at A] [--json] \
  [--words | --meaning [--exact] | --both] [--in <path> | --in-hex <bytes>] \
  [--without-folder <absolute-directory>] [--kind <kind>]... [--without-word <word>] [--changed-from <day>] [--changed-to <day>] \
  [--order relevance|newest|oldest] [meaning options]";

fn command_help(cmd: &str) -> Option<String> {
    let (syntax, details) = match cmd {
        "search" => (
            SEARCH_USAGE,
            "Plain relevance search groups copies and includes filename matches. Follow a passage with jsr text --jump PASSAGE <index> <folder> <path>. Use --locations for every matching path. Use --without-word draft to leave out files with that whole word in their filename or indexed text; parent folder names are not excluded. Use --all for mixed JSON or batch, --related to leave out files with little to do with the question, --words for words alone. Date ordering is content only. Use - to read queries from stdin. For mine, the model comes from jsr models. For filenames without text use jsr names. To omit one recorded directory for this search only, give --without-folder its exact absolute path.",
        ),
        "mail-scan-label" => (
            "mail-scan-label <index> <label fragment>",
            "Look in the saved scan-page labels of standalone mail. Type any contiguous part of a displayed label; case is ignored but punctuation and accents count. One JSON line per matching page and outer mail location. Labels can describe inline or forwarded material and do not prove direct attachment. This is not an inventory of attachments, a search of body text or a promise that OCR succeeded. No saved scan label means unknown.",
        ),
        "mail-from" => (
            "mail-from <index> <label fragment>",
            "Explicitly scan standalone mail readings in one saved snapshot. Match a contiguous part of the stored From label using filename case rules, without dropping accents or punctuation. Return one JSON line per matching location, not body mentions or mailbox members. A label can omit the address and other From entries; it does not identify an account or the writer of quoted text.",
        ),
        "names" => (
            names::USAGE,
            "Try jsr names mine 'cliffside falcon 8742 .txt'. All clues must match the recorded path. A separate .suffix matches the end of the filename. Use - for one JSON reply per line on the same snapshot. Reopen after updates.",
        ),
        "text" => (
            text::USAGE,
            "The one-argument stream 'text <index>' takes any index name literally. 'text --help' and 'text -h' show help.\n\
             Omit <folder> if the index records one folder.\n\
             The three-argument lookup 'text <index> <folder> <path>' takes positional names literally. If any argument is --, --around, --lines, --json, --hex, --jump, --from-byte or --version, the separator or option syntax takes precedence. Put -- before positional arguments to pass those names literally, as in 'text -- -- docs note.txt' or 'text -- --lines docs note.txt'.\n\
             With --around or --lines, flags can go before or after positional arguments. Use -- before dash-prefixed names in these forms.\n\
             A file lookup writes raw text to stdout and JSON metadata to stderr. Slices add a stderr summary and are capped at 64 KiB.\n\
             --json writes one object: the lines covered, at most 1,000,000 bytes of text and where to go on (--lines L:END --from-byte B); --version V says whether the text changed since a hit's version; --hex takes folder and path as hexadecimal bytes.",
        ),
        "index" => (INDEX_USAGE, RECOGNITION),
        "update" => (UPDATE_USAGE, RECOGNITION),
        "run" => (
            "run [--light] [options]",
            concat!(
                "Refresh your index for up to 15 minutes. --light runs without OCR or embedding programs.\n",
                "Use --bound slice-ms=N, --bound period-ms=N or --bound interval-ms=N to set the slice or fingerprinting cadence.\n",
                "Models come from jsr models. Configure languages with jsr settings ocr-languages."
            ),
        ),
        "rebuild" => (
            "rebuild [--light] [options] | rebuild --keep-serving",
            "Plain rebuild makes a damaged personal index again from your files, using the same slice and options as run; it refuses a sound index. With --keep-serving, prepare a separate index while the current one keeps answering. Your original files are never touched. The preceding index is removed once the new one is a week old and has everything it had.",
        ),
        "state" => (
            "state [--json]",
            "Show your chosen folders, last index commit and recent runs.",
        ),
        "models" => (
            personal::models::USAGE,
            "List model files, their sources, licences and states. Check files you put in the models place.",
        ),
        "assistants" => (assistants::USAGE, assistants::DISCLOSURE),
        "mcp" => (
            mcp::USAGE,
            "Serve search, read, gather, show and state for your index, one JSON message per line. show adds a Space to the window; nothing else is written.",
        ),
        "programs" => (
            personal::programs::USAGE,
            "For the installer. install: check the unpacked programs against their list, let a working run stop, and put them in place of the installed ones. remove: take away the background schedule, the connections to assistants, the keyboard shortcut and the programs. Your settings, index and models stay unless you add --data.",
        ),
        "data" => (
            personal::data::USAGE,
            "Show what JustSearch keeps about you and where, or delete all of it: settings, index, Spaces, downloaded models, history, connections to assistants and the keyboard shortcut. Background runs are turned off first. Only folders with JustSearch's own marker are touched, and only files it made. Your documents stay as they are.",
        ),
        "shortcut" => (shortcut::USAGE, shortcut::HELP),
        "schedule" => (
            personal::schedule::USAGE,
            if cfg!(windows) {
                "on: the Task Scheduler starts a light run every five minutes and a full run two minutes after it, while you are logged on, at low priority and without a window; full runs only on mains power unless --on-battery is given.\n\
             off: removes both tasks; a run that is working ends with its slice.\n\
             No word: shows the tasks, their program, their next start and what differs."
            } else {
                "on: your own service manager starts a light run every five minutes and a full run two minutes after it, at low priority; full runs only on mains power unless --on-battery is given.\n\
             off: removes both entries; a run that is working ends with its slice.\n\
             No word: shows the entries, their program, their next start and what differs."
            },
        ),
        "folders" => (
            "folders [--json]",
            "Show the chosen folders and working set. Change them with add <folder>, remove <folder>, leave-out <folder> <entry>, or take-in <folder> <entry>. Of a home folder, what programs store directly in it (AppData and names that begin with a dot) is left out; with-programs <folder> takes it in, without-programs <folder> leaves it out. Relocate a renamed folder with relocate <missing old folder> <existing new folder>; its own rules move with the choice, not the files. Use first <chosen folder> to prepare it first, or normal-order to clear that priority.",
        ),
        "settings" => (
            "settings [--json]",
            "Show settings and defaults. Set work on|paused, pace gentle|full, pictures on|off (searching pictures by what they show, once its model is there), recordings on|off (listening to recordings, once its model is there), ocr-languages <name>..., or leave-out / take-in <entry> everywhere.",
        ),
        "list" => ("list <index>", "List indexed places as JSON."),
        "check" => ("check <index>", "Check the index for damage."),
        "dump" => ("dump <index>", "Dump index contents."),
        "forget" => (
            "forget <index>",
            "Compact the index and remove unheld data. For your own index, forget mine: the text of files that are gone, now instead of a week later. Files on a drive that is not connected keep theirs.",
        ),
        "drop" => ("drop <folder> <index>", "Remove a recorded folder."),
        "read" => (
            "read [--through-helper]",
            "Read unindexed raw file paths from stdin.",
        ),
        "tokens" => ("tokens", "Tokenize lines from stdin."),
        _ => return None,
    };
    Some(format!("jsr {syntax}\n{details}"))
}

fn help(cmd: &str) -> Result<u8> {
    if let Some(message) = command_help(cmd) {
        println!("{message}");
        Ok(0)
    } else {
        eprintln!("{MAIN_HELP}");
        Err(usage("unknown help command"))
    }
}

fn command(args: &[OsString]) -> Result<u8> {
    let Some((cmd, rest)) = args.split_first() else {
        eprintln!("{MAIN_HELP}");
        return Ok(64);
    };
    let cmd = text(cmd)?;
    match (cmd, rest) {
        ("--help" | "-h" | "help", []) => {
            println!("{MAIN_HELP}");
            return Ok(0);
        }
        ("help", [name]) => return help(name.to_str().unwrap_or_default()),
        ("help", _) => return Err(usage("help [command]")),
        (
            "text" | "search" | "names" | "mail-from" | "mail-scan-label" | "check" | "dump"
            | "list" | "forget" | "drop" | "read" | "tokens" | "settings" | "folders" | "mcp",
            [option],
        ) if option == "--help" || option == "-h" => return help(cmd),
        _ => {}
    }
    if matches!(cmd, "index" | "update" | "drop" | "forget")
        && let Ok(places) = jsr_sys::Places::find()
    {
        jsr_api::personal::refuse_newer(&places)?;
    }
    match cmd {
        "index" => {
            let (options, mut paths) = Options::parse_with_help(rest)?;
            if options.help {
                return help("index");
            }
            let index = paths
                .pop()
                .ok_or_else(|| usage(&format!("{INDEX_USAGE}; {RECOGNITION}")))?;
            personal::refuse_mine(index.as_os_str())?;
            if paths.is_empty() {
                return Err(usage("no folders"));
            }
            let folders = jsr_engine::canonical_folders(&paths, &index)?;
            let mut engine = reading_engine(options, |options| Engine::open(&index, options))?;
            let report = engine.run(&folders, &FolderSource, &mut std::io::stdout().lock())?;
            println!("report {report}");
            Ok(0)
        }
        "update" => update(rest),
        "run" => personal::run(rest),
        "rebuild" => personal::rebuild(rest),
        "state" => personal::state::show(rest),
        "models" => personal::models::command(rest),
        "assistants" => assistants::command(rest),
        "mcp" => mcp::command(rest),
        "programs" => personal::programs::command(rest),
        "data" => personal::data::command(rest),
        "shortcut" => shortcut::command(rest),
        "schedule" => personal::schedule::command(rest),
        "settings" | "folders" => personal::settings(cmd, rest),
        "mail-scan-label" => {
            let [dir, fragment] = rest else {
                return Err(usage("mail-scan-label <index> <label fragment>"));
            };
            let fragment = text(fragment)?;
            if fragment.trim().is_empty() {
                return Err(usage("supply part of a saved scan label"));
            }
            let index = personal::open_index(dir)?;
            let (mail, pages, matched) =
                index.mail_scan_label(fragment, &mut std::io::stdout().lock())?;
            eprintln!(
                "{matched} matching pages; {pages} saved scan pages in {mail} standalone mail locations. Includes inline or forwarded scans when recorded; not all attachments or OCR results."
            );
            Ok(0)
        }
        "mail-from" => {
            let [dir, fragment] = rest else {
                return Err(usage("mail-from <index> <label fragment>"));
            };
            let fragment = text(fragment)?;
            if fragment.trim().is_empty() {
                return Err(usage("supply part of a saved From label"));
            }
            let index = personal::open_index(dir)?;
            let (mail, labels, matched) =
                index.mail_from(fragment, &mut std::io::stdout().lock())?;
            eprintln!(
                "{matched} matching locations; {labels} saved From labels in {mail} standalone mail locations. Not a search of mailbox members or message bodies."
            );
            Ok(0)
        }
        "text" => text::command(rest),
        "search" => search::command(rest),
        "names" => names::command(rest),
        "check" | "dump" | "list" => {
            let [dir] = rest else {
                return Err(usage("expected index folder"));
            };
            let index = if cmd == "check" {
                personal::open_index_whole(dir)?
            } else {
                personal::open_index(dir)?
            };
            match cmd {
                "check" => {
                    let not_judged = index.check()?;
                    println!(
                        "ok generation {} files {}{}",
                        index.reader.commit_number(),
                        index.summary.places,
                        if not_judged == 0 {
                            String::new()
                        } else {
                            format!(" compositions-not-judged {not_judged}")
                        }
                    );
                }
                "dump" => index.dump(&mut std::io::stdout().lock())?,
                _ => index.list(&mut std::io::stdout().lock())?,
            }
            Ok(0)
        }
        "forget" => {
            let [dir] = rest else {
                return Err(usage("forget <index-dir>"));
            };
            if dir == "mine" && !jsr_engine::plant("forget-mine-is-refused") {
                return personal::forget();
            }
            let (records, bytes, held) =
                Engine::open(Path::new(dir), Options::default())?.forget()?;
            println!(
                "forgot {}",
                Obj::new()
                    .int("records", records)
                    .int("bytes", bytes)
                    .int("still_held_bytes", held)
                    .finish()
            );
            Ok(if held > 0 { 4 } else { 0 })
        }
        "drop" => {
            let [folder, dir] = rest else {
                return Err(usage("drop <folder> <index-dir>"));
            };
            personal::refuse_mine(dir)?;
            // The recorded folder is found by the path as typed, read as text, and by where
            // that path leads: a folder that is gone or has become a link is still dropped.
            let given = PathBuf::from(folder);
            let mut paths = Vec::new();
            if !jsr_engine::plant("drop-canonical-only") {
                paths.push(jsr_engine::typed_path(&given)?);
            }
            match given.canonicalize() {
                Ok(path) => paths.push(path),
                Err(e) if jsr_engine::plant("drop-requires-existing") => return Err(e.into()),
                Err(_) => {}
            }
            let mut engine = Engine::open(Path::new(dir), Options::default())?;
            engine.drop_folder(&paths, &mut std::io::stdout().lock())?;
            Ok(0)
        }
        "read" => {
            if rest.is_empty() || rest == ["--through-helper"] {
                read_paths()?;
                Ok(0)
            } else {
                Err(usage("read [--through-helper]"))
            }
        }
        "tokens" => {
            if !rest.is_empty() {
                return Err(usage("tokens takes stdin"));
            }
            let mut out = std::io::stdout().lock();
            for line in std::io::stdin().lock().lines() {
                let words = jsr_tokenize::tokens(&line?);
                let mut s = String::from("[");
                for (i, w) in words.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    json::string(&mut s, w);
                }
                s.push(']');
                writeln!(out, "{s}")?;
            }
            Ok(0)
        }
        "helper" => helper(rest),
        _ => Err(usage("unknown command")),
    }
}
/// The engine of `index` and `update`: this program's readers, through its helper roles.
fn reading_engine(
    mut options: Options,
    open: impl FnOnce(Options) -> Result<Engine>,
) -> Result<Engine> {
    options.reader_makers = jsr_extract::routing::read_kinds()
        .map(|k| (k.name().to_string(), k.maker()))
        .collect();
    options.helper = vec![std::env::current_exe()?.into_os_string(), "helper".into()];
    let mut engine = open(options)?;
    engine.readers = std::sync::Arc::new(jsr_engine::helper::stream::TwoLanes::new(
        engine.options.helper.clone(),
    ));
    Ok(engine)
}
/// `update <index-dir> [options]`: `index` over the folders the index records, taken under
/// the writer's lock. A folder that is gone or unreadable is not seen and keeps its places, as
/// in `index`; one whose path now leads elsewhere (a link put in its place or above it) cannot
/// be bound for the run (engine `FolderSource::bound`) and is treated the same way.
fn update(args: &[OsString]) -> Result<u8> {
    let (options, paths) = Options::parse_with_help(args)?;
    if options.help {
        return help("update");
    }
    let [index] = paths.as_slice() else {
        return Err(usage(&format!("{UPDATE_USAGE}; {RECOGNITION}")));
    };
    personal::refuse_mine(index.as_os_str())?;
    // Nothing is created for a folder that holds no index.
    if !index.join("justsearch-index").exists() {
        return Err(Error::new(
            Kind::Refused,
            format!("{}: no index to update", index.display()),
        ));
    }
    // Refusals come first from the last commit read alone, then again from the commit the
    // writer's lock holds, before the store's recovery or cleanup: a refusal changes no file.
    let canonical = index.canonicalize()?;
    refused_folders(&canonical, &Index::open(index)?.recorded_paths()?)?;
    let mut engine = reading_engine(options, |options| {
        Engine::open_checked(index, options, |recorded| {
            refused_folders(&canonical, recorded)
        })
    })?;
    let recorded = engine.recorded_folders()?;
    let report = engine.run(&recorded, &FolderSource, &mut std::io::stdout().lock())?;
    println!("report {report}");
    Ok(0)
}
/// The refusals of `update` for these recorded folders: none recorded, or one that is itself
/// (where it leads now is its recorded path) the index folder, inside it, or holding it.
fn refused_folders(index: &Path, recorded: &[PathBuf]) -> Result<()> {
    if recorded.is_empty() {
        return Err(Error::new(Kind::Refused, "the index records no folders"));
    }
    for folder in recorded {
        if let Ok(real) = folder.canonicalize()
            && jsr_sys::canonical_form(real.clone()) == *folder
            && (index.starts_with(&real) || real.starts_with(index))
        {
            return Err(usage("a recorded folder and the index folder overlap"));
        }
    }
    Ok(())
}
fn extract_kind(kind: &str) -> Result<jsr_extract::Kind> {
    jsr_extract::routing::read_kinds()
        .find(|reader| reader.name() == kind)
        .ok_or_else(|| usage("unknown helper kind"))
}
fn kind_name(kind: jsr_extract::Kind) -> &'static str {
    kind.name()
}
fn answer(result: std::result::Result<jsr_extract::Extracted, jsr_extract::Failure>) -> Answer {
    match result {
        Err(f) if f.reason.starts_with("over file-bytes:") => Answer::failed("over file-bytes"),
        Err(f) => Answer::failed(&format!("failed {}", f.reason.replace(['\r', '\n'], " "))),
        Ok(e) => {
            let mut parts = Vec::new();
            if !e.bounds.is_empty() {
                let mut bounds = e
                    .bounds
                    .iter()
                    .map(|(n, v)| format!("{n}={v}"))
                    .collect::<Vec<_>>();
                bounds.sort();
                bounds.dedup();
                parts.push(("bounds".into(), bounds.join(";").into_bytes()));
            }
            // Parts in the order of their names, as the helper's answer and the record ask.
            if let Some(evidence) = e.evidence {
                parts.push(("evidence".into(), evidence.into_bytes()));
            }
            if !e.attachments.is_empty() {
                parts.push(("field-attachments".into(), e.attachments.into_bytes()));
            }
            if let Some(author) = e.author.filter(|_| !jsr_engine::plant("author-dropped")) {
                parts.push(("field-author".into(), author.into_bytes()));
            }
            if let Some(location) = e.event_location {
                parts.push(("field-event-location".into(), location.into_bytes()));
            }
            if !e.locations.is_empty() && (e.outcome == "full" || e.outcome.starts_with("cut ")) {
                parts.push(("field-locations".into(), e.locations.into_bytes()));
            }
            if !e.messages.is_empty() && (e.outcome == "full" || e.outcome.starts_with("cut ")) {
                // Only a reading that chose its mails by date may call them the newest.
                if e.newest_mails {
                    parts.push(("field-mails-kept".into(), b"newest".to_vec()));
                }
                parts.push(("field-messages".into(), e.messages.into_bytes()));
            }
            if let Some(photo) = e.photo {
                parts.push(("field-photo".into(), photo.into_bytes()));
            }
            if e.heif && !jsr_engine::plant("photo-format-not-told") {
                parts.push(("field-picture-format".into(), b"heif".to_vec()));
            }
            if let Some(title) = e.title {
                parts.push(("field-title".into(), title.into_bytes()));
            }
            if !e.marks.is_empty() {
                parts.push((
                    "marks".into(),
                    jsr_record::marks_text(&e.marks).into_bytes(),
                ));
            }
            parts.push((
                "notes".into(),
                e.warnings
                    .iter()
                    .map(|w| w.replace(['\r', '\n'], " "))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into_bytes(),
            ));
            let outcome = &e.outcome;
            parts.push(("outcome".into(), outcome.as_bytes().to_vec()));
            if outcome == "full" || outcome.starts_with("cut ") {
                parts.push(("text".into(), e.text.into_bytes()));
            }
            if !e.to_recognize.is_empty() {
                let pages: String = e.to_recognize.iter().map(|p| format!("{p}\n")).collect();
                parts.push(("to-recognize".into(), pages.into_bytes()));
            }
            Answer { parts }
        }
    }
}
fn helper(args: &[OsString]) -> Result<u8> {
    let (kind, rest) = args
        .split_first()
        .ok_or_else(|| usage("helper <kind> <bound>..."))?;
    #[cfg(windows)]
    match jsr_sys::relay_reader(args) {
        Ok(Some(status)) => return Ok(status),
        Ok(None) => {}
        // A refusal inside the child (including a failed token query) must
        // also be retryable. Streaming retries through the guarded fresh path.
        Err(why) => {
            let reason: String = format!("cannot restrict the built-in document reader: {why}")
                .chars()
                .take(200)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            let mut out = std::io::stdout().lock();
            if kind == "draw" {
                out.write_all(b"P")?;
                jsr_scans::drawing::write_text(&mut out, &reason)?;
            } else if kind == jsr_engine::SOUND {
                out.write_all(&jsr_listen::unread(&reason))?;
            } else if kind != "stream" {
                out.write_all(reason.as_bytes())?;
            }
            out.flush()?;
            return Ok(jsr_engine::helper::UNREAD);
        }
    }
    #[cfg(feature = "planted")]
    jsr_engine::helper::log_helper(format_args!(
        "start {} {}",
        kind.to_string_lossy(),
        std::process::id()
    ));
    if kind == "stream" {
        return stream::helper(rest);
    }
    if kind == "draw" {
        return drawing::helper(rest);
    }
    if kind == jsr_engine::SOUND {
        return sound::helper(rest);
    }
    #[cfg(all(feature = "planted", windows))]
    if let [word, name, port] = rest
        && kind == "media"
        && word == "walls"
    {
        print!("{}", walls(text(name)?, text(port)?));
        return Ok(0);
    }
    #[cfg(windows)]
    if kind == "media" {
        return Ok(jsr_scans::playing::helper(rest));
    }
    let native_only =
        jsr_scans::container(text(kind)?) && rest.last().is_some_and(|s| s == "native-only");
    let rest = if native_only {
        &rest[..rest.len() - 1]
    } else {
        rest
    };
    let kind = extract_kind(text(kind)?)?;
    let mut bounds = Bounds::default();
    for pair in rest {
        bounds.set(text(pair)?)?;
    }
    // Start before reading stdin or invoking a reader: even an endless input ends itself.
    let ms = bounds.ms;
    reader_rights::spawn_watchdog(move || {
        std::thread::sleep(Duration::from_millis(ms));
        std::process::exit(124);
    })?;
    #[cfg(feature = "planted")]
    if kind == jsr_extract::Kind::Text {
        match std::env::var("JSR_FRESH_FAULT").as_deref() {
            Ok("crash") => return Ok(70),
            Ok("hang") => stall(),
            Ok("unread") => {
                std::io::stdout().lock().write_all(b"planted unread")?;
                return Ok(jsr_engine::helper::UNREAD);
            }
            _ => {}
        }
    }
    ALLOCATOR
        .set_limit(bounds.memory_bytes)
        .map_err(|_| usage("memory bound below current use"))?;
    let input = jsr_sys::stdin_file()?;
    if let Err(why) = reader_rights::enter(Some(&input)) {
        // This is a machine condition, not a document failure or an empty reading.
        if jsr_engine::plant("reader-policy-drops-refusal") {
            return Ok(70);
        }
        std::io::stdout().lock().write_all(why.message.as_bytes())?;
        return Ok(jsr_engine::helper::UNREAD);
    }
    let extract = if native_only {
        jsr_extract::extract_native_file
    } else {
        jsr_extract::extract_file
    };
    let a = match reading_answer(extract(input, kind, &extract_limits(&bounds))) {
        Ok(a) => a,
        Err(reason) => {
            std::io::stdout()
                .lock()
                .write_all(reason.trim_start_matches("io: ").as_bytes())?;
            return Ok(jsr_engine::helper::UNREAD);
        }
    };
    std::io::stdout().lock().write_all(&a.wire()?)?;
    Ok(0)
}

fn extract_limits(bounds: &Bounds) -> jsr_extract::Limits {
    jsr_extract::Limits {
        max_input_bytes: bounds.file_bytes,
        max_chars: bounds.chars,
        time: Duration::from_secs(365 * 24 * 3600),
    }
}

fn reading_answer(
    result: std::result::Result<jsr_extract::Extracted, jsr_extract::Failure>,
) -> std::result::Result<Answer, String> {
    match result {
        Err(f) if f.reason.contains("out of memory") => Ok(Answer::failed("over memory-bytes")),
        // Unread input is a circumstance, with its reason outside the record parts.
        Err(f) if f.reason.starts_with("io: ") => Err(f.reason),
        result => Ok(answer(result)),
    }
}

#[cfg(feature = "planted")]
fn stall() -> ! {
    loop {
        std::thread::park();
    }
}

fn read_paths() -> Result<()> {
    let mut out = std::io::stdout().lock();
    let bounds = Bounds::default();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let path = line.trim();
        if path.is_empty() {
            continue;
        }
        let t = Instant::now();
        let read_kind = std::cell::Cell::new(jsr_extract::Kind::of(Path::new(path)));
        // A person supplying paths receives the same protection as ordinary indexing.
        // --through-helper remains a compatible spelling; there is no unrestricted retry.
        let a = {
            let read = || -> Result<Answer> {
                let kind = jsr_extract::Kind::of(Path::new(path))
                    .ok_or_else(|| usage("not a served file type"))?;
                let mut file = File::open(path)?;
                let kind = if jsr_engine::plant("read-path-by-name-only") {
                    kind
                } else {
                    jsr_extract::by_content(kind, &mut file)?
                };
                read_kind.set(Some(kind));
                let cmd = vec![std::env::current_exe()?.into_os_string(), "helper".into()];
                match jsr_engine::helper::run(&mut file, kind_name(kind), &cmd, &bounds)? {
                    HelperResult::Answer(a) => Ok(a),
                    HelperResult::Unread(reason) => Err(usage(&format!("io: {reason}"))),
                    HelperResult::Died => Ok(Answer::failed("died")),
                    HelperResult::Timeout => Err(usage("time bound")),
                }
            };
            match read() {
                Ok(a) => a,
                Err(e) => Answer::failed(&format!("failed {}", e.message)),
            }
        };
        let outcome = a.outcome()?;
        let record = if let Some(reason) = outcome.strip_prefix("failed ") {
            Obj::new()
                .str("file", path)
                .str("status", "FAILED")
                .str("error", reason)
                .num("ms", t.elapsed().as_secs_f64() * 1000.0)
        } else {
            let notes = a.string("notes")?.unwrap_or("");
            let warnings: Vec<_> = notes.lines().filter(|s| !s.is_empty()).collect();
            let text = a.string("text")?.unwrap_or("");
            Obj::new()
                .str("file", path)
                .str(
                    "status",
                    if outcome.starts_with("cut ") {
                        "SUCCESS_CUT"
                    } else if outcome == "no-text" {
                        "SUCCESS_EMPTY"
                    } else if outcome == "full" {
                        "SUCCESS_FULL"
                    } else {
                        "FAILED"
                    },
                )
                .str("content", text)
                .opt_str("title", a.title()?)
                .opt_str("author", a.string("field-author")?)
                .bool("truncated", outcome.starts_with("cut "))
                .strs("warnings", warnings)
                .num("ms", t.elapsed().as_secs_f64() * 1000.0)
        };
        writeln!(
            out,
            "{}",
            record
                .str("outcome", outcome)
                .str("marks", a.string("marks")?.unwrap_or(""))
                .str(
                    "maker",
                    &read_kind.get().map(|k| k.maker()).unwrap_or_default()
                )
                .finish()
        )?;
    }
    Ok(())
}
