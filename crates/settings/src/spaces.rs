//! What a person keeps in the Spaces of the window: which files, where they lie, how far they
//! were read, the passages they took out of them, and how all of that belongs together. Of the
//! text of a file only the words of such a passage, and of a mail kept out of its mailbox what
//! names it; never a searched word or a picture. Kept in the data place, so "Delete all data"
//! removes it.
mod added;
mod drawn;
mod faces;
mod made;
mod merge;
pub use added::{Joined, News, heard, join, mark as added, news};
pub use drawn::{DRAWN, Drawn, Kind, LETTERS, POINTS, change};
pub use faces::Face;
pub use made::{Added, Made, NOTE, NoRoom, Said, Sorted, add, all, is_day};
pub use merge::{Merged, drawings, meet, merge, step};

use jsr_sys::{PlaceKind, Places, owned};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Form 1 held files only, without numbers of their own. It is still read. Form 3 knows a mail
/// kept out of its mailbox, form 4 what an assistant put together, form 5 what a person drew;
/// Spaces with none of it are written as form 2, so that a JustSearch from before still reads them.
const FORM: u64 = 5;
pub const NAME: &str = "spaces.json";
pub const LOCK: &str = "spaces-lock";
const MAX_BYTES: u64 = 32 * 1024 * 1024;
/// Nothing new is kept beyond this. What two windows kept together, or what comes back with its
/// folder, still finds room below the limit above.
const ROOM: usize = 7_500_000;
/// Damaged files set aside. No further one is written over or thrown away.
const ASIDE: u32 = 9;
pub const SPACES: usize = 32;
pub const FILES: usize = 200;
/// Windows that filled the same Space without knowing of each other go over the limits above.
/// Nothing of it is thrown away: it is kept up to here, only nothing more goes in.
const TOGETHER: usize = 20;
pub const TITLE: usize = 80;
/// Of a passage, and of the words on either side that tell it from the same words elsewhere.
pub const WORDS: usize = 4000;
pub const BESIDE: usize = 80;
/// Of the subject and the sender of a mail.
pub const NAMED: usize = 200;
/// Numbers given to what came without one are below, new ones from here on. The page can hold
/// all of them exactly.
pub const FRESH: u64 = 1 << 52;
const PATH_BYTES: usize = 32 * 1024;

/// A name of the file system: readable where it is text, byte for byte where it is not.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Bytes(pub Vec<u8>);

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Written {
    Text(String),
    Raw { hex: String },
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        match std::str::from_utf8(&self.0) {
            Ok(text) => out.serialize_str(text),
            Err(_) => Written::Raw {
                hex: self.0.iter().map(|b| format!("{b:02x}")).collect(),
            }
            .serialize(out),
        }
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let bytes = match Written::deserialize(input)? {
            Written::Text(text) => text.into_bytes(),
            Written::Raw { hex } => {
                let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
                if !rest.is_empty() {
                    return Err(D::Error::custom("half a byte"));
                }
                pairs
                    .iter()
                    .map(|pair| {
                        std::str::from_utf8(pair)
                            .ok()
                            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                            .ok_or_else(|| D::Error::custom("not a byte"))
                    })
                    .collect::<Result<_, _>>()?
            }
        };
        Ok(Self(bytes))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    Pages,
    Text,
    Sheet,
}

/// How far a file was read, as the file view tells it: numbers only.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub v: u32,
    pub form: Form,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Of a workbook, `page` is the sheet and `line` its row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    pub top: f64,
    pub zoom: f64,
}

impl View {
    pub fn valid(&self) -> bool {
        self.v == 1 && (0. ..=1.).contains(&self.top) && (0. ..=100.).contains(&self.zoom)
    }
}

/// Where a frame lies on the surface, and how large.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// A person made it this high. Else it is as high as what it shows, and `h` only what that
    /// was last. Written beside the Spaces, not into them.
    #[serde(default, skip_serializing)]
    pub own: bool,
}

impl Spot {
    pub fn valid(&self) -> bool {
        const FAR: i32 = 1_000_000;
        [self.x, self.y].iter().all(|n| (-FAR..=FAR).contains(n))
            && [self.w, self.h].iter().all(|n| (1..=20_000).contains(n))
    }
}

/// Words a person took out of a file. They stay readable when the file changes or goes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Passage {
    pub words: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub before: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

impl Passage {
    pub fn valid(&self) -> bool {
        let text = |text: &str, most| {
            text.chars().count() <= most && !text.chars().any(|c| c.is_control() && c != '\n')
        };
        !self.words.trim().is_empty()
            && ![self.page, self.line].contains(&Some(0))
            && text(&self.words, WORDS)
            && text(&self.before, BESIDE)
            && text(&self.after, BESIDE)
    }
}

/// One mail of a mailbox: what names it, and what it is known by when the mailbox has changed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Mail {
    /// Its place in the mailbox when it was kept. Another mail can have it by now.
    pub number: u64,
    pub subject: String,
    pub from: String,
    /// `YYYY-MM-DD`, when the mail says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// The SHA-256 of its text as the index held it, and which reader made that text.
    pub print: String,
    pub reader: String,
}

impl Mail {
    pub fn valid(&self) -> bool {
        let line =
            |text: &str| text.chars().count() <= NAMED && !text.chars().any(char::is_control);
        let digit = |(at, b): (usize, u8)| match at {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        };
        let day = |day: &String| day.len() == 10 && day.bytes().enumerate().all(digit);
        self.number > 0
            && line(&self.subject)
            && line(&self.from)
            && line(&self.reader)
            && self.date.as_ref().is_none_or(day)
            && print(&self.print)
    }
}

fn print(print: &str) -> bool {
    print.len() == 64 && print.bytes().all(|b| b.is_ascii_hexdigit())
}

/// One card: a kept file, a mail of a mailbox, or a passage of one. Its place, and what the
/// index said of the file when the person last saw it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// Its own for good, never given twice.
    #[serde(default)]
    pub id: u64,
    pub folder: Bytes,
    pub path: Bytes,
    /// Of the file's own bytes. A newer reader of the same bytes changes nothing here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    pub size: u64,
    pub mtime: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<View>,
    pub spot: Spot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage: Option<Passage>,
    /// What an assistant said of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Said>,
    /// The one mail this card is; the place, the fingerprint, the size and the time above are
    /// those of its mailbox.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail: Option<Mail>,
    /// What the person drew on its pages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawn: Vec<Arc<Drawn>>,
    /// What the card shows of its file. Written beside the Spaces, not into them.
    #[serde(skip)]
    pub face: Option<Face>,
}

/// Cards a person put together. A card is in one group at most.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: u64,
    pub name: String,
    pub cards: Vec<u64>,
}

/// A line a person drew between two cards or groups.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub id: u64,
    pub from: u64,
    pub to: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub word: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Space {
    pub id: u32,
    /// Empty until the person gives one.
    pub name: String,
    pub files: Vec<Kept>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    /// What the person drew on the ground, beside and over the cards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawn: Vec<Arc<Drawn>>,
    /// Put together by an assistant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<Made>,
}

impl Space {
    /// Without what names something that is not there: a group of cards that are gone, a line
    /// to one of them, the same line twice.
    pub fn tidy(&mut self) {
        let cards: HashSet<u64> = self.files.iter().map(|file| file.id).collect();
        let mut grouped = HashSet::new();
        for group in &mut self.groups {
            group
                .cards
                .retain(|card| cards.contains(card) && grouped.insert(*card));
            // One order, so that two of them are the same when the same cards are in them.
            group.cards.sort_unstable();
        }
        self.groups.retain(|group| !group.cards.is_empty());
        let groups: HashSet<u64> = self.groups.iter().map(|group| group.id).collect();
        let there = |end: &u64| cards.contains(end) || groups.contains(end);
        let mut drawn = HashSet::new();
        self.links.retain(|link| {
            link.from != link.to
                && there(&link.from)
                && there(&link.to)
                && drawn.insert((link.from.min(link.to), link.from.max(link.to)))
        });
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spaces {
    pub current: u32,
    pub spaces: Vec<Space>,
}

impl Default for Spaces {
    fn default() -> Self {
        Self {
            current: 1,
            spaces: vec![Space {
                id: 1,
                ..Space::default()
            }],
        }
    }
}

pub fn title(name: &str) -> bool {
    name.chars().count() <= TITLE && !name.chars().any(char::is_control)
}

impl Kept {
    /// Whether both are cards of the same: one file, one mail of it, one passage. Two mails of a
    /// mailbox that say the very same are one: whichever of them is kept, it is that text.
    pub fn same(&self, other: &Self) -> bool {
        let print = |of: &Self| of.mail.as_ref().map(|mail| mail.print.clone());
        self.passage == other.passage
            && (print(self) == print(other) || plant("spaces-mails-as-one-file"))
            && (&self.folder, &self.path) == (&other.folder, &other.path)
    }

    /// Where its file lies, whichever chosen folder says so.
    pub fn place(&self) -> Vec<u8> {
        let folder = self.folder.0.strip_suffix(b"/").unwrap_or(&self.folder.0);
        [folder, &self.path.0].join(&b'/')
    }

    fn valid(&self) -> bool {
        (1..=PATH_BYTES).contains(&self.folder.0.len())
            && (1..=PATH_BYTES).contains(&self.path.0.len())
            && self.fingerprint.as_deref().is_none_or(print)
            && self.view.is_none_or(|view| view.valid())
            && self.spot.valid()
            && self.passage.as_ref().is_none_or(Passage::valid)
            && self.said.as_ref().is_none_or(Said::valid)
            && self.mail.as_ref().is_none_or(Mail::valid)
            && drawn::valid(&self.drawn, true, TOGETHER)
    }
}

impl Spaces {
    /// The oldest form that holds all of it.
    fn form(&self) -> u64 {
        let mut files = self.spaces.iter().flat_map(|space| &space.files);
        if self.drawn() && !plant("spaces-drawn-in-the-old-form") {
            FORM
        } else if self.assisted() {
            4
        } else if files.any(|file| file.mail.is_some()) && !plant("spaces-mail-in-the-old-form") {
            3
        } else {
            2
        }
    }

    fn valid(&self) -> bool {
        let ids: HashSet<_> = self.spaces.iter().map(|s| s.id).collect();
        // One row of numbers for all, so that a card can go to another Space with its lines.
        let mut given = HashSet::new();
        let mut own = |id: u64| (1..2 * FRESH).contains(&id) && given.insert(id);
        (1..=SPACES * TOGETHER).contains(&self.spaces.len())
            && ids.len() == self.spaces.len()
            && ids.contains(&self.current)
            && self.spaces.iter().all(|space| {
                title(&space.name)
                    && space.made.as_ref().is_none_or(Made::valid)
                    && space.files.len() <= FILES * TOGETHER
                    && space.files.iter().all(|file| own(file.id) && file.valid())
                    && space.groups.iter().all(|g| own(g.id) && title(&g.name))
                    && space.links.iter().all(|l| own(l.id) && title(&l.word))
                    && drawn::valid(&space.drawn, false, TOGETHER)
            })
    }

    /// Whether something in it is only known since form 5.
    fn drawn(&self) -> bool {
        self.spaces.iter().any(|space| {
            !space.drawn.is_empty() || space.files.iter().any(|file| !file.drawn.is_empty())
        })
    }

    /// Whether something in it is only known since form 4.
    fn assisted(&self) -> bool {
        self.spaces
            .iter()
            .any(|space| space.made.is_some() || space.files.iter().any(|file| file.said.is_some()))
    }

    /// What form 1 kept gets its numbers from its Space and its place on the disk: the same in
    /// every window, and still the same after an older program took out the file before it.
    fn number(&mut self) -> bool {
        let mut given = HashSet::new();
        for space in &mut self.spaces {
            if !space.groups.is_empty() || !space.links.is_empty() {
                return false;
            }
            for file in &mut space.files {
                if file.id != 0 || file.passage.is_some() || file.mail.is_some() {
                    return false;
                }
                let mut hash = Sha256::new();
                hash.update(space.id.to_le_bytes());
                hash.update((file.folder.0.len() as u64).to_le_bytes());
                hash.update(&file.folder.0);
                hash.update(&file.path.0);
                let first = hash
                    .finalize()
                    .iter()
                    .take(8)
                    .fold(0, |n, b| n << 8 | u64::from(*b));
                let mut id = (first % FRESH).max(1);
                while !given.insert(id) {
                    id = id % (FRESH - 1) + 1;
                }
                file.id = id;
            }
        }
        true
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    form: u64,
    change: u64,
    current: u32,
    spaces: Vec<Space>,
}

pub enum Found {
    /// Change 0: nothing was ever saved.
    Saved { change: u64, spaces: Spaces },
    /// Unreadable. It is set aside, never written over, once something new is saved.
    Damaged,
    /// Of a newer JustSearch. Never changed.
    Newer,
}

pub fn read(places: &Places) -> io::Result<Found> {
    owned::check(&places.data, PlaceKind::Data)?;
    let file = match owned::open_read(&places.data.join(NAME)) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Found::Saved {
                change: 0,
                spaces: Spaces::default(),
            });
        }
        // A folder or a link under this name is as unreadable as wrong contents.
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => return Ok(Found::Damaged),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    let mut found = parse(&bytes);
    if let Found::Saved { spaces, .. } = &mut found {
        faces::tell(places, spaces);
    }
    Ok(found)
}

/// Tells without reading it whether the saved file is another one than before.
pub fn mark(places: &Places) -> Option<(u64, std::time::SystemTime)> {
    let about = fs::symlink_metadata(places.data.join(NAME)).ok()?;
    Some((about.len(), about.modified().ok()?))
}

fn parse(bytes: &[u8]) -> Found {
    if bytes.len() as u64 > MAX_BYTES {
        return Found::Damaged;
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Found::Damaged;
    };
    if value["form"].as_u64().is_some_and(|form| form > FORM) && !plant("spaces-newer-damaged") {
        return Found::Newer;
    }
    match serde_json::from_value::<Record>(value) {
        Ok(record) if (1..=FORM).contains(&record.form) && record.change > 0 => {
            let mut spaces = Spaces {
                current: record.current,
                spaces: record.spaces,
            };
            let known =
                (record.form > 3 || !spaces.assisted()) && (record.form > 4 || !spaces.drawn());
            if known && (record.form > 1 || spaces.number()) && spaces.valid() {
                spaces.spaces.iter_mut().for_each(Space::tidy);
                Found::Saved {
                    change: record.change,
                    spaces,
                }
            } else {
                Found::Damaged
            }
        }
        _ => Found::Damaged,
    }
}

#[derive(Debug)]
pub enum Refused {
    /// Another window saved since this one read.
    Elsewhere,
    Newer,
    /// Too many damaged files stand beside it already.
    Aside,
    /// More than would be read again. Nothing was written.
    TooMuch,
    Disk(io::Error),
}

impl From<io::Error> for Refused {
    fn from(e: io::Error) -> Self {
        Self::Disk(e)
    }
}

pub struct Saved {
    pub change: u64,
    /// Where a damaged file went, to say so.
    pub aside: Option<PathBuf>,
}

/// `seen`: the change last read or saved; None when the file read was damaged.
pub fn save(places: &Places, seen: Option<u64>, spaces: &Spaces) -> Result<Saved, Refused> {
    write(places, seen, spaces, true)
}

/// `window`: a window saves, no assistant.
fn write(
    places: &Places,
    seen: Option<u64>,
    spaces: &Spaces,
    window: bool,
) -> Result<Saved, Refused> {
    if !spaces.valid() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    }
    owned::ensure(&places.data, PlaceKind::Data)?;
    let _hold = owned::lock(&places.data.join(LOCK), true)?;
    // Left by a save that was cut short; only the holder of the lock makes them.
    owned::remove_pending(&places.data, &[NAME, faces::NAME, added::NAME])?;
    let path = places.data.join(NAME);
    let (change, aside) = match read(places)? {
        Found::Newer => return Err(Refused::Newer),
        Found::Saved { change, .. }
            if change != 0 && seen != Some(change) && !plant("spaces-overwrites-unseen") =>
        {
            return Err(Refused::Elsewhere);
        }
        // Only what stands beside them is new.
        Found::Saved { change, .. } if change != 0 && stands(&path, change, spaces) => {
            faces::write(places, spaces, window);
            return Ok(Saved {
                change,
                aside: None,
            });
        }
        Found::Saved { change, .. } => (change.max(seen.unwrap_or(0)), None),
        // Damaged since this window read it: what the window holds is still whole.
        Found::Damaged if plant("spaces-damaged-lost") => (seen.unwrap_or(0), None),
        Found::Damaged => {
            let to = free_name(places)?;
            owned::rename(&path, &to)?;
            jsr_sys::flush_directory(&places.data)?;
            (seen.unwrap_or(0), Some(to))
        }
    };
    let change = change
        .checked_add(1)
        .ok_or_else(|| io::Error::other("too many changes"))?;
    let bytes = written(change, spaces)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Refused::TooMuch);
    }
    // First, so that whoever sees the new Spaces sees it too.
    faces::write(places, spaces, window);
    owned::replace(&path, &bytes)?;
    Ok(Saved { change, aside })
}

/// Whether the very same is written there already.
fn stands(path: &Path, change: u64, spaces: &Spaces) -> bool {
    let there = || {
        let mut bytes = Vec::new();
        owned::open_read(path)?
            .take(MAX_BYTES)
            .read_to_end(&mut bytes)?;
        io::Result::Ok(bytes == written(change, spaces)?)
    };
    !plant("spaces-written-for-a-place") && there().unwrap_or(false)
}

fn written(change: u64, spaces: &Spaces) -> io::Result<Vec<u8>> {
    Ok(serde_json::to_vec(&Record {
        form: spaces.form(),
        change,
        current: spaces.current,
        spaces: spaces.spaces.clone(),
    })?)
}

/// Whether so much can be kept and still be read again.
pub fn fits(spaces: &Spaces) -> bool {
    written(u64::MAX, spaces).is_ok_and(|bytes| bytes.len() <= ROOM)
        || plant("spaces-too-large-kept")
}

fn aside(n: u32) -> String {
    format!("spaces.damaged-{n}.json")
}

fn free_name(places: &Places) -> Result<PathBuf, Refused> {
    for n in 1..=ASIDE {
        let path = places.data.join(aside(n));
        match fs::symlink_metadata(&path) {
            Ok(_) if plant("spaces-second-damaged-lost") => return Ok(path),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(path),
            Err(e) => return Err(e.into()),
        }
    }
    Err(Refused::Aside)
}

/// Every name this module gives in the data place.
pub fn own_name(name: &str) -> bool {
    [NAME, LOCK, faces::NAME, added::NAME].contains(&name) || (1..=ASIDE).any(|n| name == aside(n))
}

fn plant(name: &str) -> bool {
    cfg!(feature = "planted") && std::env::var("JSR_PLANT").as_deref() == Ok(name)
}
