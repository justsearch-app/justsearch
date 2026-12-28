//! Platform-specific calls. See README.md.
use std::{io, path::Path};

/// Available bytes on the volume of an existing directory validated by the caller.
pub fn available_space(directory: &Path) -> io::Result<u64> {
    // Windows volume lookup needs a full path and may return the boot volume for a relative one.
    fs2::available_space(directory.canonicalize()?)
}

pub fn windows_file_unavailable(attributes: u32) -> bool {
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x40000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x400000;
    attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

pub fn windows_directory_unavailable(attributes: u32) -> bool {
    const DIRECTORY: u32 = 0x10;
    const RECALL_ON_OPEN: u32 = 0x40000;
    attributes & (DIRECTORY | RECALL_ON_OPEN) == DIRECTORY | RECALL_ON_OPEN
}

#[cfg(windows)]
pub fn path_has_unavailable_directory(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    let ancestors: Vec<_> = path.ancestors().collect();
    ancestors.into_iter().rev().any(|ancestor| {
        std::fs::symlink_metadata(ancestor)
            .is_ok_and(|metadata| windows_directory_unavailable(metadata.file_attributes()))
    })
}

/// Open a listed file for reading. Where the flag's value is known (Linux on x86-64 and
/// ARM64), the opening does not wait: a pipe put in the file's place opens at once and is then
/// refused by `opened_without_links`. Reading a regular file is not changed by the flag.
pub fn open_listed(path: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK, Linux include/uapi/asm-generic/fcntl.h: 00004000.
        options.custom_flags(0o4000);
    }
    options.open(path)
}

/// Validate an opened regular file before reading any of its bytes. `path` is absolute and
/// built from the canonical indexed folder and the walk's relative components.
pub fn opened_without_links(file: &std::fs::File, path: &Path) -> io::Result<()> {
    opened_as(file, path, |file| {
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).map(Some)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = file;
            Ok(None)
        }
    })
}

/// As `opened_without_links`, with the question "by which path does the system hold this open
/// file" put to `real_path`. On Linux that is the process's list of open files; where it gives
/// no answer the file is refused. `None` says that the system has no such list: only then is
/// the file's number on its disk compared instead, which a swapped folder above the file passes.
pub fn opened_as(
    file: &std::fs::File,
    path: &Path,
    real_path: impl FnOnce(&std::fs::File) -> io::Result<Option<std::path::PathBuf>>,
) -> io::Result<()> {
    let changed = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "path changed to a link or another file",
        )
    };
    if !file.metadata()?.is_file() || !std::fs::symlink_metadata(path)?.is_file() {
        return Err(changed());
    }
    match real_path(file) {
        Ok(Some(opened)) => {
            return if opened.as_os_str() == path.as_os_str() {
                Ok(())
            } else {
                Err(changed())
            };
        }
        Ok(None) => {}
        Err(e) => {
            return Err(io::Error::new(
                e.kind(),
                format!("the opened file's path cannot be told: {e}"),
            ));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata()?;
        let meant = std::fs::symlink_metadata(path)?;
        if !meant.is_file() || opened.dev() != meant.dev() || opened.ino() != meant.ino() {
            return Err(changed());
        }
    }
    Ok(())
}

/// The directory at `path`, opened, and a path that reads the opened directory itself, where
/// the system tells by which path it holds an open file (Linux: `/proc/self/fd/<n>`). That
/// must be `path` byte for byte: a link in its place or in a folder above it is refused
/// (`InvalidInput`), as is a path that cannot be told. `None` where the system has no such
/// list: then nothing binds a reading to the directory.
pub fn open_directory(path: &Path) -> io::Result<Option<(std::fs::File, std::path::PathBuf)>> {
    #[cfg(target_os = "linux")]
    {
        let (file, held) = open_bound_directory(path)?;
        let real = std::fs::read_link(&held).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("the opened folder's path cannot be told: {e}"),
            )
        })?;
        if real.as_os_str() != path.as_os_str() {
            return Err(changed_folder());
        }
        Ok(Some((file, held)))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        Ok(None)
    }
}

/// The directory named by `path`, opened without following a link in its last part, and the
/// path that reads the opened directory itself (Linux: `/proc/self/fd/<n>`). `path` is meant
/// to start at a directory held open (`/proc/self/fd/<parent>/<name>`), so the opened one is
/// that directory's entry whatever its name leads to. Anything but a directory is refused
/// (`InvalidInput`). Elsewhere `Unsupported`.
pub fn open_bound_directory(path: &Path) -> io::Result<(std::fs::File, std::path::PathBuf)> {
    #[cfg(target_os = "linux")]
    {
        // O_NONBLOCK, as in no_follow.
        hold_directory(path, 0o4000)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no folder can be held open here",
        ))
    }
}

/// Bind a directory for opening a known child without requiring permission to
/// list the directory. Opening the child still requires traversal permission.
#[cfg(target_os = "linux")]
pub fn open_searchable_directory(path: &Path) -> io::Result<(std::fs::File, std::path::PathBuf)> {
    // O_PATH, Linux include/uapi/asm-generic/fcntl.h: 010000000.
    hold_directory(path, 0o10000000)
}

#[cfg(target_os = "linux")]
fn hold_directory(path: &Path, flags: i32) -> io::Result<(std::fs::File, std::path::PathBuf)> {
    use std::{os::fd::AsRawFd, os::unix::fs::OpenOptionsExt};
    let no_follow = NO_FOLLOW.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "no opening that refuses a link is known here",
        )
    })?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(no_follow | flags)
        .open(path);
    let file = met::noted(file)?;
    // With O_PATH | O_NOFOLLOW, a link opens as the link itself.
    if !file.metadata()?.is_dir() {
        return Err(changed_folder());
    }
    let held = std::path::PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()));
    Ok((file, held))
}

/// Validate a file just opened through a held directory's path (`open_bound_directory`'s or
/// `open_directory`'s) joined with `relative`, before any of its bytes is read: as
/// `opened_without_links`, against the path the system gives the held directory now joined
/// with `relative`. So a link in any part of `relative`, or a file that is not inside that
/// directory, is refused. Elsewhere `Unsupported`.
pub fn opened_below(file: &std::fs::File, held: &Path, relative: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let directory = std::fs::read_link(held).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("the opened folder's path cannot be told: {e}"),
            )
        })?;
        opened_without_links(file, &directory.join(relative))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (file, held, relative);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no folder can be held open here",
        ))
    }
}

#[cfg(target_os = "linux")]
fn changed_folder() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "path changed to a link or another folder",
    )
}

/// O_NOFOLLOW, where its value is known. Linux include/uapi/asm-generic/fcntl.h: 00400000;
/// arch/arm64/include/uapi/asm/fcntl.h: 0100000.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const NO_FOLLOW: Option<i32> = Some(0o400000);
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const NO_FOLLOW: Option<i32> = Some(0o100000);
#[cfg(all(
    unix,
    not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))
))]
const NO_FOLLOW: Option<i32> = None;

/// For opening a file that exists by its name: where the flags' values are known, the opening
/// itself fails on a link in the last part of the path and does not wait on a pipe. Says
/// whether it does; where it does not, the caller has only a look before the opening.
pub fn no_follow(options: &mut std::fs::OpenOptions) -> bool {
    #[cfg(unix)]
    if let Some(flag) = NO_FOLLOW {
        use std::os::unix::fs::OpenOptionsExt;
        // With O_NONBLOCK (00004000), as in `open_listed`.
        options.custom_flags(flag | 0o4000);
        return true;
    }
    let _ = options;
    false
}

/// For creating a file only its owner may read or write, whatever the process's mask allows.
/// On Windows a file takes the access list of its folder: nothing is set.
pub fn owner_only(options: &mut std::fs::OpenOptions) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let _ = options;
}

/// Since the beginning of 1970, below zero for a time before it.
pub fn nanos(time: std::time::SystemTime) -> i128 {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    }
}

/// Stable identity bytes for an immutable file, including its creation or write time.
pub fn file_stamp(metadata: &std::fs::Metadata) -> Vec<u8> {
    let mut stamp = Vec::new();
    for time in [metadata.created(), metadata.modified()] {
        let nanos = time.ok().map_or(i128::MIN, nanos);
        stamp.extend(nanos.to_le_bytes());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        stamp.extend(metadata.dev().to_le_bytes());
        stamp.extend(metadata.ino().to_le_bytes());
        stamp.extend(metadata.ctime().to_le_bytes());
        stamp.extend(metadata.ctime_nsec().to_le_bytes());
    }
    stamp
}

/// Whether a name still leads to an opened file: a lock taken through a name protects that
/// name only then. A missing name, or one that is not a regular file, is "no".
pub fn same_file(file: &std::fs::File, path: &Path) -> io::Result<bool> {
    let named = match std::fs::symlink_metadata(path) {
        Ok(named) => named,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata()?;
        Ok(opened.dev() == named.dev() && opened.ino() == named.ino())
    }
    #[cfg(windows)]
    {
        // The file's number on its volume is not given by the standard library without an
        // unstable feature. The system tells by which path it holds the open file
        // (GetFinalPathNameByHandleW, shown in the file's debug form); a file removed while
        // open has no such path, or one in the volume's hidden folder of removed files.
        if !named.is_file() {
            return Ok(false);
        }
        let Some(held) = held_path(file) else {
            return Ok(false);
        };
        // The system names an open file by the name it was opened by (or the name that one was
        // renamed to), also for a file with several names (hard links); the store locks a file
        // only through the name it opened, so any other path is "no".
        match std::fs::canonicalize(path) {
            Ok(meant) => Ok(meant == held),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, named);
        Ok(true)
    }
}

/// The path by which Windows holds an open file, read back from the standard library's debug
/// form of the file (`File { handle: .., path: "..." }`), whose string escapes are undone here.
/// None where the form shows no path or one this does not read.
#[cfg(windows)]
fn held_path(file: &std::fs::File) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let text = format!("{file:?}");
    let start = text.find("path: \"")? + "path: \"".len();
    let mut chars = text[start..].chars();
    let mut units: Vec<u16> = Vec::new();
    loop {
        let c = match chars.next()? {
            '"' => return Some(std::ffi::OsString::from_wide(&units).into()),
            '\\' => match chars.next()? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '0' => '\0',
                'u' => {
                    if chars.next()? != '{' {
                        return None;
                    }
                    let hex: String = chars.by_ref().take_while(|c| *c != '}').collect();
                    let value = u32::from_str_radix(&hex, 16).ok()?;
                    // An unpaired surrogate, which a Windows name may hold, as its own unit.
                    if let Ok(unit @ 0xd800..=0xdfff) = u16::try_from(value) {
                        units.push(unit);
                        continue;
                    }
                    char::from_u32(value)?
                }
                c => c,
            },
            c => c,
        };
        units.extend(c.encode_utf16(&mut [0; 2]).iter());
    }
}

/// Whether an error says that another holds a lock on the bytes asked for: on Windows a read
/// or write of a region another handle has locked fails (ERROR_LOCK_VIOLATION, 33); elsewhere
/// locks bind only those who take them, and this is never the answer.
pub fn lock_violation(e: &io::Error) -> bool {
    cfg!(windows) && e.raw_os_error() == Some(33)
}

#[cfg(unix)]
pub fn flush_directory(path: &Path) -> io::Result<()> {
    std::fs::File::open(path)?.sync_all()
}

#[cfg(windows)]
pub fn flush_directory(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_BACKUP_SEMANTICS allows opening a directory handle.
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0x0200_0000)
        .open(path)?
        .sync_all()
}

/// Duplicate the borrowed standard input; never take ownership of descriptor/handle zero.
#[cfg(unix)]
pub fn stdin_file() -> io::Result<std::fs::File> {
    use std::os::fd::AsFd;
    Ok(std::fs::File::from(
        std::io::stdin().as_fd().try_clone_to_owned()?,
    ))
}
#[cfg(windows)]
pub fn stdin_file() -> io::Result<std::fs::File> {
    use std::os::windows::io::AsHandle;
    Ok(std::fs::File::from(
        std::io::stdin().as_handle().try_clone_to_owned()?,
    ))
}
/// Recover an OS path component from the bytes returned by `as_encoded_bytes`.
#[cfg(unix)]
pub fn os_string(bytes: &[u8]) -> io::Result<std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    Ok(std::ffi::OsString::from_vec(bytes.to_vec()))
}
#[cfg(windows)]
pub fn os_string(bytes: &[u8]) -> io::Result<std::ffi::OsString> {
    use std::os::windows::ffi::OsStringExt;
    // Decode WTF-8, including isolated surrogates, without assuming UTF-8 validity.
    let mut units = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let first = bytes[i];
        let (n, mut value) = match first {
            0..=127 => (1, u32::from(first)),
            194..=223 => (2, u32::from(first & 31)),
            224..=239 => (3, u32::from(first & 15)),
            240..=244 => (4, u32::from(first & 7)),
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        for j in 1..n {
            let b = *bytes.get(i + j).ok_or(io::ErrorKind::InvalidData)?;
            if b & 192 != 128 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            value = (value << 6) | u32::from(b & 63);
        }
        if value > 0x10ffff || (n > 1 && value < [0, 0, 128, 2048, 65536][n]) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if value <= 65535 {
            units.push(value as u16);
        } else {
            let v = value - 65536;
            units.push(0xd800 | (v >> 10) as u16);
            units.push(0xdc00 | (v & 1023) as u16);
        }
        i += n;
    }
    Ok(std::ffi::OsString::from_wide(&units))
}
/// An absolute path read as text, in the form canonicalisation gives, without asking the
/// system: on Windows a path that begins with a drive letter is given the `\\?\` start and
/// its drive letter in upper case, as canonicalisation always gives it (`c:\a` becomes
/// `\\?\C:\a`); every other path, and every path elsewhere, is unchanged.
pub fn canonical_form(path: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(p)) = path.components().next()
        && let std::path::Prefix::Disk(letter) = p.kind()
    {
        let mut out =
            std::path::PathBuf::from(format!(r"\\?\{}:", char::from(letter.to_ascii_uppercase())));
        out.extend(path.components().skip(1));
        return out;
    }
    path
}

/// A foreign program's command whose address space, processor time and core files the
/// system limits before it runs (README, "Contained programs"). On Linux the limits are set by
/// util-linux `prlimit` (`/usr/bin/prlimit`, `/bin/prlimit`), which then runs the program;
/// the environment is emptied but for `env`. Elsewhere no such containment exists without
/// unsafe code: the reason is returned and nothing is run.
pub fn contained(
    program: &Path,
    args: &[std::ffi::OsString],
    memory_bytes: u64,
    cpu_seconds: u64,
    env: &[(&str, &str)],
) -> Result<std::process::Command, String> {
    #[cfg(target_os = "linux")]
    {
        let limiter = ["/usr/bin/prlimit", "/bin/prlimit"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.is_file())
            .ok_or("no prlimit program (util-linux) to limit a foreign program")?;
        let mut c = std::process::Command::new(limiter);
        c.arg(format!("--as={memory_bytes}"))
            .arg(format!("--cpu={cpu_seconds}"))
            .arg("--core=0")
            .arg(program)
            .args(args)
            .env_clear();
        for (k, v) in env {
            c.env(k, v);
        }
        Ok(c)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (program, args, memory_bytes, cpu_seconds, env);
        Err("a foreign program's memory cannot be limited on this platform".into())
    }
}

/// A child started without a console window of its own. On Windows a console program started
/// by a program that has no console (`jsr-run`, a program with a window) otherwise opens a
/// terminal window; the standard library's flag for the child's creation prevents it. Elsewhere
/// nothing changes.
pub fn no_window(command: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// How long a process that this one started has worked: its processor time, all its threads
/// together. None where the system does not say.
#[cfg(target_os = "linux")]
pub fn worked(id: u32) -> Option<std::time::Duration> {
    let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
    // The name in brackets can hold anything; user and system time follow it as the 12th and
    // 13th field, in the hundredths of a second Linux promises to programs.
    let mut times = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let mut next = || times.next()?.parse::<u64>().ok();
    Some(std::time::Duration::from_millis((next()? + next()?) * 10))
}
#[cfg(windows)]
pub use jsr_confine::worked;
#[cfg(not(any(target_os = "linux", windows)))]
pub fn worked(_: u32) -> Option<std::time::Duration> {
    None
}

mod reader_command;
#[cfg(windows)]
pub use jsr_confine::media;
pub use reader_command::{ReaderChild, document_helper_command, spawn_reader};
#[cfg(windows)]
pub use reader_command::{reader_loader_failure, relay_reader, spawn_player};
pub mod installed;
mod local_time;
pub use local_time::local_offset;
mod places;
#[cfg(target_os = "linux")]
pub mod reader_rights;
pub use places::{
    GUIDE_FOLDERS, PLACE_MARKER, PlaceKind, Places, absolute_choice, choice_bytes, environment,
    name_ends_with, name_key, names_equal, one_of, path_within, place_marker,
    thunderbird_folders_in, windows_places,
};

pub mod met;
pub mod owned;
mod sealed;
pub use sealed::{Held, INPUT, never_started, sealed, sealed_on, sealed_over, sealing_lacks};
#[cfg(feature = "letter")]
pub mod power;
#[cfg(feature = "letter")]
pub mod window;

/// Locale used for defaults. Unix processes receive it from their login
/// environment. Windows also has a per-user regional format setting.
pub fn user_locale() -> Option<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()));
    #[cfg(windows)]
    if locale.is_none() {
        static REGIONAL_FORMAT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        return REGIONAL_FORMAT
            .get_or_init(|| {
                let name = international("", "LocaleName", "REG_SZ")?;
                Some(name.replace('-', "_"))
            })
            .clone();
    }
    locale
}

/// What Windows keeps for this person under `International`.
#[cfg(windows)]
fn international(below: &str, name: &str, kind: &str) -> Option<String> {
    let root = std::env::var_os("SystemRoot")?;
    let program = Path::new(&root).join("System32").join("reg.exe");
    let output = no_window(&mut std::process::Command::new(program))
        .arg("query")
        .arg(format!(r"HKCU\Control Panel\International{below}"))
        .args(["/v", name])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    std::str::from_utf8(&output.stdout)
        .ok()?
        .lines()
        .find_map(|line| {
            let mut fields = line.split_ascii_whitespace();
            (fields.next()? == name && fields.next()? == kind)
                .then(|| fields.next().map(str::to_owned))
                .flatten()
        })
}

/// The languages this computer shows its programs in, the most wanted first. Not `user_locale`: on
/// Windows that is the format of dates and numbers, which can be another one.
pub fn shown_languages() -> Vec<String> {
    // The program that reads files loads none of the window's libraries: it reads the same list
    // where the system keeps it.
    #[cfg(all(windows, not(feature = "letter")))]
    {
        let list = international(r"\User Profile", "Languages", "REG_MULTI_SZ");
        let list = list.unwrap_or_default();
        list.split(r"\0").map(str::to_owned).collect()
    }
    #[cfg(all(windows, feature = "letter"))]
    {
        use windows::System::UserProfile::GlobalizationPreferences;
        GlobalizationPreferences::Languages()
            .map(|all| all.into_iter().map(|name| name.to_string()).collect())
            .unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        wanted_languages(|key| std::env::var(key).ok())
    }
}

/// As programs with gettext read them: the first of these variables that is set gives the language,
/// and unless it says "none", LANGUAGE can hold a whole list to go before it.
#[cfg(not(windows))]
fn wanted_languages(read: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let set = |key| read(key).filter(|value| !value.is_empty());
    let Some(one) = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set) else {
        return Vec::new();
    };
    let none = matches!(one.split('.').next(), Some("C" | "POSIX"));
    let list = set("LANGUAGE").filter(|_| !none).unwrap_or_default();
    let list = list.split(':').filter(|name| !name.is_empty());
    list.map(str::to_owned).chain([one.clone()]).collect()
}

#[cfg(all(test, not(windows)))]
#[test]
fn the_language_of_programs_is_read_as_other_programs_read_it() {
    let asked = |set: &[(&str, &str)]| {
        wanted_languages(|key| {
            let hit = set.iter().find(|(name, _)| *name == key);
            hit.map(|(_, value)| (*value).to_owned())
        })
    };
    assert_eq!(asked(&[]), [""; 0]);
    assert_eq!(asked(&[("LANG", "de_AT.UTF-8")]), ["de_AT.UTF-8"]);
    let both = [("LANG", "de_DE.UTF-8"), ("LC_MESSAGES", "en_US.UTF-8")];
    assert_eq!(asked(&both), ["en_US.UTF-8"]);
    assert_eq!(asked(&[("LANG", "de_DE"), ("LC_ALL", "")]), ["de_DE"]);
    let list = [("LANG", "en_US.UTF-8"), ("LANGUAGE", "nds:de:en")];
    assert_eq!(asked(&list), ["nds", "de", "en", "en_US.UTF-8"]);
    assert_eq!(
        asked(&[("LANG", "C.UTF-8"), ("LANGUAGE", "de")]),
        ["C.UTF-8"]
    );
}

/// Whether the system refuses to write a program file because it is running or loaded.
pub fn program_in_use(path: &Path) -> bool {
    const REFUSAL: i32 = if cfg!(windows) { 32 } else { 26 };
    match std::fs::OpenOptions::new().write(true).open(path) {
        // An update may have put a new file here while the old one still runs.
        #[cfg(target_os = "linux")]
        Ok(_) => runs(path),
        #[cfg(not(target_os = "linux"))]
        Ok(_) => false,
        Err(e) if e.raw_os_error() == Some(REFUSAL) => true,
        // Installed for the whole computer: nobody may write it, running or not.
        #[cfg(target_os = "linux")]
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => runs(path),
        Err(_) => false,
    }
}

/// Whether one of this person's processes runs this program file, or the one it replaced.
#[cfg(target_os = "linux")]
fn runs(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // The kernel's own name for a file that is no longer under its name.
    let mut replaced = path.canonicalize().unwrap_or_default().into_os_string();
    replaced.push(" (deleted)");
    let file = |path: &Path| std::fs::metadata(path).map(|m| (m.dev(), m.ino()));
    let Ok(program) = file(path) else {
        return false;
    };
    std::fs::read_dir("/proc").is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let exe = entry.path().join("exe");
            let Ok(runs) = file(&exe) else {
                return false;
            };
            // A file can really have the name of a replaced one.
            let was_here = || {
                std::fs::read_link(&exe).is_ok_and(|exe| exe == *replaced)
                    && file(Path::new(&replaced)).ok() != Some(runs)
            };
            runs == program || (was_here() && !installed::planted("replaced-program-unseen"))
        })
    })
}

/// Whether what a person's folders hold here is a link or a junction, so that what is found
/// behind it lies elsewhere. A file or folder that OneDrive keeps in step has the same mark in
/// Windows without being one.
pub fn leads_elsewhere(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// Whether this is anything but a plain file or folder, for places of JustSearch's own. Not for
/// a person's files: see [`leads_elsewhere`].
pub fn linked(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    m.is_symlink()
}
