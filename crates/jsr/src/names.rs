use crate::{help, search::number, text, usage};
use jsr_api::{DEFAULT_N, Error, ErrorKind, MAX_NAME_QUERY, SearchIndex};
use jsr_engine::{format_path, json::Obj};
use std::{
    ffi::OsString,
    io::{self, BufRead, Read, Write},
    path::Path,
};

pub(super) const USAGE: &str = "names <index> <clues>|- [-n N] [--from P --at A] [--json]";

pub(super) fn command(args: &[OsString]) -> jsr_engine::Result<u8> {
    match run(args) {
        Ok(code) => Ok(code),
        Err(error) => {
            eprintln!("jsr: {error}");
            if args.get(1).is_some_and(|q| q == "-") {
                let _ = writeln!(io::stdout().lock(), "{}", error.json());
            }
            Ok(error.kind.exit())
        }
    }
}

fn run(args: &[OsString]) -> Result<u8, Error> {
    let [dir, query, rest @ ..] = args else {
        return Err(usage(USAGE).into());
    };
    let query = text(query)?;
    let mut json = false;
    let mut n = DEFAULT_N;
    let mut from = 0;
    let mut at = None;
    let mut args = rest.iter();
    while let Some(option) = args.next() {
        match text(option)? {
            "--help" | "-h" => return Ok(help("names")?),
            "--json" => json = true,
            "-n" => n = number(args.next(), "missing limit", "invalid limit")?,
            "--from" => from = number(args.next(), "missing --from", "invalid --from")?,
            "--at" => at = Some(text(args.next().ok_or_else(|| usage("missing --at"))?)?),
            _ => return Err(usage(USAGE).into()),
        }
    }
    if n > 1000 || (from > 0 && at.is_none()) {
        return Err(usage("limit must be 0..1000 and --from above 0 requires --at").into());
    }

    let index = if dir == "mine" {
        crate::personal::mine()?.open()?
    } else {
        SearchIndex::open(Path::new(dir))?
    };
    if at.is_some_and(|pin| pin != index.at()) {
        return Err(Error::new(
            ErrorKind::Portion,
            "index changed; restart names",
        ));
    }
    let names = index.names()?;
    let mut out = io::stdout().lock();
    if query == "-" {
        let mut status = 0;
        let mut input = io::stdin().lock();
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            if input
                .by_ref()
                .take(MAX_NAME_QUERY as u64 + 3)
                .read_until(b'\n', &mut bytes)?
                == 0
            {
                break;
            }
            if bytes.last() == Some(&b'\n') {
                bytes.pop();
                if bytes.last() == Some(&b'\r') {
                    bytes.pop();
                }
            }
            if bytes.len() > MAX_NAME_QUERY {
                return Err(usage("name query exceeds 128 KiB").into());
            }
            let reply = match std::str::from_utf8(&bytes) {
                Ok(q) => names.search(q, from, n)?.json(q),
                Err(_) => {
                    let error = Error::new(ErrorKind::Failed, "expected UTF-8 clues");
                    status = error.kind.exit();
                    error
                        .json_obj(Obj::new().str("query_hex", &jsr_engine::hex(&bytes)))
                        .finish()
                }
            };
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
        return Ok(status);
    }

    let page = names.search(query, from, n)?;
    if json {
        writeln!(out, "{}", page.json(query))?;
    } else {
        for hit in &page.hits {
            let unseen = if hit.seen && hit.folder.seen {
                ""
            } else {
                " (unseen)"
            };
            writeln!(
                out,
                "{}\t{}\t{}{unseen}",
                format_path(&hit.folder.path),
                format_path(&hit.path),
                format_path(hit.outcome.as_bytes())
            )?;
        }
        eprintln!(
            "{} shown of {} recorded matches at {} ({} folders unseen, {} incomplete)",
            page.hits.len(),
            page.total,
            page.at,
            page.folders_not_seen,
            page.folders_incomplete
        );
    }
    Ok(0)
}
