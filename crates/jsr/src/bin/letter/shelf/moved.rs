//! Files of cards that were moved or renamed. Once a check has ended, the index is asked where the
//! contents of a lost card lie now. It has those of every file it read: none is opened for this.
//! The place is only offered. The person decides, and all that is taken together is one step.
use super::{
    Board, Bytes, File, Looked, Out, SOON, Shelf, State, look, mend::one_place, round, ties,
};
use crate::identity::Item;
use jsr_api::{Mine, SearchIndex};
use jsr_engine::{Folder, Place, hex, plant};
use jsr_settings::spaces::{self, Kept};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Contents that lie in more places than these are looked at by the file's own name alone.
const MANY: usize = 20;
/// No more places of one name are remembered: with so many nobody could say which it is.
const MOST: usize = 2000;
/// A memory stick keeps the time of a file only this closely.
const CLOSELY: i64 = 2_000_000_000;

/// What a file held when it was last seen where its card says.
#[derive(Clone, Debug)]
pub(super) struct Stood {
    /// None: it had changed and nobody read it since, or its contents can't be known.
    print: Option<String>,
    size: u64,
    mtime: i64,
}

impl Stood {
    pub fn of(now: &super::Now) -> Self {
        Self {
            print: now.fingerprint.clone(),
            size: now.size,
            mtime: now.mtime,
        }
    }

    /// Written since the index read it.
    pub fn unread() -> Self {
        Self {
            print: None,
            size: 0,
            mtime: 0,
        }
    }
}

/// Where a lost card's file was found again.
#[derive(Clone, Debug)]
pub(super) struct Found {
    item: Item,
    /// The file had changed since, and this is how it was before.
    earlier: bool,
}

impl PartialEq for Found {
    fn eq(&self, other: &Self) -> bool {
        let of = |found: &Self| (found.item.root.clone(), found.item.path.clone());
        of(self) == of(other) && self.earlier == other.earlier
    }
}

/// What the page is told of it: only while the card has no file.
pub(super) fn told(file: &File) -> Value {
    let found = file.found.as_ref().filter(|_| file.state == State::Gone);
    let Some((found, Ok(place))) = found.map(|found| (found, found.item.describe())) else {
        return Value::Null;
    };
    json!({"name":place["name"],"parent":place["parent"],"full":place["full"],"earlier":found.earlier})
}

/// The last part of a path as the index has it.
fn name(path: &[u8]) -> &[u8] {
    path.rsplit(|b| *b == b'/').next().unwrap_or(path)
}

/// A place of the index as one path, whichever of the chosen folders holds it.
fn whole(folder: &[u8], path: &[u8]) -> Vec<u8> {
    let folder = folder.strip_suffix(b"/").unwrap_or(folder);
    plain([folder, path].join(&b'/'))
}

fn plain(mut path: Vec<u8>) -> Vec<u8> {
    if cfg!(windows) {
        path.iter_mut()
            .filter(|b| **b == b'\\')
            .for_each(|b| *b = b'/');
    }
    path
}

/// Whether this place is in the trash. The index has it when a whole home folder is chosen.
fn thrown_away(folder: &[u8], path: &[u8]) -> bool {
    let all = String::from_utf8_lossy(&whole(folder, path)).into_owned();
    let parts: Vec<_> = all.split('/').collect();
    let bin = |part: &&str| {
        [".Trash", ".Trashes"].contains(part)
            || part.starts_with(".Trash-")
            || part.eq_ignore_ascii_case("$recycle.bin")
    };
    let desktop = parts.windows(2).any(|pair| pair == ["Trash", "files"]);
    (desktop || parts.iter().any(bin)) && !plant("shelf-found-in-the-trash")
}

/// Contents that are looked for.
#[derive(Clone, Debug, PartialEq)]
struct Want {
    print: String,
    size: u64,
    /// The file held something else since.
    earlier: bool,
}

/// A card whose file is gone: where that lay, and what is looked for, the newest first.
#[derive(Clone, Debug, PartialEq)]
struct Lost {
    place: Vec<u8>,
    wants: Vec<Want>,
    mail: bool,
}

impl Lost {
    fn of(file: &File) -> Option<Self> {
        let want = |print: Option<&String>, size: u64, earlier| {
            // Nothing tells one empty file from another.
            let told = size > 0 || plant("shelf-found-empty-file");
            let print = print.filter(|_| told)?.clone();
            Some(Want {
                print,
                size,
                earlier,
            })
        };
        let (kept, stood) = (&file.kept, file.stood.as_ref());
        let same = stood.is_none_or(|stood| stood.print == kept.fingerprint);
        let last = stood.filter(|_| !same);
        let last = last.and_then(|stood| want(stood.print.as_ref(), stood.size, false));
        let own = want(kept.fingerprint.as_ref(), kept.size, !same);
        let wants: Vec<_> = last.into_iter().chain(own).collect();
        (!wants.is_empty()).then(|| Self {
            place: plain(kept.place()),
            wants,
            mail: kept.mail.is_some(),
        })
    }
}

type Spot = (Vec<u8>, Vec<u8>);

/// Places that hold one thing. Those named as a lost file are remembered all, of others only as
/// many as are looked at.
#[derive(Debug, Default)]
struct Spots {
    named: Vec<Spot>,
    others: Vec<Spot>,
}

/// What the index says of all lost files together.
#[derive(Debug, Default)]
struct Known {
    /// Whose old place is still there: its folder was not checked to the end since.
    listed: HashSet<Vec<u8>>,
    /// How large the files are that are not read yet: one of them can be the one that is lost.
    unread: HashSet<u64>,
    places: HashMap<String, Spots>,
    /// Mailboxes by name. One grows all the time and still holds the mail that is looked for.
    boxes: HashMap<Vec<u8>, Vec<Spot>>,
    /// Those of them that are not read yet.
    closed: HashSet<Vec<u8>>,
}

type Visit<'a> = dyn FnMut(&[u8], &[u8], &Place) + 'a;

/// Every place of the index is passed once for all lost files together.
fn known(lost: &[Lost], pass: impl FnOnce(&mut Visit<'_>) -> bool) -> Option<Known> {
    let mut known = Known::default();
    let mut old: HashMap<&[u8], Vec<&[u8]>> = HashMap::new();
    for one in lost {
        old.entry(name(&one.place)).or_default().push(&one.place);
    }
    let boxes: HashSet<&[u8]> = (lost.iter().filter(|one| one.mail))
        .map(|one| name(&one.place))
        .collect();
    let wants = || lost.iter().flat_map(|one| &one.wants);
    let sizes: HashSet<u64> = wants().map(|want| want.size).collect();
    let prints: HashSet<&str> = wants().map(|want| want.print.as_str()).collect();
    let all = pass(&mut |folder, path, place| {
        let own = name(path);
        for was in old.get(own).into_iter().flatten() {
            if **was == whole(folder, path) {
                known.listed.insert(was.to_vec());
            }
        }
        let mailbox = boxes.contains(own) && ["mbox", "pst"].contains(&&*place.kind);
        if !mailbox && !sizes.contains(&place.size) {
            return;
        }
        if place.outcome == "waiting" {
            known.unread.insert(place.size);
            if mailbox {
                known.closed.insert(own.to_vec());
            }
            return;
        }
        // What was last tried to read is what lies there, also when that failed.
        let read = place.served.as_ref().map(|served| &served.fingerprint);
        let tried = Some(&place.attempted_fingerprint).filter(|tried| !tried.is_empty());
        let print = tried.or(read).map(|print| hex(print));
        let print = print.filter(|print| prints.contains(print.as_str()));
        if print.is_none() && !mailbox || thrown_away(folder, path) {
            return;
        }
        let spot = (folder.to_vec(), path.to_vec());
        if mailbox {
            let boxes = known.boxes.entry(own.to_vec()).or_default();
            if boxes.len() <= MOST {
                boxes.push(spot.clone());
            }
        }
        if let Some(print) = print {
            let spots = known.places.entry(print).or_default();
            if old.contains_key(own) {
                if spots.named.len() <= MOST {
                    spots.named.push(spot);
                }
            } else if spots.others.len() <= MANY {
                spots.others.push(spot);
            }
        }
    });
    all.then_some(known)
}

/// What a search among the places of some contents comes to.
enum Pick {
    Nowhere,
    /// More than one place, or one that can't be looked at now.
    Unsure,
    At(Box<Looked>),
}

/// The one place that counts. `below`: the way to the file below the folder that was renamed.
fn pick(
    spots: &Spots,
    called: &[u8],
    mut look: impl FnMut(&Spot) -> Option<Looked>,
    below: impl FnOnce() -> Option<Vec<u8>>,
) -> Pick {
    let mut there = |all: &mut dyn Iterator<Item = &Spot>| {
        let mut found: Vec<Looked> = Vec::new();
        for looked in all.filter_map(&mut look) {
            let place = |of: &Looked| of.item.as_ref().map(|at| whole(&at.root, &at.path));
            // The same file, in the index by two folders.
            if !found.iter().any(|one| place(one) == place(&looked)) {
                found.push(looked);
            }
        }
        found
    };
    let open = |one: Looked| match one.state.open() {
        true => Pick::At(Box::new(one)),
        false => Pick::Unsure,
    };
    let own = || spots.named.iter().filter(|(_, path)| name(path) == called);
    if own().count() > MANY {
        return Pick::Unsure;
    }
    let mut named = there(&mut own());
    if named.len() == 1 || !named.is_empty() && plant("shelf-found-one-of-several") {
        return open(named.remove(0));
    }
    if named.is_empty() {
        let others =
            || (spots.named.iter().filter(|(_, path)| name(path) != called)).chain(&spots.others);
        if others().count() > MANY {
            return Pick::Unsure;
        }
        let mut others = there(&mut others());
        return match others.len() {
            0 => Pick::Nowhere,
            1 => open(others.remove(0)),
            _ => Pick::Unsure,
        };
    }
    let Some(below) = below() else {
        return Pick::Unsure;
    };
    named.retain(|one| {
        let place = one.item.as_ref().map(|at| whole(&at.root, &at.path));
        place.is_some_and(|place| place.ends_with(&below))
    });
    match named.len() {
        1 => open(named.remove(0)),
        _ => Pick::Unsure,
    }
}

/// Where the file of this card is now. None where that is in any doubt.
fn find(
    file: &File,
    lost: &Lost,
    known: &Known,
    mut look: impl FnMut(&File) -> Looked,
    below: impl Fn() -> Option<Vec<u8>>,
) -> Option<(Looked, bool)> {
    if known.listed.contains(&lost.place) && !plant("shelf-found-while-still-listed") {
        return None;
    }
    let called = name(&lost.place);
    let unread =
        |want: &Want| known.unread.contains(&want.size) && !plant("shelf-found-before-all-is-read");
    let mut at = |spot: &Spot, holds: &dyn Fn(&Looked) -> bool| {
        let mut there = file.clone();
        there.kept.folder = Bytes(spot.0.clone());
        there.kept.path = Bytes(spot.1.clone());
        (there.item, there.now) = (None, None);
        let looked = look(&there);
        let gone = matches!(looked.state, State::LeftOut | State::Gone)
            || !looked.state.open() && plant("shelf-found-elsewhere-while-away");
        let other = looked.state.open() && !holds(&looked) && !plant("shelf-found-other-contents");
        (!gone && !other).then_some(looked)
    };
    if lost.mail {
        // The mail itself says that it is the same.
        let mut spots = Spots {
            named: known.boxes.get(called).cloned().unwrap_or_default(),
            others: Vec::new(),
        };
        for want in &lost.wants {
            let same = known.places.get(&want.print);
            for spot in same
                .iter()
                .flat_map(|all| all.named.iter().chain(&all.others))
            {
                if !spots.named.contains(spot) {
                    spots.others.push(spot.clone());
                }
            }
        }
        if lost.wants.iter().any(unread) || known.closed.contains(called) {
            return None;
        }
        let held = |looked: &Looked| {
            let now = looked.now.as_ref();
            now.is_some_and(|now| now.mail.is_some() || plant("shelf-found-another-mail"))
        };
        return match pick(&spots, called, |spot| at(spot, &held), below) {
            Pick::At(looked) => Some((*looked, false)),
            _ => None,
        };
    }
    // Of a file that changed since the card knew it, and of which nothing else is known, at least
    // the time is: see `Board::saw`.
    let last = (file.stood.as_ref()).map_or(file.kept.mtime, |stood| stood.mtime);
    for want in &lost.wants {
        if unread(want) {
            return None;
        }
        let Some(spots) = known.places.get(&want.print) else {
            continue;
        };
        let same = |looked: &Looked| {
            let now = looked.now.as_ref();
            now.is_some_and(|now| {
                now.fingerprint.as_ref() == Some(&want.print) && now.size == want.size
            })
        };
        match pick(spots, called, |spot| at(spot, &same), &below) {
            Pick::Nowhere => {}
            Pick::Unsure => return None,
            Pick::At(looked) => {
                let time = looked.now.as_ref().map_or(0, |now| now.mtime);
                let older = time.saturating_add(CLOSELY) < last;
                let earlier = (want.earlier || older) && !plant("shelf-found-earlier-unsaid");
                return Some((*looked, earlier));
            }
        }
    }
    None
}

/// The way to this file below the topmost folder that is no longer there, which is the one that
/// was renamed. None when no folder on the way is missing.
fn below(root: PathBuf, path: &[u8]) -> Option<Vec<u8>> {
    let (mut at, mut parts) = (root, path.split(|b| *b == b'/'));
    while let Some(part) = parts.next() {
        at.push(jsr_sys::os_string(part).ok()?);
        let missing = |e: std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
        if at.symlink_metadata().is_err_and(missing) {
            let rest: Vec<_> = parts.collect();
            return (!rest.is_empty()).then(|| [&b"/"[..], &rest.join(&b'/')].concat());
        }
    }
    None
}

/// The last answers of the index, and the cards whose files are still to be looked for.
#[derive(Default)]
pub(super) struct Search {
    at: String,
    lost: Vec<Lost>,
    known: Option<Known>,
    todo: Vec<(u64, File, Lost)>,
    /// Of all that are looked for this time.
    all: Vec<Lost>,
    found: Vec<(u64, Option<Found>)>,
    begun: bool,
    /// How often the whole index was passed.
    passes: usize,
}

impl Search {
    /// The answers stay the same until the index or what is lost is another, however often is asked.
    fn know(&mut self, index: &SearchIndex, lost: &[Lost]) -> Option<&Known> {
        let old = plant("shelf-found-by-an-old-index") && self.known.is_some();
        if (self.at != index.at() || self.lost != lost || self.known.is_none()) && !old {
            self.passes += 1;
            self.known = known(lost, |visit| {
                let each = |folder: &Folder, path: Vec<u8>, place: Place| {
                    visit(&folder.path, &path, &place);
                };
                index.index().visit_places(each).is_ok()
            });
            (self.at, self.lost) = (index.at().to_owned(), lost.to_vec());
        }
        self.known.as_ref()
    }

    /// The file of this card as it was found now, and whether that is an earlier version.
    fn one(
        &mut self,
        shelf: &Shelf,
        programs: &Path,
        opened: &mut round::Opened<SearchIndex>,
        round: u64,
        (file, lost, all): (&File, &Lost, &[Lost]),
    ) -> Option<(Looked, bool)> {
        let (mine, settings) = opened.places(Some(round), None, || Mine::new(programs).ok())?;
        let index = opened.get(Some(round), (None, settings.change), || {
            mine.open_recorded().ok().map(SearchIndex::for_one_round)
        })?;
        let known = self.know(index, all)?;
        let silent = &shelf.0.silent;
        let folder = || {
            let (root, path) = (file.kept.folder.0.clone(), file.kept.path.0.clone());
            let at = PathBuf::from(jsr_sys::os_string(&root).ok()?);
            let (send, answer) = std::sync::mpsc::sync_channel(1);
            let asked = super::patiently(silent, &root, super::PATIENCE, move || {
                let _ = send.send(below(at, &path));
                Ok((0, 0))
            });
            asked.ok().and_then(|_| answer.try_recv().ok()).flatten()
        };
        find(
            file,
            lost,
            known,
            |there| look(programs, there, silent, opened, Some(round)),
            folder,
        )
    }
}

impl Board {
    /// The cards whose files can be looked for.
    fn strays(&self) -> Vec<(u64, File, Lost)> {
        let all = self.files.iter().filter(|(_, file)| {
            let own = self.guides.contains(&file.kept.folder);
            file.space.is_some() && file.state == State::Gone && file.wish.is_none() && !own
        });
        all.filter_map(|(n, file)| Some((*n, file.clone(), Lost::of(file)?)))
            .collect()
    }

    /// Nothing is offered any more, until it is looked for anew.
    pub(super) fn unfind(&mut self) {
        self.seek = true;
        if plant("shelf-found-stays-offered") {
            return;
        }
        for file in self.files.values_mut() {
            self.list |= file.found.take().is_some();
        }
    }

    /// Whether there is a lost file to look for now. While a check goes on, the index can't say
    /// yet where they are.
    pub(super) fn seeks(&mut self, search: &mut Search) -> bool {
        if !self.settled && !plant("shelf-found-during-a-check") || plant("shelf-found-never") {
            search.todo.clear();
            search.begun = false;
            return false;
        }
        if std::mem::take(&mut self.seek) {
            search.todo = self.strays();
            search.all = search.todo.iter().map(|(.., lost)| lost.clone()).collect();
            search.found.clear();
            search.begun = !search.todo.is_empty();
        }
        search.begun
    }

    /// Whether another card of this one's Space stands for that file already.
    fn has(&self, n: u64, item: &Item) -> bool {
        let Some(file) = self.files.get(&n) else {
            return true;
        };
        let there = Kept {
            folder: Bytes(item.root.clone()),
            path: Bytes(item.path.clone()),
            ..file.kept.clone()
        };
        let same = |(other, one): (&u64, &File)| {
            *other != n
                && one.space == file.space
                && one.kept.passage == there.passage
                && one_place(&one.kept, &there)
        };
        self.files.iter().any(same) && !plant("shelf-found-onto-another-card")
    }

    /// All were looked for: this is offered from now on, and nothing else.
    fn offer(&mut self, mut all: Vec<(u64, Option<Found>)>) {
        // Of two cards that lost the same contents, the one whose name is found.
        all.sort_by_key(|(n, found)| {
            let own = self.files.get(n).map(|file| name(&file.kept.path.0));
            let there = found.as_ref().map(|found| name(&found.item.path));
            (own != there, *n)
        });
        let mut given: Vec<(Option<u32>, Kept)> = Vec::new();
        for (n, found) in all {
            let found = found.filter(|found| !self.has(n, &found.item));
            let Some(file) = self.files.get_mut(&n).filter(|f| f.state == State::Gone) else {
                continue;
            };
            let found = found.filter(|found| {
                let there = Kept {
                    folder: Bytes(found.item.root.clone()),
                    path: Bytes(found.item.path.clone()),
                    ..file.kept.clone()
                };
                let twice = given.iter().any(|(space, one)| {
                    *space == file.space && one.passage == there.passage && one_place(one, &there)
                });
                let twice = twice && !plant("shelf-found-for-two-cards");
                given.push((file.space, there));
                !twice
            });
            self.list |= file.found != found;
            file.found = found;
        }
    }

    /// The file had changed when it was seen just now. A later start of the window knows it by this
    /// time: found again, contents that are older are not what the card stood for last.
    pub(super) fn saw(&mut self, n: u64) {
        let Some(file) = self.files.get_mut(&n) else {
            return;
        };
        let changed =
            file.state == State::Changed && file.space.is_some() && file.kept.mail.is_none();
        let time = (file.now.as_ref())
            .filter(|now| now.fingerprint.is_some() && file.kept.fingerprint.is_some())
            .map_or(0, |now| now.mtime);
        if changed && time > file.kept.mtime && !plant("shelf-found-change-forgotten") {
            file.kept.mtime = time;
            self.write_within(super::REST);
        }
    }

    /// The cards stand for their files at the new places, and stay all else they are. One step. What
    /// was done to a card since it was asked for counts first: it is left alone.
    fn go_on(&mut self, ready: Vec<(u64, File, Looked)>) -> Result<Vec<Value>, &'static str> {
        let (before, old) = (self.whole(), self.files.clone());
        let mut all = Vec::new();
        for (n, was, looked) in ready {
            let (Some(item), Some(now)) = (looked.item.clone(), looked.now.clone()) else {
                continue;
            };
            let still = |file: &&mut File| {
                file.space == was.space
                    && file.state == State::Gone
                    && file.found == was.found
                    && one_place(&file.kept, &was.kept)
                    && file.kept.fingerprint == was.kept.fingerprint
                    || plant("shelf-found-over-what-was-done")
            };
            if self.has(n, &item) {
                continue;
            }
            let Some(file) = self.files.get_mut(&n).filter(still) else {
                continue;
            };
            let turn = file.turn;
            file.kept.mtime = now.mtime;
            if file.kept.fingerprint == now.fingerprint {
                file.kept.size = now.size;
            }
            all.extend(self.looked(n, turn, looked));
        }
        if all.is_empty() {
            return Ok(all);
        }
        if !spaces::fits(&self.whole()) {
            self.files = old;
            return Err(ties::NO_ROOM);
        }
        self.theirs(&before);
        if !plant("shelf-found-is-no-step") {
            self.past.did(before, self.whole());
        }
        self.list = true;
        self.write_within(SOON);
        Ok(all)
    }
}

impl Shelf {
    /// Whether a check of the folders goes on. Once it has ended, moved files are looked for.
    pub fn checking(&self, goes_on: bool) {
        let mut board = self.board();
        if board.settled != goes_on {
            return;
        }
        board.settled = !goes_on;
        // This check sees where it went.
        board.missed &= !goes_on;
        board.unfind();
        drop(board);
        self.0.changed.notify_all();
    }

    /// Whether a card lost its file and nobody checked the folders since. Said once: who deleted
    /// the file for good is not looked after again and again.
    pub fn missed(&self) -> bool {
        let missed = std::mem::take(&mut self.board().missed);
        missed && !plant("shelf-lost-file-waits")
    }

    /// Looks for one lost file; after the last one the page is told of all together.
    pub(super) fn seek(
        &self,
        programs: &Path,
        opened: &mut round::Opened<SearchIndex>,
        search: &mut Search,
    ) {
        let round = self.board().round;
        if let Some((n, file, lost)) = search.todo.pop() {
            let all = std::mem::take(&mut search.all);
            let found = search.one(self, programs, opened, round, (&file, &lost, &all));
            search.all = all;
            let found = found.and_then(|(looked, earlier)| {
                let item = looked.item?;
                Some(Found { item, earlier })
            });
            search.found.push((n, found));
        }
        if search.todo.is_empty() {
            search.begun = false;
            let mut board = self.board();
            // Something changed meanwhile: it is all looked for anew.
            if !board.seek && board.settled {
                board.offer(std::mem::take(&mut search.found));
            }
        }
    }

    /// The person wants these cards to go on with the files that were found. Each is looked at once
    /// more: what was offered can be gone or another file by now.
    pub(super) fn take_up(
        &self,
        programs: &Path,
        cards: &[u64],
        opened: &mut round::Opened<SearchIndex>,
        search: &mut Search,
        out: &Out,
    ) {
        let (strays, round) = {
            let board = self.board();
            (board.strays(), board.round)
        };
        let all: Vec<_> = strays.iter().map(|(.., lost)| lost.clone()).collect();
        let mut ready = Vec::new();
        for (n, file, lost) in strays {
            let Some(offered) = file.found.clone().filter(|_| cards.contains(&n)) else {
                continue;
            };
            let again = search.one(self, programs, opened, round, (&file, &lost, &all));
            let again = again.filter(|(looked, earlier)| {
                looked.item.as_ref().is_some_and(|item| {
                    let now = Found {
                        item: item.clone(),
                        earlier: *earlier,
                    };
                    now == offered
                })
            });
            ready.extend(again.map(|(looked, _)| (n, file, looked)));
        }
        // What another window did to a card meanwhile counts first.
        if let Ok(places) = jsr_sys::Places::find()
            && !plant("shelf-found-other-window-unheard")
        {
            self.news(&places);
        }
        let done = {
            let mut board = self.board();
            let done = board.go_on(ready);
            // It is not where it was offered any more: the next check says where it is.
            let over = done.is_ok() && !plant("shelf-found-gone-stays-offered");
            for n in cards.iter().filter(|_| over) {
                let file = board.files.get_mut(n);
                board.list |= file.is_some_and(|file| file.found.take().is_some());
            }
            done
        };
        match done {
            Ok(files) => {
                let taken = files.len();
                files.into_iter().for_each(|told| out(told));
                out(json!({"kind":"space","followed":{"cards":taken,"left":cards.len()-taken}}));
            }
            Err(why) => out(json!({"kind":"space","refused":why})),
        }
    }
}

#[cfg(test)]
mod tests;
