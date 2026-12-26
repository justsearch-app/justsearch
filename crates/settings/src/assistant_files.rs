//! No in-place truncation. Publish a complete file and retain the exact displaced copy until compared.
use crate::plant;
use jsr_sys::owned;
use std::{env, path::PathBuf};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Claude,
    /// Claude's own window, not the program for a terminal.
    ClaudeDesktop,
    Codex,
    Copilot,
}
#[cfg(target_os = "linux")]
pub const CLIENTS: [Client; 4] = [
    Client::ClaudeDesktop,
    Client::Claude,
    Client::Codex,
    Client::Copilot,
];
/// On Windows its settings can stand in a folder of its package. That has not been tried yet.
#[cfg(not(target_os = "linux"))]
pub const CLIENTS: [Client; 3] = [Client::Claude, Client::Codex, Client::Copilot];
impl Client {
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::ClaudeDesktop => "claude-desktop",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::ClaudeDesktop => "Claude Desktop",
            Self::Codex => "Codex CLI",
            Self::Copilot => "GitHub Copilot",
        }
    }
    pub fn file(self, home: &Path) -> std::result::Result<PathBuf, String> {
        let (key, default, file) = match self {
            Self::Claude => ("CLAUDE_CONFIG_DIR", home.to_owned(), ".claude.json"),
            Self::ClaudeDesktop => (
                "XDG_CONFIG_HOME",
                home.join(".config"),
                "Claude/claude_desktop_config.json",
            ),
            Self::Codex => ("CODEX_HOME", home.join(".codex"), "config.toml"),
            Self::Copilot => ("COPILOT_HOME", home.join(".copilot"), "mcp-config.json"),
        };
        let dir = env::var_os(key)
            .filter(|v| !v.is_empty())
            .map_or(default, PathBuf::from);
        if !dir.is_absolute() {
            return Err(format!(
                "{key} is not an absolute directory. No default was edited."
            ));
        }
        Ok(dir.join(file))
    }
}
pub fn valid_instance(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    path::Path,
    time::{Duration, SystemTime},
};

mod native;
pub use native::snapshot;
use native::{dir_sync, directory, exchange, fresh, link, private_dir, read_opts, rm, user_file};
const MARK: &str = "JustSearch assistant config transaction v1\n";
const GRANT: &str = "JustSearch managed connection 1 ";
fn bad(message: &str) -> io::Error {
    io::Error::other(message)
}
fn hash(s: Option<&str>) -> String {
    s.map_or_else(
        || "absent".to_owned(),
        |v| format!("{:x}", Sha256::digest(v.as_bytes())),
    )
}
const ART: [&str; 6] = [
    "writing-intent",
    "writing-proposal",
    "proposal",
    "previous",
    "intervening",
    "intent",
];
fn clean(dir: &Path) -> io::Result<()> {
    for f in ART {
        rm(&dir.join(f))?;
    }
    dir_sync(dir)
}
fn retained(d: &Path) -> io::Error {
    bad(&format!(
        "Settings changed during an edit. No competing version was discarded. Recovery files are in {}. No further edit was made.",
        d.display()
    ))
}
fn recover(dir: &Path, path: &Path) -> io::Result<()> {
    let mut any = false;
    for name in ART {
        any |= dir.join(name).try_exists()?;
    }
    if !any {
        return Ok(());
    }
    let Some(j) = snapshot(&dir.join("intent"))? else {
        // Only this pre-intent name may exist before anything could have been published.
        if dir.join("writing-intent").try_exists()?
            && ART[1..].iter().all(|n| !dir.join(n).exists())
        {
            rm(&dir.join("writing-intent"))?;
            return dir_sync(dir);
        }
        return Err(retained(dir));
    };
    let Some((before, after)) = j.trim_end().split_once(' ') else {
        return Err(retained(dir));
    };
    if ![before, after]
        .iter()
        .all(|v| *v == "absent" || (v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())))
    {
        return Err(retained(dir));
    }
    let current = hash(snapshot(path)?.as_deref());
    let mut found = Vec::new();
    for name in ["proposal", "previous", "intervening"] {
        if let Some(s) = snapshot(&dir.join(name))? {
            found.push(hash(Some(&s)));
        }
    }
    if (current == before || current == after) && found.iter().all(|h| h == before || h == after) {
        clean(dir)
    } else {
        Err(retained(dir))
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Phase {
    BeforeCheck,
    IntentStaged,
    ProposalStaged,
    BeforePublish,
    AfterPublish,
}
fn lock_private(area: &Path, provider: Option<&Path>) -> io::Result<File> {
    directory(area)?;
    let owner = area.join("owner");
    // A program that is just being started holds a copy of every open file for a moment, so a
    // finished edit can still seem to be going on. Half a second is waited for that.
    let mut looks = if plant("connection-lock-never-waits") {
        1
    } else {
        26
    };
    let mut held = || {
        looks -= 1;
        if looks == 0 {
            return Err(bad("Another JustSearch connection edit is in progress."));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        Ok(())
    };
    let mark = loop {
        match snapshot(&owner) {
            // On Windows nobody else reads a locked file (ERROR_LOCK_VIOLATION).
            Err(e) if cfg!(windows) && e.raw_os_error() == Some(33) => held()?,
            read => break read?,
        }
    };
    if mark.as_deref() != Some(MARK) {
        return Err(bad(
            "The connection recovery folder is not ours; the assistant’s settings file was not changed.",
        ));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = provider;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let here = fs::symlink_metadata(area)?;
        if here.uid() != nix::unistd::geteuid().as_raw() || here.mode() & 0o077 != 0 {
            return Err(bad(
                "The connection recovery directory is not private to this user. The assistant’s settings file was not changed.",
            ));
        }
        if let Some(provider) = provider
            && let Ok(there) = fs::symlink_metadata(provider)
            && there.uid() != here.uid()
        {
            return Err(bad(
                "The assistant settings belong to a different account. The assistant’s settings file was not changed.",
            ));
        }
    }
    let lease = read_opts().open(owner)?;
    loop {
        match lease.try_lock() {
            Ok(()) => return Ok(lease),
            Err(fs::TryLockError::WouldBlock) => held()?,
            Err(_) => return Err(bad("Another JustSearch connection edit is in progress.")),
        }
    }
}
/// The private folder beside this assistant's settings, if there is one. An empty one was left by
/// a start or an end that was cut short: it holds nothing of anybody's and goes.
fn private_area(path: &Path, client: Client) -> io::Result<Option<PathBuf>> {
    let Some(parent) = path.parent() else {
        return Ok(None);
    };
    let area = parent.join(format!(".justsearch-{}-connection", client.id()));
    let meta = match fs::symlink_metadata(&area) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
        Ok(meta) => meta,
    };
    if meta.is_dir()
        && !link(&meta)
        && fs::read_dir(&area)?.next().is_none()
        && !plant("connection-empty-folder-stays")
    {
        owned::remove_empty_folder(&area)?;
        return Ok(None);
    }
    Ok(Some(area))
}
/// After a disconnection: takes the private folder away when nothing but its owner's mark is left
/// in it. An access of another profile and files kept for a recovery stay, with the folder.
pub fn retire(path: &Path, client: Client) -> io::Result<()> {
    let Some(area) = private_area(path, client)? else {
        return Ok(());
    };
    let lease = lock_private(&area, None)?;
    let staged = area.join("next-access");
    if snapshot(&staged)?.is_some_and(|s| s.starts_with(GRANT)) {
        rm(&staged)?;
    }
    for entry in fs::read_dir(&area)? {
        if entry?.file_name() != "owner" {
            return Ok(());
        }
    }
    rm(&area.join("owner"))?;
    // Windows removes no folder with an open file in it.
    drop(lease);
    owned::remove_empty_folder(&area)?;
    area.parent().map_or(Ok(()), dir_sync)
}
pub fn recover_if_needed(path: &Path, client: Client) -> io::Result<()> {
    let Some(area) = private_area(path, client)? else {
        return Ok(());
    };
    let _lease = lock_private(&area, Some(path))?;
    recover(&area, path)
}
#[derive(Clone, Copy)]
pub enum Access<'a> {
    None,
    Grant(&'a str),
    Revoke(&'a str),
}
fn token_text(c: Client, id: &str) -> String {
    let scope = if jsr_sys::installed::active() {
        "installed"
    } else {
        "development"
    };
    format!("{GRANT}{} {scope} {id}\n", c.id())
}
// Match only the tiny grant this profile actually accepts, irrespective of the assistant's settings.
fn accepted_record(record: &str, c: Client) -> Option<&str> {
    let id = record.trim_end().split(' ').next_back()?;
    (valid_instance(id) && record == token_text(c, id)).then_some(id)
}
fn grant_at(area: &Path, c: Client) -> io::Result<Option<String>> {
    let p = area.join("access");
    let m = match fs::symlink_metadata(&p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !m.is_file() || link(&m) || m.len() >= 130 {
        return Ok(None);
    }
    Ok(snapshot(&p)?
        .as_deref()
        .and_then(|v| accepted_record(v, c))
        .map(str::to_owned))
}
fn current_grant(path: &Path, c: Client) -> Option<String> {
    let d = path
        .parent()?
        .join(format!(".justsearch-{}-connection", c.id()));
    grant_at(&d, c).ok().flatten()
}
pub fn can_revoke(path: &Path, c: Client) -> bool {
    current_grant(path, c).is_some()
}
pub fn allowed(path: &Path, c: Client, id: &str) -> bool {
    valid_instance(id) && current_grant(path, c).as_deref() == Some(id)
}
/// The day and time of the access record say when this connection last asked for something. No
/// other file tells it, so nothing of it outlives the access. Failing to note it harms no answer.
pub fn note_use(path: &Path, c: Client, id: &str) {
    if !allowed(path, c, id) || plant("connection-use-unnoted") {
        return;
    }
    let record = path
        .with_file_name(format!(".justsearch-{}-connection", c.id()))
        .join("access");
    if let Ok(file) = read_opts().write(true).open(record) {
        let _ = file.set_modified(SystemTime::now());
    }
}
/// None before the first question, and where the disk does not keep when a file was made.
pub fn last_use(path: &Path, c: Client) -> Option<SystemTime> {
    current_grant(path, c)?;
    let record = path
        .with_file_name(format!(".justsearch-{}-connection", c.id()))
        .join("access");
    let meta = fs::symlink_metadata(record).ok()?;
    let (made, used) = (meta.created().ok()?, meta.modified().ok()?);
    // Making it takes a moment too.
    let after = used.duration_since(made).ok()?;
    (after >= Duration::from_secs(1) || plant("connection-used-from-the-start")).then_some(used)
}
pub fn revoke_current(path: &Path, c: Client) -> io::Result<bool> {
    let Some(d) = private_area(path, c)? else {
        return Ok(false);
    };
    let _lease = lock_private(&d, None)?;
    if grant_at(&d, c)?.is_none() {
        return Ok(false);
    }
    rm(&d.join("access"))?;
    dir_sync(&d)?;
    Ok(true)
}
fn grant(area: &Path, c: Client, a: Access) -> io::Result<()> {
    if let Access::Grant(id) = a {
        let record = token_text(c, id);
        let staged = area.join("next-access");
        let live = area.join("access");
        // These are our own tiny generation records, never the provider's account settings.
        if staged.try_exists()? {
            let s = snapshot(&staged)?;
            if !s.as_deref().is_some_and(|s| s.starts_with(GRANT)) {
                return Err(retained(area));
            }
            rm(&staged)?;
        }
        fresh(&staged, record.as_bytes())?;
        owned::rename(&staged, &live)?;
        dir_sync(area)?;
    }
    Ok(())
}
#[cfg(test)]
pub(super) fn update(
    path: &Path,
    c: Client,
    before: Option<&str>,
    after: &str,
    hook: impl FnMut(Phase),
) -> io::Result<()> {
    update_access(path, c, before, after, Access::None, hook)
}
/// Publish a single already-disclosed change to this assistant's ordinary configuration file.
pub fn persist(
    path: &Path,
    c: Client,
    before: Option<&str>,
    after: &str,
    access: Access<'_>,
) -> io::Result<()> {
    let name = match c {
        Client::Claude => ".claude.json",
        Client::ClaudeDesktop => "claude_desktop_config.json",
        Client::Codex => "config.toml",
        Client::Copilot => "mcp-config.json",
    };
    if path.file_name().and_then(|f| f.to_str()) != Some(name) {
        return Err(bad("Not this assistant's configuration file."));
    }
    update_access(path, c, before, after, access, |_| {})
}
fn update_access(
    path: &Path,
    client: Client,
    before: Option<&str>,
    after: &str,
    access: Access,
    mut hook: impl FnMut(Phase),
) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| bad("The settings path has no parent."))?;
    if !parent.try_exists()? {
        let grand = parent
            .parent()
            .ok_or_else(|| bad("No settings directory."))?;
        directory(grand)?;
        match private_dir(parent) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            other => other?,
        };
    }
    directory(parent)?;
    let area = parent.join(format!(".justsearch-{}-connection", client.id()));
    let mark = area.join("owner");
    match private_dir(&area) {
        Ok(()) => {
            fresh(&mark, MARK.as_bytes())?;
            dir_sync(&area)?;
        }
        // Whether it is ours is asked with the lock, below.
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    let _lease = lock_private(&area, Some(path))?;
    recover(&area, path)?;
    user_file(path)?;
    hook(Phase::BeforeCheck);
    if snapshot(path)?.as_deref() != before {
        return Err(bad(
            "The assistant settings changed before saving; the assistant’s settings file was not changed. Retry.",
        ));
    }
    if let Access::Revoke(id) = access
        && allowed(path, client, id)
    {
        rm(&area.join("access"))?;
        dir_sync(&area)?;
    }
    let stage = area.join("proposal");
    let backup = area.join("previous");
    fresh(
        &area.join("writing-intent"),
        format!("{} {}\n", hash(before), hash(Some(after))).as_bytes(),
    )?;
    hook(Phase::IntentStaged);
    owned::rename(&area.join("writing-intent"), &area.join("intent"))?;
    dir_sync(&area)?;
    fresh(&area.join("writing-proposal"), after.as_bytes())?;
    hook(Phase::ProposalStaged);
    owned::rename(&area.join("writing-proposal"), &stage)?;
    dir_sync(&area)?;
    hook(Phase::BeforePublish);
    if before.is_none() {
        match owned::publish_new_link(&stage, path) {
            Ok(()) => {
                dir_sync(parent)?;
                hook(Phase::AfterPublish);
                clean(&area)?;
                return if snapshot(path)?.as_deref() == Some(after) {
                    grant(&area, client, access)
                } else {
                    Err(bad(
                        "The assistant changed its settings after saving; its version was kept.",
                    ))
                };
            }
            Err(e) => {
                clean(&area)?;
                return Err(if e.kind() == io::ErrorKind::AlreadyExists {
                    bad(
                        "The assistant created its settings while saving; its new file was kept unchanged.",
                    )
                } else {
                    e
                });
            }
        }
    }
    let displaced = exchange(path, &stage, &backup)?;
    dir_sync(parent)?;
    dir_sync(&area)?;
    hook(Phase::AfterPublish);
    let old = snapshot(&displaced)?;
    let current = snapshot(path)?;
    if old.as_deref() != before {
        if current.as_deref() == Some(after) {
            // Preserve a second concurrent writer too: never delete an unexpected displaced result.
            let temp = exchange(path, &displaced, &area.join("intervening"))?;
            dir_sync(parent)?;
            dir_sync(&area)?;
            if snapshot(&temp)?.as_deref() == Some(after) && snapshot(path)? == old {
                clean(&area)?;
                return Err(bad(
                    "The assistant changed its settings while saving. Its newer settings were put back unchanged; retry.",
                ));
            }
        }
        return Err(retained(&area));
    }
    clean(&area)?;
    if current.as_deref() == Some(after) {
        grant(&area, client, access)
    } else {
        Err(bad(
            "The assistant changed its settings immediately after saving; its version was kept.",
        ))
    }
}

#[cfg(test)]
#[path = "../tests/data/assistant_interruptions.rs"]
mod interruptions;
#[cfg(test)]
#[path = "../tests/data/assistant_files.rs"]
mod tests;
