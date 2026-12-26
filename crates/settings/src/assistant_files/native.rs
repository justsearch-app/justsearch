//! Platform file primitives, private staging and atomic exchange; no assistant format or grants.
use super::bad;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
const MAX: u64 = 16 * 1024 * 1024;
pub(super) fn read_opts() -> OpenOptions {
    let mut op = OpenOptions::new();
    op.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        op.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        op.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT, inspected before reading.
    }
    op
}
pub(super) fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}
pub(super) fn directory(p: &Path) -> io::Result<()> {
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(bad(
            "The settings directory is not an absolute ordinary path.",
        ));
    }
    for path in p.ancestors() {
        let m = fs::symlink_metadata(path)?;
        if !m.is_dir() || link(&m) {
            return Err(bad(
                "A settings directory is a link or not a directory; the assistant’s settings file was not changed.",
            ));
        }
    }
    Ok(())
}
pub fn snapshot(path: &Path) -> io::Result<Option<String>> {
    if let Some(parent) = path.parent() {
        if parent.try_exists()? {
            directory(parent)?;
        } else {
            // Validate every existing ancestor before accepting a missing configuration.
            for p in parent.ancestors() {
                if p.try_exists()? {
                    directory(p)?;
                    break;
                }
            }
            return Ok(None);
        }
    }
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if link(&m) || !m.is_file() || m.len() > MAX {
        return Err(bad(
            "Settings are not an ordinary file within the 16 MiB limit; the assistant’s settings file was not changed.",
        ));
    }
    let mut f = read_opts().open(path)?;
    let opened = f.metadata()?;
    if link(&opened) || !opened.is_file() || opened.len() > MAX {
        return Err(bad(
            "Settings changed type or exceeded the size limit; the assistant’s settings file was not changed.",
        ));
    }
    let mut bytes = Vec::new();
    (&mut f).take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(bad(
            "Settings exceed 16 MiB; the assistant’s settings file was not changed.",
        ));
    }
    String::from_utf8(bytes).map(Some).map_err(|_| {
        bad("Settings are not valid UTF-8; the assistant’s settings file was not changed.")
    })
}
pub(super) fn private_dir(p: &Path) -> io::Result<()> {
    jsr_sys::owned::make_private_folders(p, false)?;
    #[cfg(windows)]
    {
        // Restrict the newly created, still empty work area before placing any settings bytes there.
        powershell(
            "$x=New-Object System.Security.AccessControl.DirectorySecurity; $x.SetAccessRuleProtection($true,$false); $s=[System.Security.Principal.WindowsIdentity]::GetCurrent().User; $r=[System.Security.AccessControl.FileSystemAccessRule]::new($s,'FullControl','ContainerInherit,ObjectInherit','None','Allow');$x.AddAccessRule($r);[System.IO.Directory]::SetAccessControl($env:JSR_AREA,$x)",
            &[("JSR_AREA", p)],
        )?;
    }
    Ok(())
}
pub(super) fn fresh(p: &Path, b: &[u8]) -> io::Result<File> {
    let mut f = jsr_sys::owned::create(p)?;
    f.write_all(b)?;
    f.sync_all()?;
    Ok(f)
}
pub(super) fn dir_sync(p: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(p)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        Ok(())
    }
}
pub(super) fn rm(p: &Path) -> io::Result<()> {
    jsr_sys::owned::remove_entry(p)
}
#[cfg(windows)]
fn powershell(script: &str, pairs: &[(&str, &Path)]) -> io::Result<()> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let root = std::env::var_os("SystemRoot").ok_or_else(|| bad("SystemRoot is missing."))?;
    let ps = Path::new(&root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut p = Command::new(ps);
    p.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &format!("$ErrorActionPreference='Stop'; {script}"),
    ])
    .env_clear()
    .env("SystemRoot", &root)
    .creation_flags(0x0800_0000)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    for (name, path) in pairs {
        p.env(name, path);
    }
    if p.status()?.success() {
        Ok(())
    } else {
        Err(bad(
            "Windows refused the protected file operation; no unprotected fallback was used.",
        ))
    }
}
// 'displaced' and 'stage' are different paths on Windows, the same path on Linux.
// For an existing target, there is never a gap in its name.
#[cfg(target_os = "linux")]
pub(super) fn exchange(target: &Path, stage: &Path, _backup: &Path) -> io::Result<PathBuf> {
    use nix::fcntl::{RenameFlags, renameat2};
    let d = File::open("/")?;
    renameat2(&d, target, &d, stage, RenameFlags::RENAME_EXCHANGE).map_err(io::Error::from)?;
    Ok(stage.to_owned())
}
#[cfg(windows)]
pub(super) fn exchange(target: &Path, stage: &Path, backup: &Path) -> io::Result<PathBuf> {
    powershell(
        "[System.IO.File]::Replace($env:JSR_STAGE,$env:JSR_DEST,$env:JSR_OLD,$false)",
        &[
            ("JSR_STAGE", stage),
            ("JSR_DEST", target),
            ("JSR_OLD", backup),
        ],
    )?;
    Ok(backup.to_owned())
}
#[cfg(not(any(windows, target_os = "linux")))]
pub(super) fn exchange(_: &Path, _: &Path, _: &Path) -> io::Result<PathBuf> {
    Err(bad(
        "This system cannot exchange settings safely; the assistant’s settings file was not changed.",
    ))
}
pub(super) fn user_file(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if link(&m) || !m.is_file() || m.permissions().readonly() => Err(bad(
            "The settings file is linked, read-only or not a regular file; the assistant’s settings file was not changed.",
        )),
        #[cfg(unix)]
        Ok(m)
            if {
                use std::os::unix::fs::MetadataExt;
                m.nlink() != 1
            } =>
        {
            Err(bad(
                "The settings file has multiple hard links; the assistant’s settings file was not changed.",
            ))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
