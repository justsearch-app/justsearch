//! Owns the removable exact-name desktop action; never edits a user's other bindings.
use jsr_sys::owned;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
pub const COMPONENT: &str = "justsearch-keyboard-local.desktop";
pub fn file() -> std::result::Result<PathBuf, String> {
    let home = env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|v| PathBuf::from(v).join(".local/share")))
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "No absolute KDE data home was found.".to_owned())?;
    Ok(home.join("kglobalaccel").join(COMPONENT))
}
fn exact_bytes(p: &Path, bytes: &str) -> std::result::Result<bool, String> {
    let mut missing = false;
    for ancestor in p.ancestors().skip(1) {
        match fs::symlink_metadata(ancestor) {
            Ok(m) if !m.is_dir() || m.file_type().is_symlink() => {
                return Err(
                    "The KDE data path is linked or not a directory; nothing was changed.".into(),
                );
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => missing = true,
            Err(e) => return Err(e.to_string()),
            _ => (),
        }
    }
    if missing {
        return Ok(false);
    }
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Ok(m)
            if m.is_file()
                && !m.file_type().is_symlink()
                && m.len() < 8192
                && fs::read(p).is_ok_and(|v| {
                    v == bytes.as_bytes()
                        || v.strip_prefix(b"#!/usr/bin/env xdg-open\n") == Some(bytes.as_bytes())
                }) =>
        {
            Ok(true)
        }
        Ok(_) => Err(
            "The file for the JustSearch shortcut was changed by hand. It was left as it is."
                .into(),
        ),
        Err(e) => Err(e.to_string()),
    }
}
pub fn withdraw(path: &Path, body: &str) -> std::result::Result<(), String> {
    use nix::fcntl::{RenameFlags, renameat2};
    check_path(path)?;
    let parent = path.parent().ok_or("No shortcut folder.")?;
    let dir = fs::File::open(parent).map_err(|e| e.to_string())?;
    let saved = parent.join(format!(
        ".justsearch-keyboard-{}-withdrawn",
        std::process::id()
    ));
    renameat2(&dir, path, &dir, &saved, RenameFlags::RENAME_NOREPLACE).map_err(|e| {
        format!("Could not withdraw the exact shortcut without overwriting another file: {e}")
    })?;
    if exact_bytes(&saved, body).ok() != Some(true) {
        if renameat2(&dir, &saved, &dir, path, RenameFlags::RENAME_NOREPLACE).is_err() {
            return Err(format!(
                "The shortcut changed twice. Both files were preserved; the withdrawn copy is at {}.",
                saved.display()
            ));
        }
        return Err("The shortcut changed during removal. Its newer version was restored.".into());
    }
    owned::remove_entry(&saved)
        .and_then(|_| dir.sync_all())
        .map_err(|e| e.to_string())
}
pub fn publish(path: &Path, src: &str) -> std::result::Result<(), String> {
    check_path(path)?;
    let parent = path.parent().ok_or("No shortcut folder.")?;
    owned::make_private_folders(parent, true).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(".justsearch-keyboard-{}-new", std::process::id()));
    let mut out = owned::create(&tmp).map_err(|e| e.to_string())?;
    let result = out
        .write_all(src.as_bytes())
        .and_then(|_| out.sync_all())
        .and_then(|_| owned::publish_new_link(&tmp, path));
    let _ = owned::remove_entry(&tmp);
    result.map_err(|e| {
        format!("Could not publish the shortcut without overwriting an existing file: {e}")
    })
}
fn check_path(p: &Path) -> Result<(), String> {
    if p == file()? {
        Ok(())
    } else {
        Err("Not the dedicated JustSearch desktop shortcut.".into())
    }
}
pub fn known(p: &Path, bytes: &str) -> Result<bool, String> {
    check_path(p)?;
    exact_bytes(p, bytes)
}
