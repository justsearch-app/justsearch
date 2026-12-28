//! Read the stored text of one indexed file.
//!
//! Only the index is read: the person's file itself is never opened.
use crate::{Error, ErrorKind, SearchIndex};
use jsr_engine::{Folder, Hidden, Index, TextWindow, hex, json::Obj, plant};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    path::{Component, Path},
};

/// The most bytes of text one answer holds (W6d).
pub const MAX_TEXT_BYTES: usize = 1_000_000;
const AROUND_RADIUS: usize = 20;

pub const FOLDER_NOT_RECORDED: &str =
    "folder not recorded: name a folder by its recorded path, or one that exists";

/// A folder or path as the caller gives it: as text the system resolves (a folder may also be
/// a spelling that leads to it), or as the exact bytes a hit's `folder_hex` or `path_hex` gives.
#[derive(Clone, Debug)]
pub enum Name {
    Text(OsString),
    Bytes(Vec<u8>),
}

impl Name {
    /// A name given as hexadecimal bytes, as hits give `folder_hex` and `path_hex`.
    pub fn from_hex(hex: &str) -> Result<Self, Error> {
        crate::request::unhex(hex)
            .map(Self::Bytes)
            .ok_or_else(|| Error::new(ErrorKind::Usage, "--hex takes hexadecimal bytes"))
    }
}

/// Lines of the stored text, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Lines(usize, usize),
    Around(usize),
}

impl Window {
    /// The same window as the engine's plain `jsr text` slices take.
    pub fn engine(self) -> TextWindow {
        match self {
            Self::Lines(start, end) => TextWindow::Lines(start..=end),
            Self::Around(line) => TextWindow::Around(line),
        }
    }

    /// The last line requested, limited to the stored text's line count.
    pub fn last_line(self, total: usize) -> usize {
        match self {
            Self::Lines(_, end) => end.min(total),
            Self::Around(line) if line <= total => line.saturating_add(AROUND_RADIUS).min(total),
            Self::Around(_) => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ReadRequest {
    /// None: the index records one folder, and this is it.
    pub folder: Option<Name>,
    pub path: Name,
    /// None: the whole text.
    pub window: Option<Window>,
    /// Bytes to leave out of the first line covered (W6d).
    pub from_byte: usize,
    /// A hit's `version`: the answer says whether the text served now is another one (W6b).
    pub version: Option<String>,
}

impl ReadRequest {
    pub fn new(folder: Option<Name>, path: Name) -> Self {
        Self {
            folder,
            path,
            window: None,
            from_byte: 0,
            version: None,
        }
    }
}

/// The part of the text an answer holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Piece {
    /// First and last line covered, from 1; both 0 when no line is covered.
    pub from: usize,
    pub to: usize,
    /// The lines of the whole text.
    pub total: usize,
    pub clipped: bool,
    /// Where `--lines <line>:<to> --from-byte <byte>` goes on after a cut answer.
    pub next: Option<(usize, usize)>,
    pub text: String,
}

/// One file's stored text and what the index says of it.
pub struct Reading {
    pub commit: u64,
    pub folder: Vec<u8>,
    pub path: Vec<u8>,
    pub fingerprint: Option<String>,
    /// The served text's version, the value a hit carries; None when nothing is served.
    pub version: Option<String>,
    /// How the file was read, in the words `jsr list` uses.
    pub outcome: String,
    /// The file's `jsr list` row with the commit, as plain `jsr text` writes it.
    pub row: String,
    /// The whole served text; None when the file serves none.
    pub text: Option<String>,
    /// Ranges of `text` that the original's normal view does not show, ascending and apart.
    pub hidden: Vec<Hidden>,
    /// A native display can request an exact, small saved worksheet excerpt. No CLI field.
    pub sheet: Option<jsr_engine::SheetExcerpt>,
    /// A native display can describe the proven reader of this exact saved text. No CLI field.
    pub read_as_mailbox: bool,
    /// Multiple physical pages enumerated by this direct picture’s own saved record.
    pub picture_pages: Option<u32>,
    /// A property of the explicitly opened native reading, not passage text.
    pub saved_creator: Option<jsr_engine::SavedCreator>,
    /// A standalone email reader’s saved outer From label, not the writer of quoted text.
    pub saved_mail_from: Option<jsr_engine::SavedPropertyValue>,
    /// An explicitly selected standalone email’s own saved Subject, not a quoted heading.
    pub saved_mail_subject: Option<jsr_engine::SavedPropertyValue>,
    /// A bounded display of already recorded scan labels in this standalone saved mail.
    pub saved_mail_scans: Option<jsr_engine::SavedMailScanLabels>,
    /// A mailbox read from its newest mails back: the first mail read. No CLI field.
    pub mails_from: Option<jsr_engine::MailsFrom>,
    /// Optional source detail from the same complete single-event record, not from its body.
    pub event_location: Option<String>,
    /// Byte offsets and levels of the headings the saved text's reader marked.
    pub headings: Vec<(usize, u8)>,
    /// The part of the text the request asked for; None when the file serves none.
    pub piece: Option<Piece>,
    /// With a `version` in the request: whether the text served now is another one.
    pub changed_since: Option<bool>,
}

impl Reading {
    /// The promised read form: one object on one line.
    pub fn json(&self) -> String {
        let obj = Obj::new().int("commit", self.commit);
        let obj = name_field(obj, "folder", &self.folder);
        let obj = name_field(obj, "path", &self.path);
        let piece = self.piece.clone().unwrap_or_default();
        let next = piece.next.map_or_else(
            || "null".to_owned(),
            |(line, byte)| {
                Obj::new()
                    .int("line", line as u64)
                    .int("byte", byte as u64)
                    .finish()
            },
        );
        obj.opt_str("fingerprint", self.fingerprint.as_deref())
            .opt_str("version", self.version.as_deref())
            .int("from", piece.from as u64)
            .int("to", piece.to as u64)
            .raw(
                "total",
                &if plant("read-total-as-text") {
                    format!("\"{}\"", piece.total)
                } else {
                    piece.total.to_string()
                },
            )
            .bool("clipped", piece.clipped)
            .raw("next", &next)
            .raw(
                "changed_since",
                &self
                    .changed_since
                    .map_or_else(|| "null".to_owned(), |changed| changed.to_string()),
            )
            .opt_str(
                "no_text",
                self.text.is_none().then_some(self.outcome.as_str()),
            )
            .opt_str("text", self.piece.as_ref().map(|piece| piece.text.as_str()))
            .finish()
    }
}

/// `name` as text, or `name_hex` where its bytes are not text.
fn name_field(obj: Obj, name: &str, bytes: &[u8]) -> Obj {
    match std::str::from_utf8(bytes) {
        Ok(text) => obj.str(name, text),
        Err(_) => obj.str(&format!("{name}_hex"), &hex(bytes)),
    }
}

/// The version of a served record, as a hit gives it (step 2, S20).
pub(crate) fn version_of(record: &str) -> String {
    hex(&Sha256::digest(record.as_bytes())[..16])
}

/// Read one file's stored text from the pinned index.
pub fn read(index: &SearchIndex, request: &ReadRequest) -> Result<Reading, Error> {
    complete_read(index, request, None, false)
}

/// Whether a file listed by its name alone in an older view is the same listing in `index`:
/// recorded at the same folder and path, with the size and change time the list was built
/// from. Gone, moved or changed is not; nothing here relaxes a served version's own check.
pub fn listed_as_before(
    index: &SearchIndex,
    folder: &[u8],
    path: &[u8],
    size: u64,
    changed: &str,
) -> bool {
    let mut request = ReadRequest::new(
        Some(Name::Bytes(folder.to_vec())),
        Name::Bytes(path.to_vec()),
    );
    request.window = Some(Window::Lines(1, 1));
    let Ok(reading) = read_for_display(index, &request, None) else {
        return false;
    };
    let Ok(row) = serde_json::from_str::<serde_json::Value>(&reading.row) else {
        return false;
    };
    let size_same = row["size"].as_u64() == Some(size) || plant("listed-ignores-size");
    let time_same = row["mtime"]
        .as_i64()
        .is_some_and(|mtime| crate::time::format(i128::from(mtime)) == changed)
        || plant("listed-ignores-time");
    reading.folder == folder && reading.path == path && size_same && time_same
}

/// Whether an opened file has the size and change time its listing shows: enough for a small
/// picture of a video, whose bytes are too many to read again.
pub fn opened_as_listed(file: &std::fs::File, size: u64, changed: &str) -> bool {
    let time = |info: &std::fs::Metadata| {
        let since = info.modified().ok()?.duration_since(std::time::UNIX_EPOCH);
        i128::try_from(since.ok()?.as_nanos()).ok()
    };
    file.metadata().is_ok_and(|info| {
        info.len() == size && time(&info).is_some_and(|ns| crate::time::format(ns) == changed)
    })
}

/// The change time of a file in the index, as the lists of results write it.
pub fn listed_time(mtime: i64) -> String {
    crate::time::format(i128::from(mtime))
}

/// For a native display: optional workbook cells and a bounded DOCX creator from the same record.
pub fn read_for_display(
    index: &SearchIndex,
    request: &ReadRequest,
    focus: Option<jsr_engine::SheetFocus>,
) -> Result<Reading, Error> {
    complete_read(index, request, focus, true)
}

fn complete_read(
    index: &SearchIndex,
    request: &ReadRequest,
    focus: Option<jsr_engine::SheetFocus>,
    with_properties: bool,
) -> Result<Reading, Error> {
    let mut reading = read_record(index, request, focus, with_properties)?;
    reading.piece = reading
        .text
        .as_deref()
        .map(|text| piece(text, request.window, request.from_byte))
        .transpose()
        .map_err(|error| {
            if reading.changed_since == Some(true) && !plant("stale-offset-as-usage") {
                changed()
            } else {
                error
            }
        })?;
    Ok(reading)
}

/// Return the exact passage named by a discovery source. Check the served
/// version before applying even the first byte offset to the reading.
pub fn jump(
    index: &SearchIndex,
    folder: Option<Name>,
    path: Name,
    token: &str,
) -> Result<String, Error> {
    let usage = || {
        Error::new(
            ErrorKind::Usage,
            "--jump takes a passage from a search result",
        )
    };
    let mut fields = token.split(':');
    let version = fields
        .next()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(usage)?;
    let mut number = || {
        fields
            .next()
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or_else(usage)
    };
    let start = number()?;
    let end = number()?;
    if fields.next().is_some() || end <= start || end - start > MAX_TEXT_BYTES {
        return Err(usage());
    }
    let mut request = ReadRequest::new(folder, path);
    request.version = Some(version.to_owned());
    let reading = read_record(index, &request, None, false)?;
    if reading.changed_since != Some(false) && !plant("stale-jump") {
        return Err(changed());
    }
    reading
        .text
        .as_deref()
        .and_then(|s| s.get(start..end))
        .map(str::to_owned)
        .ok_or_else(usage)
}

fn changed() -> Error {
    Error::new(ErrorKind::Gone, "the stored reading changed. Search again.")
}

/// A mailbox's mails as asked: those holding a question's words best (at most twenty, as
/// the row's mail is chosen), or one by its number with its lines. `None` for a file that is
/// no mailbox read as its mails. A `version` that is no longer served is refused, as `jump`.
pub fn mails(
    index: &SearchIndex,
    request: &ReadRequest,
    asked: jsr_engine::MailsAsked<'_>,
) -> Result<Option<jsr_engine::MailList>, Error> {
    let (folder, path) = place_of(index, request)?;
    let Some((row, list)) = index.index.mails(folder, &path, asked)? else {
        return Err(gone(
            request,
            ErrorKind::NoSuchFile,
            format!(
                "no such file in {}: {}",
                jsr_engine::format_path(&folder.path),
                jsr_engine::format_path(&path)
            ),
        ));
    };
    if let Some(asked) = &request.version {
        let fields: serde_json::Value = serde_json::from_str(&row)
            .map_err(|e| Error::new(ErrorKind::Damaged, format!("place row: {e}")))?;
        if fields["record"].as_str().map(version_of).as_ref() != Some(asked) {
            return Err(changed());
        }
    }
    Ok(list)
}

fn gone(request: &ReadRequest, kind: ErrorKind, message: String) -> Error {
    if request.version.is_some() {
        Error::new(
            ErrorKind::Gone,
            format!("the file left the index: {message}"),
        )
    } else {
        Error::new(kind, message)
    }
}

/// The recorded folder and the path inside it that a request names.
fn place_of<'a>(
    index: &'a SearchIndex,
    request: &ReadRequest,
) -> Result<(&'a Folder, Vec<u8>), Error> {
    if let Some(mine) = &index.mine
        && (!index.one_round || plant("shelf-newer-asked-for-each-file"))
    {
        crate::personal::refuse_newer(mine.places())?;
    }
    let gone = |kind, message| gone(request, kind, message);
    let path = inside_path(&request.path)?;
    let engine = &index.index;
    let folder = match &request.folder {
        None => only_folder(engine)?,
        Some(name) => find_folder_with(engine, name, index.mine.is_some(), index.recorded_names)?
            .ok_or_else(|| {
            let expected = if index.recorded_names {
                "folder not recorded: use the folder name from a hit"
            } else {
                FOLDER_NOT_RECORDED
            };
            gone(
                ErrorKind::NoSuchFolder,
                format!("{expected}; recorded folders: {}", folders(engine)),
            )
        })?,
    };
    Ok((folder, path))
}

fn read_record(
    index: &SearchIndex,
    request: &ReadRequest,
    focus: Option<jsr_engine::SheetFocus>,
    with_properties: bool,
) -> Result<Reading, Error> {
    let (folder, path) = place_of(index, request)?;
    let gone = |kind, message| gone(request, kind, message);
    let engine = &index.index;
    if plant("library-prints") {
        println!("reading {}", jsr_engine::format_path(&path));
    }
    let Some((row, entry)) = engine.display_file(folder, &path, focus, with_properties)? else {
        return Err(gone(
            ErrorKind::NoSuchFile,
            format!(
                "no such file in {}: {}",
                jsr_engine::format_path(&folder.path),
                jsr_engine::format_path(&path)
            ),
        ));
    };
    let fields: serde_json::Value = serde_json::from_str(&row)
        .map_err(|e| Error::new(ErrorKind::Damaged, format!("place row: {e}")))?;
    let (text, context) = entry.unzip();
    let context = context.unwrap_or_default();
    let (text, hidden) = text.unzip();
    let version = fields["record"].as_str().map(version_of);
    #[cfg(feature = "planted")]
    let text = if plant("read-opens-file") {
        let mut file = jsr_sys::os_string(&folder.path).map(std::path::PathBuf::from)?;
        file.push(jsr_sys::os_string(&path)?);
        Some(std::fs::read(file)?)
    } else {
        text
    };
    let text = text
        .map(String::from_utf8)
        .transpose()
        .map_err(|_| Error::new(ErrorKind::Damaged, "served text is not UTF-8"))?;
    Ok(Reading {
        commit: engine.reader.commit_number(),
        folder: folder.path.clone(),
        path,
        fingerprint: fields["fingerprint"].as_str().map(str::to_owned),
        changed_since: request
            .version
            .as_ref()
            .map(|asked| version.as_ref() != Some(asked)),
        version,
        outcome: fields["outcome"].as_str().unwrap_or_default().to_owned(),
        row,
        text,
        hidden: hidden.unwrap_or_default(),
        sheet: context.sheet,
        read_as_mailbox: context.read_as_mailbox,
        picture_pages: context.picture_pages,
        saved_creator: context.creator,
        saved_mail_from: context.mail_from,
        saved_mail_subject: context.mail_subject,
        saved_mail_scans: context.mail_scans,
        mails_from: context.mails_from,
        event_location: context.event_location,
        headings: context.headings,
        piece: None,
    })
}

/// The lines a window covers of `text`, at most [`MAX_TEXT_BYTES`] of them, the first line
/// started `from_byte` bytes in.
pub fn piece(text: &str, window: Option<Window>, from_byte: usize) -> Result<Piece, Error> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let total = lines.len();
    let start = match window {
        None => 1,
        Some(Window::Lines(start, _)) => start.max(1),
        Some(Window::Around(line)) => line.saturating_sub(AROUND_RADIUS).max(1),
    };
    let end = window.map_or(total, |window| window.last_line(total));
    let usage = |message: &str| Error::new(ErrorKind::Usage, message);
    if start > end {
        if from_byte > 0 {
            return Err(usage("--from-byte lies beyond the line"));
        }
        return Ok(Piece {
            total,
            ..Piece::default()
        });
    }
    let first = lines[start - 1];
    if from_byte > 0 && from_byte >= first.len() {
        return Err(usage("--from-byte lies beyond the line"));
    }
    if !first.is_char_boundary(from_byte) {
        return Err(usage("--from-byte falls inside a character"));
    }
    let cap = if plant("read-ignores-byte-cap") {
        usize::MAX
    } else {
        MAX_TEXT_BYTES
    };
    let mut piece = Piece {
        from: start,
        to: start,
        total,
        ..Piece::default()
    };
    for (number, line) in (start..=end).zip(&lines[start - 1..end]) {
        let skip = if number == start { from_byte } else { 0 };
        let line = &line[skip..];
        let room = cap - piece.text.len();
        if line.len() > room {
            let taken = line.floor_char_boundary(room);
            piece.clipped = true;
            if taken == 0 && number > start {
                piece.next = Some((number, 0));
            } else {
                piece.to = number;
                piece.text.push_str(&line[..taken]);
                piece.next = Some((number, skip + taken));
            }
            return Ok(piece);
        }
        piece.to = number;
        piece.text.push_str(line);
    }
    Ok(piece)
}

/// A path inside a folder, as the index keeps it: parts joined by `/`.
pub fn inside_path(name: &Name) -> Result<Vec<u8>, Error> {
    let (bytes, native) = match name {
        Name::Text(path) => (path.as_encoded_bytes(), true),
        Name::Bytes(bytes) => (bytes.as_slice(), false),
    };
    let mut bytes = bytes.to_vec();
    if cfg!(windows) && native {
        for b in &mut bytes {
            if *b == b'\\' {
                *b = b'/';
            }
        }
    }
    if bytes.contains(&0)
        || bytes
            .split(|b| *b == b'/')
            .any(|part| part.is_empty() || part == b"." || part == b"..")
    {
        return Err(Error::new(
            ErrorKind::Usage,
            "expected a path inside the folder",
        ));
    }
    Ok(bytes)
}

fn folders(index: &Index) -> String {
    let mut names: Vec<_> = index
        .folders
        .iter()
        .take(10)
        .map(|folder| jsr_engine::format_path(&folder.path))
        .collect();
    if index.folders.len() > 10 {
        names.push(format!("({} more)", index.folders.len() - 10));
    }
    names.join(", ")
}

fn only_folder(index: &Index) -> Result<&Folder, Error> {
    if let [folder] = index.folders.as_slice() {
        return Ok(folder);
    }
    if plant("text-infers-ambiguous-folder")
        && let Some(folder) = index.folders.first()
    {
        return Ok(folder);
    }
    Err(Error::new(
        ErrorKind::Usage,
        format!(
            "the index records {} folders; name the folder: {}",
            index.folders.len(),
            folders(index)
        ),
    ))
}

/// The recorded folder a name names: exact bytes for `Name::Bytes`; for text, as the person
/// chose it (the person's index), its exact recorded path as typed (`.` and repeated
/// separators read as text, no `..`), or where the system resolves it.
pub fn find_folder<'a>(
    index: &'a Index,
    name: &Name,
    mine: bool,
) -> Result<Option<&'a Folder>, Error> {
    find_folder_with(index, name, mine, false)
}

fn find_folder_with<'a>(
    index: &'a Index,
    name: &Name,
    mine: bool,
    recorded_only: bool,
) -> Result<Option<&'a Folder>, Error> {
    let folder = match name {
        Name::Bytes(bytes) => return Ok(index.recorded_folder(bytes)),
        // An empty name names no folder; the resolver cannot make it absolute.
        Name::Text(folder) if folder.is_empty() => return Ok(None),
        Name::Text(folder) => Path::new(folder),
    };
    if mine {
        let typed = jsr_sys::absolute_choice(folder)?;
        let bytes = typed.as_os_str().as_encoded_bytes();
        let found = index.recorded_folder(bytes).or_else(|| {
            index.folders.iter().find(|f| {
                jsr_sys::os_string(&f.path).is_ok_and(|spelling| {
                    jsr_sys::names_equal(jsr_sys::choice_bytes(Path::new(&spelling)), bytes)
                })
            })
        });
        if found.is_some() {
            return Ok(found);
        }
    }
    if recorded_only {
        let typed = jsr_engine::typed_path(folder)?;
        return Ok(index.recorded_folder(typed.as_os_str().as_encoded_bytes()));
    }
    resolve_folder(index, folder).map_err(Error::from)
}

/// The recorded folder a folder argument names. Its exact recorded path, as typed (`.` and
/// repeated separators read as text, no `..`), names it also when it is gone; any other name
/// is resolved as the system resolves it, as `index` does, or refused.
pub fn resolve_folder<'a>(
    index: &'a Index,
    given: &Path,
) -> jsr_engine::Result<Option<&'a Folder>> {
    let bytes = |p: &Path| p.as_os_str().as_encoded_bytes().to_vec();
    let traverses = given.components().any(|c| c == Component::ParentDir);
    if !traverses && let Some(f) = index.recorded_folder(&bytes(&jsr_engine::typed_path(given)?)) {
        return Ok(Some(f));
    }
    Ok(given
        .canonicalize()
        .ok()
        .and_then(|real| index.recorded_folder(&bytes(&jsr_sys::canonical_form(real)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_piece_goes_on_where_it_ended_and_the_pieces_make_the_text() {
        let line = format!(
            "{}é{}\n",
            "a".repeat(MAX_TEXT_BYTES - 1),
            "b".repeat(1_500_000)
        );
        let text = format!("first\n{line}last");
        let mut joined = String::new();
        let mut at = (1, 0);
        let mut window = None;
        loop {
            let piece = piece(&text, window, at.1).unwrap();
            assert!(piece.text.len() <= MAX_TEXT_BYTES);
            joined.push_str(&piece.text);
            match piece.next {
                Some(next) => {
                    assert!(piece.clipped);
                    at = next;
                    window = Some(Window::Lines(next.0, 3));
                }
                None => break,
            }
        }
        assert_eq!(joined, text);
    }

    #[test]
    fn from_byte_must_start_a_character_within_the_line() {
        let text = "aé\nb\n";
        assert_eq!(piece(text, None, 1).unwrap().text, "é\nb\n");
        for byte in [2, 4, 9] {
            assert_eq!(piece(text, None, byte).unwrap_err().kind, ErrorKind::Usage);
        }
        assert_eq!(piece("", None, 0).unwrap().total, 0);
    }
}
