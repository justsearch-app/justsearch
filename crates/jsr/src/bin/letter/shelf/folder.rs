//! A Space as a folder of copies, to give to somebody who has no JustSearch: its groups as
//! folders, its files in the order of their days, each mail as a file of its own, and a page that
//! says what is what. The files themselves are only read. The page of the window names the Space;
//! where the folder goes the person says in the system's own dialog, and the page never hears it.
mod names;
mod overview;

use super::{File, Looked, Out, Shelf, State, admitted, on_disk, patiently};
use crate::identity::Item;
use jsr_api::{Mine, personal::guide::Guide};
use jsr_settings::spaces::{Bytes, Drawn, Group, Kept, Kind, is_day};
use jsr_sys::{owned, window::Original};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

/// The page beside the files, under a name in the language of the window.
fn overview() -> &'static str {
    if crate::view::german() {
        "Übersicht.html"
    } else {
        "Overview.html"
    }
}
/// So much is copied before it is asked whether the person still wants it.
const PIECE: usize = 1 << 20;
/// So much is on the drive for certain before more is written: how far it is stays true, and a
/// stop does not wait for minutes of writing.
const SETTLED: u64 = 32 << 20;
/// A mail longer than this comes as its text.
const MAIL: u64 = 200 << 20;
/// What a mail counts beside the files, for how far it is.
const LETTER: u64 = 1 << 16;
/// So many mails of its day are asked whether they are the one of the card.
const ASKED: usize = 400;
const OFTEN: Duration = Duration::from_millis(250);
/// The closed window waits so long for the piece that is being written.
const LAST: Duration = Duration::from_secs(2);
const CUT: &str =
    "The window was closed before the folder was saved. Only some of the files are in it.";
const NONE: &str = "The window was closed before the folder was saved. Nothing was saved.";

/// What the page asks for.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Ask {
    Save {
        space: u32,
    },
    Stop,
    /// The folder saved last, in the file manager.
    Show,
}

/// Why a file did not come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Gone,
    Away,
    /// It is written while it is copied.
    Changing,
    /// The drive it goes to is full.
    Full,
    /// The drive it goes to takes no file of this size.
    Large,
    /// The place it goes to is not there any more.
    Lost,
    Failed,
    LeftOut,
    Stopped,
}

impl Why {
    fn label(self) -> &'static str {
        match self {
            Self::Gone => "gone",
            Self::Away => "away",
            Self::Changing => "changing",
            Self::Full => "full",
            Self::Large => "large",
            Self::Lost => "lost",
            Self::Failed => "failed",
            Self::LeftOut => "left-out",
            Self::Stopped => "stopped",
        }
    }

    /// Of writing the copy, not of reading the file.
    fn writing(e: &io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Full,
            io::ErrorKind::FileTooLarge => Self::Large,
            _ => Self::Lost,
        }
    }

    /// Nothing after it can come either.
    fn ends(self) -> bool {
        matches!(self, Self::Full | Self::Lost | Self::Stopped)
    }
}

impl From<State> for Why {
    fn from(state: State) -> Self {
        match state {
            State::Gone => Self::Gone,
            State::Away => Self::Away,
            State::LeftOut => Self::LeftOut,
            _ => Self::Failed,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Became {
    Waiting,
    /// In the folder, by this place in it.
    Here(String),
    Missing(Why),
    LeftOut,
}

enum What {
    File,
    /// Its subject, and which one it is.
    Mail(jsr_settings::spaces::Mail),
    Passage {
        words: String,
        page: Option<u32>,
    },
}

/// A card as it goes into the folder.
struct Card {
    kept: Kept,
    /// What the look found, for the text of a mail and the reading its number is of.
    found: Looked,
    what: What,
    day: Option<String>,
    called: String,
    /// The name of a mail that is a file of its own already.
    letter: Option<String>,
    notes: Vec<String>,
    became: Became,
}

struct Part {
    heading: Option<String>,
    cards: Vec<Card>,
}

/// A Space as it is when the person asks.
struct Gathered {
    name: String,
    files: Vec<File>,
    groups: Vec<Group>,
    ground: Vec<Arc<Drawn>>,
}

struct Plan {
    name: String,
    parts: Vec<Part>,
    ground: Vec<String>,
    /// Files, each once: of one left out of Search not even the name is told.
    left_out: usize,
}

type Spot = (i32, i32, i32);

/// The order in which things that lie on the ground are read, as the page reads them
/// (workspace.js): in rows, each from left to right.
fn read<T>(mut list: Vec<(Spot, T)>) -> Vec<T> {
    list.sort_by_key(|((_, y, _), _)| *y);
    let mut out = Vec::new();
    while let Some(&((_, top, high), _)) = list.first() {
        let row = |&((_, y, h), _): &(Spot, T)| y == top || y < top.saturating_add(high.min(h) / 2);
        let (mut row, rest): (Vec<_>, Vec<_>) = list.into_iter().partition(row);
        row.sort_by_key(|((x, ..), _)| *x);
        out.extend(row.into_iter().map(|(_, one)| one));
        list = rest;
    }
    out
}

/// What was typed there, from above to below.
fn typed(drawn: &[Arc<Drawn>]) -> impl Iterator<Item = &Arc<Drawn>> {
    let mut all: Vec<_> = drawn.iter().filter(|one| one.kind == Kind::Text).collect();
    all.sort_by_key(|one| (one.page, one.at.get(1).copied(), one.at.first().copied()));
    all.into_iter()
}

/// What a card says beside its file, for a copy of it in words.
pub(super) struct Beside {
    /// "6 June 2024", in the language of the window. That of a mail stands in the mail itself.
    pub day: Option<String>,
    pub notes: Vec<String>,
}

pub(super) fn beside(file: &File, found: &Looked) -> Beside {
    let card = Card::of(file.clone(), found.clone());
    let own = matches!(card.what, What::File);
    let day = card.day.filter(|_| own);
    Beside {
        day: day.map(|day| overview::day(&day, crate::view::german())),
        notes: card.notes,
    }
}

/// Groups in the order they are read: months by their time and before the others.
pub(super) fn by_time(heading: Option<&str>) -> (bool, Option<String>) {
    let time = heading.and_then(names::stretch);
    (time.is_none(), time)
}

impl Card {
    fn of(file: File, found: Looked) -> Self {
        let place = found.item.as_ref().or(file.item.as_ref());
        let place = place.and_then(|item| item.describe().ok());
        let name = place.as_ref().and_then(|place| place["name"].as_str());
        let name = name.unwrap_or_default().to_owned();
        let now = found.now.as_ref();
        let about = now
            .map(|now| &now.about)
            .or(found.old.as_ref().map(|(about, _)| about))
            .or(file.last.as_ref());
        let letter = about.and_then(|about| about.mail.as_ref());
        let sent = letter.and_then(|letter| letter.date.clone());
        let subject = letter.map(|letter| letter.subject.clone());
        let subject = subject.filter(|subject| !subject.trim().is_empty());
        let mail = file.kept.mail.clone();
        let mail = mail.or_else(|| Some(now?.mail.as_ref()?.mail.clone()));
        let said = file.kept.said.as_ref();
        let day = said.and_then(|said| said.day.clone());
        let day = day.or_else(|| mail.as_ref()?.date.clone()).or(sent);
        let mut notes: Vec<_> = (said.map(|said| said.note.clone()).into_iter())
            .filter(|note| !note.trim().is_empty())
            .collect();
        notes.extend(typed(&file.kept.drawn).map(|one| match one.page {
            Some(page) if crate::view::german() => format!("Seite {page}: {}", one.text),
            Some(page) => format!("Page {page}: {}", one.text),
            None => one.text.clone(),
        }));
        let mut letter = None;
        let (what, called) = if let Some(passage) = &file.kept.passage {
            let words = passage.words.clone();
            let page = passage.page;
            (What::Passage { words, page }, name)
        } else if let Some(mail) = mail {
            let subject = match &*mail.subject {
                "" => crate::view::told("(no subject)"),
                subject => subject.to_owned(),
            };
            (What::Mail(mail), subject)
        } else if file.wish.is_some() {
            // Never its mailbox in place of it.
            (What::File, crate::view::told("This mail"))
        } else {
            // A mail saved as a file is called as its card is.
            let subject = subject.filter(|_| !jsr_engine::plant("folder-letter-by-its-file"));
            let end = Path::new(&name).extension().unwrap_or_default();
            letter = subject.map(|subject| (subject, end.to_string_lossy().into_owned()));
            (
                What::File,
                letter
                    .as_ref()
                    .map_or(name.clone(), |(subject, _)| subject.clone()),
            )
        };
        // What its name says already is not said again.
        notes.retain(|note| !called.starts_with(&**note));
        let became = match found.state {
            State::LeftOut if !jsr_engine::plant("folder-tells-what-is-left-out") => {
                Became::LeftOut
            }
            _ if place.is_none() => Became::LeftOut,
            // The choice of folders could not be read: nothing is known to be allowed.
            _ if found.item.is_none() => Became::Missing(Why::Failed),
            State::Gone | State::Away => Became::Missing(found.state.into()),
            _ => Became::Waiting,
        };
        Self {
            day: day.filter(|day| is_day(day)),
            kept: file.kept,
            found,
            what,
            called,
            letter: letter.map(|(subject, end)| format!("{subject}.{end}")),
            notes,
            became,
        }
    }

    fn passage(&self) -> bool {
        matches!(self.what, What::Passage { .. })
    }

    /// The same thing to copy.
    fn same(&self, other: &Self) -> bool {
        let mail = |card: &Self| match &card.what {
            What::Mail(mail) => Some(mail.print.clone()),
            _ => None,
        };
        (&self.kept.folder, &self.kept.path, mail(self))
            == (&other.kept.folder, &other.kept.path, mail(other))
    }
}

/// By the days the cards name, those without one after them as they lie; a passage stands below
/// its file.
fn in_order(cards: Vec<(Spot, Card)>) -> Vec<Card> {
    let cards = read(cards);
    let file = |card: &Card| (card.kept.folder.clone(), card.kept.path.clone());
    let files: Vec<_> = cards
        .iter()
        .filter(|card| !card.passage())
        .map(file)
        .collect();
    let (passages, mut cards): (Vec<_>, Vec<_>) =
        (cards.into_iter()).partition(|card| card.passage() && files.contains(&file(card)));
    if !jsr_engine::plant("folder-order-as-it-lies") {
        cards.sort_by(|a, b| (a.day.is_none(), &a.day).cmp(&(b.day.is_none(), &b.day)));
    }
    let mut at = 0;
    for passage in passages {
        let same = |card: &Card| file(card) == file(&passage);
        if let Some(last) = cards.iter().rposition(same) {
            at = last + 1;
        }
        cards.insert(at.min(cards.len()), passage);
    }
    cards
}

impl Plan {
    fn of(gathered: Gathered, mut look: impl FnMut(&File) -> Looked) -> Self {
        let Gathered {
            name,
            files,
            groups,
            ground,
        } = gathered;
        let spot = |file: &File| (file.kept.spot.x, file.kept.spot.y, file.kept.spot.h.max(1));
        let mut hidden: Vec<(Bytes, Bytes)> = Vec::new();
        let mut loose = Vec::new();
        let mut of: Vec<Vec<(Spot, Card)>> = groups.iter().map(|_| Vec::new()).collect();
        for file in files {
            let found = look(&file);
            let (at, id) = (spot(&file), file.kept.id);
            let card = Card::of(file, found);
            if card.became == Became::LeftOut {
                let file = (card.kept.folder.clone(), card.kept.path.clone());
                if !hidden.contains(&file) {
                    hidden.push(file);
                }
                continue;
            }
            let group = groups.iter().position(|group| group.cards.contains(&id));
            match group.and_then(|group| of.get_mut(group)) {
                Some(cards) => cards.push((at, card)),
                None => loose.push((at, card)),
            }
        }
        let mut parts = Vec::new();
        for (group, cards) in groups.into_iter().zip(of) {
            let top = |pick: fn(&Spot) -> i32| cards.iter().map(|(spot, _)| pick(spot)).min();
            // Of a group whose files are all left out not even the name is told.
            let (Some(x), Some(y), Some(high)) = (top(|s| s.0), top(|s| s.1), top(|s| s.2)) else {
                continue;
            };
            let heading = Some(group.name).filter(|name| !name.trim().is_empty());
            let heading = Some(heading.unwrap_or_else(|| crate::view::told("Group")));
            let cards = in_order(cards);
            parts.push(((x, y, high), Part { heading, cards }));
        }
        let mut parts = read(parts);
        // Months are read in the order of their time, wherever they lie, and before the others.
        if !jsr_engine::plant("folder-months-as-they-lie") {
            parts.sort_by_cached_key(|part| by_time(part.heading.as_deref()));
        }
        if !loose.is_empty() {
            let cards = in_order(loose);
            parts.insert(
                0,
                Part {
                    heading: None,
                    cards,
                },
            );
        }
        Self {
            name: match name.trim() {
                "" => "Space".into(),
                name => name.to_owned(),
            },
            parts,
            ground: typed(&ground).map(|one| one.text.clone()).collect(),
            left_out: hidden.len(),
        }
    }

    fn cards(&mut self) -> impl Iterator<Item = &mut Card> {
        self.parts.iter_mut().flat_map(|part| &mut part.cards)
    }
}

/// The mailbox read last: a Space often holds many mails of one.
struct Mailbox {
    path: PathBuf,
    size: u64,
    changed: i128,
    mails: jsr_extract::MailFile,
}

/// Where a file lies now and how long it is, asked anew each time.
type There<'a> = dyn Fn(&Kept) -> Result<(PathBuf, (u64, i128)), Why> + 'a;

/// One folder being saved.
struct Work<'a> {
    there: &'a There<'a>,
    /// The words of a mail as they were read.
    said: &'a dyn Fn(&Looked) -> Option<String>,
    stop: &'a AtomicBool,
    /// Of all there is to copy, what is done.
    told: &'a mut dyn FnMut(u64, u64),
    /// Bytes that may still be written. Only a test has fewer than there is room for.
    room: u64,
    done: u64,
    all: u64,
    mailbox: Option<Mailbox>,
}

/// What came of it.
struct Saved {
    /// None when nothing is left of it.
    folder: Option<PathBuf>,
    count: usize,
    of: usize,
    stopped: bool,
    missing: Vec<(Why, String)>,
    left_out: usize,
}

impl Work<'_> {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire) && !jsr_engine::plant("folder-does-not-stop")
    }

    fn write(&mut self, copy: &mut owned::Beside, bytes: &[u8]) -> Result<(), Why> {
        let room = self.room.checked_sub(bytes.len() as u64);
        self.room = room.ok_or(Why::Full)?;
        copy.write(bytes).map_err(|e| Why::writing(&e))
    }

    fn begin(&self, folder: &Path) -> Result<owned::Beside, Why> {
        owned::Beside::begin(folder).map_err(|e| Why::writing(&e))
    }

    /// The bytes of this file, beside the name it will have.
    fn copy(&mut self, from: &Path, folder: &Path) -> Result<(owned::Beside, SystemTime), Why> {
        let unread = |_: io::Error| Why::Failed;
        let from = match jsr_engine::plant("folder-follows-links") {
            true => from.canonicalize().map_err(unread)?,
            false => from.to_owned(),
        };
        let original = match Original::at(from) {
            Ok(original) => original,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Why::Gone),
            Err(_) => return Err(Why::Failed),
        };
        let mut reader = original.reader().map_err(unread)?;
        let changed = reader
            .metadata()
            .and_then(|meta| meta.modified())
            .map_err(unread)?;
        let mut copy = self.begin(folder)?;
        let mut piece = vec![0; PIECE];
        let (mut length, mut settled) = (0, 0);
        loop {
            if self.stopped() {
                return Err(Why::Stopped);
            }
            let n = match reader.read(&mut piece) {
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) if original.confirm().is_err() => return Err(Why::Changing),
                Err(_) => return Err(Why::Failed),
            };
            if n == 0 {
                break;
            }
            if let Err(why) = self.write(&mut copy, &piece[..n]) {
                if jsr_engine::plant("folder-keeps-half-a-file") {
                    return Ok((copy, changed));
                }
                return Err(why);
            }
            length += n as u64;
            if length > original.length {
                // It grows as fast as it is read.
                return Err(Why::Changing);
            }
            if length - settled >= SETTLED {
                settled = length;
                copy.settle().map_err(|e| Why::writing(&e))?;
            }
            self.done += n as u64;
            (self.told)(self.done, self.all);
        }
        let whole = length == original.length && original.confirm().is_ok();
        if !whole && !jsr_engine::plant("folder-takes-what-changed") {
            return Err(Why::Changing);
        }
        Ok((copy, changed))
    }

    /// The bytes of the mail in its mailbox as it is now, only if it is certainly that one.
    fn letter(&mut self, card: &Card) -> Option<Vec<u8>> {
        let What::Mail(mail) = &card.what else {
            return None;
        };
        let now = card.found.now.as_ref()?;
        let stand = now.mail.as_ref()?;
        if now.kind != "mbox" {
            return None;
        }
        let (path, _) = (self.there)(&card.kept).ok()?;
        let original = Original::at(path.clone()).ok()?;
        let mut file = original.reader().ok()?;
        let held = file.metadata().ok()?;
        let (size, changed) = (held.len(), jsr_sys::nanos(held.modified().ok()?));
        let known = self.mailbox.as_ref().is_some_and(|known| {
            (&known.path, known.size, known.changed) == (&path, size, changed)
        });
        if !known {
            let stop = self.stop;
            let mails =
                jsr_extract::MailFile::open(&mut file, || !stop.load(Ordering::Acquire)).ok()?;
            self.mailbox = Some(Mailbox {
                path,
                size,
                changed,
                mails,
            });
        }
        let mails = &self.mailbox.as_ref()?.mails;
        // The number is that of the reading. Mails come and go in a mailbox: then only the one
        // that says the same is it.
        let number = stand.mail.number;
        let same = (size, changed) == (now.size, i128::from(now.mtime));
        let number = if same || jsr_engine::plant("folder-mail-by-its-old-number") {
            number
        } else {
            let limits = jsr_extract::Limits::default();
            let mut is = |number: u64| {
                let text = mails.reading(&mut file, number, &limits)?;
                (print(&text) == stand.mail.print).then_some(number)
            };
            is(number).or_else(|| {
                let day = mails.on(mail.date.as_deref()).take(ASKED);
                day.take_while(|_| !self.stop.load(Ordering::Acquire))
                    .find_map(is)
            })?
        };
        let bytes = mails.mail(&mut file, number, MAIL).ok()??;
        original.confirm().ok()?;
        Some(bytes)
    }

    /// The file for one card, not yet under its name, with that name and the time of the original.
    fn made(
        &mut self,
        card: &Card,
        folder: &Path,
    ) -> Result<(owned::Beside, String, Option<SystemTime>), Why> {
        let (path, _) = (self.there)(&card.kept)?;
        if !matches!(card.what, What::Mail(_)) || jsr_engine::plant("folder-mail-is-its-mailbox") {
            let (copy, changed) = self.copy(&path, folder)?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let changed = (!jsr_engine::plant("folder-copy-is-of-today")).then_some(changed);
            let name = card.letter.clone().unwrap_or_else(|| name.into_owned());
            return Ok((copy, name, changed));
        }
        // A dot in a subject begins no ending.
        let subject = &card.called;
        let (bytes, end) = match self.letter(card) {
            Some(bytes) => (bytes, "eml"),
            None if self.stopped() => return Err(Why::Stopped),
            None => {
                let text = (self.said)(&card.found).ok_or(Why::Gone)?;
                (super::copy::letter(subject, &text).into_bytes(), "txt")
            }
        };
        let mut copy = self.begin(folder)?;
        self.write(&mut copy, &bytes)?;
        self.done += LETTER;
        (self.told)(self.done, self.all);
        Ok((copy, format!("{subject}.{end}"), None))
    }

    /// Everything of the plan into a new folder in `into`.
    fn save(&mut self, plan: &mut Plan, into: &Path) -> io::Result<Saved> {
        let folder = make(into, &plan.name)?;
        let there = self.there;
        let mut of = 0;
        for card in plan
            .cards()
            .filter(|card| card.became == Became::Waiting && !card.passage())
        {
            of += 1;
            let mail = matches!(card.what, What::Mail(_));
            // One that is not there says so when its turn comes.
            let size = if mail {
                Some(LETTER)
            } else {
                there(&card.kept).ok().map(|(_, (size, _))| size)
            };
            self.all += size.unwrap_or_default();
        }
        let mut given = names::Given::with(overview());
        let mut folders = Vec::new();
        let (mut count, mut end) = (0, None::<Why>);
        for part in &mut plan.parts {
            // Its folder is made with the first file that is ready for it.
            let mut own: Option<(String, names::Given)> = None;
            for at in 0..part.cards.len() {
                let (before, rest) = part.cards.split_at_mut(at);
                let Some(card) = rest.first_mut() else { break };
                if card.became != Became::Waiting || card.passage() {
                    continue;
                }
                if let Some(same) = before
                    .iter()
                    .find(|other| !other.passage() && other.same(card))
                {
                    card.became = same.became.clone();
                    of -= 1;
                    continue;
                }
                if self.stopped() {
                    end = Some(Why::Stopped);
                }
                let made = match end {
                    Some(why) => Err(why),
                    None => self.made(card, &folder),
                };
                let placed = made.and_then(|(copy, name, changed)| {
                    let day = card.day.as_deref();
                    let put = |given: &mut names::Given, below: &str| {
                        let name = given.file(day, &name, &crate::view::told("File"));
                        let place = format!("{below}{name}");
                        copy.finish(&folder.join(&place), changed).map(|()| place)
                    };
                    let place = match (&part.heading, &mut own) {
                        (None, _) => put(&mut given, ""),
                        (Some(_), Some((below, own))) => put(own, below),
                        (Some(heading), none) => {
                            let heading = names::stretch(heading).unwrap_or(heading.clone());
                            let name = given.folder(&heading, &crate::view::told("Group"));
                            let made = folder.join(&name);
                            owned::make_folder(&made).and_then(|()| {
                                folders.push(made);
                                let (below, own) =
                                    none.insert((format!("{name}/"), names::Given::default()));
                                put(own, below)
                            })
                        }
                    };
                    place.map_err(|e| Why::writing(&e))
                });
                card.became = match placed {
                    Ok(place) => {
                        count += 1;
                        Became::Here(place)
                    }
                    Err(Why::LeftOut) => {
                        plan.left_out += 1;
                        of -= 1;
                        Became::LeftOut
                    }
                    Err(why) => {
                        if why.ends() {
                            end = Some(why);
                        }
                        Became::Missing(why)
                    }
                };
            }
        }
        self.passages(plan);
        let mut missing: Vec<_> = plan
            .cards()
            .filter(|card| !card.passage())
            .filter_map(|card| match card.became {
                Became::Missing(why) if why != Why::Stopped => Some((why, card.called.clone())),
                _ => None,
            })
            .collect();
        let words = !plan.ground.is_empty()
            || plan
                .cards()
                .any(|card| card.passage() && card.became != Became::LeftOut);
        let stopped = end == Some(Why::Stopped);
        let mut kept = count > 0 || words && !stopped;
        if kept {
            let page = overview::page(plan);
            let written = self.begin(&folder).and_then(|mut copy| {
                self.write(&mut copy, page.as_bytes())?;
                copy.finish(&folder.join(overview()), None)
                    .map_err(|e| Why::writing(&e))
            });
            if let Err(why) = written {
                missing.push((why, overview().into()));
                kept = count > 0;
            }
        }
        // Only what is empty goes, of what was made here.
        for made in folders.iter().rev().chain((!kept).then_some(&folder)) {
            let _ = owned::remove_empty_folder(made);
        }
        Ok(Saved {
            folder: kept.then_some(folder),
            count,
            of,
            stopped,
            missing,
            left_out: plan.left_out,
        })
    }

    /// A passage names its file, as a link where that is in the folder.
    fn passages(&self, plan: &mut Plan) {
        let mut places: HashMap<(Bytes, Bytes), String> = HashMap::new();
        for card in plan.cards() {
            if let (What::File, Became::Here(place)) = (&card.what, &card.became) {
                let file = (card.kept.folder.clone(), card.kept.path.clone());
                places.entry(file).or_insert_with(|| place.clone());
            }
        }
        for card in plan.cards().filter(|card| card.passage()) {
            let file = (card.kept.folder.clone(), card.kept.path.clone());
            card.became = match places.get(&file) {
                Some(place) => Became::Here(place.clone()),
                None if (self.there)(&card.kept).is_err_and(|why| why == Why::LeftOut) => {
                    Became::LeftOut
                }
                None => Became::Waiting,
            };
        }
    }
}

fn print(text: &str) -> String {
    use sha2::{Digest, Sha256};
    jsr_engine::hex(&Sha256::digest(text.trim().as_bytes()))
}

/// A new folder of this name in `into`, never one that is there.
fn make(into: &Path, name: &str) -> io::Result<PathBuf> {
    let name = names::folder(name, "Space");
    let mut number = 1;
    loop {
        let folder = into.join(match number {
            1 => name.clone(),
            n => format!("{name} ({n})"),
        });
        match owned::make_folder(&folder) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if jsr_engine::plant("folder-into-an-existing-one") {
                    return Ok(folder);
                }
                number += 1;
            }
            result => return result.map(|()| folder),
        }
    }
}

impl Saved {
    /// Stopped before anything was made.
    fn nothing() -> Self {
        Self {
            folder: None,
            count: 0,
            of: 0,
            stopped: true,
            missing: vec![],
            left_out: 0,
        }
    }

    fn told(&self, name: &str) -> Value {
        let folder = self.folder.as_ref().and_then(|folder| folder.file_name());
        let folder = folder.map(|name| name.to_string_lossy().into_owned());
        // Its name is that of the Space unless something had to be different.
        let other = folder.as_ref().filter(|folder| *folder != name);
        let missing: Vec<_> = self
            .missing
            .iter()
            .map(|(why, name)| (why.label(), name))
            .collect();
        json!({"kind":"space","folder":{"over":true,"kept":folder.is_some(),"as":other,"count":self.count,
            "of":self.of,"stopped":self.stopped,"missing":missing,"leftOut":self.left_out}})
    }
}

/// Where this file lies in the folders chosen now. Asked before each file is read: what was left
/// out since is not copied.
fn allowed(programs: &Path, kept: &Kept) -> Result<(Item, PathBuf), Why> {
    let mine = Mine::new(programs).map_err(|_| Why::Failed)?;
    let own = |own: &Guide| crate::guide::folder(mine.places(), *own) == kept.folder;
    let guide = Guide::ALL.into_iter().find(own);
    let mine = guide.map_or(mine.clone(), |guide| mine.guide(guide));
    let settings = mine.settings().map_err(|_| Why::Failed)?.settings;
    if settings.change.is_none() || !settings.has_own("folders") {
        return Err(Why::Failed);
    }
    admitted(kept, &settings).ok_or(Why::LeftOut)
}

#[derive(Default)]
struct Going {
    busy: bool,
    /// The window closes: nothing new begins.
    closing: bool,
    /// What closing cut off, in the words for it.
    cut: Option<&'static str>,
    /// The folder saved last.
    last: Option<PathBuf>,
}

#[derive(Default)]
struct Held {
    stop: AtomicBool,
    going: Mutex<Going>,
    over: Condvar,
}

/// The one folder this window saves at a time.
#[derive(Clone, Default)]
pub struct Saver(Arc<Held>);

/// It is over, also when the thread ended otherwise than it should.
struct Over(Saver);

impl Drop for Over {
    fn drop(&mut self) {
        self.0.going().busy = false;
        self.0.0.over.notify_all();
    }
}

fn refused(why: &str) -> Value {
    json!({"kind":"space","folder":{"refused":why}})
}

impl Saver {
    fn going(&self) -> MutexGuard<'_, Going> {
        self.0.going.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn busy(&self) -> bool {
        self.going().busy
    }

    pub fn stop(&self) {
        self.0.stop.store(true, Ordering::Release);
    }

    /// The window closes: what is being saved ends with the piece it is at.
    pub fn leave(&self) {
        self.going().closing = true;
        self.stop();
    }

    /// Waits for that end, and gives what there is to say of it.
    pub fn left(&self) -> Option<&'static str> {
        let going = self.going();
        let waited = self
            .0
            .over
            .wait_timeout_while(going, LAST, |going| going.busy);
        let (going, _) = waited.unwrap_or_else(|e| e.into_inner());
        // It hangs at a drive that does not answer: what is there is cut off as well.
        if going.busy { Some(CUT) } else { going.cut }
    }

    pub fn show(&self, out: &Out) {
        let (last, out) = (self.going().last.clone(), out.clone());
        // A file manager may take its time.
        let show = move || {
            let shown =
                last.is_some_and(|folder| jsr_sys::window::show_folder(&folder, || true).is_ok());
            if !shown {
                out(refused(
                    "The folder can’t be shown. It may have been moved.",
                ));
            }
        };
        let _ = thread::Builder::new()
            .name("letter-folder-show".into())
            .spawn(show);
    }

    /// The Space goes into a new folder in `into`, on a thread of its own.
    pub fn save(&self, shelf: &Shelf, programs: PathBuf, space: u32, into: PathBuf, out: &Out) {
        {
            let mut going = self.going();
            if going.busy || going.closing {
                return;
            }
            going.busy = true;
            going.cut = None;
            self.0.stop.store(false, Ordering::Release);
        }
        let over = Over(self.clone());
        let gathered = shelf.gathered(space);
        let words = out.clone();
        let work = move || {
            let out = words;
            let saver = &over.0;
            let told = saver.work(gathered, &programs, &into, &out);
            drop(over);
            out(told);
        };
        out(json!({"kind":"space","folder":{"on":0}}));
        if thread::Builder::new()
            .name("letter-folder".into())
            .spawn(work)
            .is_err()
        {
            out(refused("Saving didn’t work. Try again."));
        }
    }

    fn work(&self, gathered: Gathered, programs: &Path, into: &Path, out: &Out) -> Value {
        // Questions of its own: the shelf has the same drives open and would be told they are away.
        let silent = Arc::default();
        let mut opened = super::round::Opened::default();
        let mut plan = Plan::of(gathered, |file| {
            if self.0.stop.load(Ordering::Acquire) {
                return State::Waiting.into();
            }
            super::look(programs, file, &silent, &mut opened, Some(0))
        });
        let there = |kept: &Kept| {
            let (item, path) = allowed(programs, kept)?;
            let (root, probe) = (item.root.clone(), path.clone());
            let disk = patiently(&silent, &root, super::PATIENCE, move || {
                on_disk(&item, &probe)
            });
            Ok((path, disk.map_err(Why::from)?))
        };
        let (mut last, mut before) = (Instant::now(), 0);
        let mut told = |done: u64, all: u64| {
            let on = done
                .min(all)
                .saturating_mul(100)
                .checked_div(all)
                .unwrap_or_default();
            if on != before && last.elapsed() >= OFTEN {
                (last, before) = (Instant::now(), on);
                out(json!({"kind":"space","folder":{"on":on}}));
            }
        };
        let mut work = Work {
            there: &there,
            said: &|now| super::copy::said(programs, now),
            stop: &self.0.stop,
            told: &mut told,
            room: u64::MAX,
            done: 0,
            all: 0,
            mailbox: None,
        };
        if work.stopped() {
            let mut going = self.going();
            going.cut = going.closing.then_some(NONE);
            return Saved::nothing().told(&plan.name);
        }
        match work.save(&mut plan, into) {
            Ok(saved) => {
                let mut going = self.going();
                if saved.stopped && going.closing {
                    going.cut = Some(if saved.folder.is_some() { CUT } else { NONE });
                }
                going.last.clone_from(&saved.folder);
                saved.told(&plan.name)
            }
            Err(e) => refused(match Why::writing(&e) {
                Why::Full => "There is no room left there. Choose another place.",
                _ => "Nothing can be saved there. Choose another place.",
            }),
        }
    }
}

impl Shelf {
    /// This Space as it is now: from here on the board is free again.
    fn gathered(&self, space: u32) -> Gathered {
        let board = self.board();
        let name = board.spaces.iter().find(|(id, _)| *id == space);
        let groups = board.groups.iter().filter(|(of, _)| *of == space);
        Gathered {
            name: name.map(|(_, name)| name.clone()).unwrap_or_default(),
            files: (board
                .files
                .values()
                .filter(|file| file.space == Some(space)))
            .cloned()
            .collect(),
            groups: groups.map(|(_, group)| group.clone()).collect(),
            ground: board.ground_of(space),
        }
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    // Folders really written, beside the files they are copies of.
    use super::super::mail::{Stand, tests::mailbox};
    use super::super::tests::{SPOT, kept_at, now};
    use super::*;
    use jsr_settings::spaces::{Mail, Passage, Said, Spot as Place};
    use std::cell::RefCell;
    use std::fs;

    type Done = std::result::Result<(), Box<dyn std::error::Error>>;

    struct Bench {
        root: PathBuf,
        docs: PathBuf,
        to: PathBuf,
        next: u64,
        left_out: Vec<String>,
        room: u64,
        stop: AtomicBool,
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn day(n: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000 + n * 86_400)
    }

    impl Bench {
        fn new(name: &str) -> std::result::Result<Self, Box<dyn std::error::Error>> {
            let root =
                std::env::temp_dir().join(format!("letter-folder-{name}-{}", std::process::id()));
            fs::create_dir(&root)?;
            let root = root.canonicalize()?;
            let (docs, to) = (root.join("docs"), root.join("to"));
            fs::create_dir(&docs)?;
            fs::create_dir(&to)?;
            Ok(Self {
                root,
                docs,
                to,
                next: 0,
                left_out: vec![],
                room: u64::MAX,
                stop: AtomicBool::new(false),
            })
        }

        /// A card at its place below the others, of a file that is there with these bytes.
        fn card(
            &mut self,
            path: &str,
            bytes: Option<&[u8]>,
        ) -> std::result::Result<File, Box<dyn std::error::Error>> {
            self.next += 1;
            if let Some(bytes) = bytes {
                let full = self.docs.join(path);
                fs::create_dir_all(full.parent().ok_or("no parent")?)?;
                fs::write(&full, bytes)?;
                fs::File::options()
                    .write(true)
                    .open(&full)?
                    .set_modified(day(self.next))?;
            }
            let y = i32::try_from(self.next)? * 1000;
            let kept = Kept {
                id: self.next,
                spot: Place { y, ..SPOT },
                ..kept_at(&self.docs.to_string_lossy(), path)
            };
            Ok(File {
                // As the last look left it.
                item: Some(self.item(&kept)),
                kept,
                space: Some(1),
                state: State::Checking,
                now: None,
                last: None,
                stood: None,
                found: None,
                wish: None,
                asked: None,
                wanted: false,
                forgotten: false,
                turn: 0,
            })
        }

        fn there(&self, kept: &Kept) -> Result<(PathBuf, (u64, i128)), Why> {
            let path = String::from_utf8_lossy(&kept.path.0).into_owned();
            if self.left_out.contains(&path) {
                return Err(Why::LeftOut);
            }
            let (item, full) = (self.item(kept), self.docs.join(path));
            Ok((full.clone(), on_disk(&item, &full)?))
        }

        fn item(&self, kept: &Kept) -> Item {
            Item {
                root: kept.folder.0.clone(),
                path: kept.path.0.clone(),
                ..Item::default()
            }
        }

        fn look(&self, file: &File) -> Looked {
            let there = |state| Looked {
                item: Some(self.item(&file.kept)),
                ..Looked::from(state)
            };
            match self.there(&file.kept) {
                Ok((_, (size, time))) => Looked {
                    now: Some(now(None, size, i64::try_from(time).unwrap_or_default())),
                    ..there(State::Same)
                },
                Err(Why::LeftOut) => State::LeftOut.into(),
                Err(_) => there(State::Gone),
            }
        }

        fn save_as(&self, gathered: Gathered, told: &mut dyn FnMut(u64, u64)) -> (Saved, String) {
            let mut plan = Plan::of(gathered, |file| self.look(file));
            self.save_plan(&mut plan, told)
        }

        fn save_plan(&self, plan: &mut Plan, told: &mut dyn FnMut(u64, u64)) -> (Saved, String) {
            let mut work = Work {
                there: &|kept| self.there(kept),
                said: &|now| {
                    Some(format!(
                        "{}\n\nas it was read\n",
                        now.now.as_ref()?.mail.as_ref()?.mail.subject
                    ))
                },
                stop: &self.stop,
                told,
                room: self.room,
                done: 0,
                all: 0,
                mailbox: None,
            };
            let saved = work.save(plan, &self.to).unwrap();
            let page = saved
                .folder
                .as_ref()
                .map(|folder| fs::read_to_string(folder.join(overview())));
            (saved, page.map_or(String::new(), Result::unwrap_or_default))
        }

        fn save(&self, files: Vec<File>, groups: Vec<Group>) -> (Saved, String) {
            self.save_as(space("Harbour Clinic", files, groups), &mut |_, _| ())
        }

        /// All that lies in the folder it was saved to, with a file that is not whole.
        fn all(&self) -> Vec<String> {
            fn walk(folder: &Path, below: &Path, out: &mut Vec<String>) {
                for entry in fs::read_dir(folder).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        walk(&path, below, out);
                    } else {
                        out.push(
                            path.strip_prefix(below)
                                .unwrap()
                                .to_string_lossy()
                                .into_owned(),
                        );
                    }
                }
            }
            let mut out = vec![];
            walk(&self.to, &self.to, &mut out);
            out.sort();
            out
        }
    }

    fn space(name: &str, files: Vec<File>, groups: Vec<Group>) -> Gathered {
        Gathered {
            name: name.into(),
            files,
            groups,
            ground: vec![],
        }
    }

    fn group(name: &str, cards: &[&File]) -> Group {
        Group {
            id: 900,
            name: name.into(),
            cards: cards.iter().map(|card| card.kept.id).collect(),
        }
    }

    fn said(mut file: File, day: &str, note: &str) -> File {
        file.kept.said = Some(Said {
            day: Some(day.to_owned()).filter(|day| !day.is_empty()),
            note: note.into(),
        });
        file
    }

    fn passage(mut file: File, words: &str) -> File {
        file.kept.passage = Some(Passage {
            words: words.into(),
            before: String::new(),
            after: String::new(),
            page: Some(3),
            line: None,
        });
        file
    }

    /// These words of the page, in this order.
    fn follow(page: &str, words: &[&str]) {
        let mut rest = page;
        for word in words {
            let at = rest.find(word);
            assert!(at.is_some(), "{word} after the one before it: {page}");
            rest = &rest[at.unwrap_or_default() + word.len()..];
        }
    }

    #[test]
    fn a_space_goes_into_a_new_folder_with_its_groups_in_the_order_of_their_days() -> Done {
        let mut bench = Bench::new("groups")?;
        // Another folder of that name, and a file of the next.
        fs::create_dir(bench.to.join("Harbour Clinic"))?;
        fs::write(bench.to.join("Harbour Clinic/Overview.html"), "theirs")?;
        fs::write(bench.to.join("harbour clinic (2)"), "a file")?;
        fs::write(bench.to.join("Harbour Clinic (2)"), "a file")?;
        let a = bench.card("July.pdf", Some(b"seven"))?;
        let a = said(a, "2024-07-01", "The second one");
        let b = said(
            bench.card("old/Invoice L24-0732.pdf", Some(b"six"))?,
            "2024-06-06",
            "",
        );
        let c = bench.card("Plan.pdf", Some(b"no day"))?;
        let d = said(bench.card("June.pdf", Some(b"june"))?, "2024-06", "June");
        let e = bench.card("new/Plan.pdf", Some(b"another"))?;
        let loose = bench.card("Overview.html", Some(b"loose"))?;
        let groups = vec![
            group("Invoices: open?", &[&a, &b, &c, &d, &e]),
            group("Nothing in it", &[]),
        ];
        let files = vec![a, b, c, d, e, loose];
        let before: Vec<_> = ["July.pdf", "Plan.pdf"]
            .map(|name| fs::metadata(bench.docs.join(name)))
            .into_iter()
            .collect();
        let (saved, page) = bench.save(files, groups);
        assert_eq!((saved.count, saved.of, saved.stopped), (6, 6, false));
        assert_eq!(
            saved.told("Harbour Clinic")["folder"]["as"],
            "Harbour Clinic (3)"
        );
        let new: Vec<_> = bench
            .all()
            .into_iter()
            .filter_map(|name| Some(name.strip_prefix("Harbour Clinic (3)/")?.to_owned()))
            .collect();
        assert_eq!(
            new,
            [
                "Invoices_ open_/2024-06 June.pdf",
                "Invoices_ open_/2024-06-06 Invoice L24-0732.pdf",
                "Invoices_ open_/2024-07-01 July.pdf",
                "Invoices_ open_/Plan (2).pdf",
                "Invoices_ open_/Plan.pdf",
                "Overview (2).html",
                "Overview.html",
            ]
        );
        assert_eq!(
            fs::read_to_string(bench.to.join("Harbour Clinic/Overview.html"))?,
            "theirs"
        );
        assert_eq!(fs::read_dir(bench.to.join("Harbour Clinic"))?.count(), 1);
        follow(
            &page,
            &[
                "<h1",
                "Harbour Clinic</h1>",
                "Overview%20%282%29.html",
                "Invoices: open?</h2>",
                "June 2024",
                "June.pdf",
                "6 June 2024",
                "Invoice L24-0732.pdf",
                "1 July 2024",
                "July.pdf",
                "The second one",
                ">Plan.pdf",
                ">Plan.pdf",
            ],
        );
        assert!(
            !page.contains("Nothing in it") && !page.contains(">June<"),
            "{page}"
        );
        // The copies are as old as the files, and the files are as they were.
        let folder = saved.folder.ok_or("no folder")?;
        let copy = folder.join("Invoices_ open_/2024-07-01 July.pdf");
        assert_eq!(fs::read(&copy)?, b"seven");
        assert_eq!(fs::metadata(&copy)?.modified()?, day(1));
        for (name, before) in ["July.pdf", "Plan.pdf"].iter().zip(before) {
            let before = before?;
            let now = fs::metadata(bench.docs.join(name))?;
            assert_eq!(
                (now.modified()?, now.len()),
                (before.modified()?, before.len())
            );
        }
        assert_eq!(fs::read(bench.docs.join("July.pdf"))?, b"seven");
        Ok(())
    }

    #[test]
    fn every_link_of_the_overview_leads_to_its_file_and_nothing_in_it_is_more_than_words() -> Done {
        let mut bench = Bench::new("overview")?;
        let hard = "Übergabe #3 100% & 'mehr' ä.txt";
        let a = said(
            bench.card(hard, Some(b"a"))?,
            "2024-06-06",
            "<script>alert(1)</script> & \"more\"",
        );
        let mut quoted = passage(bench.card(hard, None)?, "Rent <b>is</b> due");
        quoted.kept.drawn = vec![typed_at(Some(2), "Ask \"Anna\"", 5)];
        let alone = passage(bench.card("Lease.pdf", Some(b"l"))?, "Kept words");
        let gone = bench.card("Lost.pdf", None)?;
        let groups = vec![group(
            "<img src=x onerror=alert(1)>",
            &[&a, &quoted, &alone, &gone],
        )];
        let mut gathered = space("A </title><script>", vec![a, quoted, alone, gone], groups);
        gathered.ground = vec![
            typed_at(None, "Below\nsecond line", 900),
            typed_at(None, "Above <i>", 100),
        ];
        let (saved, page) = bench.save_as(gathered, &mut |_, _| ());
        assert_eq!(
            (saved.count, saved.missing.clone()),
            (1, vec![(Why::Gone, "Lost.pdf".to_owned())])
        );
        let folder = saved.folder.ok_or("no folder")?;
        let mut links = 0;
        for rest in page.split("href=\"").skip(1) {
            let place = rest.split('"').next().unwrap_or_default();
            assert!(
                !place.contains([' ', '#', '&', ':', '\'']) && place.is_ascii(),
                "{place}"
            );
            let mut bytes = vec![];
            let mut at = place.as_bytes();
            while let Some((&first, rest)) = at.split_first() {
                if first == b'%' {
                    bytes.push(u8::from_str_radix(std::str::from_utf8(&rest[..2])?, 16)?);
                    at = &rest[2..];
                } else {
                    bytes.push(first);
                    at = rest;
                }
            }
            assert!(folder.join(String::from_utf8(bytes)?).is_file(), "{place}");
            links += 1;
        }
        assert_eq!(links, 2, "the file, and the passage of it: {page}");
        for wrong in [
            "<script", "<img", "<b>", "<i>", "<link", "http:", "https:", "url(",
        ] {
            assert!(!page.contains(wrong), "{wrong}: {page}");
        }
        follow(
            &page,
            &[
                "default-src 'none'",
                "A &lt;/title&gt;",
                "&lt;img src=x",
                "Übergabe #3 100% &amp; &#39;mehr&#39; ä.txt",
                "&lt;script&gt;alert(1)",
                "“Rent &lt;b&gt;is",
                ", page 3",
                "Page 2: Ask &quot;Anna&quot;",
                "“Kept words”",
                "Lease.pdf",
                "Lost.pdf",
                "(not in this folder)",
                "Notes</h2>",
                "Above &lt;i&gt;",
                "Below\nsecond line",
            ],
        );
        // The file of a passage is not taken along: only its words were kept.
        assert!(!bench.all().iter().any(|name| name.contains("Lease")));
        Ok(())
    }

    fn typed_at(page: Option<u32>, text: &str, y: i32) -> Arc<Drawn> {
        let drawn =
            json!({"id":y,"kind":"text","page":page,"at":[0,y],"ink":0,"wide":10,"text":text});
        Arc::new(serde_json::from_value(drawn).unwrap())
    }

    /// A mailbox, and the card of its mail with this subject as the index read it.
    fn letter(
        bench: &mut Bench,
        mailbox_text: &str,
        subject: &str,
    ) -> std::result::Result<(File, Stand), Box<dyn std::error::Error>> {
        let limits = jsr_extract::Limits::default();
        let bytes = io::Cursor::new(mailbox_text.as_bytes());
        let read = jsr_extract::extract_stream(
            bytes,
            jsr_extract::Kind::Mbox,
            &limits,
            Instant::now() + limits.time,
        );
        let read = read.map_err(|e| e.reason)?;
        let found = read.messages.lines().find_map(|line| {
            let parts: Vec<_> = line.split(' ').collect();
            let own = read
                .text
                .get(parts[0].parse().ok()?..parts[1].parse().ok()?)?;
            own.starts_with(subject).then(|| {
                (
                    parts[6].parse::<u64>().ok(),
                    parts[7].to_owned(),
                    print(own),
                )
            })
        });
        let (number, date, print) = found.ok_or("no such mail")?;
        let mail = Mail {
            number: number.ok_or("no number")?,
            subject: subject.into(),
            from: "Anna".into(),
            date: Some(date).filter(|date| date != "-"),
            print,
            reader: "mbox".into(),
        };
        let mut card = bench.card("Inbox", None)?;
        card.kept.mail = Some(mail.clone());
        Ok((
            card,
            Stand {
                mail,
                lines: (1, 2),
            },
        ))
    }

    fn mail(subject: &str, day: u32, words: &str) -> String {
        format!(
            "From - Fri Mar  4 09:12:00 2016\nSubject: {subject}\nDate: {day} Mar 2016 09:12:00 +0100\n\n{words}\n\n"
        )
    }

    #[test]
    fn a_mail_becomes_a_file_of_its_own_and_never_its_mailbox() -> Done {
        let mut bench = Bench::new("mail")?;
        let (one, two, three) = (
            mail("Swifts", 3, "Twenty today"),
            mail("Bees", 3, ">From here on\nnone"),
            mail("Swifts", 3, "None today"),
        );
        let whole = [&*one, &*two, &*three].concat();
        fs::write(bench.docs.join("Inbox"), &whole)?;
        let read = bench
            .there(&kept_at(&bench.docs.to_string_lossy(), "Inbox"))
            .map_err(|_| "not there")?
            .1;
        let (card, stand) = letter(&mut bench, &whole, "Bees")?;
        let save = |bench: &Bench, card: &File, stand: &Stand, kind: &str, read: (u64, i128)| {
            let look = |_: &File| Looked {
                item: Some(bench.item(&card.kept)),
                now: Some(super::super::Now {
                    kind: kind.into(),
                    size: read.0,
                    mtime: i64::try_from(read.1).unwrap_or_default(),
                    ..mailbox(Some(stand.clone()))
                }),
                ..State::Same.into()
            };
            let mut plan = Plan::of(space("Mail", vec![card.clone()], vec![]), look);
            let (saved, _) = bench.save_plan(&mut plan, &mut |_, _| ());
            let folder = saved.folder.unwrap_or_default();
            let names = fs::read_dir(&folder)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.filter(|name| name != overview()).collect();
            let name = names.pop().unwrap_or_default();
            assert!(names.is_empty());
            let text = fs::read_to_string(folder.join(&name)).unwrap();
            fs::remove_dir_all(folder).unwrap();
            (name, text)
        };
        let own = "Subject: Bees\nDate: 3 Mar 2016 09:12:00 +0100\n\nFrom here on\nnone";
        let sent = ("2016-03-03 Bees.eml".to_owned(), own.to_owned());
        assert_eq!(save(&bench, &card, &stand, "mbox", read), sent);
        // Other mails came and went since it was read: its number is another mail's now.
        fs::write(
            bench.docs.join("Inbox"),
            [&*one, &*one, &*three, &*two, &*one].concat(),
        )?;
        assert_eq!(save(&bench, &card, &stand, "mbox", read), sent);
        // Not there any more, or in a mailbox that does not give its bytes: its words as they were read.
        let words = (
            "2016-03-03 Bees.txt".to_owned(),
            "Bees\n\nas it was read".to_owned(),
        );
        assert_eq!(save(&bench, &card, &stand, "pst", read), words);
        fs::write(bench.docs.join("Inbox"), [&*one, &*three].concat())?;
        assert_eq!(save(&bench, &card, &stand, "mbox", read), words);
        Ok(())
    }

    #[test]
    fn months_are_read_in_the_order_of_their_time_wherever_they_lie() -> Done {
        let mut bench = Bench::new("months")?;
        let mut card =
            |name: &str, x, y| -> std::result::Result<File, Box<dyn std::error::Error>> {
                let mut card = bench.card(name, Some(name.as_bytes()))?;
                (card.kept.spot.x, card.kept.spot.y) = (x, y);
                Ok(card)
            };
        // As a collection lays them out: March over June, July beside March, then no date.
        let cards = [
            card("July.pdf", 400, 0)?,
            card("Plan.pdf", 800, 0)?,
            card("March.pdf", 0, 0)?,
            card("June.pdf", 0, 500)?,
        ];
        let [july, plan, march, june] = &cards;
        let groups = vec![
            group("Jul 2024", &[july]),
            group("No date", &[plan]),
            group("Mar 2024", &[march]),
            group("Jun 2024", &[june]),
        ];
        let (_, page) = bench.save(cards.to_vec(), groups);
        follow(&page, &["Mar 2024", "Jun 2024", "Jul 2024", "No date"]);
        Ok(())
    }

    #[test]
    fn a_mail_that_is_a_file_already_is_called_by_its_subject() -> Done {
        let mut bench = Bench::new("letter")?;
        let card = bench.card("export-0017.eml", Some(b"Subject: Scratch"))?;
        let about = super::super::about::About {
            mail: Some(super::super::about::Letter {
                subject: "Scratch: v1.2 / front".into(),
                from: "Laura Renner".into(),
                date: Some("2024-07-02".into()),
            }),
            ..Default::default()
        };
        let of = [group("Jul 2024", &[&card])];
        let look = |file: &File| Looked {
            item: Some(bench.item(&file.kept)),
            old: Some((about.clone(), super::super::moved::Stood::unread())),
            ..State::Same.into()
        };
        let mut plan = Plan::of(space("Harbour Clinic", vec![card], of.into()), look);
        let (_, page) = bench.save_plan(&mut plan, &mut |_, _| ());
        let all = bench.all();
        let name = "2024-07/2024-07-02 Scratch_ v1.2 _ front.eml";
        assert!(all.iter().any(|one| one.ends_with(name)), "{all:?}");
        follow(&page, &["Jul 2024", "Scratch: v1.2 / front"]);
        Ok(())
    }

    #[test]
    fn what_can_not_come_is_named_and_what_is_left_out_is_only_counted() -> Done {
        let mut bench = Bench::new("missing")?;
        fs::create_dir(bench.root.join("private"))?;
        fs::write(bench.root.join("private/Diary.txt"), "secret")?;
        // A folder that became a link out of the chosen one, and a file that did.
        std::os::unix::fs::symlink(bench.root.join("private"), bench.docs.join("inner"))?;
        std::os::unix::fs::symlink(
            bench.root.join("private/Diary.txt"),
            bench.docs.join("Diary link.txt"),
        )?;
        let mut files = vec![];
        for (path, bytes) in [
            ("Lease.pdf", Some(b"lease".as_slice())),
            ("Lost.pdf", None),
            ("inner/Diary.txt", None),
            ("Diary link.txt", None),
            ("Anna.pdf", Some(b"anna")),
            ("Anna.pdf", None),
        ] {
            files.push(bench.card(path, bytes)?);
        }
        files[5] = passage(files[5].clone(), "Anna said");
        let groups = vec![group("About Anna", &[&files[4]])];
        bench.left_out = vec!["Anna.pdf".into()];
        let (saved, page) = bench.save(files, groups);
        let missing: Vec<_> = saved
            .missing
            .iter()
            .map(|(why, name)| (why.label(), &**name))
            .collect();
        assert_eq!(
            missing,
            [
                ("gone", "Lost.pdf"),
                ("gone", "Diary.txt"),
                ("gone", "Diary link.txt")
            ]
        );
        assert_eq!((saved.count, saved.left_out), (1, 1));
        let told = saved.told("Harbour Clinic").to_string();
        assert!(
            !told.contains("Anna") && !page.contains("Anna"),
            "{told} {page}"
        );
        assert!(
            !told.contains(&*bench.to.to_string_lossy()),
            "no place on the disk: {told}"
        );
        assert_eq!(
            bench.all(),
            ["Harbour Clinic/Lease.pdf", "Harbour Clinic/Overview.html"]
        );
        Ok(())
    }

    #[test]
    fn a_file_that_changes_while_it_is_copied_does_not_come() -> Done {
        let mut bench = Bench::new("changes")?;
        let long = vec![7; 3 * PIECE];
        let files = vec![
            bench.card("Growing.log", Some(&long))?,
            bench.card("Lease.pdf", Some(b"lease"))?,
        ];
        let path = bench.docs.join("Growing.log");
        let once = RefCell::new(true);
        let mut told = |_, _| {
            if once.replace(false) {
                // As long as before, and other bytes.
                fs::write(&path, vec![8; 3 * PIECE]).unwrap();
            }
        };
        let (saved, _) = bench.save_as(space("Logs", files, vec![]), &mut told);
        assert_eq!(saved.missing, [(Why::Changing, "Growing.log".to_owned())]);
        assert_eq!((saved.count, saved.of), (1, 2));
        assert_eq!(bench.all(), ["Logs/Lease.pdf", "Logs/Overview.html"]);
        Ok(())
    }

    #[test]
    fn without_room_or_stopped_half_way_no_file_is_there_that_is_not_whole() -> Done {
        let mut bench = Bench::new("half")?;
        let long = vec![7; 3 * PIECE];
        let a = bench.card("One.pdf", Some(b"one"))?;
        let b = bench.card("Film.mp4", Some(&long))?;
        let c = bench.card("Three.pdf", Some(b"three"))?;
        let groups = || vec![group("Films", &[&b])];
        let files = || vec![a.clone(), b.clone(), c.clone()];
        bench.room = 2 * PIECE as u64;
        let (saved, page) = bench.save(files(), groups());
        assert_eq!((saved.count, saved.of, saved.stopped), (2, 3, false));
        // What the half film took is free again, so that the overview can say what is missing.
        assert!(
            saved
                .missing
                .iter()
                .any(|(why, name)| *why == Why::Full && name == "Film.mp4"),
            "{:?}",
            saved.missing
        );
        assert!(page.contains("(not in this folder)"), "{page}");
        assert!(
            !bench
                .all()
                .iter()
                .any(|name| name.contains("Film") || name.ends_with(".part")),
            "{:?}",
            bench.all()
        );
        assert!(
            !bench.to.join("Harbour Clinic/Films").exists(),
            "nothing empty stays"
        );
        bench.room = u64::MAX;
        let stop = &bench.stop;
        let mut told = |done, all| {
            assert!(done <= all);
            stop.store(done > PIECE as u64, Ordering::Release);
        };
        let (saved, _) = bench.save_as(space("Stopped", files(), groups()), &mut told);
        assert_eq!((saved.count, saved.of, saved.stopped), (2, 3, true));
        assert!(
            saved.missing.is_empty(),
            "the person stopped it: {:?}",
            saved.missing
        );
        let all: Vec<_> = bench
            .all()
            .into_iter()
            .filter(|name| name.starts_with("Stopped"))
            .collect();
        assert_eq!(
            all,
            [
                "Stopped/One.pdf",
                "Stopped/Overview.html",
                "Stopped/Three.pdf"
            ]
        );
        // Before anything was there: no folder either.
        bench.stop.store(true, Ordering::Release);
        let (saved, _) = bench.save_as(space("Never", files(), vec![]), &mut |_, _| ());
        assert_eq!((saved.count, saved.stopped, saved.folder), (0, true, None));
        assert!(!bench.to.join("Never").exists());
        Ok(())
    }

    #[test]
    fn a_closed_window_ends_what_it_saves_and_says_so_and_begins_no_other() {
        let saver = Saver::default();
        assert_eq!(saver.left(), None);
        saver.going().busy = true;
        let over = Over(saver.clone());
        saver.leave();
        assert!(saver.0.stop.load(Ordering::Acquire));
        let work = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            over.0.going().cut = Some(CUT);
            drop(over);
        });
        assert_eq!(saver.left(), Some(CUT));
        assert!(work.join().is_ok());
        let out: Out = Arc::new(|told| panic!("{told}"));
        saver.save(&Shelf::default(), PathBuf::new(), 1, PathBuf::new(), &out);
        assert!(!saver.busy());
    }
}
