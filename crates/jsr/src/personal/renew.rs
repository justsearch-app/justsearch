//! `jsr programs renew`: puts the newer version that lies ready in the place of the installed one.
//! The window starts it, from a copy outside the program folder, once a person closed it and all was
//! saved: a program in the folder would stand in the way, or be ended by the change. It begins when
//! the window's process is gone, looks once more whether that version still is the newest, and
//! leaves a word for the next window about how it ended.
use super::programs::{SEARCH, WINDOW, until_unused};
use crate::usage;
use jsr_api::personal::{
    newest::{self, Asking, SYSTEM},
    update::{self, Ready},
};
use jsr_engine::{Result, plant};
use jsr_settings::updates::{self, Ended};
use jsr_sys::Places;
use std::{
    ffi::OsString,
    fs::File,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

pub(super) const USAGE: &str =
    "programs renew <program folder> [--again] [--finish] [--reopen] [--unchanged]";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Asked {
    /// The person agreed that all files are read again.
    again: bool,
    /// They pressed Finish: what a cut update left half done is put in order in any case.
    finish: bool,
    /// They pressed Restart: the window opens once more, whatever comes of it.
    reopen: bool,
    /// Nothing could begin: the window only comes back.
    unchanged: bool,
}

pub(super) fn command(args: &[OsString]) -> Result<u8> {
    let [target, flags @ ..] = args else {
        return Err(usage(USAGE));
    };
    #[cfg(windows)]
    if flags.len() == 1 && flags.first().is_some_and(|flag| flag == "--repair") {
        return Ok(u8::from(!super::programs::repair(Path::new(target))));
    }
    let mut asked = Asked::default();
    for flag in flags {
        match flag.to_str() {
            Some("--again") => asked.again = true,
            Some("--finish") => asked.finish = true,
            Some("--reopen") => asked.reopen = true,
            Some("--unchanged") => asked.unchanged = true,
            _ => return Err(usage(USAGE)),
        }
    }
    let target = Path::new(target);
    // The window holds the other end and never writes: this ends when it is gone.
    let _ = std::io::stdin().lock().read_to_end(&mut vec![]);
    let places = Places::find()?;
    until_unused(&target.join(WINDOW));
    let ended = match (!asked.unchanged || plant("renew-changes-all-the-same"))
        .then(|| renew(&places, target, asked))
        .flatten()
    {
        None | Some(Ended::Withdrawn | Ended::Damaged) if asked.finish => Some(finish()),
        ended => ended,
    };
    // After a plain close these pass by themselves: the next close tries again, without a word.
    // Where a password was typed for it already, it isn't asked at every close: it is said instead.
    let passes = match ended {
        Some(Ended::NoAnswer | Ended::Withdrawn) => true,
        Some(Ended::Window | Ended::Working | Ended::InUse) => {
            cfg!(windows) || plant("renew-asks-at-every-close")
        }
        _ => false,
    } && !asked.reopen;
    if let Some(ended) = ended.filter(|_| !passes) {
        let _ = updates::ended(&places, ended);
        if ended == Ended::Done {
            let _ = update::discard(&places);
        }
    }
    if asked.reopen {
        // As from the menu: the new one, or the old one that says why.
        let _ = Command::new(target.join(WINDOW))
            .arg(jsr_sys::installed::OPTION)
            .current_dir(target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    Ok(u8::from(!matches!(ended, None | Some(Ended::Done))))
}

/// What waited is of no use: it goes, and the next window looks for another one at once.
fn away(places: &Places) {
    let _ = update::discard(places);
    if !plant("renew-waits-a-week-for-another") {
        let _ = updates::look_soon(places);
    }
}

/// None: there is nothing to do, or not now, and nothing to say about it. What a cut update left
/// half done takes the package that waits in any case, for without one the system can't mend it.
fn renew(places: &Places, target: &Path, asked: Asked) -> Option<Ended> {
    let own = newest::own()?;
    let mends = asked.finish && !plant("renew-leaves-a-cut-update");
    let look = if mends {
        update::mending
    } else {
        update::ready
    };
    let ready = look(places, &newest::keys(), SYSTEM, own)?;
    let same = ready.release.version == own;
    let on = updates::read(places).ok()?.on == Some(true);
    if !on && !same && !plant("renew-after-a-no") {
        return None;
    }
    let held_up = !mends || plant("renew-holds-up-a-cut-update");
    if ready.release.again(own) && !asked.again && held_up && !plant("renew-reads-again-unasked") {
        return None;
    }
    if leaving() {
        return None;
    }
    if !same {
        // One that was withdrawn meanwhile is not installed. The list may have changed since the look.
        match Asking::default().ask(newest::address(), &newest::keys()) {
            Ok(heard)
                if heard.news.version != ready.release.version.to_string()
                    && !plant("renew-installs-withdrawn") =>
            {
                away(places);
                return Some(Ended::Withdrawn);
            }
            Err(_) if held_up => return Some(Ended::NoAnswer),
            _ => {}
        }
    }
    let Ok(Some(package)) = ready.whole() else {
        away(places);
        return Some(Ended::Damaged);
    };
    // An assistant keeps the search open for as long as it works. The setup would write all
    // programs before it finds that out, at every close.
    let search = target.join(SEARCH);
    if cfg!(windows) {
        until_unused(&search);
        if jsr_sys::program_in_use(&search) {
            return Some(Ended::InUse);
        }
    }
    if cfg!(target_os = "linux") && !asked.reopen && !plant("renew-asks-unwritten") {
        // One that can't be written down would be asked for at every close.
        let version = ready.release.version.to_string();
        if !updates::asks(places, &version).unwrap_or(false) {
            return None;
        }
    }
    Some(install(&ready, package, target))
}

/// The person is signing out or the computer is going down: no change begins now.
fn leaving() -> bool {
    if !cfg!(target_os = "linux") {
        // Windows tells the window itself, which then doesn't start this at all.
        return false;
    }
    std::thread::sleep(Duration::from_millis(500));
    [&["--user"][..], &[]].iter().any(|whose| {
        let told = Command::new("systemctl")
            .args(*whose)
            .arg("is-system-running")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        told.is_ok_and(|told| told.stdout.trim_ascii() == b"stopping")
    })
}

/// What Windows runs once at the next sign-in: this copy, to bring the last programs back if the
/// power went between the two renames. The mark in front of the name keeps the entry until it ran.
#[cfg(windows)]
fn at_the_next_sign_in(target: Option<&Path>) -> bool {
    const RUN_ONCE: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce";
    const NAME: &str = "!JustSearch Desktop";
    let (Some(root), Ok(own)) = (std::env::var_os("SystemRoot"), std::env::current_exe()) else {
        return false;
    };
    let mut reg = Command::new(Path::new(&root).join("System32").join("reg.exe"));
    match target {
        Some(target) => {
            let mut line = OsString::from("\"");
            line.push(&own);
            line.push("\" programs renew \"");
            line.push(target);
            line.push("\" --repair");
            reg.args(["add", RUN_ONCE, "/v", NAME, "/t", "REG_SZ", "/f", "/d"])
                .arg(line);
        }
        None => {
            reg.args(["delete", RUN_ONCE, "/v", NAME, "/f"]);
        }
    }
    let done = jsr_sys::no_window(&mut reg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    done.is_ok_and(|status| status.success())
}

#[cfg(windows)]
fn install(ready: &Ready, held: File, target: &Path) -> Ended {
    if !at_the_next_sign_in(Some(target)) {
        return Ended::Failed;
    }
    // Held open so that nobody writes to it between the look at its bytes and its start.
    let done = Command::new(&ready.path)
        .arg("/S")
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .status();
    drop(held);
    // Ended by somebody in the middle, it leaves what this can put right at once.
    if super::programs::repair(target) {
        at_the_next_sign_in(None);
    }
    match done.map(|status| status.code()) {
        Ok(Some(0)) => Ended::Done,
        Ok(Some(10)) => Ended::Window,
        Ok(Some(11 | 19)) => Ended::Working,
        Ok(Some(12)) => Ended::InUse,
        _ => Ended::Failed,
    }
}

#[cfg(not(windows))]
fn install(ready: &Ready, held: File, _: &Path) -> Ended {
    use std::io::Write;
    let (list, signature) = ready.told();
    as_root("install", |to| {
        let length = |length: u64| length.to_le_bytes();
        let sent = (|| {
            for part in [list, signature] {
                to.write_all(&length(part.len() as u64))?;
                to.write_all(part)?;
            }
            to.write_all(&length(ready.package.size))?;
            std::io::copy(&mut { held }, to)
        })();
        // Refused early it stops listening; its own answer says why.
        let _ = sent;
    })
}

#[cfg(not(windows))]
fn finish() -> Ended {
    as_root("finish", |_| ())
}

/// Windows needs nobody for it: the sign-in or the waiter has put it in order.
#[cfg(windows)]
fn finish() -> Ended {
    Ended::Done
}

/// Root's side, once the person typed their password. It hears what it needs, and only its
/// number is believed.
#[cfg(not(windows))]
fn as_root(what: &str, tell: impl FnOnce(&mut std::process::ChildStdin)) -> Ended {
    const HELPER: &str = "/usr/libexec/justsearch-renew";
    let asker = newest::trial("JUSTSEARCH_UPDATES_ASKER").unwrap_or("/usr/bin/pkexec".into());
    let started = Command::new(asker)
        .args(["--disable-internal-agent", HELPER, what])
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = started else {
        return Ended::Failed;
    };
    if let Some(mut to) = child.stdin.take() {
        tell(&mut to);
    }
    match child.wait().ok().and_then(|status| status.code()) {
        Some(0) => Ended::Done,
        Some(10) => Ended::Window,
        Some(23) => Ended::Working,
        Some(24) => Ended::HalfDone,
        Some(126 | 127) => Ended::NoPassword,
        _ => Ended::Failed,
    }
}
