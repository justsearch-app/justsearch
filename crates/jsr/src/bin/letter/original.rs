//! The only boundary from a stored reading to a live document. A ticket is
//! neither a filename nor permission to open whatever happens to be there.
use crate::{
    desk::post,
    identity::{Item, Result},
    search::Rack,
};
use jsr_api::Mine;
use jsr_sys::window::{Original, Port};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

const LIMIT: u64 = 512 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(8);
const STALE: &str =
    "This file has changed since it was read. Choose Check now in Settings, then choose it again.";
const CANCELLED: &str = "Another file was chosen before this one opened.";
const UNAVAILABLE: &str =
    "This file can’t be reached. Check its drive and whether you may read it.";
pub(crate) const GONE: &str = "This file is no longer at this place. It was moved, renamed or deleted since the last check, or its drive is not connected.";
const AWAY: &str = "The folder this file was in can’t be reached. Reconnect its drive or share, or check your folders if you moved it.";
const UNSUPPORTED: &str =
    "This type of file can’t be opened from JustSearch. Show it in its folder instead.";

enum OpenProblem {
    DifferentBytes,
    Other(String),
}

impl OpenProblem {
    fn message(self) -> String {
        match self {
            Self::DifferentBytes => STALE.to_owned(),
            Self::Other(message) => message,
        }
    }
}

impl From<String> for OpenProblem {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

impl From<&str> for OpenProblem {
    fn from(message: &str) -> Self {
        Self::Other(message.to_owned())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    pub(super) id: u32,
    ticket: String,
    /// Show the file where it lies instead of opening it.
    #[serde(default)]
    show: bool,
}

struct Job {
    item: Item,
    request: Open,
    started: Instant,
}

#[derive(Default)]
struct Slot {
    next: Option<Job>,
    cancelled: bool,
}

/// The channel carries only a wakeup. Even with the worker busy and the wakeup
/// already sent, the selection can still be replaced or cleared.
#[derive(Clone)]
pub struct Door {
    wake: SyncSender<()>,
    slot: Arc<Mutex<Slot>>,
}

impl Door {
    pub fn start(port: Port, programs: PathBuf) -> std::io::Result<Self> {
        Self::worker(move |job, current| {
            let id = job.request.id;
            let ticket = &job.request.ticket;
            let result = if !current() {
                Err(CANCELLED.into())
            } else if job.request.show {
                show(&programs, &job.item, current).map_err(OpenProblem::from)
            } else {
                launch_exact(&programs, &job.item, current)
            };
            let (error, different_bytes) = match result {
                Ok(()) => (None, false),
                Err(problem) => {
                    let different = matches!(&problem, OpenProblem::DifferentBytes);
                    (Some(problem.message()), different)
                }
            };
            post(
                &port,
                json!({"kind":"handoff","id":id,"ticket":ticket,"state":error.as_deref().and_then(state),"error":error,"differentBytes":different_bytes}),
            );
        })
    }

    fn worker(
        mut handle: impl FnMut(&Job, &dyn Fn() -> bool) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (wake, recv) = mpsc::sync_channel(1);
        let slot = Arc::new(Mutex::new(Slot::default()));
        let worker = slot.clone();
        thread::Builder::new()
            .name("letter-open".into())
            .spawn(move || {
                for () in recv {
                    let job = {
                        let Ok(mut slot) = worker.lock() else { break };
                        let Some(job) = slot.next.take() else {
                            continue;
                        };
                        // Only this one worker can reset cancellation, after the
                        // previous check has returned. Request ids may repeat.
                        slot.cancelled = false;
                        job
                    };
                    let current = || {
                        job.started.elapsed() <= WAIT && worker.lock().is_ok_and(|s| !s.cancelled)
                    };
                    handle(&job, &current);
                }
            })?;
        Ok(Self { wake, slot })
    }

    pub fn cancel(&self) {
        if let Ok(mut slot) = self.slot.lock() {
            slot.cancelled = true;
            if !jsr_engine::plant("desktop-open-keeps-pending") {
                slot.next = None;
            }
        }
    }

    fn submit(&self, job: Job) -> Result<()> {
        if job.request.id == 0 {
            return Err("Invalid document request.".into());
        }
        let mut slot = self.slot.lock().map_err(|_| UNAVAILABLE)?;
        slot.cancelled = true;
        slot.next = Some(job);
        match self.wake.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => Ok(()),
            Err(TrySendError::Disconnected(())) => {
                slot.next = None;
                Err(UNAVAILABLE.into())
            }
        }
    }

    pub fn open(&self, request: Open, rack: &Rack, port: &Port) {
        let id = request.id;
        let key = request.ticket.clone();
        let start = rack.find(&key).and_then(|item| {
            self.submit(Job {
                item,
                request,
                started: Instant::now(),
            })
        });
        if let Err(message) = start {
            post(
                port,
                json!({"kind":"handoff","id":id,"ticket":key,"state":state(&message),"error":message}),
            );
        }
    }
}

/// The word the window knows for what became of the file, where the message is about that.
pub(crate) fn state(message: &str) -> Option<&'static str> {
    match message {
        GONE => Some("gone"),
        AWAY => Some("away"),
        crate::preview::CHANGED => Some("changed"),
        _ => None,
    }
}

/// Say which of the two is missing. The index still shows both until the next check.
fn unreachable(item: &Item) -> &'static str {
    let root = jsr_sys::os_string(&item.root).map(PathBuf::from);
    match (root, item.path()) {
        (Ok(root), Ok(path)) => missing(&root, &path),
        _ => UNAVAILABLE,
    }
}

fn missing(root: &Path, path: &Path) -> &'static str {
    let gone = |path: &Path| {
        path.symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    if gone(root) {
        AWAY
    } else if gone(path) {
        GONE
    } else {
        UNAVAILABLE
    }
}

/// The place of this file is there, the file is not.
pub(crate) fn is_gone(item: &Item) -> bool {
    let root = jsr_sys::os_string(&item.root).map(PathBuf::from);
    matches!((root, item.path()), (Ok(root), Ok(path)) if missing(&root, &path) == GONE)
}

/// The folder of a file gone since the last check, while that folder is still there: the
/// way back to it. None while the file is there, or when its whole place is away.
pub(crate) fn folder_left(item: &Item) -> Option<PathBuf> {
    let root = PathBuf::from(jsr_sys::os_string(&item.root).ok()?);
    folder_of_gone(&root, &item.path().ok()?)
}

fn folder_of_gone(root: &Path, path: &Path) -> Option<PathBuf> {
    let folder = path.parent().filter(|_| missing(root, path) == GONE)?;
    let real = folder
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !jsr_sys::leads_elsewhere(&m));
    (real && folder.starts_with(root)).then(|| folder.to_path_buf())
}

pub struct Checked {
    pub original: Original,
    pub stored: Stored,
}

impl std::ops::Deref for Checked {
    type Target = Stored;
    fn deref(&self) -> &Stored {
        &self.stored
    }
}

pub struct Stored {
    pub fingerprint: [u8; 32],
    pub kind: String,
    /// The parts of its text the file itself does not show.
    pub hidden: Vec<std::ops::Range<usize>>,
    /// What of it was not read, for one line above it.
    pub limits: Option<Value>,
    /// What the last check said of reading it.
    pub outcome: String,
    pub index: jsr_api::SearchIndex,
    pub mine: Mine,
}

/// Why the index holds nothing of a file: it still waits, or reading it was given up.
fn without_text(outcome: &str) -> &'static str {
    if outcome == "waiting" || jsr_engine::plant("desktop-given-up-still-waits") {
        "This file was not read yet. Check your folders first."
    } else if outcome.starts_with("unopened ") {
        "This file could not be opened. The next check tries again."
    } else if outcome == "not on this machine" {
        "This file is not stored on this computer."
    } else {
        "This file could not be read."
    }
}

pub fn checked(programs: &Path, item: &Item) -> Result<Checked> {
    let stored = stored(programs, item)?;
    let original = Original::at(item.path()?).map_err(|_| unreachable(item))?;
    Ok(Checked { original, stored })
}

/// What the index holds of a file, whether or not it is still there: only of one that the
/// folders chosen now include.
pub fn stored(programs: &Path, item: &Item) -> Result<Stored> {
    let (mine, index) = item.recorded(programs)?;
    // A file that is gone was looked for by its place alone: what is held of it now counts.
    let placed = item.version.is_none() && item.at.is_empty();
    let here = placed.then(|| Item {
        at: index.at().into(),
        ..item.clone()
    });
    let reading = here.as_ref().unwrap_or(item).read(&index)?;
    let row: Value = serde_json::from_str(&reading.row).map_err(|e| e.to_string())?;
    let kind = row["kind"].as_str().ok_or("Unknown file type.")?.to_owned();
    let expected = reading
        .fingerprint
        .as_deref()
        .ok_or_else(|| without_text(&reading.outcome))?;
    let mut fingerprint = [0; 32];
    if expected.len() != 64 || !expected.is_ascii() {
        return Err(STALE.into());
    }
    for (byte, pair) in fingerprint
        .iter_mut()
        .zip(expected.as_bytes().as_chunks::<2>().0)
    {
        let hex = std::str::from_utf8(pair).map_err(|_| STALE)?;
        *byte = u8::from_str_radix(hex, 16).map_err(|_| STALE)?;
    }
    Ok(Stored {
        fingerprint,
        kind,
        hidden: reading.hidden.iter().map(|h| h.start..h.end).collect(),
        limits: crate::limits::limits(&reading, &row),
        outcome: reading.outcome,
        index,
        mine,
    })
}

/// Explicit document types only. Do not send arbitrary paths, applications,
/// shortcuts, web content, scripts or executable file types to an OS shell.
fn mime(path: &Path) -> Result<&'static str> {
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    Ok(match ext.as_str() {
        "txt" | "md" | "log" | "text" | "tsv" => "text/plain",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "csv" => "text/csv",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "zip" => "application/zip",
        "eml" => "message/rfc822",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "ogv" => "video/ogg",
        "wmv" => "video/x-ms-wmv",
        "mpg" | "mpeg" => "video/mpeg",
        "mts" | "m2ts" => "video/mp2t",
        "3gp" => "video/3gpp",
        "mp3" => "audio/mpeg",
        "m4a" | "m4b" => "audio/mp4",
        "aac" => "audio/aac",
        "aif" | "aiff" => "audio/x-aiff",
        "amr" => "audio/AMR",
        "wma" => "audio/x-ms-wma",
        "wav" => "audio/x-wav",
        "oga" | "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        _ => return Err(UNSUPPORTED.into()),
    })
}

pub fn opens(path: &Path) -> bool {
    mime(path).is_ok()
}

/// Whether this file is played, not read: it opens before anything looked at it or heard it.
pub fn plays(path: &Path) -> bool {
    mime(path).is_ok_and(|mime| mime.starts_with("video/") || mime.starts_with("audio/"))
}

fn unvouched(read: bool, outcome: &str, length: u64) -> bool {
    if read {
        length > LIMIT
    } else {
        outcome == "unread-kind" && !jsr_engine::plant("desktop-unheard-only-shown")
    }
}

/// A video or recording that no reading vouches for, or that is too large to be read again for
/// opening it: known by the size and time in the index, as its picture is. None for any other.
fn as_listed(programs: &Path, item: &Item) -> Result<Option<(Original, Mine)>> {
    let vouch = |read, outcome: &str, length| !unvouched(read, outcome, length);
    let listed = listed(programs, item, Original::at, vouch)?;
    Ok(listed.map(|listed| (listed.original, listed.mine)))
}

/// A video or recording as the index lists it.
pub struct Listed {
    pub original: Original,
    pub mine: Mine,
    pub index: jsr_api::SearchIndex,
    pub kind: String,
    /// Of its contents, where they were read.
    pub fingerprint: Option<String>,
}

/// To be played in the window: only what is played at all, in a folder chosen now, and of the
/// size and time in the index. It is read anew for every place it is played from, so its contents
/// are not compared as for opening it.
pub fn to_play(programs: &Path, item: &Item) -> Result<Listed> {
    let vouch = |read: bool, outcome: &str, _| !read && outcome != "unread-kind";
    listed(programs, item, Original::free, vouch)?.ok_or_else(|| UNSUPPORTED.to_owned())
}

fn listed(
    programs: &Path,
    item: &Item,
    open: fn(PathBuf) -> std::io::Result<Original>,
    without: impl Fn(bool, &str, u64) -> bool,
) -> Result<Option<Listed>> {
    let path = item.path()?;
    if !plays(&path) {
        return Ok(None);
    }
    let (mine, index) = item.recorded(programs)?;
    let reading = item.read(&index)?;
    let original = open(path).map_err(|_| unreachable(item))?;
    let read = reading.fingerprint.is_some();
    if without(read, &reading.outcome, original.length) {
        return Ok(None);
    }
    let row: Value = serde_json::from_str(&reading.row).map_err(|e| e.to_string())?;
    let file = original.reader().map_err(|_| UNAVAILABLE)?;
    if !as_it_was(&row, &file) {
        return Err(STALE.into());
    }
    original.confirm().map_err(|_| STALE)?;
    Ok(Some(Listed {
        original,
        mine,
        index,
        kind: row["kind"].as_str().unwrap_or_default().to_owned(),
        fingerprint: reading.fingerprint,
    }))
}

/// Of the size and time the index has of it. What stands there instead is not what was found.
fn as_it_was(row: &Value, file: &std::fs::File) -> bool {
    let known = row["size"].as_u64().zip(row["mtime"].as_i64());
    jsr_engine::plant("desktop-another-file-played")
        || known.is_some_and(|(size, time)| {
            jsr_api::opened_as_listed(file, size, &jsr_api::listed_time(time))
        })
}

/// Any listed file, also one this window never opens or has not read. Only the folder is
/// handed over, so nothing in the file is run or interpreted.
fn show(programs: &Path, item: &Item, current: impl Fn() -> bool) -> Result<()> {
    let mine = item.mine(programs)?;
    item.check(&mine)?;
    let place = match Original::at(item.path()?) {
        Ok(place) => place,
        // A file gone since the last check: its folder, while that is still there.
        Err(_) => {
            let folder = folder_left(item).ok_or_else(|| unreachable(item))?;
            return jsr_sys::window::show_folder(&folder, current)
                .map_err(|e| format!("Couldn’t show this folder. {e}"));
        }
    };
    if !current() {
        return Err(CANCELLED.into());
    }
    place
        .show(|| item.check(&mine).is_ok() && current())
        .map_err(|e| format!("Couldn’t show this file in its folder. {e}"))
}

fn verify_exact(
    programs: &Path,
    item: &Item,
    current: impl Fn() -> bool,
) -> std::result::Result<Checked, OpenProblem> {
    let checked = checked(programs, item)?;
    if checked.original.length > LIMIT {
        return Err("This file is too large to be checked, so it was not opened.".into());
    }
    let mut file = checked.original.reader().map_err(|_| UNAVAILABLE)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut total = 0;
    loop {
        if !current() {
            return Err(CANCELLED.into());
        }
        let n = file.read(&mut buffer).map_err(|_| UNAVAILABLE)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > checked.original.length {
            return Err(STALE.into());
        }
        digest.update(&buffer[..n]);
    }
    if total != checked.original.length {
        return Err(STALE.into());
    }
    checked.original.confirm().map_err(|_| STALE)?;
    item.check(&checked.mine)?;
    if !current() {
        return Err(CANCELLED.into());
    }
    if digest.finalize()[..] != checked.fingerprint[..] {
        return Err(OpenProblem::DifferentBytes);
    }
    Ok(checked)
}

fn launch_exact(
    programs: &Path,
    item: &Item,
    current: impl Fn() -> bool,
) -> std::result::Result<(), OpenProblem> {
    let mime = mime(&item.path()?)?;
    let (original, mine) = match as_listed(programs, item)? {
        Some(found) => found,
        None => {
            let checked = verify_exact(programs, item, &current)?;
            (checked.original, checked.stored.mine)
        }
    };
    original
        .launch(mime, || item.check(&mine).is_ok() && current())
        .map_err(|e| format!("Couldn’t open this file. {e}"))?;
    original
        .confirm()
        .map_err(|_| "The file was moved while it opened. Look whether it is the right one.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_whose_reading_was_given_up_is_not_called_unread() {
        assert!(without_text("waiting").contains("not read yet"));
        for (outcome, said) in [
            ("failed time bound", "could not be read"),
            ("unopened Permission denied", "could not be opened"),
            ("not on this machine", "not stored on this computer"),
        ] {
            assert!(without_text(outcome).contains(said), "{outcome}");
        }
    }

    #[test]
    fn only_the_last_choice_survives_a_busy_worker()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        fn choice(id: u32, name: &str, show: bool) -> Job {
            Job {
                item: Item {
                    root: Vec::new(),
                    path: name.as_bytes().to_vec(),
                    ..Item::default()
                },
                request: Open {
                    id,
                    ticket: name.into(),
                    show,
                },
                started: Instant::now(),
            }
        }

        for show in [false, true] {
            for leave in [false, true] {
                let (started, checking) = mpsc::channel();
                let (release, resume) = mpsc::channel();
                let (finished, results) = mpsc::channel();
                let door = Door::worker(move |job, current| {
                    if job.request.ticket == "first" {
                        let _ = started.send(());
                        let _ = resume.recv();
                    }
                    let _ = finished.send((job.item.path.clone(), job.request.show, current()));
                })?;
                door.submit(choice(1, "first", !show))?;
                checking.recv_timeout(WAIT)?;
                door.cancel();
                door.submit(choice(2, "second", show))?;
                door.cancel();
                // Reusing an id must never revive the original check.
                door.submit(choice(1, "last", show))?;
                if leave {
                    door.cancel();
                }
                release.send(())?;
                drop(door);
                assert_eq!(
                    results.recv_timeout(WAIT)?,
                    (b"first".to_vec(), !show, false)
                );
                if !leave {
                    assert_eq!(results.recv_timeout(WAIT)?, (b"last".to_vec(), show, true));
                }
                assert_eq!(
                    results.recv_timeout(WAIT),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_missing_file_and_a_missing_folder_are_told_apart() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("jsr-letter-missing-{}", std::process::id()));
        let file = root.join("Brief.txt");
        std::fs::create_dir(&root)?;
        std::fs::write(&file, "x")?;
        let there = missing(&root, &file);
        std::fs::remove_file(&file)?;
        let moved = missing(&root, &file);
        std::fs::remove_dir(&root)?;
        let away = missing(&root, &file);
        assert_eq!([there, moved, away], [UNAVAILABLE, GONE, AWAY]);
        assert_eq!(
            [there, moved, away].map(state),
            [None, Some("gone"), Some("away")]
        );
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn only_the_folder_of_a_file_gone_since_is_offered() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("jsr-letter-left-{}", std::process::id()));
        let folder = root.join("Nebenkosten");
        let file = folder.join("Abrechnung.pdf");
        std::fs::create_dir_all(&folder)?;
        std::fs::write(&file, "x")?;
        let there = folder_of_gone(&root, &file);
        std::fs::remove_file(&file)?;
        let gone = folder_of_gone(&root, &file);
        std::fs::remove_dir(&folder)?;
        let folder_gone = folder_of_gone(&root, &file);
        std::os::unix::fs::symlink(std::env::temp_dir(), &folder)?;
        let linked = folder_of_gone(&root, &file);
        std::fs::remove_file(&folder)?;
        std::fs::remove_dir(&root)?;
        let away = folder_of_gone(&root, &file);
        assert_eq!(
            there, None,
            "the file is there; it is opened, not its folder"
        );
        assert_eq!(gone, Some(folder));
        assert_eq!([folder_gone, linked, away], [None, None, None]);
        Ok(())
    }

    #[test]
    fn documents_open_and_web_pages_or_programs_are_only_shown_in_their_folder() {
        for name in ["a.pdf", "a.DOCX", "a.txt", "a.jpg", "a.eml"] {
            assert!(opens(Path::new(name)), "{name}");
        }
        for name in ["a.html", "a.svg", "a.js", "a.py", "a.exe", "a.desktop", "a"] {
            assert!(!opens(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn what_was_not_looked_at_or_heard_yet_is_played_all_the_same() {
        assert!(unvouched(false, "unread-kind", 5));
        assert!(unvouched(true, "unread-kind", LIMIT + 1), "a long video");
        // Its bytes are compared, or it says why it cannot open.
        assert!(!unvouched(true, "full", 5));
        for outcome in ["not on this machine", "unopened Permission denied"] {
            assert!(!unvouched(false, outcome, 5), "{outcome}");
        }
        for (name, played) in [("a.MP4", true), ("a.m4a", true), ("a.pdf", false)] {
            assert_eq!(plays(Path::new(name)), played, "{name}");
        }
        assert!(!plays(Path::new("a.exe")));
    }

    #[test]
    fn what_was_put_in_the_place_of_a_video_is_not_played() -> std::io::Result<()> {
        let path =
            std::env::temp_dir().join(format!("jsr-letter-placed-{}.mp4", std::process::id()));
        std::fs::write(&path, "the video")?;
        let file = std::fs::File::open(&path)?;
        let since = file.metadata()?.modified()?;
        let time = since
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let row = |size: u64, time: u128| serde_json::json!({"size":size,"mtime":time as u64});
        assert!(as_it_was(&row(9, time), &file));
        assert!(!as_it_was(&row(8, time), &file), "of another size");
        assert!(
            !as_it_was(&row(9, time - 1_000_000_000), &file),
            "changed since"
        );
        assert!(!as_it_was(&Value::Null, &file));
        std::fs::remove_file(&path)
    }

    /// What is found by its look or its words can also be played.
    #[test]
    fn every_kind_of_video_and_recording_opens_in_its_program() {
        for kind in jsr_scans::film::NAMES.iter().chain(&jsr_listen::NAMES) {
            assert!(opens(Path::new(&format!("a.{kind}"))), "{kind}");
        }
    }
}
