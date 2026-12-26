use super::arranged::{self, Arranged};
use super::{files, gathered, output};
use jsr_api::{ErrorKind, Name, ReadRequest, Request, SearchError, SearchSession, Window};
use jsr_engine::{MeaningOptions, plant};
use serde::Deserialize;
use serde_json::{Value, json};

const SEARCH: &str = "Find files and cited lines. Try a short question with distinctive words and n=3 (1 to 50, default 10). A hit can match just one word or only a name. On the first page, files only a file or folder name matches follow the hits, by folder. Word counts cover indexed text in the hits, in any order. Check coverage before concluding absence. If citations miss the answer, use read with the hit's folder, path, version and a literal find or nearby lines. Mode is words, meaning or both. Use exact only for meaning. Filter by in or in_hex (recorded folder or path), kinds or UTC dates changed_from and changed_to (YYYY-MM-DD). Order is relevance, newest or oldest. For more, repeat with next from, at and the returned mode. Office citations flag known hidden text.";
const READ: &str = r#"Read one file's stored text. Copy folder, path (or their _hex forms) and version from a hit. For a literal fragment, even inside a number, use lines={"find":"9473"} (case-sensitive, one line, up to 128 characters). Returns matching line count and numbered lines, with excerpts for long lines. Continue with the same version and find, adding from_line inside lines. For context use around (line number) or lines="A:B" (1-based), optionally from_byte into the first line. Office text hidden in normal view is flagged when known. PDFs are not checked for hidden text. For a mailbox (kind=mbox), mail=<number> reads that one mail, and mails_matching="<question>" lists up to 20 mails holding its words best, each with subject, sender, day and lines. The code of a file (file= of a hit, or a row of gather) can stand for folder and path in file. To look into several, give all codes at once in files: the beginning of each comes in one answer."#;
const GATHER: &str = "Every file that names someone or something, in one list, for collecting all of a client, project, person, journey or topic. Prefer it to repeated searches. Give all ways it is written in names: full name, short form, contact person, project number, mail domain. Returns one row for each file: code, the file's own day (letter, mail, meeting or invoice date; ? marks a guess), path, title and the line that names it, in day order. Copies are named with their file; mails of a mailbox have rows of their own (code#number). Then come ties: what else stands in these files and hardly elsewhere, such as a project number or short form, with the files that hold only those; no further call is needed for them. If you gather for further names, give all earlier ones in known. For more files than fit, ask for one year or month at a time with day_from and day_to (YYYY, YYYY-MM or YYYY-MM-DD, by the files' own days); without names it lists everything of those days, of the given kinds (such as [\"picture\"]) or in the folder. Judge the rows: a similar name can be someone else, and a file that names them only in its path may lie in the wrong folder; its first words are shown then. The rows are made for judging, so use read only where one leaves a real doubt, with the codes of all of those in one call as files. To hand the result to the person, use show.";
const SHOW: &str = r##"Put files in front of the person: makes a Space in JustSearch, their window for files, with one card for each file, in the order of the files' days under a heading for each period. This is how to organize, sort or collect files for someone; nothing on the disk is moved or changed. If they ask for something in JustSearch, such as an overview of a project, it is not done until this is called; an answer in the chat alone is not in JustSearch. After gather, give names again (or, for everything of some days or kinds, only these) to take every row it listed for them. Add to names each tie that is theirs, such as their project number, to take its files too. Put codes of files that belong to someone else in without. files is only for what names don't bring or what you correct, each "code", "code | YYYY-MM-DD" or "code | YYYY-MM-DD | what it is in a few words"; leave the day empty when the listed one is right or there is none, and never make one up; a path may stand for the code. Give a short note wherever the file's name does not say what it is. "code p7" opens at page 7. A Space holds 200 cards: for more, make one for each year with day_from and day_to. by sets the periods: date (chosen to fit), month, quarter or year. For headings of your own instead, leave by out and put "# Heading" before its files. To add to a Space an assistant made, today or earlier, to correct it or to take something out, never write it all again: give its title, change true and only what differs, in files what to add or say otherwise (or names and days, such as the next year), in without what to take out. To a Space the person changed or made themselves, by its exact title, you can only add files this way: they stand under a heading of their own and nothing else in it changes. What someone calls their Space or area in JustSearch is one of these: asked what is in it, list it with its title and change true alone, and answer from that."##;
const STATE: &str = "Show what is indexed and the state of background work. Takes no arguments. Returns folder status, file and work counts, recent runs and schedule state in plain text.";

#[derive(Clone, Copy)]
pub(super) enum Tool {
    Search,
    Read,
    Gather,
    Show,
    State,
}

/// In the order an assistant sees them.
const TOOLS: [Tool; 5] = [
    Tool::Search,
    Tool::Read,
    Tool::Gather,
    Tool::Show,
    Tool::State,
];

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::Read => "read",
            Self::Gather => "gather",
            Self::Show => "show",
            Self::State => "state",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        TOOLS.into_iter().find(|tool| tool.name() == name)
    }

    fn description(self) -> &'static str {
        match self {
            Self::Search => SEARCH,
            Self::Read => READ,
            Self::Gather => GATHER,
            Self::Show => SHOW,
            Self::State => STATE,
        }
    }

    fn schema(self) -> Value {
        let day = json!({"type": "string", "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$"});
        // The files' own days, not when they were changed.
        let part = json!({"type": "string", "pattern": "^[0-9]{4}(-[0-9]{2}(-[0-9]{2})?)?$"});
        let mut input = json!({"type": "object", "additionalProperties": false});
        input["properties"] = match self {
            Self::Search => {
                input["required"] = json!(["question"]);
                json!({
                    "question": {"type": "string"},
                    "mode": {"enum": ["words", "meaning", "both"]},
                    "exact": {"type": "boolean"},
                    "in": {"type": "string"},
                    "in_hex": {"type": "string"},
                    "kinds": {"type": "array", "items": {"type": "string"}},
                    "changed_from": day, "changed_to": day,
                    "order": {"enum": ["relevance", "newest", "oldest"]},
                    "n": {"type": "integer", "minimum": 1, "maximum": 50, "default": 10},
                    "from": {"type": "integer", "minimum": 0, "maximum": 10000},
                    "at": {"type": "string"},
                })
            }
            Self::Read => {
                input["allOf"] = json!([
                    {"oneOf": [{"required": ["folder"]}, {"required": ["folder_hex"]}, {"required": ["file"]}, {"required": ["files"]}]},
                    {"oneOf": [{"required": ["path"]}, {"required": ["path_hex"]}, {"required": ["file"]}, {"required": ["files"]}]},
                    {"not": {"required": ["around", "lines"]}},
                    {"not": {"required": ["from_byte", "lines"], "properties": {"lines": {"type": "object"}}}},
                ]);
                json!({
                    "file": {"type": "string", "minLength": 1, "description": "code of the file, in place of folder and path"},
                    "files": {"type": "array", "minItems": 1, "maxItems": files::GLANCES, "items": {"type": "string", "minLength": 1}, "description": "codes, alone: the beginning of each file"},
                    "folder": {"type": "string", "minLength": 1},
                    "folder_hex": {"type": "string", "minLength": 2},
                    "path": {"type": "string", "minLength": 1},
                    "path_hex": {"type": "string", "minLength": 2},
                    "version": {"type": "string", "minLength": 1},
                    "around": {"type": "integer", "minimum": 1},
                    "lines": {"oneOf": [
                        {"type": "string", "pattern": "^[0-9]+:[0-9]+$"},
                        {"type": "object", "additionalProperties": false, "required": ["find"],
                         "properties": {
                             "find": {"type": "string", "minLength": 1, "maxLength": 128, "pattern": r"^[^\r\n]+$"},
                             "from_line": {"type": "integer", "minimum": 1},
                         }},
                    ]},
                    "from_byte": {"type": "integer", "minimum": 0},
                    "mail": {"type": "integer", "minimum": 1},
                    "mails_matching": {"type": "string", "minLength": 1, "maxLength": 512},
                })
            }
            Self::Gather => {
                json!({
                    "names": {"type": "array", "minItems": 1, "maxItems": jsr_api::gather::NAMES,
                        "items": {"type": "string", "minLength": 1, "maxLength": jsr_api::gather::NAME}},
                    "known": {"type": "array", "maxItems": jsr_api::gather::KNOWN + jsr_api::gather::KNOWN_CODES,
                        "items": {"type": "string", "minLength": 1, "maxLength": jsr_api::gather::NAME},
                        "description": "all names of your earlier gather calls, or codes: what they listed comes as bare codes, only new files as rows"},
                    "in": {"type": "string"},
                    "in_hex": {"type": "string"},
                    "kinds": {"type": "array", "items": {"type": "string"}},
                    "day_from": part, "day_to": part,
                })
            }
            Self::Show => {
                input["required"] = json!(["title"]);
                let codes = |most| json!({"type": "array", "maxItems": most, "items": {"type": "string", "minLength": 1}});
                json!({
                    "title": {"type": "string", "minLength": 1, "maxLength": 80, "description": "what the person calls it, such as the client's name"},
                    "names": {"type": "array", "maxItems": jsr_api::gather::NAMES,
                        "items": {"type": "string", "minLength": 1, "maxLength": jsr_api::gather::NAME}},
                    "in": {"type": "string"},
                    "in_hex": {"type": "string"},
                    "kinds": {"type": "array", "items": {"type": "string"}},
                    "day_from": part, "day_to": part,
                    "without": codes(400),
                    "files": codes(400),
                    "by": {"enum": ["date", "month", "quarter", "year"]},
                    "change": {"type": "boolean", "description": "true: correct the Space of this title that an assistant made, now or in an earlier conversation, giving only what differs"},
                })
            }
            Self::State => json!({}),
        };
        input
    }
}

pub(super) fn schemas() -> [Value; TOOLS.len()] {
    TOOLS.map(|tool| {
        let mut entry = json!({
            "name": tool.name(), "description": tool.description(), "inputSchema": tool.schema(),
            // `show` writes only what JustSearch itself keeps, and never over the person's own.
            "annotations": {"readOnlyHint": !matches!(tool, Tool::Show), "destructiveHint": false, "openWorldHint": false},
        });
        if matches!(tool, Tool::Read)
            && plant("mcp-unmarked-tool")
            && let Some(entry) = entry.as_object_mut()
        {
            entry.remove("annotations");
        }
        entry
    })
}

pub(super) struct Tools {
    session: SearchSession,
    /// What the assistant calls itself.
    pub(super) client: String,
    /// The few incomplete files of one index snapshot, named once for its searches.
    named_gaps: Option<(String, Vec<String>)>,
    /// Names whose files were counted and not listed: later they are not known for that.
    counted: Vec<String>,
    /// The Spaces of this conversation.
    arranged: Arranged,
}

impl Tools {
    pub(super) fn new() -> Self {
        Self {
            session: SearchSession::with_starting_model(MeaningOptions::default()),
            client: String::new(),
            named_gaps: None,
            counted: Vec::new(),
            arranged: Arranged::default(),
        }
    }

    pub(super) fn call(&mut self, tool: Tool, arguments: Option<&Value>) -> (String, bool) {
        if let Err(error) = crate::personal::mine()
            && error.kind == jsr_engine::Kind::AnotherForm
        {
            return (
                output::error(
                    &format!(
                        "{} Start the assistant's search connection again.",
                        error.message
                    ),
                    None,
                ),
                true,
            );
        }
        let empty = json!({});
        let arguments = arguments.unwrap_or(&empty);
        let result = if arguments
            .as_object()
            .is_some_and(|args| args.values().all(|value| !value.is_null()))
        {
            self.call_object(tool, arguments)
        } else {
            Err(Failure::Arguments(
                "give an arguments object with non-null values".into(),
            ))
        };
        match result {
            Ok(text) => (text, false),
            Err(Failure::Arguments(reason)) => {
                // What these two take is long and stands in the reason's way.
                let brief = matches!(tool, Tool::Gather | Tool::Show);
                let accepted = (!brief).then(|| tool.description());
                (output::error(&reason, accepted), true)
            }
            Err(Failure::Engine(reason)) => (output::error(&reason, None), true),
        }
    }

    fn call_object(&mut self, tool: Tool, args: &Value) -> Result<String, Failure> {
        match tool {
            Tool::Search => {
                let request = search_request(args)?;
                let mine = crate::personal::mine().map_err(Failure::engine)?;
                let index = mine.open_recorded().map_err(search_failure)?;
                self.session.set_programs(mine.programs());
                let answer =
                    jsr_api::search_with_word_evidence(&index, &request, &mut self.session);
                // Runner diagnostics belong off the protocol stream.
                for line in self.session.take_diagnostics() {
                    eprintln!("{line}");
                }
                let answer = answer.map_err(search_failure)?;
                let named = self.named_gaps(&index, &answer.metadata);
                Ok(output::search(&answer, named))
            }
            Tool::Read if args.get("files").is_some() => {
                let codes = files::codes(args)?;
                let index = crate::personal::mine()
                    .map_err(Failure::engine)?
                    .open_recorded()
                    .map_err(search_failure)?;
                files::glances(&index, &codes)
            }
            Tool::Read => {
                // What is wrong with the arguments is said also where there is no index yet.
                let known = args.get("file").is_none();
                let asked = known.then(|| ReadArgs::request(args)).transpose()?;
                let index = crate::personal::mine()
                    .map_err(Failure::engine)?
                    .open_recorded()
                    .map_err(search_failure)?;
                let (mut request, find, mails) = match asked {
                    Some(asked) => asked,
                    None => ReadArgs::request(&coded(&index, args)?)?,
                };
                let mut mail = None;
                if let Some(asked) = &mails {
                    let asked = match asked {
                        Mails::One(n) => jsr_engine::MailsAsked::Number(*n),
                        Mails::Matching(q) => jsr_engine::MailsAsked::Matching(q),
                    };
                    let list = jsr_api::mails(&index, &request, asked)
                        .map_err(read_failure)?
                        .ok_or_else(|| {
                            Failure::Arguments(
                                "mail and mails_matching take a mailbox (kind=mbox)".into(),
                            )
                        })?;
                    match asked {
                        jsr_engine::MailsAsked::Again(_) => {}
                        jsr_engine::MailsAsked::Matching(_) | jsr_engine::MailsAsked::Every => {
                            return Ok(output::mails(&list));
                        }
                        jsr_engine::MailsAsked::Number(n) => {
                            let entry = list.mails.into_iter().next().ok_or_else(|| {
                                Failure::Arguments(format!("this mailbox holds no mail {n}"))
                            })?;
                            request.window = Some(if plant("mail-read-with-neighbours") {
                                Window::Around(entry.lines.0)
                            } else {
                                Window::Lines(entry.lines.0, entry.lines.1)
                            });
                            mail = Some(entry);
                        }
                    }
                }
                let answer = jsr_api::read(&index, &request).map_err(read_failure)?;
                if let Some(entry) = &mail {
                    return Ok(output::mail(entry, &answer, &request));
                }
                if let Some(find) = find {
                    if answer.changed_since == Some(true) && !plant("mcp-find-stale") {
                        return Err(Failure::Engine(
                            "The stored reading changed. Search again and restart find with the new version.".into(),
                        ));
                    }
                    if let Some(text) = answer.text.as_deref().filter(|s| !s.is_empty()) {
                        return Ok(output::find(&answer, text, &find.find, find.from_line));
                    }
                }
                Ok(output::read(&answer, &request))
            }
            Tool::Gather => {
                let mut request = jsr_api::gather::GatherRequest::deserialize(args)
                    .map_err(deserialize_failure)?;
                if !plant("gather-counted-as-listed") {
                    let counted = |name: &String| self.counted.iter().any(|one| same(one, name));
                    request.known.retain(|name| !counted(name));
                }
                let mine = crate::personal::mine().map_err(Failure::engine)?;
                let index = mine.open_recorded().map_err(search_failure)?;
                let found = jsr_api::gather::gather(&index, &request).map_err(search_failure)?;
                self.counted
                    .retain(|one| !found.names.iter().any(|name| same(one, name)));
                let counted = found.wide.iter().map(|wide| wide.name.clone());
                self.counted.extend(counted);
                let there = arranged::about(mine.places(), &found.names);
                Ok(gathered::list(&found) + &gathered::there_is(&there))
            }
            Tool::Show => {
                let request =
                    jsr_api::gather::ShowRequest::deserialize(args).map_err(deserialize_failure)?;
                let mine = crate::personal::mine().map_err(Failure::engine)?;
                let index = mine.open_recorded().map_err(search_failure)?;
                self.arranged
                    .show(mine.places(), &index, &request, &self.client)
            }
            Tool::State => {
                if args.as_object().is_some_and(|args| !args.is_empty()) {
                    return Err(Failure::Arguments("state takes no arguments".into()));
                }
                let mine = crate::personal::mine().map_err(Failure::engine)?;
                #[cfg(feature = "planted")]
                if plant("mcp-writes-file") {
                    std::fs::write(mine.places().settings.join("mcp-write"), b"planted")
                        .map_err(Failure::engine)?;
                }
                Ok(output::state(&mine.state()))
            }
        }
    }
}

impl Tools {
    /// Name the files behind "other incomplete" when there are only a few, so an assistant
    /// can tell which file lacks what. Named once per index snapshot; nothing on failure.
    fn named_gaps(&mut self, index: &jsr_api::SearchIndex, meta: &jsr_api::Metadata) -> &[String] {
        let other = output::other_gaps(&meta.not_covered);
        if other == 0 || other > output::NAMED_GAPS {
            return &[];
        }
        if self
            .named_gaps
            .as_ref()
            .is_none_or(|(at, _)| at != &meta.at)
        {
            let mut places = Vec::new();
            let _ = index.index().visit_places(|folder, path, place| {
                if !output::counted(&place.outcome) {
                    places.push((folder.path.clone(), path, place.outcome));
                }
            });
            let named = places
                .into_iter()
                .map(|(folder, path, outcome)| {
                    let request = ReadRequest::new(
                        Some(Name::Bytes(folder.clone())),
                        Name::Bytes(path.clone()),
                    );
                    let mails = jsr_api::read(index, &request)
                        .ok()
                        .and_then(|reading| reading.mails_from);
                    output::gap(&folder, &path, &outcome, mails.as_ref())
                })
                .collect();
            self.named_gaps = Some((meta.at.clone(), named));
        }
        self.named_gaps.as_ref().map_or(&[], |(_, named)| named)
    }
}

pub(super) enum Failure {
    Arguments(String),
    Engine(String),
}

impl Failure {
    pub(super) fn engine(error: impl std::fmt::Display) -> Self {
        Self::Engine(error.to_string())
    }
}

pub(super) fn search_failure(error: SearchError) -> Failure {
    match error {
        SearchError::Index(error) if error.kind == jsr_engine::Kind::Usage => {
            // The shared validator also serves the CLI. Keep its flag names out of MCP.
            if plant("mcp-cli-argument-error") {
                return Failure::Arguments(error.to_string());
            }
            let reason = match error.message.as_str() {
                "--exact requires --meaning" => "exact requires mode to be meaning",
                "invalid --from" => "from takes an integer from 0 to 10000",
                "--from above 0 requires --at and an explicit mode" => {
                    "from above 0 requires at and an explicit mode"
                }
                "use --in or --in-hex" => "use in or in_hex",
                "--in-hex takes hexadecimal path bytes" => "in_hex takes hexadecimal path bytes",
                "--order takes relevance, newest or oldest" => {
                    "order takes relevance, newest or oldest"
                }
                message if message.starts_with("--changed-from ") => {
                    "changed_from takes a UTC day YYYY-MM-DD"
                }
                message if message.starts_with("--changed-to ") => {
                    "changed_to takes a UTC day YYYY-MM-DD"
                }
                message if message.starts_with("unknown kind ") => {
                    return Failure::Arguments(format!("kinds contains an {message}"));
                }
                message
                    if let Some(folders) =
                        message.strip_prefix("path is inside no recorded folder; ") =>
                {
                    return Failure::Arguments(format!(
                        "give in or in_hex for a recorded folder or a path inside one. The index has these {folders}"
                    ));
                }
                _ => return Failure::Arguments(error.message),
            };
            Failure::Arguments(reason.into())
        }
        SearchError::Restart(message) => {
            let reason = if plant("mcp-restart-loses-reason") {
                "index changed"
            } else {
                message
                    .strip_suffix("; ask again from the start")
                    .unwrap_or(&message)
            };
            Failure::Arguments(format!(
                "{reason}. Ask again from the start with from set to 0 and omit at"
            ))
        }
        error => Failure::engine(error),
    }
}

pub(super) fn read_failure(error: jsr_api::Error) -> Failure {
    if error.kind != ErrorKind::Usage {
        return Failure::engine(error);
    }
    let message = error.message;
    Failure::Arguments(match message.strip_prefix("--from-byte ") {
        Some(reason) => format!("from_byte {reason}"),
        None => message,
    })
}

fn deserialize_failure(error: serde_json::Error) -> Failure {
    let message = error.to_string();
    Failure::Arguments(if message.starts_with("unknown field ") {
        "use only the arguments listed above".into()
    } else {
        message
    })
}

fn search_request(args: &Value) -> Result<Request, Failure> {
    let mut request = Request::deserialize(args).map_err(deserialize_failure)?;
    // As `jsr search --all`: other spellings and one clear correction, said
    // in the answer. Quoted questions stay literal.
    request.spellings = !plant("mcp-searches-as-typed");
    // Newest or oldest first keeps the files holding every word ahead.
    request.all_words_first = true;
    if !(1..=50).contains(&request.n) {
        return Err(Failure::Arguments("n takes a number from 1 to 50".into()));
    }
    for (name, day) in [
        ("changed_from", &request.changed_from),
        ("changed_to", &request.changed_to),
    ] {
        if day.as_ref().is_some_and(|day| day.len() != 10) {
            return Err(Failure::Arguments(format!(
                "{name} takes a UTC day YYYY-MM-DD"
            )));
        }
    }
    if let Some(path) = &request.in_hex {
        name(None, Some(path), "in")?;
    }
    if request
        .inside
        .as_ref()
        .is_some_and(|path| path.is_empty() || path.contains('\0'))
    {
        return Err(Failure::Arguments(
            "in takes a recorded folder or path".into(),
        ));
    }
    request.validate().map_err(search_failure)?;
    Ok(request)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    folder: Option<String>,
    folder_hex: Option<String>,
    path: Option<String>,
    path_hex: Option<String>,
    version: Option<String>,
    around: Option<usize>,
    lines: Option<Value>,
    from_byte: Option<usize>,
    mail: Option<u64>,
    mails_matching: Option<String>,
}

/// Whether two names are one, however they are cased and spaced.
pub(super) fn same(a: &str, b: &str) -> bool {
    let words = |name: &str| name.to_lowercase().split_whitespace().collect::<String>();
    words(a) == words(b)
}

/// `file`, the code of a row of `gather`, as the folder, path and mail it stands for.
fn coded(index: &jsr_api::SearchIndex, args: &Value) -> Result<Value, Failure> {
    let mut args = args.clone();
    let Some(file) = args.as_object_mut().and_then(|args| args.remove("file")) else {
        return Ok(args);
    };
    let given = ["folder", "folder_hex", "path", "path_hex"];
    if given.iter().any(|field| args.get(field).is_some()) {
        return Err(Failure::Arguments("use file or folder and path".into()));
    }
    let file = file
        .as_str()
        .ok_or_else(|| Failure::Arguments("file takes the code of a row of gather".into()))?;
    let wanted = [file.to_owned()];
    let place = files::places(index, &wanted)?.remove(0);
    args["folder_hex"] = json!(jsr_engine::hex(&place.folder));
    args["path_hex"] = json!(jsr_engine::hex(&place.path));
    if let Some(mail) = place.mail
        && ["mail", "lines", "around", "from_byte", "mails_matching"]
            .iter()
            .all(|field| args.get(field).is_none())
    {
        args["mail"] = json!(mail);
    }
    Ok(args)
}

/// A mailbox's mails asked for in read.
enum Mails {
    One(u64),
    Matching(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Find {
    find: String,
    #[serde(default = "first_line")]
    from_line: usize,
}

fn first_line() -> usize {
    1
}

impl ReadArgs {
    fn request(args: &Value) -> Result<(ReadRequest, Option<Find>, Option<Mails>), Failure> {
        let args = Self::deserialize(args).map_err(deserialize_failure)?;
        let mails = match (args.mail, args.mails_matching.as_deref()) {
            (Some(_), Some(_)) => {
                return Err(Failure::Arguments("use mail or mails_matching".into()));
            }
            (Some(0), None) => {
                return Err(Failure::Arguments(
                    "mail takes a mail's number, from 1".into(),
                ));
            }
            (Some(n), None) => Some(Mails::One(n)),
            (None, Some(q)) if q.trim().is_empty() || q.chars().count() > 512 => {
                return Err(Failure::Arguments(
                    "mails_matching takes a question of 1 to 512 characters".into(),
                ));
            }
            (None, Some(q)) => Some(Mails::Matching(q.to_owned())),
            (None, None) => None,
        };
        if mails.is_some()
            && (args.around.is_some() || args.lines.is_some() || args.from_byte.is_some())
        {
            return Err(Failure::Arguments(
                "mail and mails_matching take no around, lines or from_byte".into(),
            ));
        }
        let path = name(args.path.as_deref(), args.path_hex.as_deref(), "path")?;
        jsr_api::inside_path(&path).map_err(|_| {
            let field = if args.path_hex.is_some() {
                "path_hex"
            } else {
                "path"
            };
            Failure::Arguments(format!("give {field} for a path inside the folder"))
        })?;
        let folder = name(args.folder.as_deref(), args.folder_hex.as_deref(), "folder")?;
        let mut find = None;
        let window = match (args.around, args.lines.as_ref()) {
            (Some(line), None) if line > 0 => Some(Window::Around(line)),
            (Some(_), None) => {
                return Err(Failure::Arguments(
                    "around takes a positive line number".into(),
                ));
            }
            (None, Some(Value::String(range))) => {
                let window = range.split_once(':').and_then(|(start, end)| {
                    let start = crate::text::positive(start)?;
                    let end = crate::text::positive(end)?;
                    (start <= end).then_some(Window::Lines(start, end))
                });
                Some(window.ok_or_else(|| {
                    Failure::Arguments("lines takes a 1-based range A:B with A <= B".into())
                })?)
            }
            (None, Some(value)) => {
                if args.from_byte.is_some() {
                    return Err(Failure::Arguments(
                        "from_byte cannot be used with find".into(),
                    ));
                }
                let filter = Find::deserialize(value).map_err(|_| {
                    Failure::Arguments(
                        "lines takes a range or an object with find and optional from_line".into(),
                    )
                })?;
                if !value.is_object()
                    || filter.find.is_empty()
                    || filter.find.contains(['\n', '\r'])
                    || filter.find.chars().count() > 128
                {
                    return Err(Failure::Arguments(
                        "find takes 1 to 128 characters on one line".into(),
                    ));
                }
                if filter.from_line == 0 || (filter.from_line > 1 && args.version.is_none()) {
                    return Err(Failure::Arguments(
                        "from_line starts at 1. To continue, supply the version from the last read"
                            .into(),
                    ));
                }
                find = Some(filter);
                None
            }
            (Some(_), Some(_)) => return Err(Failure::Arguments("use around or lines".into())),
            (None, None) => None,
        };
        if args.version.as_deref() == Some("") {
            return Err(Failure::Arguments("version takes a hit's version".into()));
        }
        Ok((
            ReadRequest {
                folder: Some(folder),
                path,
                window,
                from_byte: args.from_byte.unwrap_or_default(),
                version: args.version,
            },
            find,
            mails,
        ))
    }
}

fn name(text: Option<&str>, hex: Option<&str>, field: &str) -> Result<Name, Failure> {
    match (text, hex) {
        (Some(text), None) if !text.is_empty() && !text.contains('\0') => {
            Ok(Name::Text(text.into()))
        }
        (None, Some(hex)) if !hex.is_empty() => {
            if let Ok(Name::Bytes(bytes)) = Name::from_hex(hex)
                && !bytes.contains(&0)
            {
                return Ok(Name::Bytes(bytes));
            }
            Err(Failure::Arguments(format!(
                "{field}_hex takes hexadecimal path bytes"
            )))
        }
        _ => Err(Failure::Arguments(format!(
            "give one of {field} (text) or {field}_hex (hexadecimal bytes)"
        ))),
    }
}
