//! A newer version, fetched and kept until it is installed. Beside the package lie the list that
//! names it and the list's signature, and nothing here is believed for lying here: whoever wants to
//! install asks `ready` and `Ready::whole`, which ask the signature again.
use super::models::{allowed, curl};
use jsr_engine::plant;
use jsr_sys::{PlaceKind, Places, owned};
use jsr_update::{Keys, Package, Release, System, Version};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

/// In the place of the runs.
pub const FOLDER: &str = "update";
pub(super) const LIST: &str = "version.json";
pub(super) const SIGNATURE: &str = "version.json.sig";
/// Where the copy of `jsr` stands that waits for the window's end, out of the change's way.
pub const WORK: &str = "update-work";
const PART: &str = "package.part";
const LOCK: &str = "update-lock";
/// Where GitHub hands a release's files out.
pub const HOSTS: [&str; 2] = ["github.com", "*.githubusercontent.com"];
const REDIRECTS: usize = 4;
/// For one file, however slow the line is; what is there by then is gone on with next time.
const PATIENCE: Duration = Duration::from_secs(3 * 3600);
/// Room that stays free on the disk besides the package and what it unpacks to.
const ROOM: u64 = 200 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Another window or program is at it.
    Busy,
    Stopped,
    NoCurl,
    NoAnswer,
    NoRoom,
    /// The bytes aren't those the list names. They are gone.
    Wrong,
    Disk,
}

impl From<io::Error> for Why {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::WouldBlock => Self::Busy,
            _ => Self::Disk,
        }
    }
}

/// Names within the folder that are ours, for deleting all data.
pub(super) fn own_name(name: &str) -> bool {
    name == LIST || name == SIGNATURE || name == PART || name.starts_with("package-")
}

pub(super) fn own_lock(name: &str) -> bool {
    name == LOCK
}

/// Ends a download from another thread, at once and for good.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<(Option<Child>, bool)>>);

impl Stop {
    fn held(&self) -> MutexGuard<'_, (Option<Child>, bool)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn now(&self) {
        let mut held = self.held();
        held.1 = true;
        if let Some(child) = held.0.as_mut() {
            let _ = child.kill();
        }
    }

    pub fn stopped(&self) -> bool {
        self.held().1 && !plant("update-goes-on-after-a-no")
    }

    /// Whether it ended well, and what it said.
    fn run(&self, mut command: Command) -> Result<(Option<i32>, String), Why> {
        let out = {
            let mut held = self.held();
            if held.1 {
                return Err(Why::Stopped);
            }
            let mut child = command.spawn().map_err(|_| Why::NoCurl)?;
            let out = child.stdout.take();
            held.0 = Some(child);
            out
        };
        let mut said = String::new();
        if let Some(out) = out {
            let _ = out.take(16 * 1024).read_to_string(&mut said);
        }
        let child = self.held().0.take();
        let code = child.and_then(|mut child| child.wait().ok()?.code());
        if self.stopped() {
            return Err(Why::Stopped);
        }
        Ok((code, said))
    }
}

/// Where the packages of a release lie. The name comes from a signed list and is a plain one.
pub fn address(version: Version, name: &str) -> String {
    format!("https://github.com/justsearch-app/justsearch/releases/download/v{version}/{name}")
}

/// Another server than GitHub: one on this computer, for trying things out.
#[derive(Clone, Debug)]
pub enum Source {
    GitHub,
    #[cfg(any(debug_assertions, feature = "trial"))]
    Here(String),
}

impl Source {
    fn address(&self, version: Version, name: &str) -> (String, &'static str) {
        match self {
            Self::GitHub => (address(version, name), "=https"),
            #[cfg(any(debug_assertions, feature = "trial"))]
            Self::Here(base) => (format!("{base}/{name}"), "=http"),
        }
    }
}

/// Fetches the package of this system and keeps it with its list. What was there of another
/// version goes. Going on where an earlier download was cut is the usual case.
pub fn fetch(
    places: &Places,
    (list, signature): (&[u8], &[u8]),
    keys: &Keys,
    (system, from): (System, &Source),
    stop: &Stop,
) -> Result<(), Why> {
    if stop.stopped() {
        return Err(Why::Stopped);
    }
    let release = keys.read(list, signature).ok_or(Why::Wrong)?;
    let package = release.package(system).ok_or(Why::Wrong)?;
    owned::ensure(&places.run, PlaceKind::Run)?;
    let _held = owned::lock(&places.run.join(LOCK), false)?;
    let folder = places.run.join(FOLDER);
    let same = small(&folder.join(LIST)).is_ok_and(|kept| kept == list);
    if !same {
        empty(&folder)?;
        // It is still there when somebody else's file lies in it.
        if !folder.is_dir() {
            owned::make_folder(&folder)?;
        }
    }
    let (part, whole) = (folder.join(PART), folder.join(kept_name(&package)));
    if size(&whole) == Some(package.size) {
        return Ok(());
    }
    put(&folder.join(SIGNATURE), signature)?;
    put(&folder.join(LIST), list)?;
    let there = size(&part).unwrap_or(0);
    if there > package.size {
        owned::remove_entry(&part)?;
    }
    // The package once more to unpack it, and what it unpacks to is about three times as much.
    let needed = package.size.saturating_mul(5).saturating_add(ROOM);
    if jsr_sys::available_space(&folder)? < needed.saturating_sub(there) {
        return Err(Why::NoRoom);
    }
    if size(&part) != Some(package.size) {
        load(
            &part,
            &package,
            from.address(release.version, &package.name),
            stop,
        )?;
    }
    if !package.is(owned::open_read(&part)?)? {
        owned::remove_entry(&part)?;
        return Err(Why::Wrong);
    }
    if stop.stopped() {
        return Err(Why::Stopped);
    }
    owned::rename(&part, &whole)?;
    Ok(jsr_sys::flush_directory(&folder)?)
}

fn load(
    part: &Path,
    package: &Package,
    (mut url, protocol): (String, &str),
    stop: &Stop,
) -> Result<(), Why> {
    let began = Instant::now();
    let tool = curl().ok_or(Why::NoCurl)?;
    for _ in 0..=REDIRECTS {
        let there = size(part).unwrap_or(0);
        let time = PATIENCE.checked_sub(began.elapsed()).ok_or(Why::NoAnswer)?;
        let mut command = Command::new(&tool);
        // A redirect is answered with 47 and leaves the file alone; where it leads is looked at here.
        jsr_sys::no_window(&mut command)
            .args(["-q", "--fail", "--silent", "--globoff", "--proto", protocol])
            .args(["--location", "--max-redirs", "0", "--connect-timeout", "30"])
            .args(["--speed-limit", "500", "--speed-time", "60", "--max-time"])
            .arg(time.as_secs().max(1).to_string())
            .args(["--max-filesize", &(package.size - there).to_string()])
            .args([
                "--user-agent",
                "JustSearch",
                "--continue-at",
                "-",
                "--output",
            ])
            .arg(part)
            .args(["--write-out", "%{response_code} %{redirect_url}", &url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let (code, said) = stop.run(command)?;
        let received = size(part).unwrap_or(0);
        if received > package.size {
            // More than was told: none of it can be right.
            owned::remove_entry(part)?;
            return Err(Why::Wrong);
        }
        match (code, said.split_once(' ')) {
            (Some(0), _) if received == package.size => return Ok(()),
            (Some(47), Some((_, to))) if allowed(to, &HOSTS) => url = to.to_owned(),
            // The server can't go on in the middle: from the beginning next time.
            (Some(33), _) => {
                owned::remove_entry(part)?;
                return Err(Why::NoAnswer);
            }
            _ => return Err(Why::NoAnswer),
        }
    }
    Err(Why::NoAnswer)
}

/// A package that lies ready, by a list that is signed.
pub struct Ready {
    pub release: Release,
    pub package: Package,
    pub path: PathBuf,
    told: (Vec<u8>, Vec<u8>),
}

/// What lies ready and is newer than `own`. A look only: the bytes are read by `whole`.
pub fn ready(places: &Places, keys: &Keys, system: System, own: Version) -> Option<Ready> {
    let goes_back = plant("update-goes-backwards");
    kept(places, keys, system, |version| version > own || goes_back)
}

/// The same for an installation that was cut, also if this very program came from it already: one
/// that is exchanged counts itself as the newer version.
pub fn mending(places: &Places, keys: &Keys, system: System, own: Version) -> Option<Ready> {
    kept(places, keys, system, |version| version >= own)
}

fn kept(
    places: &Places,
    keys: &Keys,
    system: System,
    fits: impl Fn(Version) -> bool,
) -> Option<Ready> {
    let folder = places.run.join(FOLDER);
    let told = (
        small(&folder.join(LIST)).ok()?,
        small(&folder.join(SIGNATURE)).ok()?,
    );
    let release = keys.read(&told.0, &told.1)?;
    if !fits(release.version) {
        return None;
    }
    let package = release.package(system)?;
    let path = folder.join(kept_name(&package));
    (size(&path) == Some(package.size)).then_some(Ready {
        release,
        package,
        path,
        told,
    })
}

/// The system's package manager was cut while it changed JustSearch. Asked as nobody in particular.
pub fn half_done() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let asked = Command::new("/usr/bin/dpkg-query")
        .args([
            "--show",
            "--showformat=${db:Status-Want} ${db:Status-Status}",
        ])
        .arg("justsearch-desktop")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    asked.is_ok_and(|told| told.status.success() && half(told.stdout.trim_ascii()))
}

fn half(state: &[u8]) -> bool {
    state.starts_with(b"install ") && state != b"install installed"
}

/// The list and signature of a download that was cut, for going on with it.
pub fn begun(places: &Places) -> Option<(Vec<u8>, Vec<u8>)> {
    let folder = places.run.join(FOLDER);
    size(&folder.join(PART))?;
    let kept = |name| small(&folder.join(name)).ok();
    Some((kept(LIST)?, kept(SIGNATURE)?))
}

impl Ready {
    /// Whether the disk has the room that was asked for before the download, for unpacking it. An
    /// update that begins without fills the disk, and nothing can even be said about it.
    pub fn has_room(&self) -> bool {
        let needed = self.package.size.saturating_mul(4).saturating_add(ROOM);
        jsr_sys::available_space(self.path.parent().unwrap_or(&self.path))
            .map_or(true, |there| there >= needed)
            || plant("update-begins-without-room")
    }

    /// The list and its signature, for whoever asks them again.
    pub fn told(&self) -> (&[u8], &[u8]) {
        (&self.told.0, &self.told.1)
    }

    /// The package, open, and every byte of it as the list says. On Windows nobody can write to
    /// it as long as it is held.
    pub fn whole(&self) -> io::Result<Option<File>> {
        let mut how = File::options();
        how.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 1;
            how.share_mode(FILE_SHARE_READ);
        }
        if size(&self.path).is_none() {
            return Ok(None);
        }
        let mut file = how.open(&self.path)?;
        let right = self.package.is(&file)?;
        file.rewind()?;
        Ok(right.then_some(file))
    }
}

/// A copy of `jsr` that a change of the programs neither ends nor waits for.
pub fn waiter(places: &Places, programs: &Path) -> io::Result<PathBuf> {
    owned::ensure(&places.run, PlaceKind::Run)?;
    let name = format!("jsr{}", std::env::consts::EXE_SUFFIX);
    let folder = places.run.join(WORK);
    tidy(places);
    if !folder.is_dir() {
        owned::make_folder(&folder)?;
    }
    let copy = folder.join(&name);
    let mut to = owned::create(&copy)?;
    io::copy(&mut owned::open_read(&programs.join(&name))?, &mut to)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        to.set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    to.sync_all()?;
    Ok(copy)
}

/// The waiter of an earlier update. One that still works keeps its file on Windows, until later.
pub fn tidy(places: &Places) {
    let folder = places.run.join(WORK);
    let ours = fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir() && !jsr_sys::linked(&m));
    if ours {
        let name = format!("jsr{}", std::env::consts::EXE_SUFFIX);
        let _ = owned::remove_entry(&folder.join(name));
        let _ = owned::remove_empty_folder(&folder);
    }
}

pub(super) fn own_waiter(name: &str) -> bool {
    name.strip_suffix(std::env::consts::EXE_SUFFIX) == Some("jsr")
}

/// After a No, an installation, or a version that was withdrawn.
pub fn discard(places: &Places) -> Result<(), Why> {
    if !places.run.join(FOLDER).is_dir() {
        return Ok(());
    }
    owned::check(&places.run, PlaceKind::Run)?;
    let began = Instant::now();
    // A download that is just being ended still holds the lock for a moment.
    let _held = loop {
        match owned::lock(&places.run.join(LOCK), false) {
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    && began.elapsed() < Duration::from_secs(2) =>
            {
                thread::sleep(Duration::from_millis(20));
            }
            held => break held?,
        }
    };
    empty(&places.run.join(FOLDER))
}

/// Only what has a name of ours goes, and the folder if nothing else is in it.
fn empty(folder: &Path) -> Result<(), Why> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if jsr_sys::linked(&fs::symlink_metadata(folder)?) {
        return Err(Why::Disk);
    }
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(own_name) {
            owned::remove_entry(&entry.path())?;
        }
    }
    let _ = owned::remove_empty_folder(folder);
    Ok(())
}

/// The ending decides what Windows and apt take it for.
fn kept_name(package: &Package) -> String {
    format!("package-{}", package.name)
}

fn size(path: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    (meta.is_file() && !jsr_sys::linked(&meta)).then_some(meta.len())
}

fn small(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    let most = jsr_update::LARGEST_LIST + 1;
    owned::open_read(path)?.take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok() {
        owned::remove_entry(path)?;
    }
    let mut file = owned::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[path = "update_tests.rs"]
#[cfg(test)]
mod update_tests;
