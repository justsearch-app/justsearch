//! The model catalogue, check, and explicit fetch commands.
use super::{help, mine, state::display_text, usage};
use jsr_api::personal::ModelEntry;
use jsr_engine::Result;
use std::{ffi::OsString, io::Write};

pub(crate) const USAGE: &str = "models [--json] | models check <name> | models fetch <name> [--agree | --agree-digest <digest>]";

pub(crate) fn command(args: &[OsString]) -> Result<u8> {
    match args {
        [arg] if arg == "--help" || arg == "-h" => help("models"),
        [verb, name] if verb == "check" => {
            let name = name.to_string_lossy();
            let result = mine()?.check_model(&name);
            if let Some(why) = result.status.why {
                // Keep one expected path on each line and escape terminal controls.
                for line in why.split('\n') {
                    eprintln!("{}", display_text(line));
                }
            } else {
                println!("{} usable", display_text(&name));
            }
            Ok(result.exit_code)
        }
        [verb, name] if verb == "fetch" => fetch(name, Agreement::None),
        [verb, name, option, digest, rest @ ..]
            if verb == "fetch"
                && option == "--agree-digest"
                && (rest.is_empty() || matches!(rest, [one] if one == HEARS)) =>
        {
            let digest = digest.to_str().ok_or_else(|| usage(USAGE))?;
            if !rest.is_empty() {
                hear_stop()?;
            }
            fetch(name, Agreement::Digest(digest))
        }
        [verb, name, yes] if verb == "fetch" && yes == "--agree" => fetch(name, Agreement::Current),
        [] => list(false),
        [arg] if arg == "--json" => list(true),
        _ => Err(usage(USAGE)),
    }
}

/// The window starts a download so: the line "stop" ends it. The end of the input says nothing,
/// for a download goes on when the window closes.
const HEARS: &str = "--hears-stop";

fn hear_stop() -> Result<()> {
    std::thread::Builder::new().spawn(|| {
        let mut said = String::new();
        if std::io::stdin().read_line(&mut said).is_ok() && said.trim_end() == "stop" {
            jsr_api::personal::stop_download();
        }
    })?;
    Ok(())
}

fn list(json: bool) -> Result<u8> {
    let listing = mine()?.models()?;
    if json {
        println!(
            "{}",
            serde_json::to_string(&listing).map_err(std::io::Error::other)?
        );
    } else {
        println!(
            "Models place {}",
            display_text(&listing.place.to_string_lossy())
        );
        for entry in &listing.models {
            print_entry(entry);
        }
    }
    Ok(0)
}

enum Agreement<'a> {
    None,
    Current,
    Digest(&'a str),
}

fn fetch(name: &OsString, agreement: Agreement<'_>) -> Result<u8> {
    let name = name.to_string_lossy();
    let mine = mine()?;
    let listing = mine.models()?;
    let Some(entry) = listing.models.iter().find(|entry| entry.name == name) else {
        eprintln!("unknown model {:?}", display_text(&name));
        return Ok(1);
    };
    print_entry(entry);
    std::io::stdout().flush()?;
    let result = mine.fetch_model(
        entry.name,
        match agreement {
            Agreement::None => "",
            Agreement::Current => entry.digest,
            Agreement::Digest(exact) => exact,
        },
    );
    if let Some(why) = result.status.why {
        for line in why.split('\n') {
            eprintln!("{}", display_text(line));
        }
    } else {
        println!("{} {}", entry.name, result.status.state);
    }
    Ok(result.exit_code)
}

fn print_entry(entry: &ModelEntry) {
    print!("{} — {}", entry.name, entry.status.state);
    if let Some(why) = &entry.status.why {
        print!(" — {}", display_text(why));
    }
    if let Some(bytes) = entry.bytes {
        print!(" ({bytes} of {} bytes)", entry.size);
    }
    println!();
    println!(
        "  {}  {} bytes  Licence {}",
        entry.purpose, entry.size, entry.licence
    );
    let hosts: Vec<_> = entry
        .hosts
        .iter()
        .map(|host| {
            host.strip_prefix("*.")
                .map_or_else(|| host.clone(), |base| format!("servers under {base}"))
        })
        .collect();
    println!("  Hosts {}", hosts.join(", "));
    for file in &entry.files {
        println!(
            "  {}  {} bytes",
            display_text(&file.path.to_string_lossy()),
            file.size
        );
        println!("    {}", file.url);
        println!("    SHA-256 {}", file.sha256);
    }
    for old in &entry.old {
        println!("  Old copy {old}");
    }
}
