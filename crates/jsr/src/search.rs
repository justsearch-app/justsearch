use crate::{SEARCH_USAGE, help, text, usage};
use jsr_api::{
    Answer, DiscoveryHit, DiscoveryPage, ErrorKind, Mode, Request, SearchError, SearchIndex,
    SearchSession, search,
};
use jsr_engine::{Kind, MeaningOptions, Result, json::Obj, plant};
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
    path::Path,
    time::Instant,
};

pub(crate) fn command(args: &[OsString]) -> Result<u8> {
    let batch = matches!(args, [_, query, ..] if query == "-")
        && !args.iter().any(|arg| arg == "--help" || arg == "-h");
    match command_in(args) {
        // The batch form answers in its own form, also when it cannot start (W9).
        Err(error) if batch => {
            let error = jsr_api::Error::from(error);
            if !crate::personal::newer_refusal(&error) {
                eprintln!("jsr: {}", error.message);
            }
            let mut out = io::stdout().lock();
            let _ = writeln!(out, "{}", error.json()).and_then(|()| out.flush());
            Ok(error.kind.exit())
        }
        result => result,
    }
}

fn command_in(args: &[OsString]) -> Result<u8> {
    let [dir, query, rest @ ..] = args else {
        return Err(usage(SEARCH_USAGE));
    };
    let mut request = Request::new(text(query)?);
    let mut json = false;
    let mut all = false;
    let mut locations = false;
    let mut session = SearchSession::default();
    let mut args = rest.iter();
    while let Some(a) = args.next() {
        if dir == "mine" && crate::personal::model_path(a) {
            return Err(usage(crate::personal::MODEL_USAGE));
        }
        let a = text(a)?;
        match a {
            "--help" | "-h" => return help("search"),
            "--json" => json = true,
            "--all" => {
                all = true;
                request.spellings = true;
            }
            "--related" => {
                request.related = true;
                all = true;
                request.spellings = true;
            }
            "--locations" => {
                locations = true;
                all = true;
            }
            "--words" | "--meaning" | "--both" => {
                let mode = match a {
                    "--words" => Mode::Words,
                    "--meaning" => Mode::Meaning,
                    _ => Mode::Both,
                };
                if request.mode.is_some_and(|asked| asked != mode) {
                    return Err(usage("choose one of --words, --meaning or --both"));
                }
                request.mode = Some(mode);
            }
            "--exact" => request.exact = true,
            "--without-folder" => {
                if request.without_folder.is_some() {
                    return Err(usage("--without-folder takes a single directory"));
                }
                request.without_folder = Some(
                    args.next()
                        .ok_or_else(|| usage("missing --without-folder value"))?
                        .into(),
                );
            }
            "-n" => {
                request.n = number(args.next(), "missing limit", "invalid limit")?;
            }
            "--from" => {
                request.from = number(args.next(), "missing --from", "invalid --from")?;
            }
            "--meaning-model" | "--runtime" | "--meaning-runner" | "--meaning-threads" => {
                let result = session.set_meaning(a.as_ref(), args.next().map(OsString::as_os_str));
                if !plant("meaning-usage-becomes-fallback") {
                    result?;
                }
            }
            "--at" | "--in" | "--in-hex" | "--kind" | "--changed-from" | "--changed-to"
            | "--order" | "--without-word" => {
                let value = text(
                    args.next()
                        .ok_or_else(|| usage(&format!("missing {a} value")))?,
                )?
                .to_owned();
                match a {
                    "--at" => request.at = Some(value),
                    "--in" => request.inside = Some(value),
                    "--without-word" => {
                        if request.without_word.replace(value).is_some() {
                            return Err(usage("choose one --without-word value"));
                        }
                    }
                    "--in-hex" => request.in_hex = Some(value),
                    "--kind" => request.kinds.push(value),
                    "--changed-from" => request.changed_from = Some(value),
                    "--changed-to" => request.changed_to = Some(value),
                    _ => request.order = Some(value),
                }
            }
            _ => return Err(usage("unknown search option")),
        }
    }

    if all && (request.exact || request.order.as_deref().is_some_and(|o| o != "relevance")) {
        return Err(usage("--all requires relevance order without --exact"));
    }
    let path = Path::new(dir);
    // The model program is the one beside this program (W1b).
    session.set_programs(&crate::personal::own_folder()?);
    // Machine clients have a fixed content-hit contract. They opt in to
    // mixed results. A person typing an ordinary relevance query gets both.
    let mixed = all
        || (!json
            && request.question != "-"
            && request.mode.is_none()
            && request.order.as_deref().is_none_or(|o| o == "relevance"));
    let result = run(path, &mut request, &mut session, json, mixed, locations);
    let diagnostics = session.close();
    if !matches!(result, Err(SearchError::Restart(_))) {
        for line in diagnostics {
            eprintln!("{line}");
        }
    }
    match result {
        Ok(code) => Ok(code),
        Err(SearchError::Restart(message)) => {
            eprintln!("jsr: {message}");
            Ok(6)
        }
        Err(SearchError::Index(error)) => Err(error),
    }
}

pub(super) fn number(arg: Option<&OsString>, missing: &str, invalid: &str) -> Result<usize> {
    let value = text(arg.ok_or_else(|| usage(missing))?)?;
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(usage(invalid));
    }
    value.parse().map_err(|_| usage(invalid))
}

fn run(
    dir: &Path,
    request: &mut Request,
    session: &mut SearchSession,
    json: bool,
    mixed: bool,
    locations: bool,
) -> std::result::Result<u8, SearchError> {
    request.validate()?;
    let open = || {
        if dir.as_os_str() == "mine" {
            crate::personal::mine()?.open()
        } else {
            SearchIndex::open(dir)
        }
    };
    let index = match open() {
        Err(SearchError::Index(e))
            if (e.kind == Kind::Damaged && plant("meaning-damage-becomes-fallback"))
                || (e.kind == Kind::AnotherForm && plant("meaning-form-becomes-fallback")) =>
        {
            eprintln!("meaning search not available: {e}; answered by words");
            return Ok(0);
        }
        result => result?,
    };
    let index = if mixed {
        index
    } else {
        index.without_source_maps()
    };
    let discovery = index.discovery();
    let discover = |request: &Request, session: &mut SearchSession| {
        if locations {
            discovery.locations(request, session)
        } else {
            discovery.search(request, session)
        }
    };
    let mut out = io::stdout().lock();
    if request.question == "-" {
        let mut buffered;
        let out: &mut dyn Write = if plant("meaning-batch-reads-before-flush") {
            buffered = io::BufWriter::new(&mut out);
            &mut buffered
        } else {
            &mut out
        };
        let mut status = 0;
        let mut input = io::stdin().lock();
        loop {
            let mut question = Vec::new();
            match input.read_until(b'\n', &mut question) {
                Ok(0) => break,
                Ok(_) => {}
                Err(error) => {
                    // The batch ends here: its error is the last line.
                    let error = jsr_api::Error::from(error);
                    writeln!(out, "{}", error.json())
                        .and_then(|()| out.flush())
                        .map_err(jsr_engine::Error::from)?;
                    return Ok(error.kind.exit());
                }
            }
            if question.last() == Some(&b'\n') {
                question.pop();
                if question.last() == Some(&b'\r') {
                    question.pop();
                }
            }
            let started = Instant::now();
            let line = match String::from_utf8(question) {
                Ok(question) => {
                    request.question = question;
                    let latest = if plant("meaning-repins-between-questions") {
                        Some(open()?)
                    } else {
                        None
                    };
                    let result = if mixed {
                        discover(request, session).map(|page| page.json(&request.question))
                    } else {
                        search(latest.as_ref().unwrap_or(&index), request, session).map(|answer| {
                            answer.batch_json(
                                &request.question,
                                Some(started.elapsed().as_secs_f64() * 1000.0),
                            )
                        })
                    };
                    match result {
                        Ok(line) => line,
                        Err(error) => question_error(
                            Obj::new().str("query", &request.question),
                            &error.into(),
                            &mut status,
                        ),
                    }
                }
                Err(error) => question_error(
                    Obj::new().str("query_hex", &jsr_engine::hex(error.as_bytes())),
                    &jsr_api::Error::new(ErrorKind::Failed, "the question is not text"),
                    &mut status,
                ),
            };
            let written = writeln!(out, "{line}").and_then(|()| {
                if plant("meaning-batch-reads-before-flush") {
                    Ok(())
                } else {
                    out.flush()
                }
            });
            if let Err(error) = written {
                if error.kind() == io::ErrorKind::BrokenPipe {
                    if plant("meaning-continues-on-broken-pipe") {
                        continue;
                    }
                    break;
                }
                return Err(jsr_engine::Error::from(error).into());
            }
            for line in session.take_diagnostics() {
                eprintln!("{line}");
            }
            if status != 0 && plant("batch-ends-at-question-error") {
                break;
            }
        }
        return Ok(status);
    }
    let page;
    let answer;
    let (meta, details) = if mixed {
        page = discover(request, session)?;
        if json {
            writeln!(out, "{}", page.json(&request.question)).map_err(jsr_engine::Error::from)?;
            return Ok(0);
        }
        write_discovery(&mut out, &page).map_err(jsr_engine::Error::from)?;
        if let Some(note) = page.searched_note() {
            eprintln!("{note}");
        }
        (&page.content, page.metadata(Obj::new()))
    } else {
        answer = search(&index, request, session)?;
        write_hits(&mut out, &answer, json).map_err(jsr_engine::Error::from)?;
        (&answer.metadata, answer.metadata.json_obj(Obj::new()))
    };
    if let Some(reason) = &meta.fallback
        && !lose_fallback(reason, session.meaning_options())
    {
        eprintln!("meaning search not available: {reason}; answered by words");
    }
    if !json && let Some(wait) = meta.language_wait_note() {
        eprintln!("{wait}");
    }
    if !json && let Some(wait) = meta.reader_wait_note() {
        eprintln!("{wait}");
    }
    eprintln!("{}", details.finish());
    Ok(0)
}

fn write_discovery(out: &mut dyn Write, page: &DiscoveryPage<'_>) -> io::Result<()> {
    for (result, group) in page.hits.iter().zip(&page.groups) {
        if let Some(main) = &group.representative {
            let unseen = if main.seen && main.folder_seen {
                ""
            } else {
                ", unseen"
            };
            write!(
                out,
                "[{} locations, --locations, {}{unseen}] ",
                group.copies.len() + 1,
                plain_field(&main.outcome)
            )?;
        }
        if let Some(rank) = group.similar_to {
            write!(out, "[similar text to #{rank}] ")?;
        }
        match result {
            DiscoveryHit::Reading(hit) => write_reading(out, &hit.file, Some(&hit.version))?,
            DiscoveryHit::Name(name) => {
                let unseen = if name.seen && name.folder.seen {
                    ""
                } else {
                    " (unseen)"
                };
                writeln!(
                    out,
                    "name\t{}\t{}\t{}{unseen}",
                    jsr_engine::format_path(&name.path),
                    jsr_engine::format_path(&name.folder.path),
                    plain_field(&name.outcome)
                )?;
            }
        }
    }
    // Put alternate locations after the main results so a family cannot
    // fill the first screen. The flat route lists even the largest family.
    for (i, group) in page.groups.iter().enumerate() {
        if let Some(copy) = group.copies.first() {
            let unseen = if copy.seen && copy.folder_seen {
                ""
            } else {
                " (unseen)"
            };
            writeln!(
                out,
                "copy of #{}\t{}\t{}\t{}{unseen}",
                page.from + i + 1,
                jsr_engine::format_path(&copy.path),
                jsr_engine::format_path(&copy.folder),
                plain_field(&copy.outcome)
            )?;
        }
    }
    Ok(())
}

/// One question's error line; the batch's exit status becomes that of its first error.
fn question_error(before: Obj, error: &jsr_api::Error, status: &mut u8) -> String {
    if !crate::personal::newer_refusal(error) {
        eprintln!("jsr: {}", error.message);
    }
    if *status == 0 {
        *status = error.kind.exit();
    }
    if plant("batch-error-as-hit") {
        return before
            .raw(
                "hits",
                &format!("[{}]", Obj::new().str("path", &error.message).finish()),
            )
            .finish();
    }
    error.json_obj(before).finish()
}

fn write_hits(out: &mut dyn Write, answer: &Answer, json: bool) -> io::Result<()> {
    for hit in &answer.hits {
        if json {
            writeln!(out, "{}", hit.json())?;
            continue;
        }
        write_reading(out, &hit.file, None)?;
    }
    Ok(())
}

fn write_reading(
    out: &mut dyn Write,
    hit: &jsr_engine::Hit,
    version: Option<&str>,
) -> io::Result<()> {
    let mixed = version.is_some();
    write!(
        out,
        "{:.4}\t{}\t{}",
        hit.score,
        if mixed {
            jsr_engine::format_path(&hit.path_bytes).into()
        } else {
            plain_field(&hit.path)
        },
        plain_field(hit.title.as_deref().unwrap_or(""))
    )?;
    if mixed {
        write!(out, " [{}]", jsr_engine::format_path(&hit.folder_bytes))?;
    }
    if let Some(p) = &hit.passage
        && !plant("meaning-tsv-omits-range")
    {
        write!(out, "\t{}\t{}", p.range.start, p.range.end)?;
    }
    write!(out, "\t")?;
    for (i, line) in hit.lines.iter().enumerate() {
        if i != 0 {
            write!(out, " | ")?;
        }
        write!(out, "line {}", line.line)?;
        if let Some(offset) = line.offset {
            write!(out, " (byte {offset})")?;
        }
        write!(out, " {}", plain_field(&line.text))?;
        if let Some(version) = version {
            use jsr_engine::{Location, format_path};
            if let Some(at) = line.focus
                && let Some(source) = line.sources.iter().find(|s| s.range.contains(&at))
            {
                write!(out, " [")?;
                match &source.location {
                    Location::Text => {}
                    Location::ScanLabel { label, page } => write!(
                        out,
                        "scan label {} page {page} ",
                        format_path(label.as_bytes())
                    )?,
                    Location::Page(n) => write!(out, "page {n} ")?,
                    Location::Slide(n) => write!(out, "slide {n} ")?,
                    Location::Minute(n) => write!(out, "at {} ", jsr_engine::clock(*n))?,
                    Location::Cell { sheet, cell, .. } => {
                        write!(out, "{}!{cell} ", format_path(sheet.as_bytes()))?
                    }
                    Location::Member {
                        members,
                        member_line,
                    } => {
                        for member in members {
                            write!(
                                out,
                                "#{} {} ",
                                member.entry,
                                format_path(member.name.as_bytes())
                            )?;
                        }
                        write!(out, "extracted line {member_line} ")?;
                    }
                    Location::Mail {
                        number,
                        subject,
                        from,
                        date,
                        attachment,
                        print: _,
                    } => {
                        write!(out, "mail {number} ")?;
                        for value in [Some(subject), Some(from), date.as_ref()]
                            .into_iter()
                            .flatten()
                            .filter(|s| !s.is_empty())
                        {
                            write!(out, "{} ", format_path(value.as_bytes()))?;
                        }
                        if let Some(name) = attachment {
                            write!(out, "attachment {} ", format_path(name.as_bytes()))?;
                        }
                    }
                    Location::Attachment { name } => {
                        write!(out, "attachment {} ", format_path(name.as_bytes()))?
                    }
                }
                write!(out, "--jump {}]", source.jump(version))?;
            }
        }
    }
    writeln!(out)
}

fn plain_field(field: &str) -> std::borrow::Cow<'_, str> {
    if !field.bytes().any(|b| b < 0x20) && !field.starts_with('"') {
        return field.into();
    }
    let mut quoted = String::new();
    jsr_engine::json::string(&mut quoted, field);
    quoted.into()
}

#[cfg(feature = "planted")]
fn lose_fallback(reason: &str, options: &MeaningOptions) -> bool {
    let case = match reason {
        "no model given" if options.runtime.is_none() => "neither",
        "no model given" => "runtime-only",
        "no runtime given" => "model-only",
        "model files differ from the pins" => "wrong-model",
        r if r.starts_with("runtime not loadable:") => "load-error",
        r if r.starts_with("runtime not admitted for") => "unadmitted",
        r if r.starts_with("runner not started:") => "missing-runner",
        r if r.starts_with("no passage served by") => {
            return plant("meaning-search-no-passage-fallback-lost")
                || plant("meaning-search-no-words-fallback-lost");
        }
        r if r.starts_with("model failed:") => "request-error",
        r if r.starts_with("model did not answer within") => "request-hang",
        _ => return false,
    };
    plant(&format!("meaning-search-{case}-fallback-lost"))
}

#[cfg(not(feature = "planted"))]
fn lose_fallback(_: &str, _: &MeaningOptions) -> bool {
    false
}
