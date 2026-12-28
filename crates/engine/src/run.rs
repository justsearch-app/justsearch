//! All effects of a run: walk streams, fingerprinting, helper admission and commits.
#[path = "asked.rs"]
mod asked;
pub(crate) use asked::Asked;
#[path = "forgetting.rs"]
mod forgetting;
use forgetting::Why;
pub use forgetting::{Forgetting, time_now};
#[path = "ledger.rs"]
pub(crate) mod ledger;
#[path = "listening.rs"]
mod listening;
pub use listening::{KIND as SOUND, heard_times, unheard};
#[path = "looks.rs"]
mod looks;
pub use looks::{FILM, FRAMES};
#[path = "meaning_ledger.rs"]
mod meaning_ledger;
#[path = "nearest.rs"]
mod nearest;
#[path = "own_stage.rs"]
mod own_stage;
#[path = "personal.rs"]
mod personal;
#[path = "photo_stage.rs"]
mod photo_stage;
#[path = "priority.rs"]
mod priority;
#[path = "scenes.rs"]
mod scenes;
#[path = "slice_work.rs"]
mod slice_work;
use self::slice_work::failed_read;
pub(crate) use self::{
    meaning_ledger::{SHORT_WORDS, long_first},
    slice_work::LARGE,
};
/// The class of a place in the order files are read: papers, pictures, photos, hidden ones.
pub(crate) fn class_of(key: &[u8], place: &Place) -> u8 {
    nearest::turn(key, &place.kind, place.mtime).0
}
use crate::{
    Error, Folder, Kind, Options, Place, Result, Slice, Summary, WorkStage, ahead, damage, decide,
    helper::{self, Answer, HelperResult, Readers},
    model::{self, Decoder, Encoder},
    pieces::{self, Mode},
    plant, shares, usage, word_error,
};
use jsr_store::{
    Reader, Writer,
    disk::{Disk, RealDisk},
};
use jsr_wordindex::{Batch, Limits};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::OsStr,
    fs::File,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    rc::Rc,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub struct SourceFile {
    pub path: Vec<u8>,
    pub size: u64,
    pub mtime: i128,
}
#[derive(Debug)]
pub enum SourceEvent {
    File(SourceFile),
    /// A regular personal-library file, with an optional recheck hint in Unix milliseconds.
    FileWithChange(SourceFile, u64),
    Offline(SourceFile),
    Gone,
    Unseen,
    Incomplete(Vec<u8>),
    Excluded(Vec<u8>),
}
pub enum Input {
    File(File),
    Generated(Vec<u8>),
}
pub trait Source {
    fn events(
        &self,
        folder: &Folder,
        options: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>>;
    fn open(&self, folder: &Folder, path: &[u8]) -> std::io::Result<Input>;
    /// The source one run uses, when it differs from this one: `FolderSource` gives one that
    /// binds every selected folder in `bind_all`, before the run's first publication, and
    /// keeps those bindings for the whole run.
    fn bound(&self) -> Option<Box<dyn Source + '_>> {
        None
    }
    /// Called once per run with every selected folder, before any of them is walked or any
    /// progress is published: a binding source binds them all here.
    fn bind_all(&self, folders: &[Folder]) {
        let _ = folders;
    }

    /// Explicit exclusions still apply to records left behind by an incomplete walk.
    fn excludes(&self, _folder: &Folder, _path: &[u8]) -> bool {
        false
    }

    /// Whether an exclusion is evidence of a walk that found entries.
    fn personal_listing(&self) -> bool {
        false
    }

    fn different_filesystem(&self, _folder: &Folder, _path: &[u8]) -> bool {
        false
    }

    fn protect_unseen_mounts(
        &self,
        _folder: &Folder,
        _out: &mut dyn Write,
    ) -> Result<Vec<Vec<u8>>> {
        Ok(Vec::new())
    }

    fn completed_look(&self, _folder: &Folder, _out: &mut dyn Write) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn exclusion_seen(&self) -> bool {
        false
    }
}
/// The folders on disk. Each call of `events` opens the root anew; `open` opens by path. A run
/// uses `bound()`, which binds every selected root before the run publishes anything and holds
/// those bindings for the whole run (README).
pub struct FolderSource;
fn ns(time: SystemTime) -> i128 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    }
}
fn parts_bytes(parts: &[std::ffi::OsString]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            out.push(b'/');
        }
        out.extend(p.as_encoded_bytes());
    }
    out
}
pub(crate) fn os_path(bytes: &[u8]) -> Result<PathBuf> {
    Ok(PathBuf::from(jsr_sys::os_string(bytes)?))
}
impl Source for FolderSource {
    fn events(
        &self,
        folder: &Folder,
        options: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>>>> {
        let root = bind_root(&os_path(&folder.path)?)?;
        let opened = match root.held {
            Some((file, path)) => jsr_walk::Opened::Bound {
                path,
                held: Some(file),
            },
            None => jsr_walk::Opened::Unbound,
        };
        walk_events(folder, &os_path(&folder.path)?, options, opened, None, None)
    }
    fn open(&self, folder: &Folder, path: &[u8]) -> std::io::Result<Input> {
        open_at(Path::new(&jsr_sys::os_string(&folder.path)?), path)
    }
    fn bound(&self) -> Option<Box<dyn Source + '_>> {
        Some(Box::new(Bound::default()))
    }
}
fn open_at(root: &Path, path: &[u8]) -> std::io::Result<Input> {
    let mut p = root.to_path_buf();
    for part in path.split(|b| *b == b'/') {
        p.push(jsr_sys::os_string(part)?);
    }
    // Planted under two names: the opened file's real path is not compared.
    if plant("open-follows-swapped-link") || plant("parent-link-followed") {
        return Ok(Input::File(File::open(p)?));
    }
    // Looked at without following links before the opening, and checked by sys after it,
    // before any byte is read: sys's README says what each system closes.
    let listed = std::fs::symlink_metadata(&p)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if jsr_sys::windows_file_unavailable(listed.file_attributes()) {
            return Err(std::io::Error::other("not on this machine"));
        }
    }
    if !listed.is_file() {
        return Err(changed_file());
    }
    let file = jsr_sys::open_listed(&p)?;
    jsr_sys::opened_without_links(&file, &p)?;
    Ok(Input::File(file))
}
fn changed_file() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "path changed to a link or another file",
    )
}
/// A recorded folder's root as a run uses it: held open where the system can say by which path
/// it holds it, and then that path must be the recorded one; elsewhere only checked to resolve
/// to itself.
struct Root {
    held: Option<(File, PathBuf)>,
}
fn bind_root(path: &Path) -> std::io::Result<Root> {
    if let Some(held) = jsr_sys::open_directory(path)? {
        return Ok(Root { held: Some(held) });
    }
    if std::fs::canonicalize(path)? != path {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the folder's path leads elsewhere",
        ));
    }
    Ok(Root { held: None })
}
/// A subdirectory for the checked walk: opened through the directory above it where that is
/// held, else checked to resolve to itself (the walk looks again after listing).
fn open_child(
    parent: &jsr_walk::Opened,
    name: &OsStr,
    intended: &Path,
) -> std::io::Result<jsr_walk::Opened> {
    match parent {
        jsr_walk::Opened::Bound { path, .. } => {
            let (file, held) = jsr_sys::open_bound_directory(&path.join(name))?;
            Ok(jsr_walk::Opened::Bound {
                path: held,
                held: Some(file),
            })
        }
        jsr_walk::Opened::Unbound => {
            if std::fs::canonicalize(intended)? != intended {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "the folder's path leads elsewhere",
                ));
            }
            Ok(jsr_walk::Opened::Unbound)
        }
    }
}
fn walk_events<'a>(
    folder: &Folder,
    root: &Path,
    options: &Options,
    opened: jsr_walk::Opened,
    exclusion: Option<Box<jsr_walk::Exclusion<'a>>>,
    slice: Option<Rc<Slice>>,
) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + 'a>> {
    let mut walk = checked_walk(root, options, &options.own, opened, slice)?;
    let events = std::iter::from_fn(move || match &exclusion {
        Some(exclusion) => walk.next_with(exclusion.as_ref()),
        None => walk.next(),
    })
    .map(|event| Ok(source_event(event)));
    if plant("link-followed") {
        let mut events: Vec<_> = events.collect::<Result<_>>()?;
        for entry in std::fs::read_dir(root)? {
            let entry = entry?;
            if entry.file_type()?.is_symlink()
                && let Ok(m) = std::fs::metadata(entry.path())
                && m.is_file()
            {
                events.push(SourceEvent::File(SourceFile {
                    path: entry.file_name().as_encoded_bytes().to_vec(),
                    size: m.len(),
                    mtime: ns(m.modified()?),
                }));
            }
        }
        events.sort_by_key(|event| match event {
            SourceEvent::File(f) | SourceEvent::FileWithChange(f, _) | SourceEvent::Offline(f) => {
                model::place_key(folder.id, &f.path)
            }
            SourceEvent::Gone | SourceEvent::Unseen => model::place_key(folder.id, b""),
            SourceEvent::Incomplete(p) | SourceEvent::Excluded(p) => model::place_key(folder.id, p),
        });
        return Ok(Box::new(events.into_iter().map(Ok)));
    }
    Ok(Box::new(events))
}
/// `own`: the folders of JustSearch itself, which no walk enters.
fn checked_walk(
    root: &Path,
    options: &Options,
    own: &[PathBuf],
    opened: jsr_walk::Opened,
    slice: Option<Rc<Slice>>,
) -> Result<jsr_walk::Walk> {
    let bounds = jsr_walk::Bounds {
        depth: options.bounds.depth,
        entries: options.bounds.entries,
    };
    let marker = OsStr::new(jsr_store::MARKER_NAME);
    Ok(if let Some(slice) = slice {
        jsr_walk::Walk::checked_until(
            root,
            marker,
            own,
            bounds,
            opened,
            open_child,
            Box::new(move || slice.interrupted()),
        )?
    } else {
        jsr_walk::Walk::checked(root, marker, own, bounds, opened, open_child)?
    })
}

fn source_event(event: jsr_walk::Event) -> SourceEvent {
    use jsr_walk::Event;
    match event {
        Event::File {
            ref parts,
            size,
            modified,
        }
        | Event::Offline {
            ref parts,
            size,
            modified,
        } => {
            let file = SourceFile {
                path: parts_bytes(parts),
                size,
                mtime: ns(modified),
            };
            if matches!(event, Event::Offline { .. }) {
                SourceEvent::Offline(file)
            } else {
                SourceEvent::File(file)
            }
        }
        Event::Excluded { parts } => SourceEvent::Excluded(parts_bytes(&parts)),
        Event::Incomplete { parts, .. } | Event::Bound { parts, .. } => {
            SourceEvent::Incomplete(parts_bytes(&parts))
        }
    }
}

/// The folders on disk as one run uses them: every selected folder's root is opened and checked
/// once, in `bind_all` before the run's first publication, and held until the run ends (a
/// folder asked for later is bound at that use). Its walks list it and its subdirectories
/// through the held directory, and its files are opened through it: a directory put at the
/// folder's path, or above it, during the run is not read. A root that could not be bound
/// stays unbound for the run: its walks and openings fail as the binding did. Where the system
/// cannot hold a directory (README), openings go by path as in `FolderSource`.
#[derive(Default)]
struct Bound {
    roots: std::cell::RefCell<BTreeMap<u64, Binding>>,
}
/// A folder's binding for one run, or how binding it failed.
type Binding = std::result::Result<std::rc::Rc<Root>, (std::io::ErrorKind, String)>;
impl Bound {
    fn root(&self, folder: &Folder) -> std::io::Result<std::rc::Rc<Root>> {
        self.roots
            .borrow_mut()
            .entry(folder.id)
            .or_insert_with(|| {
                jsr_sys::os_string(&folder.path)
                    .and_then(|path| bind_root(Path::new(&path)))
                    .map(std::rc::Rc::new)
                    .map_err(|e| (e.kind(), e.to_string()))
            })
            .clone()
            .map_err(|(kind, message)| std::io::Error::new(kind, message))
    }
}
impl Source for Bound {
    fn bind_all(&self, folders: &[Folder]) {
        // Each root's binding, or its failure, is remembered here; the result is used later.
        for folder in folders {
            let _ = self.root(folder);
        }
    }
    fn events(
        &self,
        folder: &Folder,
        options: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        if plant("link-followed") {
            return FolderSource.events(folder, options);
        }
        let opened = match &self.root(folder)?.held {
            Some((_, path)) => jsr_walk::Opened::Bound {
                path: path.clone(),
                held: None,
            },
            None => jsr_walk::Opened::Unbound,
        };
        walk_events(folder, &os_path(&folder.path)?, options, opened, None, None)
    }
    fn open(&self, folder: &Folder, path: &[u8]) -> std::io::Result<Input> {
        if plant("open-follows-swapped-link") || plant("parent-link-followed") {
            return FolderSource.open(folder, path);
        }
        let root = self.root(folder)?;
        let Some((_, held)) = &root.held else {
            return FolderSource.open(folder, path);
        };
        open_below(held, path)
    }
}

fn open_below(held: &Path, path: &[u8]) -> std::io::Result<Input> {
    let mut relative = PathBuf::new();
    for part in path.split(|b| *b == b'/') {
        relative.push(jsr_sys::os_string(part)?);
    }
    let at = held.join(&relative);
    if !std::fs::symlink_metadata(&at)?.is_file() {
        return Err(changed_file());
    }
    let file = jsr_sys::open_listed(&at)?;
    jsr_sys::opened_below(&file, held, &relative)?;
    Ok(Input::File(file))
}
/// Generated data for figures: no directory, helper process, or retained list of inputs.
pub struct GeneratedSource {
    pub files: u64,
    pub changed: u64,
}
impl Source for GeneratedSource {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>>>> {
        let files = self.files;
        let changed = self.changed;
        Ok(Box::new((0..files).map(move |n| {
            Ok(SourceEvent::File(SourceFile {
                path: format!("{:08}/{:08}.txt", n / 1000, n).into_bytes(),
                size: if n < changed { 26 } else { 24 },
                mtime: if n < changed { 2 } else { 1 },
            }))
        })))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
        let n = String::from_utf8_lossy(path)
            .rsplit('/')
            .next()
            .and_then(|s| s.strip_suffix(".txt"))
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(Input::Generated(
            format!(
                "generated {:08} {}",
                n,
                if n < self.changed { "changed" } else { "alpha" }
            )
            .into_bytes(),
        ))
    }
}
/// The largest file of a kind that is read (`routing::input_bound`): a mailbox is read in a
/// stream.
fn over(kind: &str, file_bytes: u64) -> u64 {
    if (kind == jsr_extract::Kind::Mbox.name() || kind == jsr_extract::Kind::Pst.name())
        && !plant("mailbox-over-file-bytes")
    {
        jsr_extract::routing::input_bound(jsr_extract::Kind::Mbox, file_bytes)
    } else {
        file_bytes
    }
}
/// A mailbox larger than the file bound of other files is read again at most this often.
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// The mark of a file found by name only whose first bytes were looked at: not a mailbox.
const LOOKED: &str = "looked: not a mailbox";
/// The name has no extension (`routing::extensionless`).
pub(crate) fn unsuffixed(path: &[u8]) -> bool {
    let s = String::from_utf8_lossy(path);
    jsr_extract::routing::extensionless(s.rsplit('/').next().unwrap_or(&s)).is_some()
}
/// The first bytes of a listed file, to tell a mailbox without an extension.
fn head(source: &dyn Source, folder: &Folder, path: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::new();
    match source.open(folder, path).ok()? {
        Input::File(file) => {
            file.take(jsr_extract::routing::HEAD_BYTES as u64)
                .read_to_end(&mut head)
                .ok()?;
        }
        Input::Generated(bytes) => {
            head.extend_from_slice(&bytes[..bytes.len().min(jsr_extract::routing::HEAD_BYTES)]);
        }
    }
    Some(head)
}
pub(crate) fn kind(path: &[u8], size: u64) -> String {
    let s = String::from_utf8_lossy(path);
    // Keep the engine's existing parsing of names (including extension-only names),
    // while taking every extension-to-reader decision from extract's one table.
    let basename = s.rsplit('/').next().unwrap_or(&s);
    jsr_extract::routing::whole_name(basename)
        .or_else(|| {
            s.rsplit_once('.')
                .and_then(|(_, ext)| jsr_extract::routing::extension(ext))
        })
        .or_else(|| {
            s.rsplit_once('.')
                .filter(|(_, ext)| !ext.contains('/'))
                .and_then(|(_, ext)| jsr_extract::routing::top_level(ext))
        })
        .or_else(|| {
            (size <= jsr_extract::routing::NOTE_BYTES)
                .then(|| jsr_extract::routing::extensionless(basename))
                .flatten()
        })
        .map_or("unread-kind", jsr_extract::Kind::name)
        .to_owned()
}
/// The most words of one field a word piece holds.
pub(crate) fn field_words() -> u32 {
    if plant("long-text-ends-run") {
        return u32::MAX;
    }
    Limits::default().field_words
}
/// The outcome of a text whose words were indexed: one with more words than a piece holds
/// counts as read in part.
pub(crate) fn indexed_outcome(outcome: &str, lengths: [u64; 2]) -> String {
    let most = u64::from(Limits::default().field_words);
    if outcome == "full" && lengths[1] >= most && !plant("long-text-called-whole") {
        return "cut chars".into();
    }
    outcome.to_owned()
}
/// The words of the name (field 0) or body (field 1) as the index stores them.
pub(crate) fn body_words(
    field: usize,
    text: &str,
    map: Option<&str>,
    emit: &mut dyn FnMut(&str, u32),
) {
    if field == 1 {
        crate::messages::body_words(text, map, emit);
    } else {
        jsr_tokenize::for_each(text, emit);
    }
}
pub fn name_words(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}
pub(crate) fn stored_answer(reader: &Reader, key: &[u8]) -> Result<Answer> {
    with_answer(reader, key, |record, _| {
        let Some(record) = record else {
            return Ok(Answer::failed("unknown-record"));
        };
        Ok(Answer {
            parts: record
                .parts
                .into_iter()
                .map(|p| (p.name.to_owned(), p.bytes.to_vec()))
                .collect(),
        })
    })
}

/// Inspection can borrow the stored pieces. Only an owned answer copies them.
pub(crate) fn with_answer<T>(
    reader: &Reader,
    key: &[u8],
    inspect: impl FnOnce(Option<jsr_record::Record<'_>>, &str) -> Result<T>,
) -> Result<T> {
    reader
        .inspect_record(key, |r| {
            // A record of a kind or form this program does not know is never used: nothing of its
            // parts is shown or searched. Its bytes stay where they are.
            if !r.known()
                && !plant("unknown-record-used")
                && !(r.kind == "vectors" && plant("meaning-vectors-as-text"))
            {
                drop(r);
                return inspect(None, "");
            }
            r.text().map_err(|e| damage(e.to_string()))?;
            let maker = std::str::from_utf8(r.maker).map_err(|_| damage("record maker UTF-8"))?;
            inspect(Some(r), maker)
        })?
        .ok_or_else(|| damage("serving record is missing"))?
}
pub(crate) fn folders(reader: &Reader) -> Result<Vec<Folder>> {
    let mut folders = reader
        .range(Some(b"f"), Some(b"g"), 4096)?
        .into_iter()
        .map(|(_, v)| Folder::decode(&v))
        .collect::<Result<Vec<_>>>()?;
    if !plant("folder-number-order") {
        folders.sort_by(|a, b| a.path.cmp(&b.path));
    }
    Ok(folders)
}
fn recorded(reader: &Reader) -> Result<Vec<PathBuf>> {
    folders(reader)?.iter().map(|f| os_path(&f.path)).collect()
}
pub(crate) fn summary(reader: &Reader) -> Result<Summary> {
    let Some(b) = reader.get(b"summary")? else {
        return Ok(Summary {
            worded: Some(0),
            ..Summary::default()
        });
    };
    let mut summary = Summary::decode(&b)?;
    summary.believe_worded(reader.get(model::WORDED_KEY)?.as_deref());
    Ok(summary)
}
/// One marker covers every engine row in the snapshot, independently of the store form.
pub(crate) const FORM_KEY: &[u8] = b"engine-form";
pub const FORM: u32 = 6 + 2 * (cfg!(feature = "test-new-search") as u32);
pub const PERSONAL_FORM: u32 = FORM + 1;
/// Format raw OS path bytes losslessly and shell-safely for diagnostics:
/// - safe non-empty UTF-8 paths without whitespace, control chars or shell metacharacters stay bare;
/// - other valid UTF-8 paths without control chars or line separators are POSIX single-quoted;
/// - paths with non-UTF-8 bytes, control chars or the line and paragraph separators (U+2028,
///   U+2029) use `$'...'` byte-escaped quoting, so every formatted path stays on one line.
///
/// The three forms have disjoint prefixes and each is uniquely reversible, so distinct raw OS
/// paths always produce distinct strings without U+FFFD replacement.
pub fn format_path(raw: &[u8]) -> String {
    fn is_bare(c: char) -> bool {
        if c.is_ascii() {
            c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | ':' | '@' | ',')
        } else {
            !c.is_control() && !c.is_whitespace()
        }
    }
    fn breaks_line(c: char) -> bool {
        c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
    }
    fn push_hex(out: &mut String, byte: u8) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        out.push_str("\\x");
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        if !s.is_empty() && s.chars().all(is_bare) {
            return s.to_owned();
        }
        if !s.chars().any(breaks_line) {
            let mut out = String::with_capacity(s.len() + 2);
            out.push('\'');
            for c in s.chars() {
                if c == '\'' {
                    out.push_str("'\\''");
                } else {
                    out.push(c);
                }
            }
            out.push('\'');
            return out;
        }
    }
    let mut out = String::with_capacity(raw.len() + 3);
    out.push_str("$'");
    for chunk in raw.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '\'' => out.push_str("\\'"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if breaks_line(c) => {
                    let mut buf = [0u8; 4];
                    for &b in c.encode_utf8(&mut buf).as_bytes() {
                        push_hex(&mut out, b);
                    }
                }
                c => out.push(c),
            }
        }
        for &b in chunk.invalid() {
            push_hex(&mut out, b);
        }
    }
    out.push('\'');
    out
}
pub(crate) fn check_form(reader: &Reader) -> Result<()> {
    check_form_for(reader, false)
}

fn saved_form(reader: &Reader) -> Result<Option<u32>> {
    reader
        .get(FORM_KEY)?
        .map(|bytes| {
            bytes
                .as_slice()
                .try_into()
                .map(u32::from_le_bytes)
                .map_err(|_| damage("engine row form number length"))
        })
        .transpose()
}

/// Inspect a marked personal index without opening a writer, search pieces
/// or records. Only the current commit can establish the saved versions.
pub fn saved_personal_form(path: &Path) -> Result<u32> {
    let reader = Reader::open(Arc::new(RealDisk::new(path)), Options::default().store())?;
    let tables = match reader.check_run_forms() {
        Err(error) if error.is_newer_form() => return Err(error),
        result => result,
    };
    let form = saved_form(&reader)?.ok_or_else(|| damage("no saved engine form"))?;
    if form <= PERSONAL_FORM {
        tables?;
    }
    Ok(form)
}

/// Whether the saved commit, tables, rows or words of an index have an older form than this
/// program's. Damage and newer forms are not older, nor is an index without a commit.
pub fn saved_in_older_form(path: &Path) -> bool {
    let older = || -> Result<bool> {
        let reader = Reader::open(Arc::new(RealDisk::new(path)), Options::default().store())?;
        reader.check_run_forms()?;
        if saved_form(&reader)?.is_some_and(|form| form < PERSONAL_FORM) {
            return Ok(true);
        }
        check_word_forms(&reader).map(|()| false)
    };
    older().unwrap_or_else(|error| {
        error.kind == Kind::AnotherForm
            && !error.is_newer_form()
            && !error.message.contains(jsr_store::NEWER_DATA)
    })
}

pub(crate) fn check_form_for(reader: &Reader, personal: bool) -> Result<()> {
    match saved_form(reader)? {
        None if reader.commit_number() == 0 => Ok(()),
        None => Err(Error::new(
            Kind::AnotherForm,
            "engine rows have no form number",
        )),
        Some(number) => {
            if number != PERSONAL_FORM && (personal || number != FORM) {
                return Err(Error::new(
                    Kind::AnotherForm,
                    if number > PERSONAL_FORM {
                        format!(
                            "{} (index-refused, engine form {number})",
                            jsr_store::NEWER_DATA
                        )
                    } else {
                        format!(
                            "engine rows form {number}; expected {}",
                            if personal { PERSONAL_FORM } else { FORM }
                        )
                    },
                ));
            }
            Ok(())
        }
    }
}
pub(crate) fn check_word_forms(reader: &Reader) -> Result<()> {
    if !plant("word-form-unchecked") {
        for (name, length) in reader.pieces()? {
            let source = pieces::StoredPiece::new(reader, name, length);
            jsr_wordindex::Piece::open(&source, Limits::default()).map_err(word_error)?;
        }
    }
    Ok(())
}
/// So many word pieces are merged also while other work waits for its share of the time.
const CROWDED: usize = 16;
/// More changed files than this in one run are looked up in the notes only.
const REPLACED: usize = 10_000;

/// Rows of one key range, fetched a page at a time. Every page starts the range anew in the
/// store, which costs one block per table run, so pages grow: small ranges stay cheap in
/// memory and long ones do not pay that start for every 256 rows.
pub(crate) struct Page {
    start: Vec<u8>,
    end: Vec<u8>,
    rows: VecDeque<(Vec<u8>, Vec<u8>)>,
    done: bool,
    size: usize,
    byte_budget: usize,
    after: Option<Vec<u8>>,
    preferred: bool,
}
impl Page {
    pub(crate) const FIRST: usize = 256;
    pub(crate) const LARGEST: usize = 16_384;
    pub(crate) fn new(start: Vec<u8>, end: Vec<u8>) -> Self {
        Self {
            start,
            end,
            rows: VecDeque::new(),
            done: false,
            size: Self::FIRST,
            byte_budget: usize::MAX,
            after: None,
            preferred: false,
        }
    }
    pub(crate) fn codes(start: Vec<u8>, end: Vec<u8>) -> Self {
        Self {
            byte_budget: 2 * 1024 * 1024,
            ..Self::new(start, end)
        }
    }
    pub(crate) fn next(&mut self, r: &Reader) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        if self.rows.is_empty() && !self.done {
            // Give the store the actual last key. Only its internal seek
            // key may add a byte beyond the maximum legal item length.
            let (rows, more) = r.range_page(
                &self.start,
                &self.end,
                self.after.as_deref(),
                self.size,
                self.byte_budget,
            )?;
            self.done = !more;
            if let Some((key, _)) = rows.last() {
                let mut after = key.clone();
                if plant("search-cursor-exceeds-bound") {
                    after.push(0);
                }
                self.after = Some(after);
            }
            self.size = (self.size * 4).min(Self::LARGEST);
            self.rows = rows.into();
        }
        Ok(self.rows.pop_front())
    }
}
#[derive(Clone)]
struct Reference {
    count: u64,
    bytes: u64,
}
impl Reference {
    fn decode(b: &[u8]) -> Result<Self> {
        let mut d = Decoder(b);
        let r = Self {
            count: d.n()?,
            bytes: d.n()?,
        };
        d.done()?;
        Ok(r)
    }
    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::default();
        e.n(self.count);
        e.n(self.bytes);
        e.0
    }
}
pub(crate) fn record_size(reader: &Reader, record: &[u8]) -> Result<u64> {
    let mut key = vec![b'r'];
    key.extend(record);
    let bytes = reader
        .get(&key)?
        .ok_or_else(|| damage("record has no reference metadata"))?;
    Ok(Reference::decode(&bytes)?.bytes)
}

#[derive(Default)]
struct Content {
    count: u64,
    records: u64,
    bytes: u64,
}
impl Content {
    fn decode(b: &[u8]) -> Result<Self> {
        let mut d = Decoder(b);
        let c = Self {
            count: d.n()?,
            records: d.n()?,
            bytes: d.n()?,
        };
        d.done()?;
        Ok(c)
    }
    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::default();
        e.n(self.count);
        e.n(self.records);
        e.n(self.bytes);
        e.0
    }
}
const FAILED_REFRESH: &str = "failed attachment rereading";

enum Reuse {
    Reading { relist: bool },
    RefusedList,
}

struct PendingRecord {
    maker: String,
    relist: bool,
    key: Vec<u8>,
    answer: Answer,
}
/// One place between the look at its file and the taking of its result.
struct Flight {
    id: u64,
    key: Vec<u8>,
    old: Place,
    p: Place,
    work: Work,
    arrived: bool,
    checked: Option<u64>,
}
enum Work {
    /// Only the place's row changes.
    Place,
    Read {
        path: Vec<u8>,
        kind: String,
        maker: String,
        relist: bool,
        input: Option<Input>,
        before: (u64, i128),
        fingerprint: [u8; 32],
        from: Box<From>,
    },
}
enum From {
    Unset,
    Reused(Vec<u8>, Answer),
    Over,
    Now(HelperResult),
    Helper(thread::JoinHandle<(File, Result<HelperResult>)>),
}
impl Flight {
    fn fingerprint(&self) -> Option<[u8; 32]> {
        match &self.work {
            Work::Read { fingerprint, .. } => Some(*fingerprint),
            Work::Place => None,
        }
    }
    /// Its helper, while one reads for it and the result is not taken.
    fn helper(&self) -> Option<&thread::JoinHandle<(File, Result<HelperResult>)>> {
        match &self.work {
            Work::Read { from, .. } => match from.as_ref() {
                From::Helper(handle) => Some(handle),
                _ => None,
            },
            Work::Place => None,
        }
    }
    fn running(&self) -> bool {
        self.helper().is_some_and(|handle| !handle.is_finished())
    }
    fn in_flight(&self) -> bool {
        !self.arrived && self.helper().is_some()
    }
}
type Arrivals = (mpsc::Sender<u64>, mpsc::Receiver<u64>);
/// The largest single steps of upkeep an engine made, for the figures: of the table (bytes
/// read and written by one step) and of the word pieces (bytes of one merge's inputs).
#[derive(Clone, Copy, Debug, Default)]
pub struct Largest {
    pub step_read: u64,
    pub step_written: u64,
    pub merge_bytes: u64,
}
pub struct Engine {
    /// Resolve once, only for a full personal run with actual pages.
    pub choose_languages: Option<Box<dyn FnOnce() -> jsr_scans::cheap::Selection>>,
    pub wanted_languages: Vec<String>,
    pub previous_language_wait: Option<(u64, Vec<String>)>,
    pub writer: Writer,
    pub options: Options,
    pub disk: Arc<dyn Disk>,
    pub summary: Summary,
    /// Who reads files: the helper command of the options, unless a test puts its own here.
    pub readers: Arc<dyn Readers>,
    marks: pieces::StagedMarks,
    /// Something is staged that the last commit does not hold.
    dirty: bool,
    /// This run has committed.
    committed: bool,
    /// The folder row of a walk in progress: written with the first commit during the walk.
    walking: Option<Folder>,
    flights: u64,
    arrivals: Option<Arrivals>,
    pub largest: Largest,
    contents: BTreeMap<Vec<u8>, Content>,
    refs: BTreeMap<Vec<u8>, Reference>,
    docs: Batch,
    pending: BTreeMap<[u8; 32], Vec<PendingRecord>>,
    scan_records: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Records were admitted directly (`keep_record`): serve kept vectors without a model.
    kept_directly: bool,
    staged: usize,
    staged_bytes: usize,
    code_rows_written: u64,
    code_rows_deleted: u64,
    pub fingerprinted: u64,
    rechecked: u64,
    change_hints: BTreeMap<(u64, Vec<u8>), u64>,
    hint_after: u64,
    pub readers_run: u64,
    /// Places the recognition stage visited in the last run.
    pub scan_visits: u64,
    recompose: bool,
    slice: Option<Rc<Slice>>,
    bookkeeping: bool,
    personal_form: bool,
    unchanged_count: usize,
    read_plan: slice_work::WaitingFiles,
    waiting_epoch: u64,
    // A failed attachment replacement is settled immediately, but
    // still counts toward the consecutive helper failure limit.
    reading_failures: Vec<Option<Flight>>,
    reading_reason: String,
    reading_stopped: bool,
    vector_work: meaning_ledger::VectorWork,
    /// The content with vectors a place had before this run changed it.
    replaced: BTreeMap<Vec<u8>, Vec<u8>>,
    /// For the picture model, where it is set up.
    pictures: looks::Met,
    /// For the speech model, where it is set up.
    sounds: listening::Met,
    /// For the own reader beside Tesseract, where both are there.
    photos: photo_stage::Met,
    scenes: scenes::Met,
    focus: Option<priority::Focus>,
    /// The scans of these places only, while the files a person asked for are read.
    only: Option<std::collections::BTreeSet<Vec<u8>>>,
    pub forgetting: Forgetting,
    /// Why the place now removed goes.
    losing: Option<(Why, forgetting::Gone)>,
    /// Sizes of changed mailboxes that wait a day and are listed as they were.
    held: std::collections::BTreeSet<u64>,
    /// Contents that lost their last place since the last commit, or have one again.
    lost: BTreeMap<Vec<u8>, Option<(Why, forgetting::Gone)>>,
    #[cfg(test)]
    stop_forgetting_after: Option<u32>,
}
impl Engine {
    pub fn open(path: &Path, options: Options) -> Result<Self> {
        Self::open_checked(path, options, |_| Ok(()))
    }
    pub fn open_personal(path: &Path, options: Options, slice: Rc<Slice>) -> Result<Self> {
        Self::open_checked_at(path, options, Some(slice), |_| Ok(()))
    }
    /// As `open`, with `check` given the folders the last complete commit records once the
    /// writer's lock is held, before the store's recovery or cleanup. In a folder that already
    /// holds an index a refusal changes no file; an empty or new folder is prepared first.
    pub fn open_checked(
        path: &Path,
        options: Options,
        check: impl FnOnce(&[PathBuf]) -> Result<()>,
    ) -> Result<Self> {
        Self::open_checked_at(path, options, None, check)
    }
    fn open_checked_at(
        path: &Path,
        mut options: Options,
        slice: Option<Rc<Slice>>,
        check: impl FnOnce(&[PathBuf]) -> Result<()>,
    ) -> Result<Self> {
        if !plant("index-reads-itself") {
            options.own.push(path.to_owned());
        }
        if let Ok(places) = jsr_sys::Places::find() {
            options.own.extend(places.own_folders());
        }
        let disk: Arc<dyn Disk> = Arc::new(RealDisk::stopping(path, options.stop));
        Self::on_disk_at(disk, options, slice, check).map_err(|e| {
            if e.kind == Kind::Refused {
                Error::new(
                    Kind::Refused,
                    format!(
                        "{}: {}; give an empty or new folder",
                        path.display(),
                        e.message
                    ),
                )
            } else {
                e
            }
        })
    }
    pub fn on_disk(disk: Arc<dyn Disk>, options: Options) -> Result<Self> {
        Self::on_disk_at(disk, options, None, |_| Ok(()))
    }
    fn on_disk_at(
        disk: Arc<dyn Disk>,
        options: Options,
        slice: Option<Rc<Slice>>,
        check: impl FnOnce(&[PathBuf]) -> Result<()>,
    ) -> Result<Self> {
        let mut store = options.store();
        // A look ranges over paths and check times. Put those rows in separate
        // blocks from scan decisions, record pointers, and search metadata.
        if slice.is_some() && !plant("personal-keeps-overlapping-table-runs") {
            store.separate_key_prefixes = true;
            if !options.small {
                store.level0_files = jsr_store::Options::default().level0_files;
            }
        }
        disk.prepare()?;
        // Read-only form validation precedes the store writer's recovery and cleanup.
        {
            let reader = Reader::open(disk.clone(), store.clone())?;
            // Engine rows first: an index older than the row marker names them.
            check_form_for(&reader, slice.is_some())?;
            check_word_forms(&reader)?;
            if slice.is_some() {
                summary(&reader)?;
                recorded(&reader)?;
            }
        }
        let mut writer = Writer::open_checked(disk.clone(), store, |reader| {
            if slice.is_some() {
                check_form_for(reader, true)?;
                summary(reader)?;
            }
            check(&recorded(reader)?)
        })?;
        if writer.reader().commit_number() == 0 {
            let form = if slice.is_some() { PERSONAL_FORM } else { FORM };
            writer.put(FORM_KEY, &form.to_le_bytes())?;
        }
        let summary = summary(writer.reader())?;
        let personal_form = slice.is_some()
            || writer.reader().get(FORM_KEY)?.as_deref() == Some(&PERSONAL_FORM.to_le_bytes());
        Ok(Self {
            writer,
            readers: Arc::new(helper::HelperCommand(options.helper.clone())),
            options,
            disk,
            summary,
            marks: pieces::StagedMarks::default(),
            dirty: false,
            committed: false,
            walking: None,
            flights: 0,
            arrivals: plant("helper-results-unordered").then(mpsc::channel),
            largest: Largest::default(),
            refs: BTreeMap::new(),
            contents: BTreeMap::new(),
            docs: Batch::default(),
            pending: BTreeMap::new(),
            scan_records: BTreeMap::new(),
            kept_directly: false,
            staged: 0,
            staged_bytes: 0,
            code_rows_written: 0,
            code_rows_deleted: 0,
            fingerprinted: 0,
            rechecked: 0,
            change_hints: BTreeMap::new(),
            hint_after: u64::MAX,
            readers_run: 0,
            scan_visits: 0,
            recompose: false,
            slice,
            bookkeeping: false,
            personal_form,
            unchanged_count: 0,
            choose_languages: None,
            wanted_languages: Vec::new(),
            previous_language_wait: None,
            read_plan: slice_work::WaitingFiles::default(),
            waiting_epoch: 0,
            reading_failures: Vec::new(),
            reading_reason: String::new(),
            reading_stopped: false,
            vector_work: meaning_ledger::VectorWork::default(),
            replaced: BTreeMap::new(),
            pictures: looks::Met::default(),
            sounds: listening::Met::default(),
            photos: photo_stage::Met::default(),
            scenes: scenes::Met::default(),
            focus: None,
            only: None,
            forgetting: Forgetting::default(),
            losing: None,
            held: Default::default(),
            lost: BTreeMap::new(),
            #[cfg(test)]
            stop_forgetting_after: None,
        })
    }
    fn merge_one(&mut self, mode: Mode) -> Result<bool> {
        let merged = pieces::merge_one(
            &mut self.writer,
            self.disk.clone(),
            self.options.store(),
            mode,
            self.options.piece_merge_bytes,
            self.options.merge_limits(),
        )?;
        self.largest.merge_bytes = self.largest.merge_bytes.max(merged.unwrap_or(0));
        Ok(merged.is_some())
    }
    /// Writes a folder's row if it differs from the one the last commit holds.
    fn folder_row(&mut self, folder: &Folder) -> Result<()> {
        let row = folder.encode();
        if self.writer.reader().get(&folder.key())?.as_deref() != Some(row.as_slice()) {
            self.writer.put(&folder.key(), &row)?;
            self.dirty = true;
        }
        Ok(())
    }
    fn publish_staged(&mut self) -> Result<u64> {
        let (number, published) = self.writer.commit_timed()?;
        if let Some(slice) = &self.slice {
            slice.committed_at(published);
        }
        Ok(number)
    }
    /// A commit of what is staged; none when nothing is.
    pub fn commit(&mut self, out: &mut dyn Write) -> Result<()> {
        if !self.dirty && self.docs.is_empty() && !plant("commit-without-change") {
            if self.bookkeeping {
                self.publish_staged()?;
                self.bookkeeping = false;
                self.staged_bytes = 0;
                self.table_upkeep(&mut std::io::sink())?;
            }
            return Ok(());
        }
        // Fault: publish the served place rows before their words, references and totals.
        // The following commit completes them, hiding the fault in an uninterrupted run.
        if plant("rows-before-words") && !self.docs.is_empty() {
            self.writer.commit()?;
        }
        let has_documents = !self.docs.is_empty();
        if has_documents {
            let name = format!("words-{:020}", self.writer.commit_number() + 1);
            let mut bytes = Vec::new();
            self.docs
                .build(&mut bytes, Limits::default())
                .map_err(word_error)?;
            self.writer.add_piece(&name, &bytes)?;
        }
        for (key, r) in &self.refs {
            let mut k = vec![b'r'];
            k.extend(key);
            self.writer.put(&k, &r.encode())?;
        }
        for (fp, c) in &self.contents {
            let mut key = vec![b'c'];
            key.extend(fp);
            if c.records == 0 {
                self.writer.delete(&key)?;
            } else {
                self.writer.put(&key, &c.encode())?;
            }
        }
        self.note_places()?;
        self.marks.write(&mut self.writer)?;
        self.writer.put(b"summary", &self.summary.encode())?;
        if let Some(row) = self.summary.encode_worded() {
            self.writer.put(model::WORDED_KEY, &row)?;
        }
        let n = self.publish_staged()?;
        self.bookkeeping = false;
        if let Some(slice) = &self.slice {
            if cfg!(feature = "planted")
                && std::env::var("JSR_STOP_RUN").as_deref() == Ok("committed")
            {
                std::process::exit(99);
            }
            slice.published()?;
        }
        writeln!(out, "committed {n}")?;
        out.flush()?;
        self.refs.clear();
        self.contents.clear();
        self.docs.clear();
        self.pending.clear();
        self.scan_records.clear();
        self.staged = 0;
        self.staged_bytes = 0;
        self.dirty = false;
        self.committed = true;
        // A stage sharing the remaining time can publish its results before
        // the next stage needs them. Table and word merges can follow later.
        if self.slice.as_ref().is_none_or(|slice| !slice.reserved()) {
            self.table_upkeep(out)?;
            if has_documents {
                self.merge_told(Mode::Tiers, out)?;
            }
        } else if has_documents
            && self.writer.reader().pieces()?.len() >= CROWDED
            && !plant("word-pieces-pile-up")
            && self.merge_one(Mode::Tiers)?
        {
            // A first index shares its time for hours, and each search looks into every piece.
            writeln!(out, "committed {}", self.writer.commit_number())?;
            out.flush()?;
        }
        Ok(())
    }
    /// The table's upkeep after a commit, step by step until no step of the table is due:
    /// each step is bounded, and what they add up to follows what the commit wrote. Of
    /// record files at most one is written again; no step removes a costly record.
    fn table_upkeep(&mut self, out: &mut dyn Write) -> Result<()> {
        let mut last = self.writer.commit_number();
        loop {
            let work = if self.slice.is_some() {
                self.writer.upkeep_tables()?
            } else {
                self.writer.upkeep()?
            };
            self.largest.step_read = self.largest.step_read.max(work.read_bytes);
            self.largest.step_written = self.largest.step_written.max(work.written_bytes);
            if work.commit != last {
                last = work.commit;
                writeln!(out, "committed {last}")?;
                out.flush()?;
            }
            if work.merged_runs == 0 || !work.more {
                return Ok(());
            }
        }
    }
    /// One merge of word pieces if one is due, its commit told, and the table's upkeep
    /// after it as after every commit.
    fn merge_told(&mut self, mode: Mode, out: &mut dyn Write) -> Result<bool> {
        if !self.merge_one(mode)? {
            return Ok(false);
        }
        writeln!(out, "committed {}", self.writer.commit_number())?;
        out.flush()?;
        if !plant("no-upkeep-after-merge") {
            self.table_upkeep(out)?;
        }
        Ok(true)
    }
    fn content(&mut self, fingerprint: &[u8]) -> Result<&mut Content> {
        if !self.contents.contains_key(fingerprint) {
            let mut key = vec![b'c'];
            key.extend(fingerprint);
            let content = match self.writer.reader().get(&key)? {
                Some(b) => Content::decode(&b)?,
                None => Content::default(),
            };
            self.contents.insert(fingerprint.to_vec(), content);
        }
        self.contents
            .get_mut(fingerprint)
            .ok_or_else(|| damage("missing content reference"))
    }
    fn reference(&mut self, key: &[u8], add: bool, new_bytes: Option<u64>) -> Result<()> {
        let fp = key.get(..32).ok_or_else(|| damage("record fingerprint"))?;
        self.retain_record(key, new_bytes)?;
        let c = self.content(fp)?;
        let delta = if add {
            let delta = if c.count == 0 {
                Some((false, c.records, c.bytes))
            } else {
                None
            };
            c.count += 1;
            delta
        } else {
            c.count = c
                .count
                .checked_sub(1)
                .ok_or_else(|| damage("content references underflow"))?;
            if c.count == 0 {
                Some((true, c.records, c.bytes))
            } else {
                None
            }
        };
        if let Some((held, records, bytes)) = delta {
            if held || records > 0 {
                self.content_moved(fp, held);
            }
            if held {
                self.summary.held_records += records;
                self.summary.held_bytes += bytes;
            } else {
                self.summary.held_records -= records;
                self.summary.held_bytes -= bytes;
            }
        }
        Ok(())
    }
    /// Admit a kept record without giving it a place from the source index.
    fn retain_record(&mut self, key: &[u8], new_bytes: Option<u64>) -> Result<()> {
        let fp = key.get(..32).ok_or_else(|| damage("record fingerprint"))?;
        if !self.refs.contains_key(key) {
            let mut table_key = vec![b'r'];
            table_key.extend(key);
            let r = match self.writer.reader().get(&table_key)? {
                Some(b) => Reference::decode(&b)?,
                None => {
                    let bytes =
                        new_bytes.ok_or_else(|| damage("record has no reference metadata"))?;
                    let c = self.content(fp)?;
                    c.records += 1;
                    c.bytes += bytes;
                    let unreferenced = c.count == 0;
                    if unreferenced {
                        self.summary.held_records += 1;
                        self.summary.held_bytes += bytes;
                    }
                    Reference { count: 0, bytes }
                }
            };
            self.refs.insert(key.to_vec(), r);
        }
        Ok(())
    }
    /// Admit one finished record made outside a run, for a test's vectors without a model.
    /// The next run serves it to the file whose content it names.
    pub fn keep_record(&mut self, bytes: &[u8]) -> Result<()> {
        let key = jsr_record::Record::read(bytes, self.options.store().max_item_bytes, None)
            .map_err(|error| damage(error.0))?
            .key
            .to_vec();
        if self.writer.reader().record(&key)?.is_none() {
            self.writer.add_record(bytes)?;
            self.retain_record(&key, Some(bytes.len() as u64))?;
            self.staged_bytes += bytes.len();
            self.dirty = true;
        }
        self.kept_directly = true;
        Ok(())
    }
    fn put(
        &mut self,
        key: &[u8],
        old: Option<&Place>,
        new: Option<&Place>,
        bytes: Option<u64>,
        codes: Option<&[Vec<u8>]>,
    ) -> Result<()> {
        if let (Some(old), Some(new)) = (old, new) {
            let row = new.encode();
            if old.encode() == row && !plant("equal-row-written") {
                return Ok(());
            }
            if self.slice.is_some()
                && (old.waiting_since != new.waiting_since || old.again != new.again)
            {
                let mut previous = old.clone();
                previous.waiting_since = new.waiting_since;
                previous.again = new.again;
                if previous.encode() == row {
                    // Queue and recency changes leave the version and totals intact.
                    self.writer.put(key, &row)?;
                    self.bookkeeping = true;
                    self.staged_bytes += key.len() + row.len();
                    return Ok(());
                }
            }
        }
        fn with_meaning(place: Option<&Place>) -> Option<&crate::Served> {
            place
                .and_then(|p| p.served.as_ref())
                .filter(|s| s.meaning.is_some())
        }
        let old_served = with_meaning(old);
        let new_served = with_meaning(new);
        let same_meaning = old_served.map(|s| (&s.fingerprint, &s.meaning))
            == new_served.map(|s| (&s.fingerprint, &s.meaning));
        let stale_state_plant = (plant("meaning-version-keeps-state")
            || plant("meaning-keeps-edited-state-at-publication"))
            && codes.is_none()
            && new_served.is_some();
        if !same_meaning
            && !stale_state_plant
            && let Some(state) = new_served.and_then(|s| s.meaning.as_ref())
            && codes.is_none_or(|codes| codes.len() != state.groups.len())
        {
            return Err(damage("new meaning state has no matching codes"));
        }
        let old_key = old
            .and_then(|p| p.served.as_ref())
            .map(|s| s.record.as_slice());
        let new_key = new
            .and_then(|p| p.served.as_ref())
            .map(|s| s.record.as_slice());
        if (!same_meaning || old_key != new_key)
            && old_served
                .and_then(|s| s.meaning.as_ref())
                .is_some_and(jsr_meaning::State::prefix)
        {
            let witness = crate::meaning::continuation_key(key);
            self.writer.delete(&witness)?;
            self.staged_bytes += witness.len();
        }
        if old_key != new_key {
            if let (Some(served), Some(_)) = (old_served, new_key)
                && self.replaced.len() < REPLACED
            {
                let content = served.fingerprint.clone();
                self.replaced.insert(key.to_vec(), content);
            }
            // The file is still there, with another content.
            let replaced = self.losing.is_none() && self.personal_form && new.is_some();
            if let Some(old) = old.filter(|_| replaced) {
                self.lose(Why::Replaced, key, old);
            }
            if let Some(k) = old_key {
                self.reference(k, false, None)?;
            }
            if replaced {
                self.losing = None;
            }
            if let Some(k) = new_key {
                self.reference(k, true, bytes)?;
            }
        }
        // An index of an earlier program is counted once, before its first change.
        if self.summary.worded.is_none() && !plant("worded-never-counted") {
            let mut places = Page::new(b"p".to_vec(), b"q".to_vec());
            let mut worded = 0;
            while let Some((_, b)) = places.next(self.writer.reader())? {
                worded += u64::from(Place::decode(&b)?.worded());
            }
            self.summary.worded = Some(worded);
        }
        self.summary.change(old, new)?;
        if let Some(slice) = &self.slice {
            slice.meter.borrow_mut().changed(key, old, new);
            slice.ahead(false);
        }
        if let Some(new) = new {
            self.meet_picture(key, new);
            self.meet_photo(key, new);
        }
        let pages = |p: Option<&Place>| p.is_some_and(|p| !p.reader_record.is_empty());
        if pages(old) != pages(new) {
            if pages(new) {
                self.writer.put(&model::pages_key(key), b"")?;
            } else {
                self.writer.delete(&model::pages_key(key))?;
            }
        }
        if let Some(p) = new {
            let row = p.encode();
            self.writer.put(key, &row)?;
            if !plant("meaning-row-bytes-not-counted") {
                self.staged_bytes += key.len() + row.len();
            }
        } else {
            self.writer.delete(key)?;
            self.staged_bytes += key.len();
        }
        if same_meaning
            && plant("code-rows-rewritten")
            && let Some(state) = new_served.and_then(|s| s.meaning.as_ref())
        {
            let prefix = model::code_prefix(&state.maker, state.cut);
            for group in 0..state.groups.len() {
                let row = model::code_key(&prefix, key, group)?;
                if let Some(value) = self.writer.reader().get(&row)? {
                    self.writer.put(&row, &value)?;
                    self.code_rows_written += 1;
                }
            }
        }
        if !same_meaning && !stale_state_plant {
            let skip_delete = if new.is_none() {
                plant("code-rows-kept-on-remove")
            } else {
                plant("code-rows-kept-on-replace")
            };
            let charge = !plant("code-rows-uncharged")
                && !(codes.is_some() && plant("meaning-row-bytes-not-counted"));
            if !skip_delete && let Some(state) = old_served.and_then(|s| s.meaning.as_ref()) {
                let prefix = model::code_prefix(&state.maker, state.cut);
                for group in 0..state.groups.len() {
                    let row = model::code_key(&prefix, key, group)?;
                    self.writer.delete(&row)?;
                    self.code_rows_deleted += 1;
                    if charge {
                        self.staged_bytes += row.len();
                    }
                }
            }
            if let (Some(state), Some(codes)) = (new_served.and_then(|s| s.meaning.as_ref()), codes)
            {
                let prefix = model::code_prefix(&state.maker, state.cut);
                let count = codes
                    .len()
                    .saturating_sub(usize::from(plant("code-last-group-unwritten")));
                for (group, value) in codes.iter().take(count).enumerate() {
                    let row = model::code_key(&prefix, key, group)?;
                    self.writer.put(&row, value)?;
                    self.code_rows_written += 1;
                    if charge {
                        self.staged_bytes += row.len() + value.len();
                    }
                }
            }
        }
        self.staged += 1;
        self.dirty = true;
        Ok(())
    }
    fn remove(&mut self, key: &[u8], old: &Place) -> Result<()> {
        self.clear_last_check(key)?;
        self.leave_sound(key, old)?;
        if old.served.is_some() && !plant("old-words-kept") {
            self.marks.retire(&model::identity(key)?);
        }
        self.put(key, Some(old), None, None, None)
    }
    fn flush_walk(&mut self, out: &mut dyn Write) -> Result<()> {
        if self.staged >= self.options.walk_batch || self.staged_bytes >= self.options.commit_bytes
        {
            if let Some(folder) = self.walking.clone() {
                self.folder_row(&folder)?;
            }
            self.commit(out)?;
        }
        Ok(())
    }
    fn unsee(&mut self, folder: &Folder, source: &dyn Source, out: &mut dyn Write) -> Result<()> {
        let prefix = model::place_prefix(folder.id);
        let mut page = Page::new(prefix.clone(), model::end(&prefix));
        while let Some((k, b)) = page.next(self.writer.reader())? {
            if self.interrupted() {
                break;
            }
            let old = Place::decode(&b)?;
            if plant("unseen-folder-emptied")
                || (!plant("personal-excluded-is-empty")
                    && source.excludes(folder, &model::path_bytes(&k)?))
            {
                self.remove_for(Why::TakenOut, &k, &old)?;
            } else if old.seen {
                let mut p = old.clone();
                p.seen = false;
                self.put(&k, Some(&old), Some(&p), None, None)?;
            }
            self.flush_walk(out)?;
        }
        Ok(())
    }
    /// Merge the ordered old list and ordered walk; memory is one directory plus two pages.
    fn walk(
        &mut self,
        position: usize,
        folder: &mut Folder,
        source: &dyn Source,
        out: &mut dyn Write,
    ) -> Result<()> {
        let mut personal_events = None;
        if source.personal_listing()
            && !plant("personal-excluded-is-empty")
            && !plant("personal-keeps-empty-partial")
        {
            let mut events = source.events(folder, &self.options)?.peekable();
            if self.interrupted() {
                return Ok(());
            }
            if matches!(events.peek(), Some(Ok(SourceEvent::Unseen))) {
                folder.seen = false;
                folder.complete = false;
                // The first committed batch of unseen places must already tell the truth
                // about the root if this process is killed before finish_walk.
                self.folder_row(folder)?;
                self.unsee(folder, source, out)?;
                return self.finish_walk(folder, false, out);
            }
            personal_events = Some(events);
        } else {
            // Explicit-path indexes keep their existing empty-root behaviour.
            let mut empty_complete = true;
            let seen = match source.events(folder, &self.options) {
                Ok(mut events) => events.any(|e| {
                    self.interrupted()
                        || match e {
                            Ok(
                                SourceEvent::File(_)
                                | SourceEvent::FileWithChange(_, _)
                                | SourceEvent::Offline(_),
                            ) => true,
                            Ok(SourceEvent::Incomplete(_)) | Err(_) => {
                                empty_complete = false;
                                false
                            }
                            Ok(SourceEvent::Excluded(path)) => {
                                if source.exclusion_seen() && !plant("personal-excluded-is-empty") {
                                    return true;
                                }
                                if path.is_empty() {
                                    empty_complete = false;
                                }
                                false
                            }
                            Ok(SourceEvent::Gone) => false,
                            Ok(SourceEvent::Unseen) => {
                                empty_complete = false;
                                false
                            }
                        }
                }),
                Err(_) => {
                    empty_complete = false;
                    false
                }
            };
            if self.interrupted() {
                return Ok(());
            }
            if !seen {
                let prefix = model::place_prefix(folder.id);
                let had_places = !self
                    .writer
                    .reader()
                    .range(Some(&prefix), Some(&model::end(&prefix)), 1)?
                    .is_empty();
                let fresh_empty = empty_complete && !had_places;
                folder.seen = fresh_empty;
                folder.complete = fresh_empty;
                if !fresh_empty {
                    self.unsee(folder, source, out)?;
                }
                return self.finish_walk(folder, fresh_empty && !self.interrupted(), out);
            }
        }
        // Until the walk has ended the folder counts as seen and incomplete: a commit made
        // while it goes on says so, and a walk that changes nothing writes no row.
        folder.seen = true;
        folder.complete = false;
        self.walking = Some(folder.clone());
        let prefix = model::place_prefix(folder.id);
        let mut page = Page::new(prefix.clone(), model::end(&prefix));
        let mut old = page.next(self.writer.reader())?;
        let mut protects: Vec<Vec<u8>> = Vec::new();
        let mut to_remove = Vec::new();
        let mut complete = true;
        let events = match personal_events {
            Some(events) => events,
            None => source.events(folder, &self.options)?.peekable(),
        };
        let mut gone = false;
        let walk_ms = slice_work::check_time();
        for event in events {
            if self.slice.as_ref().is_some_and(|slice| slice.walk_entry()) {
                break;
            }
            let event = event?;
            let (path, is_notice) = match &event {
                SourceEvent::File(f)
                | SourceEvent::FileWithChange(f, _)
                | SourceEvent::Offline(f) => (&f.path, false),
                SourceEvent::Unseen => return Err(damage("unseen root after walk events")),
                SourceEvent::Gone => {
                    gone = true;
                    if let Some(slice) = &self.slice {
                        slice.facts.borrow_mut().gone.insert(folder.path.clone());
                    }
                    continue;
                }
                SourceEvent::Incomplete(p) | SourceEvent::Excluded(p) => (p, true),
            };
            let key = model::place_key(folder.id, path);
            // Notice ancestors arrive before their files; discard protection once its subtree ends.
            while old.as_ref().is_some_and(|(k, _)| *k < key) {
                #[cfg(feature = "planted")]
                if std::env::var_os("JSR_TEST_WALK_CUT_ON_OLD_ROW").is_some()
                    && let Some(slice) = &self.slice
                {
                    slice.test_expire();
                }
                if self.interrupted() {
                    if plant("slice-uses-unmatched-walk-row") {
                        break;
                    }
                    // This event may still match an old row farther ahead.
                    return self.finish_walk(folder, false, out);
                }
                let (k, b) = old.take().ok_or_else(|| damage("walk old row"))?;
                let mut p = Place::decode(&b)?;
                if protects.iter().any(|prefix| decide::protected(&k, prefix))
                    && !source.excludes(folder, &model::path_bytes(&k)?)
                {
                    if p.seen {
                        let previous = p.clone();
                        p.seen = false;
                        self.put(&k, Some(&previous), Some(&p), None, None)?;
                    }
                } else if self.slice.is_some() && !plant("slice-removes-during-walk") {
                    to_remove.push((k, p));
                } else {
                    self.remove_unlisted(folder, source, &k, &p, false)?;
                }
                self.flush_walk(out)?;
                old = page.next(self.writer.reader())?;
            }
            protects.retain(|p| decide::protected(&key, p));
            if is_notice {
                if matches!(event, SourceEvent::Incomplete(_)) {
                    complete = false;
                    protects.push(key.clone());
                }
                continue;
            }
            let (f, offline, changed_at) = match event {
                SourceEvent::File(f) => (f, false, None),
                SourceEvent::FileWithChange(f, at) => (f, false, Some(at)),
                SourceEvent::Offline(f) => (f, !plant("offline-file-is-opened"), None),
                _ => continue,
            };
            if let Some(slice) = &self.slice {
                slice.facts.borrow_mut().listed += 1;
            }
            let previous = if old.as_ref().is_some_and(|(k, _)| *k == key) {
                let (_, b) = old.take().ok_or_else(|| damage("walk row"))?;
                let p = Place::decode(&b)?;
                old = page.next(self.writer.reader())?;
                Some(p)
            } else {
                None
            };
            let mut k = kind(&f.path, f.size);
            if plant("new-kind-keeps-unread")
                && previous.as_ref().is_some_and(|p| p.kind == "unread-kind")
            {
                k = "unread-kind".into();
            }
            // A recording that was heard keeps its words until it changes, with or without the
            // speech model. A changed one is a name again until it is heard anew. The same for a
            // video that was looked at.
            if k == "unread-kind"
                && !offline
                && previous.as_ref().is_some_and(|p| {
                    own_stage::is(&p.kind)
                        && p.size == f.size
                        && (p.mtime == f.mtime || plant("changed-sound-keeps-words"))
                        && p.outcome != model::OFFLINE
                })
                && !plant("heard-words-dropped")
                && let Some(p) = &previous
            {
                k.clone_from(&p.kind);
            }
            // A file without an extension that begins as a mailbox (Thunderbird's "Inbox") is
            // read as one. Its first bytes are looked at only when it is new or changed, or
            // once when an earlier program had listed it as found by name only.
            let mut looked = false;
            if !offline
                && (k == "unread-kind"
                    || k == jsr_extract::Kind::Unlabelled.name()
                        && !plant("small-folder-kept-as-note"))
                && unsuffixed(&f.path)
            {
                let same = previous
                    .as_ref()
                    .filter(|p| p.size == f.size && p.mtime == f.mtime);
                match same {
                    Some(p) if p.kind == "mbox" => k = "mbox".into(),
                    Some(p)
                        if p.kind != "unread-kind"
                            || p.attempt == LOOKED
                            || plant("earlier-unread-not-looked") =>
                    {
                        looked = p.attempt == LOOKED;
                    }
                    _ => {
                        if let Some(head) = head(source, folder, &f.path) {
                            looked = true;
                            if jsr_extract::routing::mailbox_head(&head) {
                                k = "mbox".into();
                            }
                        }
                    }
                }
            }
            let changed = source.different_filesystem(folder, &f.path)
                || previous.as_ref().is_none_or(|p| {
                    p.size != f.size
                        || p.mtime != f.mtime
                        || p.kind != k
                        || p.outcome == model::OFFLINE
                });
            if changed && let Some(p) = &previous {
                self.leave_sound(&key, p)?;
            }
            // Thunderbird rewrites a folder whenever mail arrives or is marked read, Outlook its
            // data file while it is open, and each reading of a mailbox passes over all of it. One larger than the file bound of other
            // files that changed is read again a day after it was last read. Until then its earlier reading serves, and its place
            // keeps the size and time of that reading, so the change is not forgotten.
            let held = changed
                && (k == "mbox" || k == "pst")
                && f.size > self.options.bounds.file_bytes
                && previous.as_ref().is_some_and(|p| {
                    p.kind == k && p.served.is_some() && p.outcome != model::OFFLINE
                })
                && !source.different_filesystem(folder, &f.path)
                && Self::last_check(self.writer.reader(), &key)?
                    .is_some_and(|at| slice_work::check_time().saturating_sub(at) < DAY_MS)
                // Asked to forget, the earlier reading is what may have to go.
                && !self.forgetting.now
                && !plant("mailbox-read-on-every-change");
            if held {
                self.held.insert(f.size);
            }
            let changed = changed && !held;
            let mut p = previous.clone().unwrap_or(Place {
                reader_record: Vec::new(),
                recognition: Default::default(),
                size: f.size,
                mtime: f.mtime,
                kind: k.clone(),
                outcome: "waiting".into(),
                seen: true,
                again: false,
                tries: 0,
                deaths: 0,
                attempt: String::new(),
                attempted_fingerprint: Vec::new(),
                served: None,
                waiting_since: 0,
            });
            p.seen = true;
            if !held {
                p.size = f.size;
                p.mtime = f.mtime;
            }
            p.kind = k;
            // A file that is only a name here keeps no reading: an offline file, and a kind
            // without a reader, also when an earlier program had one for it.
            let unread = p.kind == "unread-kind" && !plant("ranking-counts-unread-kinds");
            if offline || unread && !plant("unread-kind-keeps-reading") {
                let outcome = if offline {
                    model::OFFLINE
                } else {
                    "unread-kind"
                };
                if offline {
                    self.keep_for_elsewhere(&key, &p)?;
                }
                self.only_a_name(&key, &mut p, outcome)?;
                if looked && !offline && !plant("unread-head-looked-again") {
                    p.attempt = LOOKED.into();
                }
            } else if unread {
                p.outcome = "unread-kind".into();
            } else if changed {
                p.outcome = "waiting".into();
                p.tries = 0;
                p.attempt.clear();
            }
            if self.slice.is_some() && !offline {
                if let Some(at) = changed_at
                    && at > self.hint_after
                    && at <= walk_ms
                    && !changed
                    && !held
                    && matches!(p.outcome.as_str(), "full" | "no-text")
                    && !p.again
                    && p.attempted_fingerprint.len() == 32
                {
                    self.note_change_hint(folder.id, &key, at);
                }
                self.plan_read(position, &key, &mut p)?;
            }
            if previous.as_ref() != Some(&p) {
                self.put(&key, previous.as_ref(), Some(&p), None, None)?;
                self.flush_walk(out)?;
            }
        }
        if self.interrupted() {
            return self.finish_walk(folder, false, out);
        }
        let unseen_mounts: Vec<_> = source
            .protect_unseen_mounts(folder, out)?
            .into_iter()
            .map(|path| model::place_key(folder.id, &path))
            .collect();
        complete &= unseen_mounts.is_empty();
        let hidden = |key: &[u8]| {
            unseen_mounts
                .iter()
                .any(|prefix| decide::protected(key, prefix))
        };
        if (!to_remove.is_empty() || old.is_some())
            && let Some(slice) = &self.slice
        {
            slice.work(WorkStage::Removing, 1);
        }
        for (key, p) in to_remove {
            if self.interrupted() {
                complete = false;
                break;
            }
            self.remove_unlisted(folder, source, &key, &p, hidden(&key))?;
            self.flush_walk(out)?;
            self.cut_removal(gone);
        }
        while let Some((k, b)) = old.take() {
            if self.interrupted() {
                complete = false;
                break;
            }
            let p = Place::decode(&b)?;
            let protected =
                hidden(&k) || protects.iter().any(|prefix| decide::protected(&k, prefix));
            self.remove_unlisted(folder, source, &k, &p, protected)?;
            self.flush_walk(out)?;
            self.cut_removal(gone);
            old = page.next(self.writer.reader())?;
        }
        complete &= !self.interrupted();
        if complete && let Some(bytes) = source.completed_look(folder, out)? {
            self.writer.put(&crate::identity::key(folder.id), &bytes)?;
            self.dirty = true;
        }
        folder.complete = complete;
        self.finish_walk(folder, complete, out)
    }

    /// The place keeps nothing of a reading, and no turn in the regular check of contents.
    fn only_a_name(&mut self, key: &[u8], p: &mut Place, outcome: &str) -> Result<()> {
        let served = p.served.take().is_some();
        if served {
            self.marks.retire(&model::identity(key)?);
        }
        // A video without words has the outcome of a name, and its turn.
        if p.outcome != outcome || served {
            self.clear_last_check(key)?;
        }
        p.reader_record.clear();
        p.recognition = Default::default();
        p.outcome = outcome.into();
        p.again = false;
        p.tries = 0;
        p.deaths = 0;
        p.attempt.clear();
        p.attempted_fingerprint.clear();
        p.waiting_since = 0;
        Ok(())
    }

    fn remove_unlisted(
        &mut self,
        folder: &Folder,
        source: &dyn Source,
        key: &[u8],
        old: &Place,
        protected: bool,
    ) -> Result<()> {
        let excluded = source.excludes(folder, &model::path_bytes(key)?);
        if !protected || excluded {
            let why = if excluded {
                Why::TakenOut
            } else if source.different_filesystem(folder, &model::path_bytes(key)?) {
                // Another drive where this one was: its files are not deleted.
                Why::ManyDeleted
            } else {
                Why::Deleted
            };
            self.remove_for(why, key, old)?;
        } else if old.seen {
            let mut new = old.clone();
            new.seen = false;
            self.put(key, Some(old), Some(&new), None, None)?;
        }
        Ok(())
    }

    fn cut_removal(&self, gone: bool) {
        #[cfg(feature = "planted")]
        if gone
            && std::env::var_os("JSR_TEST_GONE_CUT_AFTER_COMMIT").is_some()
            && self.committed
            && let Some(slice) = &self.slice
            && !plant("gone-removal-ignores-cut")
        {
            slice.test_expire();
        }
        #[cfg(not(feature = "planted"))]
        let _ = gone;
    }

    fn interrupted(&self) -> bool {
        self.slice.as_ref().is_some_and(|slice| slice.interrupted())
    }

    fn finish_walk(&mut self, folder: &Folder, complete: bool, out: &mut dyn Write) -> Result<()> {
        self.walking = None;
        self.folder_row(folder)?;
        let before = self.writer.commit_number();
        // The walk can queue another fingerprint for recently written files
        // without changing a single listing. Combine just these bookkeeping
        // rows across complete folders, up to the usual walk byte bound.
        let result = if complete
            && self.bookkeeping
            && !self.dirty
            && self.docs.is_empty()
            && !plant("queue-per-folder")
        {
            Ok(())
        } else {
            self.commit(out)
        };
        if (result.is_ok() || self.writer.commit_number() != before)
            && let Some(slice) = &self.slice
        {
            slice.facts.borrow_mut().walks.insert(
                folder.path.clone(),
                (folder.seen, complete.then(SystemTime::now)),
            );
        }
        result
    }
    fn reuse(
        &self,
        fingerprint: &[u8; 32],
        maker: &str,
        reuse: Reuse,
    ) -> Result<Option<(Vec<u8>, Answer)>> {
        if plant("moved-file-read-again") {
            return Ok(None);
        }
        if let Reuse::Reading { relist } = reuse
            && let Some(pending) = self.pending.get(fingerprint)
        {
            for record in pending {
                if record.maker == maker && record.relist == relist {
                    return Ok(Some((record.key.clone(), record.answer.clone())));
                }
            }
        }
        for key in self.writer.reader().record_keys(fingerprint)? {
            if !plant("meaning-reader-loads-every-record")
                && jsr_record::key_kind(&key)? != ("text", 1)
            {
                continue;
            }
            let b = self
                .writer
                .reader()
                .record(&key)?
                .ok_or_else(|| damage("record disappeared"))?;
            let r = jsr_record::Record::read(&b, b.len(), Some(&key))?;
            if !r.known() || r.maker != maker.as_bytes() {
                continue;
            }
            let bounds = std::str::from_utf8(r.bounds).map_err(|_| damage("record bounds"))?;
            if matches!(reuse, Reuse::Reading { relist: true })
                != bounds.split(';').any(|b| b.ends_with("-scan-retries=1"))
            {
                continue;
            }
            let a = stored_answer(self.writer.reader(), &key)?;
            // The original list was refused in an earlier commit. Its
            // native prefix is still the fallback if bounds have since risen.
            let suitable = if matches!(reuse, Reuse::RefusedList) {
                a.string("field-attachments")?.is_some()
            } else {
                decide::serves(maker, a.outcome()?, bounds, &self.options.bounds)
            };
            if suitable {
                return Ok(Some((key, a)));
            }
        }
        Ok(None)
    }
    /// What a place needs, decided from the list and the opened file. Nothing kept changes
    /// here: every change is made when the result is taken, in the order of the list.
    fn look(
        &mut self,
        folder: &Folder,
        key: &[u8],
        old: &Place,
        source: &dyn Source,
        now: i128,
        recheck: bool,
    ) -> Result<Option<Flight>> {
        if !old.seen
            || own_stage::is(&old.kind)
            || old.kind == "unread-kind" && !plant("ranking-counts-unread-kinds")
        {
            return Ok(None);
        }
        let kind = if old.kind == "unread-kind" {
            "text"
        } else {
            &old.kind
        }
        .to_owned();
        let maker = self.options.maker(&kind);
        let action = decide::action(
            Some(old),
            old.size,
            old.mtime,
            self.options.fingerprint_all || recheck,
            &maker,
            &self.options.bounds,
        );
        // Request changes still fingerprint the opened file before looking for a serving record.
        if action == decide::Action::Keep {
            return Ok(None);
        }
        let mut p = old.clone();
        p.waiting_since = 0;
        let identity = format!(
            "{maker};{};ms={}",
            self.options.bounds.key(),
            self.options.bounds.ms
        );
        decide::retry(&mut p, &identity);
        self.flights += 1;
        let id = self.flights;
        let flight = |p: Place, work: Work, checked| {
            Ok(Some(Flight {
                id,
                key: key.to_vec(),
                old: old.clone(),
                p,
                work,
                arrived: false,
                checked,
            }))
        };
        let path = model::path_bytes(key)?;
        let input = match source.open(folder, &path) {
            Ok(f) => f,
            Err(e) => {
                p.outcome = if self.slice.is_some() && plant("run-hides-unopened") {
                    "waiting".into()
                } else {
                    format!("unopened {e}")
                };
                self.wait_after_try(&mut p);
                return flight(p, Work::Place, None);
            }
        };
        let before = match &input {
            Input::File(f) => {
                let m = f.metadata()?;
                (m.len(), ns(m.modified()?))
            }
            Input::Generated(_) => (old.size, old.mtime),
        };
        if !decide::stable((old.size, old.mtime), before) {
            // The Windows listing can lag a write through another hard link.
            // A scheduled recheck already has the file open. Use its actual
            // metadata and still check it again before publishing the reading.
            if cfg!(windows) && recheck {
                (p.size, p.mtime) = before;
            } else {
                p.outcome = "waiting".into();
                self.wait_after_try(&mut p);
                return flight(p, Work::Place, None);
            }
        }
        if recheck {
            self.rechecked += 1;
        } else {
            self.fingerprinted += 1;
        }
        // A later folder may get a new file long after this run started.
        // Keep the start window too; an explicit clock fixes both instants.
        let recent = decide::recent(p.mtime, now)
            || (self.options.now.is_none()
                && !plant("run-start-only-recency")
                && decide::recent(p.mtime, ns(SystemTime::now())));
        let bounded = self.slice.is_some() || plant("path-fingerprint-time-bound");
        let fingerprint = match input {
            Input::File(file) if bounded => {
                fingerprint_file(file, before.0, self.options.bounds.ms)
                    .map(|(file, fingerprint)| (Input::File(file), fingerprint))
            }
            Input::File(mut file) => fingerprint(&mut file, before.0, || false)
                .map(|fingerprint| (Input::File(file), fingerprint)),
            Input::Generated(bytes) => {
                let fingerprint = Sha256::digest(&bytes).into();
                Ok((Input::Generated(bytes), fingerprint))
            }
        };
        if plant("slice-cuts-fingerprint")
            && self.slice.as_ref().is_some_and(|slice| slice.stage_over())
        {
            return Ok(None);
        }
        let (input, fingerprint) = match fingerprint {
            Ok(result) => result,
            Err(error) if bounded && error.kind() == std::io::ErrorKind::TimedOut => {
                if let Some(slice) = &self.slice {
                    slice.facts.borrow_mut().failed += 1;
                }
                if recheck {
                    return flight(old.clone(), Work::Place, Some(slice_work::check_time()));
                }
                if p.outcome != decide::FINGERPRINT_TIMEOUT {
                    p.tries = 0;
                }
                p.tries = p.tries.saturating_add(1);
                p.outcome = decide::FINGERPRINT_TIMEOUT.into();
                p.attempted_fingerprint.clear();
                p.again = false;
                self.wait_after_try(&mut p);
                return flight(p, Work::Place, None);
            }
            Err(error) => {
                p.outcome = format!("unopened fingerprint: {error}");
                self.wait_after_try(&mut p);
                return flight(p, Work::Place, None);
            }
        };
        let checked = self.personal_form.then(crate::run::slice_work::check_time);
        let again = recent && (!plant("slice-skips-recent-recheck") || self.slice.is_none());
        if recheck
            && (old.size, old.mtime) == before
            && old.attempted_fingerprint == fingerprint
            && unchanged(&input, before)?
        {
            let mut kept = old.clone();
            kept.again = again && !plant("slice-forgets-periodic-recency");
            return flight(kept, Work::Place, checked);
        }
        p.again = again;
        if p.attempted_fingerprint != fingerprint {
            p.tries = 0;
            p.deaths = 0;
            p.attempted_fingerprint = fingerprint.to_vec();
        }
        if p.outcome == "failed time bound" && p.tries >= 3 {
            return flight(p, Work::Place, checked);
        }
        // A confirmed refusal invalidates reuse of the first list, also
        // after a restart, a move or a copy. Its text record stays immutable.
        let relist = jsr_scans::container(&kind)
            && self
                .writer
                .reader()
                .get(&jsr_scans::relist_key(&fingerprint, &maker))?
                .is_some();
        flight(
            p,
            Work::Read {
                relist,
                path,
                kind,
                maker,
                input: Some(input),
                before,
                fingerprint,
                from: Box::new(From::Unset),
            },
            checked,
        )
    }
    /// Where the content comes from: a record that serves, or a reading started now. Called
    /// when no earlier place of the same content is still in the window, so that content at
    /// several paths is read once.
    fn launch(&mut self, flight: &mut Flight) -> Result<()> {
        let size = flight.p.size;
        let id = flight.id;
        let Work::Read {
            relist,
            path,
            kind,
            maker,
            input,
            fingerprint,
            from,
            ..
        } = &mut flight.work
        else {
            return Ok(());
        };
        **from = if let Some((key, answer)) =
            self.reuse(fingerprint, maker, Reuse::Reading { relist: *relist })?
        {
            From::Reused(key, answer)
        } else if size > over(kind, self.options.bounds.file_bytes) {
            From::Over
        } else {
            self.readers_run += 1;
            match input.take() {
                Some(Input::Generated(b)) => {
                    let answer = Answer {
                        parts: vec![
                            ("outcome".into(), b"full".to_vec()),
                            (
                                "text".into(),
                                String::from_utf8_lossy(&b).into_owned().into_bytes(),
                            ),
                        ],
                    };
                    *input = Some(Input::Generated(b));
                    From::Now(HelperResult::Answer(answer))
                }
                Some(Input::File(mut file)) => {
                    let readers = self.readers.clone();
                    let bounds = self.options.bounds.clone();
                    let (path, kind) = (path.clone(), kind.clone());
                    let arrived = self.arrivals.as_ref().map(|(tx, _)| tx.clone());
                    From::Helper(thread::spawn(move || {
                        let result = readers.read(&path, &mut file, &kind, &bounds);
                        if let Some(tx) = arrived {
                            let _ = tx.send(id);
                        }
                        readers.delivered(&path);
                        (file, result)
                    }))
                }
                None => return Err(damage("reading without input")),
            }
        };
        Ok(())
    }
    /// Takes one result and makes its changes: the first of the window, in the list's order.
    fn land(&mut self, window: &mut VecDeque<Flight>, out: &mut dyn Write) -> Result<()> {
        let mut at = 0;
        if let Some((_, rx)) = &self.arrivals {
            // Planted: results are taken as they arrive.
            loop {
                if let Some(i) = window.iter().position(|f| !f.in_flight()) {
                    at = i;
                    break;
                }
                self.readers.waiting(window.len());
                let id = rx.recv().map_err(|_| damage("helper threads ended"))?;
                if let Some(f) = window.iter_mut().find(|f| f.id == id) {
                    f.arrived = true;
                }
            }
        }
        if window.get(at).is_some_and(Flight::running) {
            self.readers
                .waiting(window.iter().filter(|f| f.in_flight()).count());
        }
        let Some(flight) = window.remove(at) else {
            return Ok(());
        };
        if self.slice.is_some() {
            self.settle_reading(flight)?;
        } else {
            self.apply(flight)?;
        }
        if self.staged >= self.options.commit_every
            || self.staged_bytes >= self.options.commit_bytes
        {
            self.commit(out)?;
        }
        Ok(())
    }
    fn apply(&mut self, flight: Flight) -> Result<()> {
        let Flight {
            key,
            old,
            mut p,
            work,
            checked,
            ..
        } = flight;
        let key = key.as_slice();
        if let Some(checked) = checked {
            self.set_last_check(key, checked)?;
        } else if p.outcome == decide::FINGERPRINT_TIMEOUT {
            self.clear_last_check(key)?;
        }
        let Work::Read {
            maker,
            relist,
            kind,
            input,
            before,
            fingerprint,
            from,
            ..
        } = work
        else {
            return self.put(key, Some(&old), Some(&p), None, None);
        };
        let (input, from) = match *from {
            From::Helper(handle) => {
                let (file, result) = handle.join().map_err(|_| damage("helper thread ended"))?;
                (Some(Input::File(file)), From::Now(result?))
            }
            from => (input, from),
        };
        let input = input.ok_or_else(|| damage("reading without input"))?;
        let (mut record, mut answer, mut bytes) = match from {
            From::Unset | From::Helper(_) => return Err(damage("reading not started")),
            From::Reused(record, answer) => (record, answer, None),
            from => {
                let answer = match from {
                    From::Now(result) => match decide::helper_outcome(result, &mut p) {
                        // A retryable helper failure during the one replacement
                        // read must not schedule another pass over a refused list.
                        decide::Taken::Place(_) if relist => Answer::failed(FAILED_REFRESH),
                        decide::Taken::Place(outcome) => {
                            p.outcome = outcome;
                            self.wait_after_try(&mut p);
                            return self.put(key, Some(&old), Some(&p), None, None);
                        }
                        decide::Taken::Answer(answer) => answer,
                    },
                    _ => Answer::failed("over file-bytes"),
                };
                let encode = |answer: &Answer| {
                    answer.encode_reading(
                        fingerprint,
                        &maker,
                        &self.options.bounds,
                        relist.then_some(kind.as_str()),
                    )
                };
                let (mut answer, mut bytes) = (answer.clone(), encode(&answer)?);
                // A reading the store cannot hold is this file's outcome, not the run's end.
                if bytes.len() >= self.writer.reader().max_item_bytes()
                    && !plant("large-reading-ends-run")
                {
                    answer = Answer::failed("over memory-bytes");
                    bytes = encode(&answer)?;
                }
                let record = jsr_record::Record::read(&bytes, bytes.len(), None)?
                    .key
                    .to_vec();
                (record, answer, Some(bytes))
            }
        };
        // One look at the file after the reading and before anything is staged for it: a
        // file that changed meanwhile waits, and nothing of this reading is kept.
        let late = plant("late-change-strands-record") && bytes.is_some();
        if !late && !unchanged(&input, before)? {
            p.outcome = "waiting".into();
            self.wait_after_try(&mut p);
            return self.put(key, Some(&old), Some(&p), None, None);
        }
        // A refusal belongs to the content. The path that gets the one
        // replacement may be new, and other copies can follow in this batch.
        let failed_refresh = if relist
            && let Some((original, native)) =
                self.reuse(&fingerprint, &maker, Reuse::RefusedList)?
            && (failed_read(answer.outcome()?)
                || answer.outcome()?.starts_with("over ")
                || !answer.text()?.starts_with(native.text()?)
                || answer.string("to-recognize")?.is_none())
        {
            if bytes.is_some() && !plant("attachments-retry-per-path") {
                // Keep only the failure under the replacement key. Never
                // admit a rejected answer's parts, even for a future copy.
                let failed = Answer::failed(FAILED_REFRESH);
                let bytes = failed.encode_reading(
                    fingerprint,
                    &maker,
                    &self.options.bounds,
                    Some(&kind),
                )?;
                let record = jsr_record::Record::read(&bytes, bytes.len(), None)?
                    .key
                    .to_vec();
                self.keep_reading(fingerprint, &maker, true, &record, &failed, &bytes)?;
                self.retain_record(&record, Some(bytes.len() as u64))?;
            }
            (record, answer, bytes) = (original, native, None);
            true
        } else {
            false
        };
        if self.slice.is_some() && old.served.is_some() && failed_read(answer.outcome()?) {
            p.outcome = answer.outcome()?.to_owned();
            self.wait_after_try(&mut p);
            return self.put(key, Some(&old), Some(&p), None, None);
        }
        let pages = answer.string("to-recognize")?.unwrap_or("").lines().count() as u64;
        p.reader_record = if pages == 0 {
            Vec::new()
        } else {
            record.clone()
        };
        if failed_refresh || p.reader_record != old.reader_record {
            p.recognition = model::Recognition::default();
            if old
                .served
                .as_ref()
                .is_some_and(|s| s.fingerprint == fingerprint)
            {
                p.recognition.served = old.recognition.served.clone();
            }
            if failed_refresh && pages != 0 {
                p.recognition.failed = pages;
                p.recognition.reasons.insert(FAILED_REFRESH.into(), pages);
                p.again = false;
            } else if pages != 0 {
                p.recognition.waiting = pages;
                p.recognition.reasons.insert(
                    jsr_scans::waiting_reason(&self.options.scans()).into(),
                    pages,
                );
            }
        }
        // A stable recheck of the served version changes no answer. Keep its record and
        // words, but retain the latest attempt and recency flag so rechecks can end.
        if let Some(served) = &old.served
            && served.size == p.size
            && served.mtime == p.mtime
            && served.fingerprint == fingerprint
            && !failed_refresh
            && old.outcome == indexed_outcome(answer.outcome()?, served.lengths)
        {
            if served.record == record {
                return self.put_recheck(key, &old, &p);
            }
            // Different bounds can require a new reading yet produce the same parts.
            // Keep the old record and its bounds; a changed reader identity still commits.
            let bytes = self
                .writer
                .reader()
                .record(&served.record)?
                .ok_or_else(|| damage("serving record is missing"))?;
            let previous = jsr_record::Record::read(&bytes, bytes.len(), Some(&served.record))?;
            if previous.known()
                && previous.given.is_empty()
                && previous.maker == maker.as_bytes()
                && previous.parts.len() == answer.parts.len()
                && previous
                    .parts
                    .iter()
                    .zip(&answer.parts)
                    .all(|(old, (name, bytes))| old.name == name && old.bytes == bytes)
            {
                return self.put_recheck(key, &old, &p);
            }
        }
        let mut new_bytes = match bytes {
            Some(bytes) => {
                self.keep_reading(fingerprint, &maker, relist, &record, &answer, &bytes)?;
                Some(bytes.len() as u64)
            }
            None => None,
        };
        if late && !unchanged(&input, before)? {
            p.outcome = "waiting".into();
            self.wait_after_try(&mut p);
            return self.put(key, Some(&old), Some(&p), None, None);
        }
        // A second helper death is reusable for this content and request, but
        // it cannot replace an earlier scan or give that scan a new date.
        if !old.reader_record.is_empty() && old.served.is_some() && answer.outcome()? == "died" {
            self.retain_record(&record, new_bytes)?;
            p.reader_record.clone_from(&old.reader_record);
            p.recognition.clone_from(&old.recognition);
            p.outcome = "died".into();
            return self.put(key, Some(&old), Some(&p), None, None);
        }
        if pages != 0 {
            self.retain_record(&record, new_bytes)?;
            if let Some(served) = &mut p.served
                && served.fingerprint == fingerprint
                && let Some(outcome) = if failed_refresh {
                    Some(FAILED_REFRESH.to_owned())
                } else {
                    ledger::composition_outcome(self.writer.reader(), &served.record)?
                }
                && !plant("scan-replacement-serves-reader")
            {
                // A changed timestamp made the walk mark this place waiting.
                // The fingerprint and final unchanged check have now confirmed
                // the bytes. Keep the whole composition, not the provisional
                // waiting flag that would exclude it from the OCR queue.
                if plant("languages-pin-touched")
                    || self.slice.is_none() && plant("scan-date-stale")
                {
                    p.outcome = old.outcome.clone();
                } else {
                    served.size = p.size;
                    served.mtime = p.mtime;
                    p.outcome = outcome;
                }
                return self.put_recheck(key, &old, &p);
            }
        }
        if relist
            && pages != 0
            && !plant("attachments-move-loses-ocr")
            && let Some(previous) = self.previous_attachment(&mut p, &fingerprint, &answer)?
        {
            record = previous;
            answer = stored_answer(self.writer.reader(), &record)?;
            new_bytes = None;
        }
        p.outcome = if failed_refresh {
            FAILED_REFRESH.into()
        } else {
            answer.outcome()?.to_owned()
        };
        self.staged_bytes += answer
            .parts
            .iter()
            .map(|(_, bytes)| bytes.len())
            .sum::<usize>();
        let path_bytes = model::path_bytes(key)?;
        let path = String::from_utf8_lossy(&path_bytes);
        let fields = [name_words(&path), answer.text()?];
        let map = answer.string(crate::messages::PART)?;
        let lengths = self
            .docs
            .push(model::identity(key)?, field_words(), |field, emit| {
                body_words(field, fields[field], map, emit);
            })
            .map_err(word_error)?;
        if old.served.is_some() && !plant("old-words-kept") {
            self.marks.retire(&model::identity(key)?);
        }
        p.outcome = indexed_outcome(&p.outcome, lengths);
        decide::whole_version(&mut p, fingerprint.to_vec(), record, lengths)?;
        self.put(key, Some(&old), Some(&p), new_bytes, None)?;
        Ok(())
    }
    fn keep_reading(
        &mut self,
        fingerprint: [u8; 32],
        maker: &str,
        relist: bool,
        record: &[u8],
        answer: &Answer,
        bytes: &[u8],
    ) -> Result<()> {
        self.writer.add_record(bytes)?;
        self.dirty = true;
        self.pending
            .entry(fingerprint)
            .or_default()
            .push(PendingRecord {
                relist,
                maker: maker.to_owned(),
                key: record.to_vec(),
                answer: answer.clone(),
            });
        Ok(())
    }

    // A move has no served place of its own. While a replacement list
    // is unconfirmed, reuse a whole earlier composition of these bytes
    // only if it preserves the native text and the last winning route.
    fn previous_attachment(
        &self,
        p: &mut Place,
        fingerprint: &[u8; 32],
        native: &Answer,
    ) -> Result<Option<Vec<u8>>> {
        let reader = self.writer.reader();
        let Some(winner) = reader.get(&jsr_scans::winner_key(fingerprint))? else {
            return Ok(None);
        };
        let prefix = native.text()?;
        for key in reader.record_keys(fingerprint)? {
            if jsr_record::key_kind(&key)?.0 != "composed" {
                continue;
            }
            let bytes = reader
                .record(&key)?
                .ok_or_else(|| damage("composition missing"))?;
            let record = jsr_record::Record::read(&bytes, bytes.len(), Some(&key))?;
            if let Some(c) = record.composition().map_err(|e| damage(e.to_string()))?
                && c.maker.attachment_text()
                && c.maker.reader.split([' ', ':']).next() == Some(p.kind.as_str())
                && c.maker.model.as_bytes() == winner
                && record
                    .text()
                    .map_err(|e| damage(e.to_string()))?
                    .is_some_and(|text| text.len() > prefix.len() && text.starts_with(prefix))
            {
                p.recognition
                    .served
                    .insert(c.maker.model, c.sources.pages.len() as u64);
                return Ok(Some(key));
            }
        }
        Ok(None)
    }

    /// Recheck bookkeeping joins the next commit without advancing the changed-place batch.
    fn put_recheck(&mut self, key: &[u8], old: &Place, p: &Place) -> Result<()> {
        let staged = self.staged;
        self.put(key, Some(old), Some(p), None, None)?;
        self.staged = staged;
        if let Some(slice) = &self.slice
            && old.waiting_since != 0
            && old.waiting_since < self.waiting_epoch
            && p.waiting_since == 0
        {
            // Finishing a check carried over from a slice is work even when
            // the file still serves the same text.
            slice.facts.borrow_mut().did_work = true;
        }
        Ok(())
    }
    /// Reads what the walk left to read. Up to `helpers` places are between the look at
    /// their file and the taking of their result, so at most that many helpers run at once;
    /// results are taken in the order of the list, whatever order they arrive in.
    fn read_all(
        &mut self,
        selected: &[Folder],
        source: &dyn Source,
        now: i128,
        window: &mut VecDeque<Flight>,
        out: &mut dyn Write,
    ) -> Result<()> {
        let width = if plant("helpers-serial") {
            1
        } else {
            self.options.helpers
        };
        for folder in selected {
            let prefix = model::place_prefix(folder.id);
            let mut page = Page::new(prefix.clone(), model::end(&prefix));
            while let Some((key, b)) = page.next(self.writer.reader())? {
                let old = Place::decode(&b)?;
                // A file is looked at and opened only once a helper is free for it: never
                // more files open than helpers, and no wait between its opening and its
                // reading in which the path could change unseen.
                while window.len() >= width && !plant("opened-ahead") {
                    self.land(window, out)?;
                }
                let Some(mut flight) = self.look(folder, &key, &old, source, now, false)? else {
                    continue;
                };
                if let Some(fingerprint) = flight.fingerprint() {
                    while window.iter().any(|f| f.fingerprint() == Some(fingerprint)) {
                        self.land(window, out)?;
                    }
                }
                while window.len() >= width {
                    self.land(window, out)?;
                }
                self.launch(&mut flight)?;
                window.push_back(flight);
            }
        }
        while !window.is_empty() {
            self.land(window, out)?;
        }
        Ok(())
    }
    pub fn run(
        &mut self,
        requested: &[PathBuf],
        source: &dyn Source,
        out: &mut dyn Write,
    ) -> Result<String> {
        let options = self.options.scans();
        let mut session = match &self.slice {
            Some(slice) if slice.light && !plant("light-starts-recognition") => {
                jsr_scans::Session::disabled()
            }
            Some(slice) if !slice.light => jsr_scans::Session::runner_deferred(&options),
            _ => jsr_scans::Session::runner(&options),
        };
        self.run_with(
            requested,
            source,
            &jsr_scans::Helper(&options),
            &mut session,
            out,
        )
    }
    /// A run whose pages are drawn by `drawer` and recognised by `session`'s runner (`run`
    /// uses the helper command and the runner of the options).
    pub fn run_with<D: jsr_scans::Drawer<File>, R: jsr_scans::Recognizer>(
        &mut self,
        requested: &[PathBuf],
        source: &dyn Source,
        drawer: &D,
        session: &mut jsr_scans::Session<R>,
        out: &mut dyn Write,
    ) -> Result<String> {
        // One binding of every folder for the whole run: walks, readings and recognition.
        let binding = source.bound();
        let source: &dyn Source = binding.as_deref().unwrap_or(source);
        self.fingerprinted = 0;
        self.rechecked = 0;
        self.change_hints.clear();
        self.hint_after = if self.slice.is_some() && self.personal_form && cfg!(target_os = "linux")
        {
            self.oldest_check_ms()?.unwrap_or(u64::MAX)
        } else {
            u64::MAX
        };
        self.held.clear();
        self.readers_run = 0;
        self.scan_visits = 0;
        self.recompose = false;
        self.code_rows_written = 0;
        self.code_rows_deleted = 0;
        self.committed = false;
        self.unchanged_count = 0;
        self.read_plan = slice_work::WaitingFiles::default();
        self.pictures = looks::Met::default();
        self.sounds = listening::Met::default();
        self.waiting_epoch = self.writer.commit_number().saturating_add(1);
        let now = self.options.now.unwrap_or_else(|| ns(SystemTime::now()));
        let mut fs = folders(self.writer.reader())?;
        let mut selected = Vec::new();
        let mut new_folders = Vec::new();
        for path in requested {
            let raw = path.as_os_str().as_encoded_bytes();
            let f = if let Some(f) = fs.iter().find(|f| f.path == raw) {
                f.clone()
            } else {
                if fs.len() >= 4096 {
                    return Err(usage("folder bound"));
                }
                let f = Folder {
                    id: fs.iter().map(|f| f.id).max().unwrap_or(0) + 1,
                    path: raw.to_vec(),
                    seen: false,
                    complete: false,
                };
                fs.push(f.clone());
                new_folders.push(f.clone());
                f
            };
            selected.push(f);
        }
        // Every new folder is recorded, not yet seen, in the first commit this run makes, so
        // `update` resumes an interrupted first run over all of them.
        for f in &new_folders {
            self.folder_row(f)?;
        }
        if plant("folder-number-order") {
            selected.sort_by_key(|f| f.id);
        } else {
            selected.sort_by(|a, b| a.path.cmp(&b.path));
        }
        // Every selected root is bound, or found unbindable, before anything is published.
        source.bind_all(&selected);
        for (position, folder) in selected.iter_mut().enumerate() {
            if self.interrupted() {
                break;
            }
            if let Some(slice) = &self.slice {
                slice.work(WorkStage::Walking, 1);
            }
            self.walk(position, folder, source, out)?;
        }
        // Reads reload their queue ages from the committed rows. Publish
        // the last batch even if the slice ended between folders.
        if self.bookkeeping {
            self.commit(out)?;
        }
        self.forget_gone(source)?;
        if self.forgetting.only {
            return Ok(crate::json::Obj::new()
                .int("commit", self.writer.commit_number())
                .raw("folders", "[]")
                .int("forgotten", self.forgetting.contents)
                .finish());
        }
        let meaning = if let Some(slice) = self.slice.clone() {
            self.slice_work(&slice, &selected, source, now, drawer, session, out)?
        } else {
            let mut window = VecDeque::new();
            let read = self.read_all(&selected, source, now, &mut window, out);
            Self::join_helpers(window);
            read?;
            self.commit(out)?;
            self.recognize_all(&selected, source, drawer, session, false, out)?;
            self.meaning_all(out)?
        };
        // Word pieces after a run that committed: one merge by tiers, and the small driver
        // goes on while more than two pieces are left and a merge is possible.
        if self.committed && self.options.small && !self.interrupted() {
            while self.writer.reader().pieces()?.len() > 2 && self.merge_told(Mode::Any, out)? {}
        } else if self.committed && !self.interrupted() {
            self.merge_told(Mode::Tiers, out)?;
        }
        while self.slice.is_some() && self.committed && !self.interrupted() {
            let before = self.writer.commit_number();
            let upkeep = self.writer.upkeep()?;
            self.largest.step_read = self.largest.step_read.max(upkeep.read_bytes);
            self.largest.step_written = self.largest.step_written.max(upkeep.written_bytes);
            if upkeep.commit != before {
                writeln!(out, "committed {}", upkeep.commit)?;
                out.flush()?;
            }
            // One step a run is enough but for joining: one run can leave thousands of files.
            if upkeep.step != "join" {
                break;
            }
        }
        if plant("run-removes-records") {
            self.forget()?;
        }
        let fs = folders(self.writer.reader())?;
        let selected_ids: Vec<_> = selected.iter().map(|f| f.id).collect();
        let folders_json = format!(
            "[{}]",
            fs.iter()
                .filter(|f| selected_ids.contains(&f.id))
                .map(crate::view::folder_json)
                .collect::<Result<Vec<_>>>()?
                .join(",")
        );
        let not_walked = format!(
            "[{}]",
            fs.iter()
                .filter(|f| !selected_ids.contains(&f.id))
                .map(|f| {
                    let mut s = String::new();
                    crate::json::string(&mut s, &String::from_utf8_lossy(&f.path));
                    s
                })
                .collect::<Vec<_>>()
                .join(",")
        );
        // This is a report-only view: serving text stays intact in the index.
        let (waiting, languages) = self.language_wait();
        let mut recognition = self.summary.recognition.clone();
        let without_reader = self.reader_wait();
        if without_reader > 0 {
            if let Some(n) = recognition.reasons.get_mut(jsr_scans::NOT_SUPPLIED) {
                *n = n.saturating_sub(without_reader);
                if *n == 0 {
                    recognition.reasons.remove(jsr_scans::NOT_SUPPLIED);
                }
            }
            recognition.reasons.insert(
                "waiting for reader: jsr models fetch ppocr6-small".into(),
                without_reader,
            );
        }
        if waiting > 0 {
            recognition.waiting = recognition.waiting.max(waiting);
            recognition.reasons.insert(
                format!("waiting for languages: {}", languages.join(", ")),
                waiting,
            );
        }
        let mut report = crate::json::Obj::new()
            .int("commit", self.writer.commit_number())
            .raw("folders", &folders_json)
            .raw("not_walked", &not_walked)
            .int("places", self.summary.places)
            .int("fingerprinted", self.fingerprinted)
            .int("readers_run", self.readers_run)
            .raw("recognition", &recognition.json())
            .raw(
                "meaning",
                &crate::meaning::report_json(
                    &meaning,
                    self.slice.is_some() && self.options.meaning.model.is_none(),
                    self.code_rows_written,
                    self.code_rows_deleted,
                ),
            )
            .raw(
                "outcomes",
                &crate::view::counts_json(&self.summary.outcomes),
            )
            .raw(
                "held",
                &crate::json::Obj::new()
                    .int("records", self.summary.held_records)
                    .int("bytes", self.summary.held_bytes)
                    .finish(),
            )
            .int("forgotten", self.forgetting.contents);
        if let Some(slice) = &self.slice
            && !slice.light
        {
            let mut facts = slice.facts.borrow_mut();
            if let Some(Ok(maker)) = session.cheap_maker() {
                facts.recogniser = Some(
                    maker
                        .split(';')
                        .find_map(|field| field.strip_prefix("program="))
                        .map_or_else(|| maker.clone(), |version| format!("tesseract {version}")),
                );
                facts.languages = session
                    .default_language()
                    .or(self.options.language.as_deref())
                    .map(|languages| languages.split('+').map(str::to_owned).collect());
            } else {
                facts.recogniser = if self.options.default_reading
                    && self.options.models.is_some()
                    && self.options.route == jsr_scans::Route::Heavy
                {
                    Some("ppocr6-small".into())
                } else {
                    session.heavy_maker()
                };
            }
        }
        // A cheap route names what it ran with.
        if self.options.route != jsr_scans::Route::Heavy {
            let cheap = session.cheap_maker();
            let (maker, unavailable) = match &cheap {
                Some(Ok(m)) => (Some(m.as_str()), None),
                Some(Err(e)) => (None, Some(e.as_str())),
                None => (None, Some("no cheap reader")),
            };
            let effective = maker.map_or("none", |_| self.options.route.name());
            report = report.raw(
                "route",
                &crate::json::Obj::new()
                    .str("requested", self.options.route.name())
                    .str("effective", effective)
                    .opt_str("cheap", maker)
                    .opt_str("cheap_unavailable", unavailable)
                    .finish(),
            );
        } else if let Some(language) = session.default_language() {
            // No route was asked: the default reading read pages without native words.
            report = report.raw(
                "route",
                &crate::json::Obj::new()
                    .str("requested", "default")
                    .str("effective", "cheap")
                    .str("languages", language)
                    .opt_str(
                        "cheap",
                        session.cheap_maker().and_then(|m| m.ok()).as_deref(),
                    )
                    .finish(),
            );
        }
        if self.slice.is_some() {
            report = report.int("rechecked", self.rechecked);
            if cfg!(feature = "planted")
                && std::env::var("JSR_TEST_INDEX_READ_BYTES").as_deref() == Ok("1")
            {
                report = report.int("index_read_bytes", self.disk.stats()?.read_bytes);
                report = report.int("scan_visits", self.scan_visits);
            }
        }
        Ok(report.finish())
    }
    pub fn upkeep(&mut self) -> Result<bool> {
        let word = self.merge_one(if self.options.small {
            Mode::Any
        } else {
            Mode::Pair
        })?;
        let table = self.writer.upkeep()?;
        self.largest.step_read = self.largest.step_read.max(table.read_bytes);
        self.largest.step_written = self.largest.step_written.max(table.written_bytes);
        Ok(word || table.more)
    }
    /// The recorded folders' paths in native path byte order, read through the writer.
    pub fn recorded_folders(&self) -> Result<Vec<PathBuf>> {
        recorded(self.writer.reader())
    }
    /// Drops the first recorded folder one of these paths names.
    pub fn drop_folder(&mut self, paths: &[PathBuf], out: &mut dyn Write) -> Result<()> {
        let recorded = folders(self.writer.reader())?;
        let folder = paths
            .iter()
            .find_map(|path| {
                let raw = path.as_os_str().as_encoded_bytes();
                recorded.iter().find(|f| f.path == raw)
            })
            .ok_or_else(|| usage("folder not recorded"))?
            .clone();
        let prefix = model::place_prefix(folder.id);
        let mut page = Page::new(prefix.clone(), model::end(&prefix));
        while let Some((k, b)) = page.next(self.writer.reader())? {
            if self.interrupted() {
                return self.commit(out);
            }
            let p = Place::decode(&b)?;
            self.remove_for(Why::TakenOut, &k, &p)?;
            self.flush_walk(out)?;
        }
        self.writer.delete(&folder.key())?;
        let observation = crate::identity::key(folder.id);
        if self.writer.reader().get(&observation)?.is_some() {
            self.writer.delete(&observation)?;
        }
        self.dirty = true;
        self.commit(out)
    }
    /// Old writers safely ignore continuation evidence. Their dropped places
    /// may leave an opaque row, which the current explicit forget can collect.
    fn forget_continuations(&mut self) -> Result<()> {
        let band = (b"v1".as_slice(), b"v2".as_slice());
        if self
            .writer
            .reader()
            .range(Some(band.0), Some(band.1), 1)?
            .is_empty()
        {
            return Ok(());
        }
        let mut keep = Vec::new();
        let mut places = Page::new(b"p".to_vec(), b"q".to_vec());
        while let Some((key, raw)) = places.next(self.writer.reader())? {
            if Place::decode(&raw)?
                .served
                .and_then(|s| s.meaning)
                .is_some_and(|s| s.prefix())
            {
                keep.push(crate::meaning::continuation_key(&key));
            }
        }
        keep.sort_unstable();
        let mut witnesses = Page::new(band.0.to_vec(), band.1.to_vec());
        while let Some((key, _)) = witnesses.next(self.writer.reader())? {
            if key
                .as_slice()
                .try_into()
                .is_ok_and(|key: &[u8; 34]| keep.binary_search(key).is_err())
            {
                self.writer.delete(&key)?;
                self.dirty = true;
                self.staged_bytes += key.len();
                self.staged += 1;
                if self.staged >= self.options.walk_batch
                    || self.staged_bytes >= self.options.commit_bytes
                {
                    self.commit(&mut std::io::sink())?;
                }
            }
        }
        self.commit(&mut std::io::sink())
    }

    pub fn forget(&mut self) -> Result<(u64, u64, u64)> {
        let mut page = Page::new(b"r".to_vec(), b"s".to_vec());
        let (mut records, mut bytes, mut batch) = (0, 0, 0);
        while let Some((key, b)) = page.next(self.writer.reader())? {
            let r = Reference::decode(&b)?;
            let fp = key
                .get(1..33)
                .ok_or_else(|| damage("record reference key"))?;
            let unreferenced = if let Some(c) = self.contents.get(fp) {
                c.count == 0
            } else {
                let mut key = vec![b'c'];
                key.extend(fp);
                self.writer
                    .reader()
                    .get(&key)?
                    .map(|b| Content::decode(&b))
                    .transpose()?
                    .is_none_or(|c| c.count == 0)
            };
            if unreferenced
                || plant("forget-shared-content")
                || (plant("meaning-forget-removes-shared-vectors")
                    && jsr_record::key_kind(&key[1..])?.0 == "vectors")
            {
                self.writer.remove_record(&key[1..])?;
                self.writer.delete(&key)?;
                self.dirty = true;
                records += 1;
                bytes += r.bytes;
                batch += 1;
                let c = self.content(fp)?;
                c.records -= 1;
                c.bytes -= r.bytes;
                if unreferenced {
                    self.summary.held_records -= 1;
                    self.summary.held_bytes -= r.bytes;
                }
                if batch >= self.options.walk_batch {
                    self.commit(&mut std::io::sink())?;
                    batch = 0;
                }
            }
        }
        self.commit(&mut std::io::sink())?;
        let mut attempts = Page::new(b"a".to_vec(), b"b".to_vec());
        while let Some((key, _)) = attempts.next(self.writer.reader())? {
            let fp = key.get(1..33).ok_or_else(|| damage("page attempt key"))?;
            if self.content(fp)?.count == 0 {
                self.writer.delete(&key)?;
                self.dirty = true;
            }
        }
        self.commit(&mut std::io::sink())?;
        self.forget_continuations()?;
        while self.upkeep()? {}
        if plant("forget-rewrite-before-pieces") {
            self.writer.rewrite_table()?;
        }
        // Old word pieces may hold forgotten words. Compaction retires every stale posting.
        self.compact_dead()?;
        self.writer.upkeep()?;
        if !plant("forget-rewrite-before-pieces") {
            self.writer.rewrite_table()?;
        }
        let live: std::collections::BTreeSet<_> = self
            .writer
            .reader()
            .files()?
            .into_iter()
            .map(|(_, n, _)| n)
            .collect();
        let mut held = 0;
        for entry in self.disk.list()? {
            if entry.regular
                && !live.contains(&entry.name)
                && (entry.name.starts_with("rec-")
                    || entry.name.starts_with("piece-")
                    || (entry.name.starts_with("run-") && !plant("forget-table-files-uncounted")))
            {
                held += entry.length;
            }
        }
        Ok((records, bytes, held))
    }
    /// Every piece that has marks is written again without its marked documents, so that
    /// no piece holds a word of a replaced or forgotten file.
    fn compact_dead(&mut self) -> Result<()> {
        while pieces::rewrite_marked(
            &mut self.writer,
            self.disk.clone(),
            self.options.store(),
            self.options.merge_limits(),
        )? {}
        Ok(())
    }
}

// A concurrently growing file cannot extend the parent's pass indefinitely. The
// extra byte distinguishes growth; size/time are checked again before admission.
fn fingerprint(
    reader: &mut dyn Read,
    size: u64,
    expired: impl Fn() -> bool,
) -> std::io::Result<[u8; 32]> {
    let mut input = reader.take(size.saturating_add(1));
    let mut hasher = Sha256::new();
    let mut bytes = [0; 65_536];
    loop {
        if expired() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        let n = input.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        hasher.update(&bytes[..n]);
    }
    Ok(hasher.finalize().into())
}

fn fingerprint_file(mut file: File, size: u64, ms: u64) -> std::io::Result<(File, [u8; 32])> {
    let started = Instant::now();
    let limit = Duration::from_millis(if plant("fingerprint-ignores-time-bound") {
        60_000
    } else {
        ms
    });
    let (send, receive) = mpsc::channel();
    // A disk read can itself block. The worker owns the open file and stops after
    // that read returns if the run has already timed out and moved on.
    thread::Builder::new().spawn(move || {
        let result = fingerprint(&mut file, size, || started.elapsed() >= limit);
        let _ = send.send(result.map(|hash| (file, hash)));
    })?;
    receive
        .recv_timeout(limit.saturating_sub(started.elapsed()))
        .map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => std::io::ErrorKind::TimedOut.into(),
            mpsc::RecvTimeoutError::Disconnected => {
                std::io::Error::other("fingerprint worker ended")
            }
        })?
}
fn unchanged(input: &Input, before: (u64, i128)) -> Result<bool> {
    match input {
        Input::File(f) => {
            let m = f.metadata()?;
            Ok(decide::stable(before, (m.len(), ns(m.modified()?))))
        }
        Input::Generated(_) => Ok(true),
    }
}
/// A path as typed, made absolute by reading its text: no link is followed, `.` and `..` and
/// repeated or trailing separators are taken out, and the result has the form an index
/// records for a folder (`jsr_sys::canonical_form`), so a folder that is gone is found.
pub fn typed_path(path: &Path) -> std::io::Result<PathBuf> {
    let mut out = PathBuf::new();
    for part in std::path::absolute(path)?.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    Ok(jsr_sys::canonical_form(out))
}
/// Validate every relation before opening the writer, so refusal changes no index files.
pub fn canonical_folders(paths: &[PathBuf], index: &Path) -> Result<Vec<PathBuf>> {
    let index = if index.exists() {
        index.canonicalize()?
    } else {
        let parent = index
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        parent
            .canonicalize()?
            .join(index.file_name().ok_or_else(|| usage("index name"))?)
    };
    let recorded = if index.join("justsearch-index").exists() {
        crate::Index::open(&index)?
            .folders
            .iter()
            .map(|f| os_path(&f.path))
            .collect::<Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let mut folders = Vec::new();
    for p in paths {
        let p = match p.canonicalize() {
            Ok(p) => p,
            Err(e) => {
                // A recorded folder that is gone or cannot be resolved stays recorded: the
                // run goes on with the others and says that this one was not seen.
                let typed = typed_path(p)?;
                if plant("gone-folder-refused") || !recorded.contains(&typed) {
                    return Err(e.into());
                }
                if folders.contains(&typed) {
                    return Err(usage("duplicate or nested indexed folders"));
                }
                folders.push(typed);
                continue;
            }
        };
        if !p.is_dir() {
            return Err(usage("not a folder"));
        }
        if p.starts_with(&index) && !plant("nested-folders-accepted") {
            return Err(usage("indexed folder is inside the index folder"));
        }
        if recorded
            .iter()
            .any(|q| p != *q && (p.starts_with(q) || q.starts_with(&p)))
            && !plant("nested-folders-accepted")
        {
            return Err(usage("nested recorded folders"));
        }
        if folders
            .iter()
            .any(|q: &PathBuf| p.starts_with(q) || q.starts_with(&p))
            && !plant("nested-folders-accepted")
        {
            return Err(usage("duplicate or nested indexed folders"));
        }
        folders.push(p);
    }
    Ok(folders)
}

#[cfg(test)]
mod tests {
    /// A later root is bound with the first, before any walk: replaced with an ordinary
    /// directory after the first root's walk, it is still read as it was when the run began.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_later_root_is_bound_before_the_first_walk() {
        let tmp = std::env::temp_dir().join(format!("jsr-bound-later-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        for d in ["aaa", "zzz", "spare"] {
            std::fs::create_dir_all(tmp.join(d)).unwrap();
        }
        let tmp = tmp.canonicalize().unwrap();
        std::fs::write(tmp.join("aaa/a.txt"), "a").unwrap();
        std::fs::write(tmp.join("zzz/original.txt"), "o").unwrap();
        std::fs::write(tmp.join("spare/alien.txt"), "x").unwrap();
        let folder = |id, name: &str| Folder {
            id,
            path: tmp.join(name).as_os_str().as_encoded_bytes().to_vec(),
            seen: true,
            complete: true,
        };
        let (first, later) = (folder(1, "aaa"), folder(2, "zzz"));
        let files = |source: &dyn Source, f: &Folder| -> Vec<Vec<u8>> {
            source
                .events(f, &Options::default())
                .unwrap()
                .filter_map(|e| match e.unwrap() {
                    SourceEvent::File(f) => Some(f.path),
                    _ => None,
                })
                .collect()
        };
        let run = FolderSource.bound().unwrap();
        run.bind_all(&[first.clone(), later.clone()]);
        assert_eq!(files(&*run, &first), [b"a.txt".to_vec()]);
        std::fs::rename(tmp.join("zzz"), tmp.join("zzz.old")).unwrap();
        std::fs::rename(tmp.join("spare"), tmp.join("zzz")).unwrap();
        assert_eq!(files(&*run, &later), [b"original.txt".to_vec()]);
        assert!(run.open(&later, b"alien.txt").is_err());
        drop(run);
        // Without binding it first, the later root is the replacement: the case above.
        let late = FolderSource.bound().unwrap();
        assert_eq!(files(&*late, &later), [b"alien.txt".to_vec()]);
        std::fs::remove_dir_all(tmp).unwrap();
    }
    /// One run's binding reads the directory its root named at the first use: an ordinary
    /// directory put at the path later, even with a file of the same size and time, is not
    /// read in that run; the next run's binding reads it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_run_reads_the_root_it_bound_and_the_next_run_the_replacement() {
        use std::io::Read;
        let tmp = std::env::temp_dir().join(format!("jsr-bound-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("root/sub")).unwrap();
        std::fs::create_dir_all(tmp.join("other/sub")).unwrap();
        let tmp = tmp.canonicalize().unwrap();
        let stamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        for (dir, body) in [("root", "original"), ("other", "replaced")] {
            let file = tmp.join(dir).join("sub/a.txt");
            std::fs::write(&file, body).unwrap();
            std::fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(stamp)
                .unwrap();
        }
        std::fs::write(tmp.join("other/sub/alien.txt"), "alien").unwrap();
        let root = tmp.join("root");
        let folder = Folder {
            id: 1,
            path: root.as_os_str().as_encoded_bytes().to_vec(),
            seen: true,
            complete: true,
        };
        let listed = |source: &dyn Source| -> Vec<Vec<u8>> {
            source
                .events(&folder, &Options::default())
                .unwrap()
                .filter_map(|e| match e.unwrap() {
                    SourceEvent::File(f) => Some(f.path),
                    _ => None,
                })
                .collect()
        };
        let body = |source: &dyn Source| {
            let Input::File(mut file) = source.open(&folder, b"sub/a.txt").unwrap() else {
                panic!("not a file")
            };
            let mut s = String::new();
            file.read_to_string(&mut s).unwrap();
            s
        };
        let run = FolderSource.bound().unwrap();
        assert_eq!(listed(&*run), [b"sub/a.txt".to_vec()]);
        std::fs::rename(&root, tmp.join("root.old")).unwrap();
        std::fs::rename(tmp.join("other"), &root).unwrap();
        assert_eq!(listed(&*run), [b"sub/a.txt".to_vec()]);
        assert_eq!(body(&*run), "original");
        drop(run);
        let next = FolderSource.bound().unwrap();
        assert_eq!(
            listed(&*next),
            [b"sub/a.txt".to_vec(), b"sub/alien.txt".to_vec()]
        );
        assert_eq!(body(&*next), "replaced");
        // A link put at the path cannot be bound: the run's walks and openings fail.
        drop(next);
        std::fs::rename(&root, tmp.join("other")).unwrap();
        std::os::unix::fs::symlink(tmp.join("other"), &root).unwrap();
        let linked = FolderSource.bound().unwrap();
        assert!(linked.events(&folder, &Options::default()).is_err());
        assert!(linked.open(&folder, b"sub/a.txt").is_err());
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn shared_routing_preserves_extension_only_names() {
        assert_eq!(super::kind(b".txt", 8), "text");
        assert_eq!(super::kind(b"nested/.PDF", 8), "pdf");
        assert_eq!(super::kind(b"message.EML", 8), "mail");
        assert_eq!(super::kind(b"archive.ZIP", 8), "zip");
        assert_eq!(super::kind(b"archive.period/Studio list", 48), "plain-note");
        assert_eq!(
            super::kind(
                b"archive.period/Studio list",
                jsr_extract::routing::NOTE_BYTES + 1
            ),
            "unread-kind"
        );
        assert_eq!(super::kind(b".private", 48), "unread-kind");
        assert_eq!(
            super::kind(b"README", jsr_extract::routing::NOTE_BYTES + 1),
            "text"
        );
    }
    use super::*;
    #[test]
    fn a_late_file_is_still_recent_at_admission() -> Result<()> {
        let source = GeneratedSource {
            files: 1,
            changed: 0,
        };
        let mut folder = Folder {
            id: 1,
            path: b"root".to_vec(),
            seen: true,
            complete: true,
        };
        let mut engine = Engine::on_disk(
            Arc::new(jsr_store::memory::MemoryDisk::new()),
            Options::default(),
        )?;
        engine.walk(0, &mut folder, &source, &mut Vec::new())?;
        let key = model::place_key(1, b"00000000/00000000.txt");
        let mut place = engine.load_place(&key)?;
        // Model a long walk without sleeping. Generated inputs use the listed stamp.
        let start = ns(SystemTime::now()) - 60_000_000_000;
        let mut again = |mtime| -> Result<bool> {
            place.mtime = mtime;
            let file = engine
                .look(&folder, &key, &place, &source, start, false)?
                .ok_or_else(|| damage("expected a reading"))?;
            Ok(file.p.again)
        };
        assert!(!again(start - 2_000_000_001)?);
        assert!(again(start)?);
        assert!(!again(start + 600_000_000_000)?);
        assert!(again(ns(SystemTime::now()))?);
        Ok(())
    }

    /// A reader that this program no longer has: what it read is neither served nor kept.
    #[test]
    fn a_kind_without_a_reader_keeps_no_earlier_reading() -> Result<()> {
        struct Named(&'static str);
        impl Source for Named {
            fn events(
                &self,
                _: &Folder,
                _: &Options,
            ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>>>> {
                Ok(Box::new(std::iter::once(Ok(SourceEvent::File(
                    SourceFile {
                        path: self.0.into(),
                        size: 1,
                        mtime: 1,
                    },
                )))))
            }
            fn open(&self, _: &Folder, _: &[u8]) -> std::io::Result<Input> {
                Ok(Input::Generated(b"needle".to_vec()))
            }
        }
        let mut engine = Engine::on_disk(
            Arc::new(jsr_store::memory::MemoryDisk::new()),
            Options::default(),
        )?;
        let root = [PathBuf::from("root")];
        engine.run(&root, &Named("shop.txt"), &mut Vec::new())?;
        let text = model::place_key(1, b"shop.txt");
        let read = engine.load_place(&text)?;
        assert!(read.served.is_some());
        // The row an earlier program left for a database it could read.
        let key = model::place_key(1, b"shop.db");
        let old = Place {
            kind: "sqlite".into(),
            ..read.clone()
        };
        engine.put(&key, None, Some(&old), None, None)?;
        engine.remove(&text, &read)?;
        engine.commit(&mut Vec::new())?;
        assert!(engine.load_place(&key)?.served.is_some());
        engine.run(&root, &Named("shop.db"), &mut Vec::new())?;
        let place = engine.load_place(&key)?;
        assert_eq!(place.outcome, "unread-kind");
        assert_eq!((place.served, place.kind.as_str()), (None, "unread-kind"));
        assert_eq!(engine.summary.places, 1);
        assert_eq!(
            engine.summary.outcomes,
            BTreeMap::from([("unread-kind".into(), 1)])
        );
        Ok(())
    }

    struct Growing {
        remaining: usize,
    }
    impl Read for Growing {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            if self.remaining == 0 {
                return Err(std::io::Error::other("read beyond observed size plus one"));
            }
            let n = bytes.len().min(self.remaining);
            bytes[..n].fill(b'x');
            self.remaining -= n;
            Ok(n)
        }
    }
    #[test]
    fn pages_grow_and_return_every_row_once_in_order() -> Result<()> {
        use jsr_store::{Options, Writer, memory::MemoryDisk};
        for rows in [0usize, 1, 255, 256, 257, 1_280, 1_281, 20_000] {
            let disk = std::sync::Arc::new(MemoryDisk::new());
            let mut w = Writer::open(disk, Options::default())?;
            // Rows of the range in two commits, so two table runs, with neighbours outside it.
            w.put(b"o", b"before")?;
            w.put(b"q", b"after")?;
            for i in (0..rows).filter(|i| i % 2 == 0) {
                w.put(format!("p{i:08}").as_bytes(), &i.to_be_bytes())?;
            }
            w.commit()?;
            for i in (0..rows).filter(|i| i % 2 == 1) {
                w.put(format!("p{i:08}").as_bytes(), &i.to_be_bytes())?;
            }
            w.commit()?;
            let mut page = Page::new(b"p".to_vec(), b"q".to_vec());
            let (mut seen, mut sizes) = (0usize, Vec::new());
            loop {
                if page.rows.is_empty() && !page.done {
                    sizes.push(page.size);
                }
                let Some((k, v)) = page.next(w.reader())? else {
                    break;
                };
                assert_eq!(k, format!("p{seen:08}").into_bytes(), "{rows} rows");
                assert_eq!(v, seen.to_be_bytes(), "{rows} rows");
                seen += 1;
            }
            assert_eq!(seen, rows);
            let mut expected = vec![Page::FIRST];
            let mut covered = Page::FIRST;
            while covered <= rows {
                let next = (expected[expected.len() - 1] * 4).min(Page::LARGEST);
                expected.push(next);
                covered += next;
            }
            assert_eq!(sizes, expected, "page sizes for {rows} rows");
        }
        assert_eq!((Page::FIRST, Page::LARGEST), (256, 16_384));
        Ok(())
    }
    #[test]
    fn fingerprint_pass_is_bounded_even_when_input_does_not_end() -> std::io::Result<()> {
        let mut input = Growing { remaining: 11 };
        let actual = fingerprint(&mut input, 10, || false)?;
        let expected: [u8; 32] = Sha256::digest([b'x'; 11]).into();
        assert_eq!(actual, expected);
        assert_eq!(input.remaining, 0);
        Ok(())
    }
}

#[cfg(test)]
mod word_form_tests {
    use super::*;
    use jsr_store::memory::MemoryDisk;

    #[test]
    fn writing_refuses_unknown_word_form_before_changing_any_file() -> Result<()> {
        let disk = Arc::new(MemoryDisk::new());
        let options = Options::default();
        let mut writer = Writer::open(disk.clone(), options.store())?;
        let mut bytes = Vec::new();
        writer.put(FORM_KEY, &FORM.to_le_bytes())?;
        jsr_wordindex::build(&[], &mut bytes, Limits::default()).map_err(word_error)?;
        bytes[..8].copy_from_slice(b"JSRWI001");
        writer.add_piece("old-words", &bytes)?;
        writer.commit()?;
        drop(writer);
        let files = disk.list()?;
        let before: Vec<_> = files
            .iter()
            .map(|f| Ok((f.name.clone(), disk.read(&f.name, 0, f.length as usize)?)))
            .collect::<Result<_>>()?;
        let stats = disk.stats()?;
        let error = match Engine::on_disk(disk.clone(), options) {
            Err(e) => e,
            Ok(_) => return Err(damage("writer accepted an unknown word form")),
        };
        assert_eq!(error.kind, Kind::AnotherForm);
        assert_eq!((disk.stats()? - stats).written_bytes, 0);
        let metadata = |files: Vec<jsr_store::disk::Entry>| {
            files
                .into_iter()
                .map(|f| (f.name, f.length, f.regular))
                .collect::<Vec<_>>()
        };
        assert_eq!(metadata(disk.list()?), metadata(files));
        for (name, bytes) in before {
            assert_eq!(disk.read(&name, 0, bytes.len())?, bytes);
        }
        Ok(())
    }

    #[test]
    fn format_path_keeps_unicode_line_separators_on_one_line() {
        let line = format_path("/tmp/a\u{2028}b".as_bytes());
        let paragraph = format_path("/tmp/a\u{2029}b".as_bytes());
        assert_eq!(line, "$'/tmp/a\\xe2\\x80\\xa8b'");
        assert_eq!(paragraph, "$'/tmp/a\\xe2\\x80\\xa9b'");
        assert_ne!(line, format_path(b"/tmp/a b"));
        assert_eq!(
            format_path("/tmp/a\u{00a0}b".as_bytes()),
            "'/tmp/a\u{00a0}b'"
        );
    }

    #[test]
    fn format_path_is_lossless_shell_quoted_and_injective() {
        assert_eq!(format_path(b"/tmp/plain_dir-1.2"), "/tmp/plain_dir-1.2");
        assert_eq!(
            format_path(b"/tmp/from with space"),
            "'/tmp/from with space'"
        );
        assert_eq!(format_path(b"/tmp/a'b"), "'/tmp/a'\\''b'");
        assert_eq!(format_path(b""), "''");
        let a = format_path(b"/tmp/from with space-\xfe");
        let b = format_path(b"/tmp/from with space-\xff");
        assert_eq!(a, "$'/tmp/from with space-\\xfe'");
        assert_eq!(b, "$'/tmp/from with space-\\xff'");
        assert_ne!(a, b);
        assert!(!a.contains('\u{FFFD}') && !b.contains('\u{FFFD}'));
        // Distinct raw inputs cannot collide across bare, single-quoted, and $'...' forms.
        let inputs: &[&[u8]] = &[
            b"",
            b"plain",
            b"'plain'",
            b"$'plain'",
            b"/tmp/from with space",
            b"/tmp/from with space-\xfe",
            b"/tmp/from with space-\xff",
            b"/tmp/from with space-\\xfe",
            b"/tmp/from\n\\xfe",
            b"/tmp/from\n\xfe",
            "/tmp/\u{FFFD}".as_bytes(),
        ];
        let mut seen = std::collections::BTreeSet::new();
        for &raw in inputs {
            let formatted = format_path(raw);
            assert!(
                seen.insert(formatted.clone()),
                "collision for {raw:?}: {formatted}"
            );
        }
    }
}
