//! `jsr programs`: the installer's work on the folder of installed programs. The installer
//! unpacks, shows its messages and makes the shortcut; everything that could leave a person
//! without a working program happens here (README.md, "Installed programs").
use super::{newer_refusal, place_gone, take_run_lock, ties};
use crate::usage;
use jsr_api::{
    Scheduled,
    personal::{erase, refuse_newer, schedule_off_by_name, stop},
};
use jsr_engine::{Result, hex, plant};
use jsr_sys::{PlaceKind, Places, installed::PROGRAM_LIST, owned};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(crate) const USAGE: &str = "programs install <unpacked folder> <program folder> [--wait <seconds>] [--told <new file>] | programs remove <program folder> [--data] [--wait <seconds>] [--told <new file>]";
/// The installer makes this file on the person's computer, so no list can name its content.
const UNINSTALLER: &str = "uninstall.exe";
pub(super) const WINDOW: &str = if cfg!(windows) {
    "letter.exe"
} else {
    "letter"
};
pub(super) const SEARCH: &str = if cfg!(windows) { "jsr.exe" } else { "jsr" };
/// A run stops at its next commit; a long file can hold that up.
pub(super) const WAIT: Duration = Duration::from_secs(120);
/// Helpers of a run that has just ended, and a virus scanner reading new files, let go soon.
const SETTLE: Duration = Duration::from_secs(10);

/// Why nothing was changed. The exit status tells the installer which message to show.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stop {
    Window,
    Run,
    InUse,
    Download,
    Newer,
    Partly(String),
    Data(String),
    Schedule(String),
    Refused(String),
}

impl Stop {
    pub(super) fn code(&self) -> u8 {
        match self {
            Self::Refused(_) => 1,
            Self::Window => 10,
            Self::Run => 11,
            Self::InUse => 12,
            Self::Schedule(_) => 13,
            // 14 to 16 are the setup's own.
            Self::Partly(_) => 17,
            Self::Newer => 18,
            Self::Download => 19,
            Self::Data(_) => 20,
        }
    }

    pub(super) fn words(&self) -> &str {
        match self {
            Self::Window => "the JustSearch window is open",
            Self::Run => "a background check is still working",
            Self::InUse => "another program is using JustSearch, for example an assistant",
            Self::Download => "a download for JustSearch is still under way",
            Self::Newer => jsr_store::NEWER_DATA,
            Self::Schedule(why) | Self::Refused(why) | Self::Partly(why) | Self::Data(why) => why,
        }
    }
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        Self::Refused(error.to_string())
    }
}

type Done<T> = std::result::Result<T, Stop>;

fn refused<T>(why: impl Into<String>) -> Done<T> {
    Err(Stop::Refused(why.into()))
}

/// The setup shows at most 1023 characters of a message, and adds some of its own.
pub(super) const SETUP_ROOM: usize = 500;

pub(crate) fn command(args: &[OsString]) -> Result<u8> {
    if let [word, rest @ ..] = args
        && word == "renew"
    {
        // This copy lies in the run place, where the usual look refuses programs.
        if !plant("renew-looks-elsewhere") {
            jsr_sys::installed::enter_unchecked()?;
        }
        return super::renew::command(rest);
    }
    let (args, told) = match args {
        [rest @ .., flag, file] if flag == "--told" => (rest, Some(Path::new(file))),
        _ => (args, None),
    };
    let (args, wait) = match args {
        [rest @ .., flag, seconds] if flag == "--wait" => {
            let seconds = seconds.to_str().and_then(|s| s.parse().ok());
            (
                rest,
                Duration::from_secs(seconds.ok_or_else(|| usage(USAGE))?),
            )
        }
        _ => (args, WAIT),
    };
    // A profile that cannot be entered has no run of ours working on it, and must not
    // keep anyone from installing the programs that could explain it.
    let (args, data) = match args {
        [rest @ .., flag] if flag == "--data" => (rest, true),
        _ => (args, false),
    };
    let entered = match args {
        [] => return Err(usage(USAGE)),
        _ => jsr_sys::installed::enter().and_then(|()| Places::find()),
    };
    let refusal = entered.as_ref().err().map(ToString::to_string);
    let places = entered.ok();
    let said = RefCell::new(String::new());
    let done = match args {
        [word, staged, target] if word == "install" && !data => {
            absolute(staged).and_then(|staged| {
                let target = absolute(target)?;
                // Older programs could not open what is here, and could not be told apart
                // from a broken installation.
                if let Some(places) = &places
                    && let Err(error) = refuse_newer(places)
                    && newer_refusal(&error.into())
                    && !plant("programs-older-over-newer")
                {
                    return Err(Stop::Newer);
                }
                install(&staged, &target, || {
                    stand_aside(places.as_ref(), &target, wait)
                })
            })
        }
        [word, target] if word == "remove" => absolute(target).and_then(|target| {
            remove(
                &target,
                || {
                    let hold = stand_aside(places.as_ref(), &target, wait)?;
                    if data {
                        // Refused before anything is taken away, and said why.
                        match (&places, refusal) {
                            (Some(places), _) => erase::look(places).map(|_| ()),
                            (None, why) => Err(io::Error::other(why.unwrap_or_default()).into()),
                        }
                        .map_err(|e| Stop::Data(e.message))?;
                    }
                    Ok(hold)
                },
                || {
                    if places.is_none() {
                        // Settings and data that cannot be used must not keep the programs here.
                        if plant("programs-need-the-profile") {
                            return Err(Stop::Schedule("the profile cannot be read".into()));
                        }
                        jsr_sys::installed::enter_unchecked()?;
                    }
                    if let Some(places) = places.as_ref().filter(|_| data) {
                        // Before the programs: what cannot be deleted now needs them again.
                        said.replace(super::data::all(places, &target, SETUP_ROOM)?);
                        return Ok(());
                    }
                    schedule_off()?;
                    // Before the programs: both start one of them, and a removal that was cut
                    // short is started again only while `jsr` is there.
                    said.replace(
                        ties::take(&target, true)
                            .left(SETUP_ROOM / 3)
                            .unwrap_or_default(),
                    );
                    Ok(())
                },
            )
        }),
        _ => return Err(usage(USAGE)),
    };
    let (code, said) = match &done {
        Ok(()) => (0, said.into_inner()),
        Err(why) => (why.code(), why.words().to_owned()),
    };
    if !said.is_empty() {
        println!("{said}");
    }
    if let Some(told) = told {
        // The setup's own reading of the line above would lose every letter beyond ASCII.
        let bytes: Vec<u8> = said.encode_utf16().flat_map(u16::to_le_bytes).collect();
        owned::create(told)?.write_all(&bytes)?;
    }
    Ok(code)
}

fn absolute(path: &OsString) -> Done<PathBuf> {
    let path = PathBuf::from(path);
    if path.is_absolute() && path.file_name().is_some() {
        Ok(path)
    } else {
        refused("expected the full path of a folder")
    }
}

/// Each program file by name with its SHA-256.
type List = BTreeMap<String, String>;

fn parse(text: &str) -> Option<List> {
    let mut list = List::new();
    for line in text.lines() {
        let (hash, name) = line.split_once("  ")?;
        let plain = name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && !name.starts_with('.')
            && !name.eq_ignore_ascii_case(PROGRAM_LIST)
            && !name.eq_ignore_ascii_case(UNINSTALLER);
        let hashed = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        if !plain || !hashed || list.keys().any(|known| known.eq_ignore_ascii_case(name)) {
            return None;
        }
        list.insert(name.to_owned(), hash.to_ascii_lowercase());
    }
    (!list.is_empty()).then_some(list)
}

fn read_list(folder: &Path) -> Done<List> {
    let bytes = owned::read(&folder.join(PROGRAM_LIST))?;
    match std::str::from_utf8(&bytes).ok().and_then(parse) {
        Some(list) => Ok(list),
        // Left behind by `remove` beside files that are not ours.
        None if bytes.is_empty() => Ok(List::new()),
        None => refused("the list of program files is damaged"),
    }
}

enum Found {
    Nothing,
    /// An empty folder, or a folder with our list.
    Ours(Option<List>),
}

/// Only a folder that is empty or holds our list is ever renamed or emptied.
fn look(folder: &Path) -> Done<Found> {
    let meta = match fs::symlink_metadata(folder) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Found::Nothing),
        Err(e) => return Err(e.into()),
    };
    if jsr_sys::linked(&meta) || !meta.is_dir() {
        return refused("the program folder is a link or a file");
    }
    if fs::read_dir(folder)?.next().is_none() {
        return Ok(Found::Ours(None));
    }
    match fs::symlink_metadata(folder.join(PROGRAM_LIST)) {
        Ok(_) => Ok(Found::Ours(Some(read_list(folder)?))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if plant("programs-adopt-foreign") {
                return Ok(Found::Ours(None));
            }
            refused("the program folder holds files that are not JustSearch's")
        }
        Err(e) => Err(e.into()),
    }
}

fn beside(target: &Path, ending: &str) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(ending);
    target.with_file_name(name)
}

fn retry(until: Duration, mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let began = Instant::now();
    loop {
        match action() {
            Err(_) if began.elapsed() < until => std::thread::sleep(Duration::from_millis(100)),
            result => return result,
        }
    }
}

/// After an installation that was cut short between its two renames: the last programs stand under
/// the other name, and nothing of ours could be started any more. They come back.
#[cfg(windows)]
pub(super) fn repair(target: &Path) -> bool {
    let whole = |folder: &Path| matches!(look(folder), Ok(Found::Ours(Some(list))) if !list.is_empty() && folder.join(WINDOW).is_file());
    let old = beside(target, ".old");
    if !whole(target) && whole(&old) {
        let _ = owned::remove_empty_folder(target);
        let _ = retry(SETTLE, || owned::rename(&old, target));
    }
    whole(target)
}

fn install<H>(staged: &Path, target: &Path, aside: impl FnOnce() -> Done<H>) -> Done<()> {
    let list = read_list(staged)?;
    if list.is_empty() {
        return refused("the list of program files is damaged");
    }
    let (new, old) = (beside(target, ".new"), beside(target, ".old"));
    if let Some(parent) = target.parent() {
        owned::make_folders(parent)?;
    }
    // An earlier installation that was cut short: between the two renames the last
    // programs stand under the other name; after them, only the tidying is left.
    let mut last = look(target)?;
    match look(&old)? {
        Found::Ours(Some(_)) if matches!(last, Found::Nothing) => {
            owned::rename(&old, target)?;
            last = look(target)?;
        }
        Found::Ours(Some(_)) => tidy(&old, target)?,
        Found::Ours(None) => owned::remove_empty_folder(&old)?,
        Found::Nothing => {}
    }
    empty_unfinished(&new)?;
    let copied = copy(staged, &new, &list);
    if copied.is_err() {
        let _ = empty_unfinished(&new);
    }
    copied?;
    stop("programs-copied");
    let swapped = aside().and_then(|_hold| {
        if matches!(last, Found::Ours(_)) {
            retry(SETTLE, || owned::rename(target, &old)).map_err(|_| Stop::InUse)?;
        }
        stop("programs-apart");
        if cfg!(feature = "planted")
            && std::env::var("JSR_STOP_RUN").as_deref() == Ok("programs-lost")
        {
            // As a virus scanner could do between the two renames.
            empty_unfinished(&new)?;
        }
        let placed = retry(SETTLE, || owned::rename(&new, target));
        if let Err(error) = placed {
            if matches!(last, Found::Ours(_)) && !plant("programs-not-restored") {
                retry(SETTLE, || owned::rename(&old, target))?;
            }
            return Err(error.into());
        }
        if cfg!(feature = "planted")
            && std::env::var("JSR_STOP_RUN").as_deref() == Ok("programs-spoiled")
        {
            owned::remove_entry(&target.join(WINDOW))?;
        }
        if let Err(why) = whole(target, &list)
            && !plant("programs-not-looked-at-again")
            && !plant("programs-unchecked")
        {
            retry(SETTLE, || owned::rename(target, &new))?;
            if matches!(last, Found::Ours(_)) {
                retry(SETTLE, || owned::rename(&old, target))?;
            }
            return Err(why);
        }
        if let Some(parent) = target.parent() {
            jsr_sys::flush_directory(parent)?;
        }
        Ok(())
    });
    if swapped.is_err() {
        let _ = empty_unfinished(&new);
    }
    swapped?;
    stop("programs-swapped");
    if plant("programs-update-disconnects") {
        ties::take(target, true);
    }
    if matches!(last, Found::Ours(_)) {
        // The new programs are in place. What cannot be tidied now is tidied next time.
        let _ = tidy(&old, target);
    }
    Ok(())
}

/// A virus scanner can take a file away as soon as it stands in its place. The last programs
/// are still there then.
fn whole(folder: &Path, list: &List) -> Done<()> {
    for (name, hash) in list {
        let sum = owned::open_read(&folder.join(name)).and_then(|mut file| {
            let mut sum = Sha256::new();
            io::copy(&mut file, &mut sum)?;
            Ok(hex(&sum.finalize()))
        });
        if !sum.is_ok_and(|sum| sum == *hash) {
            return refused(format!(
                "{name} was taken away or changed right after it was installed, perhaps by a virus scanner"
            ));
        }
    }
    Ok(())
}

/// `.new` is written only here. It is flat, so a folder inside is somebody else's.
fn empty_unfinished(new: &Path) -> Done<()> {
    let meta = match fs::symlink_metadata(new) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if jsr_sys::linked(&meta) || !meta.is_dir() {
        return refused("a link or a file is in the way of the new programs");
    }
    for entry in fs::read_dir(new)? {
        owned::remove_entry(&entry?.path())?;
    }
    Ok(owned::remove_empty_folder(new)?)
}

fn copy(staged: &Path, new: &Path, list: &List) -> Done<()> {
    owned::make_folder(new)?;
    let uninstaller = staged.join(UNINSTALLER);
    let extra = uninstaller.is_file().then_some((UNINSTALLER, None));
    for (name, hash) in list
        .iter()
        .map(|(name, hash)| (name.as_str(), Some(hash)))
        .chain(extra)
    {
        let mut from = owned::open_read(&staged.join(name))
            .map_err(|e| Stop::Refused(format!("{name} is missing or unreadable: {e}")))?;
        let mut to = owned::create(&new.join(name))?;
        let mut sum = Sha256::new();
        let mut block = vec![0; 1 << 20];
        loop {
            let n = from.read(&mut block)?;
            if n == 0 {
                break;
            }
            sum.update(&block[..n]);
            to.write_all(&block[..n])?;
        }
        to.sync_all()?;
        if hash.is_some_and(|hash| *hash != hex(&sum.finalize())) && !plant("programs-unchecked") {
            return refused(format!("{name} is damaged"));
        }
    }
    let mut file = owned::create(&new.join(PROGRAM_LIST))?;
    file.write_all(&owned::read(&staged.join(PROGRAM_LIST))?)?;
    file.sync_all()?;
    jsr_sys::flush_directory(new)?;
    Ok(())
}

/// Move what is not ours from the last programs' folder to the new one, then remove the rest.
/// The list goes last, so a tidying that is cut short can go on.
fn tidy(old: &Path, target: &Path) -> Done<()> {
    if let Found::Ours(None) = look(old)? {
        return Ok(owned::remove_empty_folder(old)?);
    }
    let list = read_list(old)?;
    for entry in fs::read_dir(old)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_str().is_some_and(|name| is_ours(name, &list)) {
            continue;
        }
        let mut to = target.join(&name);
        let mut number = 1;
        while fs::symlink_metadata(&to).is_ok() {
            let mut other = OsString::from(format!("kept-{number}-"));
            other.push(&name);
            to = target.join(other);
            number += 1;
        }
        owned::rename(&entry.path(), &to)?;
    }
    stop("programs-tidying");
    remove_listed(old, &list)?;
    remove_rest(old)
}

fn is_ours(name: &str, list: &List) -> bool {
    name == PROGRAM_LIST || name == UNINSTALLER || list.contains_key(name)
}

/// What a second start of the uninstaller needs goes last: the program that does this work,
/// then the uninstaller, then the list.
/// The listed files, `jsr` last, so that whatever is cut short can be started again.
fn remove_listed(folder: &Path, list: &List) -> Done<()> {
    let late = |name: &&str| *name == SEARCH && !plant("programs-remove-in-name-order");
    let names = || list.keys().map(String::as_str);
    for (n, name) in names()
        .filter(|name| !late(name))
        .chain(names().filter(late))
        .enumerate()
    {
        retry(SETTLE, || owned::remove_entry(&folder.join(name)))?;
        stop("programs-removing");
        stop(&format!("programs-removing-{n}"));
    }
    Ok(())
}

/// What is left once the programs are gone: the uninstaller, the list and the folder.
fn remove_rest(folder: &Path) -> Done<()> {
    retry(SETTLE, || owned::remove_entry(&folder.join(UNINSTALLER)))?;
    let foreign = fs::read_dir(folder)?
        .flatten()
        .any(|entry| entry.file_name() != PROGRAM_LIST);
    if foreign && !plant("programs-forget-the-folder") {
        // Somebody's own files stay. An empty list says that the folder is still ours, so
        // installing again is not refused because of them.
        return Ok(owned::replace(&folder.join(PROGRAM_LIST), b"")?);
    }
    owned::remove_entry(&folder.join(PROGRAM_LIST))?;
    if fs::read_dir(folder)?.next().is_none() {
        // A terminal can stand in it. An empty folder harms nobody and is used again.
        let _ = owned::remove_empty_folder(folder);
    }
    Ok(())
}

fn remove<H>(
    target: &Path,
    aside: impl FnOnce() -> Done<H>,
    schedule: impl FnOnce() -> Done<()>,
) -> Done<()> {
    let list = match look(target)? {
        Found::Ours(Some(list)) if !list.is_empty() => list,
        _ => return refused("no installed JustSearch programs there"),
    };
    let _hold = aside()?;
    schedule()?;
    let removed = || -> Done<()> {
        // Left by an installation that was cut short.
        if let Ok(Found::Ours(_)) = look(&beside(target, ".old")) {
            tidy(&beside(target, ".old"), target)?;
        }
        empty_unfinished(&beside(target, ".new"))?;
        remove_listed(target, &list)?;
        // The uninstaller first takes the menu entry and Windows' own entry away, then itself:
        // an entry must never be left without the program it starts.
        if target.join(UNINSTALLER).exists() && !plant("programs-take-the-uninstaller") {
            return Ok(());
        }
        remove_rest(target)
    };
    removed().map_err(|why| Stop::Partly(why.words().to_owned()))
}

pub(super) fn schedule_off() -> Done<()> {
    match schedule_off_by_name() {
        // Without a service manager there is no schedule to leave behind.
        Ok(Scheduled::Off { .. } | Scheduled::NoManager { .. }) => Ok(()),
        Ok(Scheduled::Refused(why) | Scheduled::Unschedulable(why)) => Err(Stop::Schedule(why)),
        Ok(_) => Err(Stop::Schedule(
            "the schedule could not be turned off".into(),
        )),
        Err(error) => Err(Stop::Schedule(error.to_string())),
    }
}

/// A window that is closing ends soon.
pub(super) fn until_unused(program: &Path) {
    let began = Instant::now();
    while jsr_sys::program_in_use(program) && began.elapsed() < SETTLE {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The run lock, once a working run has let go of it. None without a run place.
pub(super) fn hold(places: &Places, wait: Duration) -> Done<Option<File>> {
    if !places.run.is_dir() || plant("programs-ignore-run") {
        return Ok(None);
    }
    match owned::check(&places.run, PlaceKind::Run) {
        // A deletion has just taken it.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        checked => checked?,
    }
    // A folder whose marker is still to come: a lock file in it would make it a stranger's.
    if jsr_sys::place_marker(&places.run)?.is_none() && !plant("programs-lock-unmarked-place") {
        return Ok(None);
    }
    hold_runs(places, wait)
}

/// Ask a working run to stop, wait for it, and keep others from starting until the returned
/// lock is dropped. Nothing is ended by force and no choice of the person's is changed.
fn stand_aside(places: Option<&Places>, target: &Path, wait: Duration) -> Done<Option<File>> {
    let window = || jsr_sys::program_in_use(&target.join(WINDOW));
    if window() {
        return Err(Stop::Window);
    }
    let hold = match places {
        Some(places) => hold(places, wait)?,
        None => None,
    };
    let began = Instant::now();
    loop {
        let used = fs::read_dir(target).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| jsr_sys::program_in_use(&entry.path()))
        });
        if !used {
            return Ok(hold);
        }
        if began.elapsed() >= SETTLE {
            return Err(if window() {
                Stop::Window
            } else if places.is_some_and(erase::downloading)
                && !plant("programs-blame-an-assistant")
            {
                Stop::Download
            } else {
                Stop::InUse
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn hold_runs(places: &Places, wait: Duration) -> Done<Option<File>> {
    let path = places.run.join("run-lock");
    let began = Instant::now();
    let mut asked = false;
    loop {
        match take_run_lock(&path) {
            Ok(hold) => return Ok((!place_gone(places)?).then_some(hold)),
            Err(e) if e.kind() == io::ErrorKind::NotFound && !places.run.is_dir() => {
                return Ok(None);
            }
            Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Err(e.into()),
            Err(_) if !asked => {
                // A failure here only means waiting for the end of the run's slice.
                let _ = jsr_settings::interrupt_run(places);
                asked = true;
            }
            Err(_) if began.elapsed() >= wait => return Err(Stop::Run),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}
