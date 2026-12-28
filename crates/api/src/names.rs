//! Lookup by recorded location alone. No reader, word postings or model required.
mod local_link;
mod printed_code;
use crate::{Error, ErrorKind, SearchIndex, photos::Photo};
use jsr_engine::{Folder, SearchFilter, SearchOrder, json::Obj, path_fields, plant};
use std::{
    cell::{OnceCell, RefCell},
    collections::{BTreeMap, BTreeSet},
};
use unicode_normalization::UnicodeNormalization;

/// Maximum UTF-8 bytes per question, including whitespace.
pub const MAX_NAME_QUERY: usize = 128 * 1024;

pub struct NameSearch<'a> {
    pub(crate) index: &'a SearchIndex,
    entries: Vec<NameHit<'a>>,
    // Only these basenames can possibly contain a missing Latin mark.
    marked: Vec<usize>,
    // Pictures, the files most often known by their folder alone.
    pictures: Vec<usize>,
    // Their readers' records, until their cameras' notes are read.
    unread: RefCell<Vec<Vec<u8>>>,
    // Their contents, for what they show; zeros where none was read.
    contents: Vec<[u8; 32]>,
    // Videos whose frames were looked at. A question for pictures is never asked of them.
    videos: Vec<Video>,
    last: RefCell<(String, Vec<usize>)>,
}

pub(crate) struct Video {
    entry: usize,
    pub content: [u8; 32],
    pub record: Vec<u8>,
}

/// Which frame of a video looks like the question.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// From 1, as the pages of its drawing.
    pub frame: u32,
    /// Where it stands in the video.
    pub second: f64,
}

pub struct NameHit<'a> {
    pub folder: &'a Folder,
    pub path: Vec<u8>,
    pub kind: String,
    pub outcome: String,
    pub seen: bool,
    pub has_record: bool,
    /// The size the index records for the file, in bytes.
    pub size: u64,
    pub(super) changed: i128,
    key: Box<str>,
    // Where the path below the root starts in the key.
    relative: usize,
    // Where the words a file holds start: the chosen folder's own name
    // (`chosen_name`), or the path below a home folder.
    counted: usize,
    basename: usize,
    // A collision only sends both candidates through full copy comparison.
    pub(super) copy_bucket: Option<u16>,
    // What a picture's camera noted, once `NameSearch::photos` read it.
    photo: OnceCell<Box<Photo>>,
}

/// Files an assistant's search finds by their recorded name or folder
/// alone, beside the files its words found. Nothing inside them is read.
pub struct Named {
    /// What the names hold: the question, or each word of it some name holds
    /// when none holds the whole question.
    pub clues: Vec<String>,
    /// Every such file the filters allow, except the word hits shown.
    pub total: usize,
    /// By folder, in the order of each folder's best name.
    pub groups: Vec<NamedGroup>,
}

pub struct NamedGroup {
    /// The recorded folder, and the folder below it that holds the files.
    pub folder: Vec<u8>,
    pub within: Vec<u8>,
    pub count: usize,
    /// The first few, or all when few.
    pub files: Vec<NamedFile>,
}

pub struct NamedFile {
    pub path: Vec<u8>,
    pub kind: String,
    pub changed: String,
}

pub struct NamePage<'a> {
    pub at: &'a str,
    pub from: usize,
    pub total: usize,
    pub folders_not_seen: usize,
    pub folders_incomplete: usize,
    pub hits: Vec<&'a NameHit<'a>>,
    /// For videos offered by what they show, by their place in `hits`.
    pub moments: BTreeMap<usize, Moment>,
}

pub(super) fn normalized(text: &str) -> String {
    if plant("names-lowercase-only") {
        return text.nfc().flat_map(char::to_lowercase).collect();
    }
    jsr_tokenize::display_key(text)
}

/// A question as names are matched against it: `separators`, with a French or
/// Italian elision taken apart ("photos d'août" asks for "août").
pub(super) fn asked_key(text: &str) -> String {
    let key = separators(text);
    if !key.contains(['\'', '’']) {
        return key;
    }
    key.split(' ')
        // Keys are upper case; an elided word before the apostrophe is ASCII.
        .map(
            |word| match crate::when::elided(&word.to_ascii_lowercase()) {
                Some(at) => format!(
                    "{} {}",
                    word[..at].trim_end_matches(['\'', '’']),
                    &word[at..]
                ),
                None => word.to_owned(),
            },
        )
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn separators(text: &str) -> String {
    let mut key = normalized(text);
    if cfg!(windows) {
        key = key.replace('\\', "/");
    }
    key
}

/// What a file's name holds of the folder chosen to search: the folder's own
/// name ("Rechnungen", "Dokumente"), as a display key, never the folders
/// above it, and nothing for a home folder, whose name is the user's ("anna",
/// "Max Schneider"). A word above it would stand in every file's name.
pub(crate) fn chosen_name(root: &[u8]) -> String {
    let raw = String::from_utf8_lossy(root);
    if plant("names-root-above-counts") {
        return separators(&raw);
    }
    let parts: Vec<&str> = raw
        .split(|c| c == '/' || cfg!(windows) && c == '\\')
        .filter(|part| !part.is_empty())
        .collect();
    let Some((own, above)) = parts.split_last() else {
        return String::new();
    };
    let home = above.last().is_some_and(|parent| {
        parent.eq_ignore_ascii_case("home") || parent.eq_ignore_ascii_case("users")
    }) || std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .is_some_and(|home| std::path::Path::new(&home) == std::path::Path::new(&*raw));
    if home && !plant("names-home-name-counts") {
        String::new()
    } else {
        separators(own)
    }
}

// Only one ordinary apostrophe inside a word; no deletion or path reinterpretation.
fn alternate_apostrophe(q: &str) -> Option<String> {
    if q.len() > 256 || q.contains(['/', '\\']) {
        return None;
    }
    let at = q.find(['\'', '’'])?;
    let first = q[at..].chars().next()?;
    let left = &q[..at];
    let right = &q[at + first.len_utf8()..];
    if !left.ends_with(char::is_alphabetic)
        || !right.starts_with(char::is_alphabetic)
        || right.contains(['\'', '’'])
    {
        return None;
    }
    let other = if first == '’' { '\'' } else { '’' };
    Some(normalized(&format!("{left}{other}{right}")))
}

fn complete_name_expression(file: &str, expression: &str, whole_file: bool) -> bool {
    if whole_file {
        return file == expression;
    }
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    stem.match_indices(expression).any(|(i, part)| {
        let left = &stem[..i];
        let right = &stem[i + part.len()..];
        (left.is_empty() || left.ends_with(char::is_whitespace))
            && (right.is_empty() || right.starts_with(char::is_whitespace))
    })
}

pub(super) fn suffix(clue: &str) -> bool {
    clue.starts_with('.') && clue.len() > 1 && !clue.contains('/')
}

impl SearchIndex {
    /// Prepare once per pinned snapshot. Discard the whole view on a failed walk.
    pub fn names(&self) -> Result<NameSearch<'_>, Error> {
        // Avoid spare capacity in a long-lived listing. The saved count
        // is only a bounded allocation hint, never a limit on the walk.
        let mut entries = Vec::with_capacity(self.index.summary.places.min(32_768) as usize);
        let mut marked = Vec::new();
        let mut pictures = Vec::new();
        let mut unread = Vec::new();
        let mut contents = Vec::new();
        let mut videos = Vec::new();
        let mut previous = None;
        let mut root = String::new();
        let mut counted = 0;
        self.index.visit_places(|folder, path, place| {
            if plant("names-require-text") && place.served.is_none() {
                return;
            }
            if previous != Some(folder.id) {
                root = separators(&String::from_utf8_lossy(&folder.path));
                if !root.ends_with('/') {
                    root.push('/');
                }
                let own = chosen_name(&folder.path);
                counted = if own.is_empty() {
                    root.len()
                } else {
                    root.rfind(&format!("/{own}/")).map_or(0, |at| at + 1)
                };
                previous = Some(folder.id);
            }
            let relative = normalized(&String::from_utf8_lossy(&path));
            let mut key = String::with_capacity(root.len() + relative.len());
            key.push_str(&root);
            key.push_str(&relative);
            let basename = key.rfind('/').map_or(0, |i| i + 1);
            if !key[basename..].is_ascii() {
                marked.push(entries.len());
            }
            if place.kind == "picture" {
                pictures.push(entries.len());
                unread.push(place.reader_record);
                contents.push(
                    place
                        .served
                        .as_ref()
                        .and_then(|served| served.fingerprint.as_slice().try_into().ok())
                        .unwrap_or_default(),
                );
            }
            if place.kind == jsr_engine::FILM
                && let Some(served) = &place.served
                && let Ok(content) = served.fingerprint.as_slice().try_into()
            {
                videos.push(Video {
                    entry: entries.len(),
                    content,
                    record: served.record.clone(),
                });
            }
            entries.push(NameHit {
                folder,
                path,
                key: key.into_boxed_str(),
                relative: root.len(),
                counted,
                changed: place
                    .served
                    .as_ref()
                    .map_or(place.mtime, |served| served.mtime),
                basename,
                kind: place.kind,
                outcome: place.outcome,
                seen: place.seen,
                has_record: place.served.is_some(),
                size: place.size,
                photo: OnceCell::new(),
                copy_bucket: place.served.as_ref().and_then(|served| {
                    let fingerprint: &[u8; 32] = served.fingerprint.as_slice().try_into().ok()?;
                    served
                        .record
                        .starts_with(fingerprint)
                        .then(|| u16::from_le_bytes([fingerprint[0], fingerprint[1]]))
                }),
            });
        })?;
        Ok(NameSearch {
            index: self,
            entries,
            marked,
            pictures,
            unread: RefCell::new(unread),
            contents,
            videos,
            last: RefCell::default(),
        })
    }
}

/// A word of a path begins with a clue, both display keys, or is the name
/// a possessive names: "SCHUL" in "SCHULFEST 2024", not in "EINSCHULUNG".
pub(super) fn holds_word(path: &str, clue: &str) -> bool {
    if plant("names-folder-inside-words") {
        return path.contains(clue) || names_owner(path, clue);
    }
    path.split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(clue))
        || names_owner(path, clue)
}

/// A word of the path is the name a possessive clue names: "PAULS" in
/// "GEBURTSTAG PAUL 2024", "ANNAS" in "ANNA".
pub(super) fn names_owner(path: &str, clue: &str) -> bool {
    clue.chars().count() >= 4
        && !plant("names-possessive-literal")
        && clue.strip_suffix('S').is_some_and(|name| {
            path.split(|c: char| !c.is_alphanumeric())
                .any(|w| w == name)
        })
}

/// A word asking for pictures, "fotos" or "pictures", not for a word in
/// their names. Words held by a file of any kind, "ordner", are not.
pub(super) fn picture_word(clue: &str) -> bool {
    !plant("names-picture-words-literal")
        && jsr_engine::kind_words::kinds(clue).is_some_and(|kinds| kinds.contains(&"picture"))
}

impl NameHit<'_> {
    /// A picture answers a word asking for pictures.
    fn shows(&self, clue: &str) -> bool {
        self.kind == "picture" && picture_word(clue)
    }

    /// Its folders below the root hold every clue, other than words asking
    /// for pictures, which it is one.
    pub(super) fn named_by_folder(&self, clues: &[&str]) -> bool {
        let folders = self.folders();
        clues.iter().any(|clue| !picture_word(clue))
            && clues
                .iter()
                .all(|clue| !suffix(clue) && (holds_word(folders, clue) || self.shows(clue)))
    }

    /// The words its path holds: from the chosen folder's own name on. A
    /// clue written as a path ("/home/anna/Dokumente/brief.txt") may stand
    /// anywhere in it.
    fn holds(&self, clue: &str) -> bool {
        if clue.contains('/') {
            self.key.contains(clue)
        } else {
            self.key[self.counted..].contains(clue)
        }
    }

    /// What its camera noted; nothing before `NameSearch::photos`.
    pub fn photo(&self) -> Option<&Photo> {
        self.photo.get().map(|photo| &**photo)
    }

    /// The day its camera says it was taken.
    pub(super) fn taken(&self) -> Option<i64> {
        self.photo().and_then(Photo::day)
    }

    /// Its path below the root, folders and name.
    pub(super) fn below_root(&self) -> &str {
        self.key.get(self.relative..).unwrap_or_default()
    }

    /// The folders below the root, without the file's own name.
    fn folders(&self) -> &str {
        self.key
            .get(self.relative..self.basename)
            .unwrap_or_default()
    }

    pub fn changed_at(&self) -> String {
        crate::time::format(self.changed)
    }

    /// `excused` gives, for each clue, the kinds of file holding it without
    /// writing it (`kinds::held_without_writing`).
    fn rank(&self, query: &str, clues: &[&str], excused_by: &[Option<&[&str]>]) -> Option<usize> {
        let file = &self.key[self.basename..];
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let mut rank = 4;
        // A word naming the file's kind ("fotos", "pdf") or a little word
        // ("vom") need not stand in the path, once a telling word does.
        let mut excused = false;
        let mut telling = false;
        for (&clue, by) in clues.iter().zip(excused_by) {
            if suffix(clue) {
                if !file.ends_with(clue) {
                    return None;
                }
            } else if file == clue || stem == clue {
                rank = 1;
            } else if file.starts_with(clue) {
                rank = rank.min(2);
            } else if file.contains(clue) {
                rank = rank.min(3);
            } else if !self.holds(clue) {
                if !by.is_some_and(|kinds| kinds.is_empty() || kinds.contains(&self.kind.as_str()))
                {
                    return None;
                }
                excused = true;
                continue;
            }
            telling |= by.is_none();
        }
        if excused && !telling {
            return None;
        }
        if file == query || stem == query {
            return Some(0);
        }
        Some(rank)
    }

    pub(crate) fn allowed(&self, filter: &SearchFilter) -> bool {
        if let Some((id, within)) = &filter.path {
            if *id != self.folder.id {
                return false;
            }
            if !within.is_empty()
                && !self
                    .path
                    .strip_prefix(within.as_slice())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
            {
                return false;
            }
        }
        filter
            .without
            .as_ref()
            .is_none_or(|x| !x.excludes(self.folder.id, &self.path))
            && filter
                .without_folder
                .as_ref()
                .is_none_or(|dir| !dir.excludes(self.folder.id, &self.path))
            && filter
                .only
                .as_ref()
                .is_none_or(|only| only.holds(&jsr_engine::place_key(self.folder.id, &self.path)))
            && (filter.kinds.is_empty() || filter.kinds.contains(&self.kind))
            && filter.in_time(self.changed, || {
                jsr_engine::place_key(self.folder.id, &self.path)
            })
    }

    pub(super) fn json_obj(&self) -> Obj {
        let obj = path_fields(
            path_fields(Obj::new(), "folder", &self.folder.path),
            "path",
            &self.path,
        )
        .bool("folder_seen", self.folder.seen)
        .bool("folder_complete", self.folder.complete)
        .bool("seen", self.seen)
        .bool("has_record", self.has_record)
        .int("size", self.size)
        .str("kind", &self.kind)
        .str("outcome", &self.outcome);
        // Only a photo whose camera noted them has these.
        [
            ("taken", self.photo().and_then(Photo::taken)),
            ("near", self.photo().and_then(Photo::near)),
        ]
        .into_iter()
        .fold(obj, |obj, (name, value)| match value {
            Some(value) => obj.str(name, &value),
            None => obj,
        })
    }
}

impl NameSearch<'_> {
    /// visit_places walks roots in path order and each relative path in
    /// place-key order (component separators sort before any filename byte).
    pub(super) fn recorded(&self, root: &[u8], path: &[u8]) -> Option<&NameHit<'_>> {
        let parts = |b: &u8| *b == b'/';
        let i = self
            .entries
            .binary_search_by(|row| {
                row.folder
                    .path
                    .as_slice()
                    .cmp(root)
                    .then_with(|| row.path.split(parts).cmp(path.split(parts)))
            })
            .ok()?;
        self.entries.get(i)
    }

    /// A whole word as the name finder sees it, including roots and recorded
    /// locations with no readable text. This veto must not open original files.
    /// Search the already-prepared keys only for otherwise absent typed words:
    /// ordinary exact questions pay nothing and no second vocabulary is kept.
    pub(super) fn holds_word(&self, word: &str) -> bool {
        let wanted = normalized(word);
        let joins =
            |c: char| c.is_alphanumeric() || unicode_normalization::char::is_combining_mark(c);
        self.entries.iter().any(|e| {
            let key = &e.key[e.counted..];
            key.match_indices(wanted.as_str()).any(|(i, hit)| {
                !key[..i].chars().next_back().is_some_and(joins)
                    && !key[i + hit.len()..].chars().next().is_some_and(joins)
            })
        })
    }

    /// Whether this is so for the name and folders of any recorded file.
    pub(super) fn any_path(&self, is: impl Fn(&str) -> bool) -> bool {
        self.entries.iter().any(|e| is(&e.key[e.counted..]))
    }

    /// Last resort for an otherwise unanswered native search. It reads no
    /// source bytes: the saved basename is evidence even on an unsupported file.
    pub(super) fn remembered_basename(
        &self,
        query: &str,
        limit: usize,
        filter: &SearchFilter,
        current: &impl Fn() -> bool,
    ) -> (Vec<(usize, &NameHit<'_>)>, usize) {
        if let Some(code) = printed_code::Code::from_question(query) {
            let mut rows = Vec::new();
            let mut total = 0;
            let mut spelling = None;
            for (i, row) in self.entries.iter().enumerate() {
                if i % 64 == 0 && !current() {
                    return (Vec::new(), 0);
                }
                let base = &row.key[row.basename..];
                if !base.contains(printed_code::separator_or_space) || !row.allowed(filter) {
                    continue;
                }
                let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
                let mut hit = false;
                for printed in code.tokens(stem) {
                    // With genuinely different printed groupings the compact
                    // clue does not identify which identifier the person meant.
                    if spelling.is_some_and(|p| p != printed) {
                        return (Vec::new(), 0);
                    }
                    spelling = Some(printed);
                    hit = true;
                }
                if hit {
                    total += 1;
                    if rows.len() < limit {
                        rows.push((3, row));
                    }
                }
            }
            return (rows, total);
        }
        if let Some(alternate) = alternate_apostrophe(query) {
            // A dot in an earlier word (e.g. "Dr.") isn't a filename extension.
            let whole_file = alternate
                .split_whitespace()
                .next_back()
                .is_some_and(|last| last.contains('.'));
            let mut rows = Vec::new();
            let mut total = 0;
            for (i, row) in self.entries.iter().enumerate() {
                if i % 64 == 0 && !current() {
                    return (Vec::new(), 0);
                }
                if complete_name_expression(&row.key[row.basename..], &alternate, whole_file)
                    && row.allowed(filter)
                {
                    total += 1;
                    if rows.len() < limit {
                        rows.push((3, row));
                    }
                }
            }
            return (rows, total);
        }
        if self.marked.is_empty()
            || !(3..=32).contains(&query.len())
            || !query.bytes().all(|c| c.is_ascii_alphabetic())
        {
            return (Vec::new(), 0);
        }
        let query = query.to_ascii_lowercase();
        let columns: Vec<_> = query
            .bytes()
            .filter_map(jsr_tokenize::unmarked_latin_letter)
            .collect();
        let dj = jsr_tokenize::initial_dj(&query);
        let matches = |token: &str| {
            if token.is_ascii() {
                return false;
            }
            std::iter::once(&columns).chain(&dj).any(|spelling| {
                let mut letters = token.chars().flat_map(char::to_lowercase);
                spelling
                    .iter()
                    .all(|c| letters.next().is_some_and(|x| c.binary_search(&x).is_ok()))
                    && letters.next().is_none()
            })
        };
        let mut rows = Vec::new();
        let mut total = 0;
        for (n, &i) in self.marked.iter().enumerate() {
            if n % 64 == 0 && !current() {
                return (Vec::new(), 0);
            }
            let row = &self.entries[i];
            let base = &row.key[row.basename..];
            let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
            if row.allowed(filter)
                && stem
                    .split(|c: char| {
                        !c.is_alphanumeric() && !unicode_normalization::char::is_combining_mark(c)
                    })
                    .any(matches)
            {
                total += 1;
                if rows.len() < limit {
                    rows.push((3, row));
                }
            }
        }
        (rows, total)
    }

    /// Pictures a folder names for the question: every word but one, a
    /// word such as "urlaub" that a picture without text may show, or every
    /// word when a word such as "fotos" asks for pictures. Numbers must all
    /// be held, and some other word of four letters or more.
    pub(super) fn folder_pictures(
        &self,
        query: &str,
        limit: usize,
        filter: &SearchFilter,
    ) -> Vec<&NameHit<'_>> {
        let query = asked_key(query.trim());
        let words: Vec<_> = query.split_whitespace().collect();
        let clues: Vec<_> = words
            .iter()
            .copied()
            .filter(|clue| !picture_word(clue))
            .collect();
        let asked = clues.len() < words.len();
        if clues.is_empty()
            || clues.iter().any(|clue| suffix(clue))
            || plant("names-no-folder-pictures")
        {
            return Vec::new();
        }
        let mut found = Vec::new();
        for &i in &self.pictures {
            let entry = &self.entries[i];
            let folders = entry.folders();
            let mut missing = clues.iter().filter(|clue| !holds_word(folders, clue));
            let missed = missing.next();
            // A folder sharing only the year, or a letter, is no answer.
            let named = clues.iter().any(|clue| {
                Some(clue) != missed
                    && clue.chars().count() >= 4
                    && clue.chars().any(char::is_alphabetic)
                    && !plant("names-folder-year-answers")
            });
            let answers = match missed {
                // The names alone miss a folder holding the owner's name.
                None => asked || clues.iter().any(|clue| !folders.contains(clue)),
                Some(missed) => {
                    clues.len() >= 2
                        && missing.next().is_none()
                        && missed.chars().count() >= 3
                        && missed.chars().all(char::is_alphabetic)
                        && !entry.holds(missed)
                }
            };
            if !answers || !named || !entry.allowed(filter) {
                continue;
            }
            found.push(entry);
            if found.len() >= limit {
                break;
            }
        }
        found
    }

    /// Read what the pictures' cameras noted, once for this state of the
    /// index. Only a question that can ask for it needs it.
    pub fn photos(&self) -> Result<(), Error> {
        let mut unread = self.unread.borrow_mut();
        if unread.is_empty() {
            return Ok(());
        }
        let photos = crate::photos::of(&self.index.index, &unread)?;
        for (&i, photo) in self.pictures.iter().zip(photos) {
            if photo != Photo::default() {
                let _ = self.entries[i].photo.set(Box::new(photo));
            }
        }
        *unread = Vec::new();
        Ok(())
    }

    pub(crate) fn picture_contents(&self) -> &[[u8; 32]] {
        &self.contents
    }

    /// Each picture with its content.
    pub(crate) fn pictures_with_contents(&self) -> impl Iterator<Item = (&NameHit<'_>, &[u8; 32])> {
        let hits = self.pictures.iter().map(|&i| &self.entries[i]);
        hits.zip(&self.contents)
    }

    pub(crate) fn videos(&self) -> impl Iterator<Item = (&NameHit<'_>, &Video)> {
        self.videos.iter().map(|v| (&self.entries[v.entry], v))
    }

    /// Photos that answer the question by where or when they were taken.
    pub(super) fn photos_asked(
        &self,
        asked: &crate::photos::Asked,
        filter: &SearchFilter,
    ) -> Result<Vec<&NameHit<'_>>, Error> {
        self.photos()?;
        Ok(asked.answers(
            self.pictures
                .iter()
                .map(|&i| &self.entries[i])
                .filter(|entry| entry.allowed(filter))
                .map(|entry| {
                    (
                        entry,
                        entry.photo(),
                        entry.below_root(),
                        crate::when::named_day(&entry.path),
                        entry.changed,
                    )
                }),
        ))
    }

    /// Pictures of a time the question names ("fotos von letzter woche"),
    /// newest first: those whose path holds each of `clues` (none: every
    /// picture) and that `of_time` dates inside it from their path and
    /// change time.
    pub(super) fn pictures_of_time(
        &self,
        clues: &[&str],
        of_time: impl Fn(&NameHit<'_>) -> Option<i64>,
        limit: usize,
        filter: &SearchFilter,
    ) -> Vec<&NameHit<'_>> {
        let mut found: Vec<(i64, i128, &NameHit<'_>)> = self
            .pictures
            .iter()
            .map(|&i| &self.entries[i])
            .filter(|entry| clues.iter().all(|clue| entry.holds(clue)))
            .filter(|entry| entry.allowed(filter))
            .filter_map(|entry| Some((of_time(entry)?, entry.changed, entry)))
            .collect();
        found.sort_by_key(|&(day, changed, _)| std::cmp::Reverse((day, changed)));
        found
            .into_iter()
            .take(limit)
            .map(|(.., entry)| entry)
            .collect()
    }

    /// The files of a time the question names and nothing else ("gestern",
    /// "mail von gestern"), newest first: those of each asked kind that
    /// `of_time` dates inside it from their path and change time.
    pub(super) fn files_of_time(
        &self,
        kinds: &[&str],
        of_time: impl Fn(&NameHit<'_>) -> Option<i64>,
        limit: usize,
        filter: &SearchFilter,
    ) -> Vec<&NameHit<'_>> {
        let mut found: Vec<(i64, i128, &NameHit<'_>)> = self
            .entries
            .iter()
            .filter(|entry| {
                kinds
                    .iter()
                    .all(|word| jsr_engine::kind_words::holds(word, &entry.kind))
            })
            .filter(|entry| entry.allowed(filter))
            .filter_map(|entry| Some((of_time(entry)?, entry.changed, entry)))
            .collect();
        found.sort_by_key(|&(day, changed, _)| std::cmp::Reverse((day, changed)));
        found
            .into_iter()
            .take(limit)
            .map(|(.., entry)| entry)
            .collect()
    }

    pub(super) fn ranked(
        &self,
        query: &str,
        limit: usize,
        filter: &SearchFilter,
    ) -> (Vec<(usize, &NameHit<'_>)>, usize) {
        let addressed = self.addressed(query, filter);
        let query = separators(query.trim());
        let clues: Vec<_> = query.split_whitespace().collect();
        if clues.is_empty() {
            return (Vec::new(), 0);
        }
        let excused_by: Vec<_> = clues
            .iter()
            .map(|clue| (!suffix(clue)).then(|| written_or_not(clue)).flatten())
            .collect();
        let mut tiers: [Vec<_>; 5] = Default::default();
        let mut total = 0;
        // An appended substring narrows the previous set. A changed suffix
        // (.t -> .txt) can admit new files, as can an edit or a backspace.
        // Cache *all* matches before filters or limits, even for an empty page.
        let (previous, matches) = &mut *self.last.borrow_mut();
        // A little or kind word need not stand in a name once a telling
        // word does. A longer question admits only names the shorter one
        // did while every name it admits holds a telling word the shorter
        // one also asked (or nothing was excused there), and its last word,
        // once longer, still has to be written.
        let excusable = |clue: &str| {
            !suffix(clue)
                && written_or_not(clue).is_some()
                && !plant("names-narrow-past-kind-words")
        };
        let stable = || {
            let before: Vec<&str> = previous.split_whitespace().collect();
            let Some((&last, firm)) = before.split_last() else {
                return false;
            };
            let grown = clues.get(firm.len()).copied().unwrap_or(last);
            (firm.iter().any(|clue| !excusable(clue)) || before.iter().all(|clue| !excusable(clue)))
                && (grown == last || !excusable(grown))
        };
        let narrow = !previous.is_empty()
            && query.starts_with(previous.as_str())
            && previous
                .split_whitespace()
                .next_back()
                .is_some_and(|word| !word.starts_with('.'))
            && stable();
        let mut include = |i: usize| {
            let entry = &self.entries[i];
            let Some(rank) = entry.rank(&query, &clues, &excused_by) else {
                return false;
            };
            if entry.allowed(filter) {
                total += 1;
                if tiers[rank].len() < limit {
                    tiers[rank].push((rank, entry));
                }
            }
            true
        };
        if narrow {
            matches.retain(|&i| include(i));
        } else {
            matches.clear();
            matches.extend((0..self.entries.len()).filter(|&i| include(i)));
        }
        if plant("names-cache-only-shown") {
            matches.truncate(limit);
        }
        // Names holding the question alike, "Lohnabrechnung 2025-01" …
        // "2026-11": the newest first, as the words order equal files.
        if !plant("names-equal-oldest-first") {
            for tier in &mut tiers {
                tier.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.changed));
            }
        }
        // A complete location carries the literal path spelling. Keep folded
        // peers as alternatives. An exact record can have fallen beyond the
        // retained per-tier page, but already contributes to the total.
        for entry in addressed.into_iter().rev() {
            if let Some(rank) = entry.rank(&query, &clues, &excused_by) {
                if let Some(i) = tiers[rank]
                    .iter()
                    .position(|(_, hit)| std::ptr::eq(*hit, entry))
                {
                    tiers[rank].remove(i);
                }
            } else {
                total += 1;
            }
            if limit > 0 {
                tiers[0].insert(0, (0, entry));
            }
        }
        *previous = query;
        (tiers.into_iter().flatten().take(limit).collect(), total)
    }

    /// The files whose name or folder holds the question, or else a word of
    /// it, that the filter allows, leaving out those `by_words` (the place
    /// keys of some names) says the words found.
    pub(super) fn named<E>(
        &self,
        question: &str,
        filter: &SearchFilter,
        by_words: impl FnOnce(&BTreeSet<Vec<u8>>) -> Result<BTreeSet<Vec<u8>>, E>,
    ) -> Result<Option<Named>, E> {
        const FILES: usize = 4096;
        const GROUPS: usize = 8;
        const FEW: usize = 3;
        let question = question.trim();
        let (mut hits, mut total) = self.ranked(question, FILES, filter);
        let mut clues = vec![question.to_owned()];
        // A word naming the kind of file or a little word need not stand in
        // the names ("Gardasee Fotos"): say only the words they all hold.
        let telling: Vec<&str> = question
            .split_whitespace()
            .filter(|word| crate::kinds::telling(&separators(word)))
            .collect();
        if total > 0
            && !telling.is_empty()
            && telling.len() < question.split_whitespace().count()
            && !plant("names-say-whole-question")
        {
            clues = vec![telling.join(" ")];
        }
        if total == 0 {
            // "Gardasee Fotos": the folder is named for one word only.
            clues.clear();
            let mut seen = BTreeSet::new();
            for word in question.split_whitespace() {
                if word.chars().count() < 4
                    || !word.chars().all(char::is_alphabetic)
                    || !seen.insert(normalized(word))
                {
                    continue;
                }
                let (more, count) = self.ranked(word, FILES, filter);
                if count > 0 {
                    clues.push(word.to_owned());
                    hits.extend(more);
                }
            }
            let mut unique = BTreeSet::new();
            hits.retain(|(_, hit)| unique.insert(std::ptr::from_ref(*hit)));
            total = hits.len();
        }
        let key = |hit: &NameHit<'_>| jsr_engine::place_key(hit.folder.id, &hit.path);
        let found = by_words(&hits.iter().map(|(_, hit)| key(hit)).collect())?;
        let before = hits.len();
        hits.retain(|(_, hit)| !found.contains(&key(hit)));
        total -= before - hits.len();
        let mut groups: Vec<NamedGroup> = Vec::new();
        for (_, hit) in hits {
            let within = hit
                .path
                .iter()
                .rposition(|&b| b == b'/')
                .map_or(&[][..], |end| &hit.path[..end]);
            let at = groups
                .iter()
                .position(|g| g.folder == hit.folder.path && g.within == within);
            let group = match at {
                Some(at) => &mut groups[at],
                None if groups.len() < GROUPS => {
                    groups.push(NamedGroup {
                        folder: hit.folder.path.clone(),
                        within: within.to_vec(),
                        count: 0,
                        files: Vec::new(),
                    });
                    let last = groups.len() - 1;
                    &mut groups[last]
                }
                None => continue,
            };
            group.count += 1;
            if group.files.len() < FEW {
                group.files.push(NamedFile {
                    path: hit.path.clone(),
                    kind: hit.kind.clone(),
                    changed: hit.changed_at(),
                });
            }
        }
        Ok((!groups.is_empty()).then_some(Named {
            clues,
            total,
            groups,
        }))
    }

    /// Up to `limit` allowed files whose path below its root passes `holds`,
    /// in recorded order. `near` is a cheap first look at the path bytes.
    pub(super) fn holding(
        &self,
        near: impl Fn(&[u8]) -> bool,
        holds: impl Fn(&str) -> bool,
        filter: &SearchFilter,
        limit: usize,
    ) -> Vec<&NameHit<'_>> {
        self.entries
            .iter()
            .filter(|entry| {
                near(&entry.path)
                    && entry.allowed(filter)
                    && holds(&String::from_utf8_lossy(&entry.path))
            })
            .take(limit)
            .collect()
    }

    /// Explicit desktop clues. Like ordinary names lookup, this never opens
    /// a source file. Sorting uses the recorded time before pagination.
    pub fn filtered(&self, req: &crate::Request) -> Result<NamePage<'_>, crate::SearchError> {
        req.validate()?;
        if req.question.len() > MAX_NAME_QUERY {
            return Err(crate::usage("name query exceeds 128 KiB"));
        }
        if let Some(mine) = &self.index.mine {
            crate::personal::refuse_newer(mine.places())?;
        }
        let order = req.sort()?;
        Ok(self.page(
            &req.question,
            req.from,
            req.n,
            &req.filter(self.index)?,
            order,
        ))
    }

    pub fn search(&self, query: &str, from: usize, n: usize) -> Result<NamePage<'_>, Error> {
        if query.len() > MAX_NAME_QUERY {
            return Err(Error::new(ErrorKind::Usage, "name query exceeds 128 KiB"));
        }
        if n > 1000 {
            return Err(Error::new(ErrorKind::Usage, "limit exceeds 1000"));
        }
        // The list stays open between questions, like a pinned content search.
        if let Some(mine) = &self.index.mine
            && !plant("names-ignore-newer-data")
        {
            crate::personal::refuse_newer(mine.places())?;
        }
        Ok(self.page(
            query,
            from,
            n,
            &SearchFilter::default(),
            SearchOrder::Relevance,
        ))
    }

    fn page(
        &self,
        query: &str,
        from: usize,
        n: usize,
        filter: &SearchFilter,
        order: SearchOrder,
    ) -> NamePage<'_> {
        let rank_only = order == SearchOrder::Relevance;
        let limit = if rank_only {
            from.saturating_add(n)
        } else {
            self.entries.len()
        };
        let (mut hits, total) = self.ranked(query, limit, filter);
        if !rank_only {
            let time = |hit: &NameHit<'_>| {
                let own = filter.own.as_ref();
                let own =
                    own.and_then(|own| own.get(&jsr_engine::place_key(hit.folder.id, &hit.path)));
                filter.stands_by(own, hit.changed)
            };
            hits.sort_by_cached_key(|(_, hit)| order.key(time(hit)));
        }
        let hits = hits.into_iter().skip(from).take(n).map(|(_, hit)| hit);
        NamePage {
            from,
            total,
            ..self.page_of(hits.collect())
        }
    }

    /// All of these on one page.
    pub(crate) fn page_of<'b>(&'b self, hits: Vec<&'b NameHit<'b>>) -> NamePage<'b> {
        let folders = &self.index.index.folders;
        NamePage {
            at: self.index.at(),
            from: 0,
            total: hits.len(),
            folders_not_seen: folders.iter().filter(|f| !f.seen).count(),
            folders_incomplete: folders.iter().filter(|f| f.seen && !f.complete).count(),
            hits,
            moments: BTreeMap::new(),
        }
    }
}

impl NamePage<'_> {
    pub fn json(&self, query: &str) -> String {
        let hits: Vec<_> = self
            .hits
            .iter()
            .enumerate()
            .map(|(i, hit)| match self.moments.get(&i) {
                Some(at) => hit
                    .json_obj()
                    .int("frame", at.frame.into())
                    .raw("second", &format!("{:.1}", at.second)),
                None => hit.json_obj(),
            })
            .map(Obj::finish)
            .collect();
        Obj::new()
            .str("query", query)
            .str("at", self.at)
            .int("from", self.from as u64)
            .int("total", self.total as u64)
            .int("folders_not_seen", self.folders_not_seen as u64)
            .int("folders_incomplete", self.folders_incomplete as u64)
            .raw("hits", &format!("[{}]", hits.join(",")))
            .finish()
    }
}

/// The kinds of file holding `clue` without writing it (`kinds::held_without_writing`);
/// a word asking for the newest or oldest ("letzter vertrag") is held by every file,
/// once a telling word stands in the name.
fn written_or_not(clue: &str) -> Option<&'static [&'static str]> {
    crate::kinds::held_without_writing(clue).or_else(|| {
        (crate::discovery::asks_latest(clue) && !plant("names-latest-word-written"))
            .then_some(&[][..])
    })
}

#[cfg(test)]
mod tests {
    use super::normalized;

    #[test]
    fn case_changes_that_split_an_accent_keep_the_same_key() {
        for (lower, upper) in [
            ("Μαΐου", "ΜΑΪ\u{301}ΟΥ"),
            ("μαΰ", "ΜΑΫ\u{301}"),
            ("ΐ", "Ι\u{308}\u{301}"),
            ("ẖ", "H\u{331}"),
            ("ǰ", "J\u{30c}"),
        ] {
            assert_eq!(normalized(lower), normalized(upper));
        }
        assert_ne!(normalized("ΐ"), normalized("ϊ"));
        assert_ne!(normalized("ı"), normalized("I"));
    }
}
