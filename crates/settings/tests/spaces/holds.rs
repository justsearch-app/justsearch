//! What must hold of one state out of two: `wrongs` names all that does not. Each question is asked
//! of one thing at a time (a card, where it lies, a stroke on it), by what it was, what each side
//! made of it and what came out. How `merge.rs` goes about it is not looked at.
use super::super::*;
use super::deeds::{added, one_file};
use std::collections::{BTreeMap, BTreeSet, HashSet};

thread_local! {
    static ASKED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// Runs this with the question asked that the games leave out for what is left open.
pub fn asked<T>(fault: &'static str, run: impl FnOnce() -> T) -> T {
    ASKED.set(Some(fault));
    let done = run();
    ASKED.set(None);
    done
}

/// Whether this is left out, see `open` in `games.rs`.
pub fn known(fault: &'static str) -> bool {
    ASKED.get() != Some(fault)
}

type Strokes = BTreeMap<u64, Arc<Drawn>>;

/// All of one state by its number, with the number of the Space it is in.
struct Things<'a> {
    cards: BTreeMap<u64, (u32, &'a Kept)>,
    groups: BTreeMap<u64, (u32, &'a Group)>,
    lines: BTreeMap<u64, (u32, &'a Link)>,
    spaces: BTreeMap<u32, &'a Space>,
}

impl<'a> Things<'a> {
    fn of(all: &'a Spaces) -> Self {
        let each = || all.spaces.iter();
        Self {
            cards: (each().flat_map(|s| s.files.iter().map(|one| (one.id, (s.id, one))))).collect(),
            groups: (each().flat_map(|s| s.groups.iter().map(|one| (one.id, (s.id, one)))))
                .collect(),
            lines: (each().flat_map(|s| s.links.iter().map(|one| (one.id, (s.id, one))))).collect(),
            spaces: each().map(|space| (space.id, space)).collect(),
        }
    }

    fn home(&self, card: u64) -> Option<u32> {
        self.cards.get(&card).map(|(space, _)| *space)
    }

    /// Of a card or a group.
    fn end(&self, id: u64) -> Option<u32> {
        let group = || self.groups.get(&id).map(|(space, _)| *space);
        self.home(id).or_else(group)
    }

    fn groups_of(&self, card: u64) -> BTreeSet<u64> {
        let all = self.groups.values();
        let with = all.filter(|(_, group)| group.cards.contains(&card));
        with.map(|(_, group)| group.id).collect()
    }
}

/// What a card's file became, the stronger the later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Became {
    Same,
    /// Only noticed that it changed.
    Noticed,
    /// Its new contents were used, a mail stands elsewhere or is worded anew, another chosen
    /// folder tells the same place.
    Seen,
    /// Its whole chosen folder is at another place.
    Folder,
    /// Somebody gave the card the file it stands for now.
    Given,
}

fn became(was: &Kept, now: &Kept) -> Became {
    let anew = |old: &Mail, new: &Mail| {
        old.reader != new.reader && {
            let named = |mail: &Mail| {
                (
                    mail.number,
                    mail.subject.clone(),
                    mail.from.clone(),
                    mail.date.clone(),
                )
            };
            named(old) == named(new)
        }
    };
    let mail = match (&was.mail, &now.mail) {
        (None, None) => true,
        (Some(old), Some(new)) => old.print == new.print || anew(old, new),
        _ => false,
    };
    if was.place() != now.place() {
        return match was.folder != now.folder && was.path == now.path {
            true => Became::Folder,
            false => Became::Given,
        };
    }
    if !mail {
        Became::Given
    } else if file(was) == file(now) {
        Became::Same
    } else if now.mail.is_none()
        && was.mtime != now.mtime
        && (&was.fingerprint, was.size) == (&now.fingerprint, now.size)
    {
        Became::Noticed
    } else {
        Became::Seen
    }
}

/// The card without where it lies, how far it was read, what it shows and what is drawn on it.
fn file(card: &Kept) -> Kept {
    Kept {
        spot: Spot {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
            own: false,
        },
        view: None,
        face: None,
        drawn: Vec::new(),
        ..card.clone()
    }
}

fn strokes(all: &[Arc<Drawn>]) -> Strokes {
    all.iter().map(|one| (one.id, one.clone())).collect()
}

fn drew(was: &[Arc<Drawn>], now: &[Arc<Drawn>]) -> bool {
    now.iter().any(|one| !was.contains(one))
}

/// What this side has where it changed it, else what the other one has.
fn pick<'a, T: PartialEq>(was: &T, mine: &'a T, theirs: &'a T) -> &'a T {
    if mine == was { theirs } else { mine }
}

/// Taken away on one side a stroke is gone, unless the other one changed it.
fn both_drew(was: &[Arc<Drawn>], mine: &[Arc<Drawn>], theirs: &[Arc<Drawn>]) -> Strokes {
    let (was, mine, theirs) = (strokes(was), strokes(mine), strokes(theirs));
    let ids: BTreeSet<_> = mine.keys().chain(theirs.keys()).collect();
    let stays = |id: &u64| match (was.get(id), mine.get(id), theirs.get(id)) {
        (Some(was), Some(mine), Some(theirs)) => Some(pick(was, mine, theirs)),
        (Some(was), Some(one), None) | (Some(was), None, Some(one)) => (one != was).then_some(one),
        // Brought back while it was there: it stays as it is there.
        (None, one, other) => other.or(one),
        _ => None,
    };
    let all = ids.into_iter();
    all.filter_map(|id| Some((*id, stays(id)?.clone())))
        .collect()
}

/// What was done in a Space, and not only learned by looking at its files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    Nothing,
    /// Something was only taken away.
    Less,
    More,
}

pub fn done(was: &Space, now: &Space) -> Done {
    let old = |id: u64| was.files.iter().find(|file| file.id == id);
    let card = |now: &Kept| {
        old(now.id).is_none_or(|was| {
            let file = match became(was, now) {
                Became::Given => true,
                // The contents of a mailbox are nothing of a mail.
                _ => now.mail.is_none() && was.fingerprint != now.fingerprint,
            };
            file || (was.spot, was.view) != (now.spot, now.view) || drew(&was.drawn, &now.drawn)
        })
    };
    let group = |now: &Group| {
        let was = was.groups.iter().find(|was| was.id == now.id);
        was.is_none_or(|was| {
            was.name != now.name || now.cards.iter().any(|card| !was.cards.contains(card))
        })
    };
    let by = |space: &Space| space.made.as_ref().map(|made| (made.turn, made.theirs));
    if was.name != now.name
        || now.files.iter().any(card)
        || now.groups.iter().any(group)
        || now.links.iter().any(|line| !was.links.contains(line))
        || drew(&was.drawn, &now.drawn)
        || by(was) != by(now)
    {
        return Done::More;
    }
    let size = |space: &Space| {
        let on = space.files.iter().map(|file| file.drawn.len());
        let cards = space.groups.iter().map(|group| group.cards.len());
        (
            (space.files.len(), space.groups.len(), space.links.len()),
            space.drawn.len() + on.sum::<usize>() + cards.sum::<usize>(),
        )
    };
    match size(was) == size(now) {
        true => Done::Nothing,
        false => Done::Less,
    }
}

/// What came out, and what the window was told about its numbers.
pub struct Came<'a> {
    pub all: &'a Spaces,
    pub renumbered: &'a [(u32, u32)],
    /// None where nobody asks for them.
    pub twins: Option<&'a [(u64, u64)]>,
}

/// The same with other numbers: of Spaces, and of cards that are one with another.
pub fn renamed(all: &Spaces, spaces: &[(u32, u32)], cards: &[(u64, u64)]) -> Spaces {
    let mut all = all.clone();
    let space = |id: u32| {
        let new = spaces.iter().find(|(from, _)| *from == id);
        new.map_or(id, |(_, to)| *to)
    };
    let card = |id: &mut u64| {
        let new = cards.iter().find(|(from, _)| from == id);
        *id = new.map_or(*id, |(_, to)| *to);
    };
    all.current = space(all.current);
    for one in &mut all.spaces {
        one.id = space(one.id);
        one.files.iter_mut().for_each(|file| card(&mut file.id));
        for group in &mut one.groups {
            group.cards.iter_mut().for_each(card);
        }
        for line in &mut one.links {
            card(&mut line.from);
            card(&mut line.to);
        }
    }
    all
}

/// The cards of `side` that became one with a card of the same file on the other side.
fn twins(side: &Spaces, was: &Things, other: &Things, now: &Things) -> Vec<(u64, u64)> {
    let mut found = Vec::new();
    for space in &side.spaces {
        let here = Some(space.id);
        for own in &space.files {
            if was.home(own.id) == here || now.home(own.id) == here {
                continue;
            }
            // One that both have never gives way to a new one.
            if added(own.id) || other.cards.contains_key(&own.id) {
                continue;
            }
            let one = now.cards.values().find(|(home, one)| {
                Some(*home) == here
                    && one_file(one, own)
                    && !added(one.id)
                    && other.cards.contains_key(&one.id)
            });
            let one = one.map(|(_, one)| *one);
            found.extend(one.map(|one| (own.id, one.id)));
        }
    }
    found
}

/// Without the cards that are one with another now, whose number stands wherever theirs stood.
fn as_one(side: &Spaces, twins: &[(u64, u64)]) -> Spaces {
    let mut side = side.clone();
    for space in &mut side.spaces {
        let gone = |file: &Kept| twins.iter().any(|(from, _)| *from == file.id);
        space.files.retain(|file| !gone(file));
    }
    renamed(&side, &[], twins)
}

pub fn wrongs(was: &Spaces, mine: &Spaces, theirs: &Spaces, came: &Came) -> Vec<String> {
    let mut wrong = Vec::new();
    let mine = renamed(mine, came.renumbered, &[]);
    let (b, now) = (Things::of(was), Things::of(came.all));
    once(came.all, &b, (&mine, theirs), &mut wrong);
    let (here, there) = (Things::of(&mine), Things::of(theirs));
    let (own, other) = (
        twins(&mine, &b, &there, &now),
        twins(theirs, &b, &here, &now),
    );
    if let Some(told) = came.twins {
        let untold = own.iter().filter(|one| !told.contains(one));
        wrong.extend(untold.map(|one| format!("not told that {one:?} are one card")));
    }
    for (id, one) in &other {
        // The one that was saved first stays, unless the card is older than both.
        if b.home(*one).is_none() {
            wrong.push(format!("card {id} was saved first and gave way to {one}"));
        }
    }
    let mut more = BTreeMap::<u64, More>::new();
    for (side, other, twins) in [(&here, &there, &own), (&there, &here, &other)] {
        for (id, one) in twins {
            let of = |all: &Things| all.cards.get(id).map(|(_, card)| card.drawn.clone());
            let was = of(&b).unwrap_or_default();
            let drawn = both_drew(&was, &of(side).unwrap(), &of(other).unwrap_or(was.clone()));
            let more = more.entry(*one).or_default();
            more.drawn.extend(drawn);
            more.groups.extend(side.groups_of(*id));
        }
    }
    let (m, t) = (as_one(&mine, &own), as_one(theirs, &other));
    let table = Table {
        sides: [&here, &there],
        b: &b,
        m: &Things::of(&m),
        t: &Things::of(&t),
        now: &now,
        more,
    };
    table.spaces(&mut wrong);
    table.cards(&mut wrong);
    table.groups(&mut wrong);
    table.lines(&mut wrong);
    let front = m.current;
    if now.spaces.contains_key(&front) && came.all.current != front {
        wrong.push(format!("not Space {front} is in front"));
    }
    wrong
}

/// Nothing is there twice.
fn once(all: &Spaces, was: &Things, sides: (&Spaces, &Spaces), wrong: &mut Vec<String>) {
    let mut seen = HashSet::new();
    let mut number = |what: &str, id: u64| {
        if !seen.insert((what.to_owned(), id)) {
            wrong.push(format!("{what} {id} is there twice"));
        }
    };
    for space in &all.spaces {
        number("Space", u64::from(space.id));
        let groups = space.groups.iter().map(|group| group.id);
        let lines = space.links.iter().map(|line| line.id);
        let cards = space.files.iter().map(|file| file.id);
        cards
            .chain(groups)
            .chain(lines)
            .for_each(|id| number("thing", id));
    }
    let new = |side: &Spaces, space: u32, id: u64| {
        let mut own = side.spaces.iter().filter(|one| one.id == space);
        let there = own.any(|one| one.files.iter().any(|file| file.id == id));
        there && was.home(id) != Some(space)
    };
    for space in &all.spaces {
        for (n, one) in space.files.iter().enumerate() {
            for other in &space.files[n + 1..] {
                // Of two that were there before and are of one file now nothing says that one goes.
                let old = [one, other].map(|card| was.cards.contains_key(&card.id));
                // One was taken out and put in again on the side that has not the other.
                let again = |one: &Kept, other: &Kept| {
                    let has = |side: &Spaces, id: u64| {
                        side.spaces
                            .iter()
                            .any(|space| space.files.iter().any(|file| file.id == id))
                    };
                    [sides.0, sides.1].iter().any(|side| {
                        was.cards.contains_key(&one.id) && !has(side, one.id) && has(side, other.id)
                    })
                };
                let again = (again(one, other) || again(other, one)) && known("put in again");
                let both = |side: &Spaces| {
                    [one, other].iter().all(|card| {
                        side.spaces.iter().any(|all| {
                            all.id == space.id
                                && all
                                    .files
                                    .iter()
                                    .any(|file| file.id == card.id && one_file(file, one))
                        })
                    })
                };
                let again = again || both(sides.0) || both(sides.1);
                // Only one side has this Space: what is in it stays as it is there.
                let knows = |side: &Spaces| side.spaces.iter().any(|one| one.id == space.id);
                let again = again || !knows(sides.0) || !knows(sides.1);
                if one_file(one, other)
                    && old != [true, true]
                    && !added(one.id)
                    && !added(other.id)
                    && !again
                {
                    wrong.push(format!("cards {} and {} are of one file", one.id, other.id));
                }
                let across = |one: &Kept, other: &Kept| {
                    new(sides.0, space.id, one.id) && new(sides.1, space.id, other.id)
                };
                if (one.spot.x, one.spot.y) == (other.spot.x, other.spot.y)
                    && (across(one, other) || across(other, one))
                {
                    wrong.push(format!("card {} lies over {}", one.id, other.id));
                }
            }
        }
    }
}

struct Table<'a> {
    b: &'a Things<'a>,
    m: &'a Things<'a>,
    t: &'a Things<'a>,
    now: &'a Things<'a>,
    /// Those of the two sides with all their cards.
    sides: [&'a Things<'a>; 2],
    more: BTreeMap<u64, More>,
}

/// What a card has from those that became one with it.
#[derive(Clone, Default)]
struct More {
    drawn: Strokes,
    groups: BTreeSet<u64>,
}

impl Table<'_> {
    fn spaces(&self, wrong: &mut Vec<String>) {
        let ids: BTreeSet<_> = [self.b, self.m, self.t]
            .iter()
            .flat_map(|all| all.spaces.keys())
            .collect();
        for id in self.now.spaces.keys() {
            // There is always one.
            let only =
                self.now.spaces.len() == 1 && *self.now.spaces[id] == Spaces::default().spaces[0];
            if !ids.contains(id) && !only {
                wrong.push(format!("Space {id} comes from nowhere"));
            }
        }
        for id in ids {
            let (was, now) = (self.b.spaces.get(id), self.now.spaces.get(id));
            let [one, other] = self.sides.map(|side| side.spaces.get(id));
            match (one, other) {
                (Some(mine), Some(theirs)) => {
                    let Some(now) = now else {
                        wrong.push(format!("Space {id} is lost"));
                        continue;
                    };
                    if was.is_none() {
                        self.one_new(mine, theirs, now, wrong);
                    }
                    let empty = Space::default();
                    let old: &Space = was.map_or(&empty, |was| was);
                    let name = pick(&old.name, &mine.name, &theirs.name);
                    // Two new ones of a number that are the same one have two names.
                    if now.name != *name && (was.is_some() || now.name != theirs.name) {
                        wrong.push(format!("Space {id}: not named {name:?}"));
                    }
                    if strokes(&now.drawn) != both_drew(&old.drawn, &mine.drawn, &theirs.drawn) {
                        wrong.push(format!("Space {id}: not what was drawn on its ground"));
                    }
                    if let (Some(old), Some(mine), Some(theirs)) =
                        (&old.made, &mine.made, &theirs.made)
                    {
                        let Some(made) = &now.made else {
                            wrong.push(format!("Space {id}: an assistant made it"));
                            continue;
                        };
                        let side = if mine.theirs { one } else { other };
                        let before = self.b.spaces[id];
                        let still = !old.theirs
                            || side.is_some_and(|side| done(before, side) != Done::Nothing);
                        let expected = if mine.theirs == theirs.theirs {
                            mine.theirs
                        } else {
                            still
                        };
                        if (made.theirs, made.turn) != (expected, theirs.turn) {
                            wrong.push(format!(
                                "Space {id}: the person's: {expected}, turn {}",
                                theirs.turn
                            ));
                        }
                    }
                }
                (Some(own), None) | (None, Some(own)) => {
                    let done = was.map_or(Done::More, |was| done(was, own));
                    match now {
                        None if done == Done::More => wrong.push(format!("Space {id} is lost")),
                        Some(_) if done == Done::Nothing && self.now.spaces.len() > 1 => {
                            wrong.push(format!("Space {id} was removed and is there"));
                        }
                        Some(now)
                            if done != Done::Nothing
                                && (now.name != own.name
                                    || strokes(&now.drawn) != strokes(&own.drawn)
                                    || now.made != own.made) =>
                        {
                            wrong.push(format!("Space {id} is not as it was left"));
                        }
                        _ => {}
                    }
                }
                (None, None) => {
                    if now.is_some_and(|now| **now != Spaces::default().spaces[0]) {
                        wrong.push(format!("Space {id} was removed by both and is there"));
                    }
                }
            }
        }
    }

    /// Two new Spaces of one number that became one: something is in both, or nothing is lost.
    fn one_new(&self, mine: &Space, theirs: &Space, now: &Space, wrong: &mut Vec<String>) {
        let card = |card: &Kept| theirs.files.iter().any(|other| other.id == card.id);
        let drawn = |one: &Arc<Drawn>| theirs.drawn.iter().any(|other| other.id == one.id);
        if mine.files.iter().any(card) || mine.drawn.iter().any(drawn) {
            return;
        }
        let empty = mine.files.is_empty() && mine.drawn.is_empty();
        if !(empty && (mine.name == now.name || known("empty and of one number"))) {
            wrong.push(format!("two new Spaces are one: {:?}", mine.name));
        }
    }

    fn cards(&self, wrong: &mut Vec<String>) {
        let ids: BTreeSet<_> = [self.b, self.m, self.t, self.now]
            .iter()
            .flat_map(|all| all.cards.keys())
            .collect();
        for id in ids {
            let was = self.b.cards.get(id);
            let now = self.now.cards.get(id);
            let (one, other) = (self.m.cards.get(id), self.t.cards.get(id));
            let mut say = |what: &str| wrong.push(format!("card {id}: {what}"));
            match (one, other) {
                (Some(mine), Some(theirs)) => match now {
                    Some(now) => self.both(was, mine, theirs, now, &mut say),
                    None => say("is lost"),
                },
                (Some(own), None) | (None, Some(own)) => {
                    let gone = if one.is_some() { self.t } else { self.m };
                    let stays = was.is_none_or(|was| {
                        was.0 != own.0
                            || became(was.1, own.1) == Became::Given
                            || drew(&was.1.drawn, &own.1.drawn)
                            // With its whole Space, in which something else was done.
                            || !gone.spaces.contains_key(&own.0) && self.back(own.0)
                    });
                    match now {
                        Some(_) if !stays => say("was taken out and is there"),
                        None if stays => say("is lost"),
                        Some(now) => {
                            if now.0 != own.0 {
                                say(&format!("is in Space {} and not in {}", now.0, own.0));
                            }
                            if file(now.1) != file(own.1) {
                                say("is not of the file it was of");
                            }
                            if (now.1.view, &now.1.face) != (own.1.view, &own.1.face) {
                                say("does not show what it showed");
                            }
                            if now.1.spot != own.1.spot && !self.below(*id, own, now) {
                                say("does not lie where it lay");
                            }
                            if !self.all_drawn(now.1, &mut strokes(&own.1.drawn)) {
                                say("has not what was drawn on it");
                            }
                        }
                        None => {}
                    }
                }
                (None, None) if now.is_some() => say("comes from nowhere"),
                (None, None) => {}
            }
        }
    }

    /// New here, over one that is new there: it was laid below that.
    fn below(&self, id: u64, own: &(u32, &Kept), now: &(u32, &Kept)) -> bool {
        let new =
            |all: &Things, id: u64| all.home(id) == Some(own.0) && self.b.home(id) != Some(own.0);
        let mut over = self
            .t
            .cards
            .iter()
            .filter(|(other, _)| **other != id && new(self.t, **other));
        let place = |card: &Kept| (card.spot.x, card.spot.y);
        new(self.m, id)
            && over.any(|(_, (_, other))| place(other) == place(own.1))
            && now.1.spot.x == own.1.spot.x
            && now.1.spot.y > own.1.spot.y
    }

    /// Whether that is on the card, with what comes from others that are one with it.
    fn all_drawn(&self, now: &Kept, drawn: &mut Strokes) -> bool {
        let more = self.more.get(&now.id).cloned().unwrap_or_default();
        let is = strokes(&now.drawn);
        for (id, one) in more.drawn {
            // Of a stroke that both have, each in its own form, one is there.
            if !drawn.contains_key(&id) || is.get(&id) == Some(&one) {
                drawn.insert(id, one);
            }
        }
        is == *drawn
    }

    fn both(
        &self,
        was: Option<&(u32, &Kept)>,
        mine: &(u32, &Kept),
        theirs: &(u32, &Kept),
        now: &(u32, &Kept),
        say: &mut impl FnMut(&str),
    ) {
        let id = now.1.id;
        let home = was.map_or(mine.0, |was| *pick(&was.0, &mine.0, &theirs.0));
        if now.0 != home {
            say(&format!("is in Space {} and not in {home}", now.0));
        }
        let none = Vec::new();
        let old = was.map_or(&none, |was| &was.1.drawn);
        let mut drawn = both_drew(old, &mine.1.drawn, &theirs.1.drawn);
        if !self.all_drawn(now.1, &mut drawn) {
            say("has not what was drawn on it");
        }
        // Brought back by a step while it was there: it is one of the two.
        let Some(was) = was else {
            return;
        };
        let (here, there) = (became(was.1, mine.1), became(was.1, theirs.1));
        let of = match here {
            Became::Same | Became::Noticed if there != Became::Same => theirs,
            _ if there > here => theirs,
            _ => mine,
        };
        if file(now.1) != file(of.1) {
            say(&format!(
                "is not of the file it was given: here {here:?}, there {there:?}"
            ));
        }
        if now.1.view != *pick(&was.1.view, &mine.1.view, &theirs.1.view) {
            say("is not read as far as it was");
        }
        if now.1.face != *pick(&was.1.face, &mine.1.face, &theirs.1.face) {
            say("does not show what it showed");
        }
        let spot = match (mine.0 == home, theirs.0 == home) {
            // Sent there by both: nothing says which place counts.
            (true, true) if was.0 != home && now.1.spot == theirs.1.spot => theirs.1.spot,
            (true, true) => *pick(&was.1.spot, &mine.1.spot, &theirs.1.spot),
            (true, false) => mine.1.spot,
            _ => theirs.1.spot,
        };
        if now.1.spot != spot && !self.below(id, mine, now) {
            say("does not lie where it was laid");
        }
    }

    fn groups(&self, wrong: &mut Vec<String>) {
        for (id, (space, _)) in &self.now.cards {
            let of = |all: &Things| all.cards.contains_key(id).then(|| all.groups_of(*id));
            let (was, mine, theirs) = (of(self.b), of(self.m), of(self.t));
            let mut may: Vec<BTreeSet<u64>> = match (mine, theirs) {
                (Some(mine), Some(theirs)) => {
                    let was = was.unwrap_or_default();
                    match (mine == was, theirs == was) {
                        (true, _) => vec![theirs],
                        (_, true) => vec![mine],
                        // A card is in one group at most, and nothing says in which of two.
                        _ => vec![mine, theirs],
                    }
                }
                (Some(own), None) | (None, Some(own)) => {
                    let gone = if self.m.cards.contains_key(id) {
                        self.t
                    } else {
                        self.m
                    };
                    // Taken out there and still here for its own sake: its group is asked nothing.
                    if self.b.home(*id) == Some(*space) && gone.spaces.contains_key(space) {
                        continue;
                    }
                    vec![own]
                }
                _ => continue,
            };
            // Two that are one now: it is in the group that either was in.
            if let Some(more) = self.more.get(id).filter(|more| !more.groups.is_empty()) {
                let all: Vec<_> = may.iter().flatten().chain(&more.groups).copied().collect();
                may = all.into_iter().map(|one| BTreeSet::from([one])).collect();
            }
            let is = self.now.groups_of(*id);
            if may.contains(&is) {
                continue;
            }
            let says = format!("card {id} is in {is:?} and not in one of {may:?}");
            match is.first() {
                // Taken apart on one side, and something put into it on the other: it stays.
                Some(group) if self.grew(*group) => {}
                Some(_) => wrong.push(says),
                None => {
                    // Its group is where the other cards are.
                    let apart = |group: &u64| {
                        self.now
                            .groups
                            .get(group)
                            .is_some_and(|(home, _)| home != space)
                    };
                    if !may.iter().flatten().any(apart) {
                        wrong.push(says);
                    }
                }
            }
        }
        for (id, (_, now)) in &self.now.groups {
            let of = |all: &Things| all.groups.get(id).map(|(_, group)| group.name.clone());
            let (was, mine, theirs) = (of(self.b), of(self.m), of(self.t));
            let name = match (mine, theirs) {
                (Some(mine), Some(theirs)) => match was {
                    Some(was) => pick(&was, &mine, &theirs).clone(),
                    None => continue,
                },
                (Some(own), None) | (None, Some(own)) => own,
                (None, None) => {
                    wrong.push(format!("group {id} comes from nowhere"));
                    continue;
                }
            };
            if now.name != name {
                wrong.push(format!("group {id} is not named {name:?}"));
            }
        }
    }

    /// Whether this Space is there for what was in it, and not since there is always one.
    fn back(&self, space: u32) -> bool {
        let only = self.now.spaces.len() == 1;
        let empty = |now: &&Space| only && *now == &Spaces::default().spaces[0];
        self.now.spaces.get(&space).is_some_and(|now| !empty(now))
    }

    /// A group that one side took apart, and the other put a card into or named anew.
    fn grew(&self, id: u64) -> bool {
        let of = |all: &Things| all.groups.get(&id).map(|(_, group)| (*group).clone());
        let Some(was) = of(self.b) else {
            return false;
        };
        let ((Some(own), None) | (None, Some(own))) = (of(self.m), of(self.t)) else {
            return false;
        };
        own.name != was.name || own.cards.iter().any(|card| !was.cards.contains(card))
    }

    fn lines(&self, wrong: &mut Vec<String>) {
        let ids: BTreeSet<_> = [self.b, self.m, self.t, self.now]
            .iter()
            .flat_map(|all| all.lines.keys())
            .collect();
        for id in ids {
            let of = |all: &Self, which: fn(&Self) -> &Things| {
                which(all)
                    .lines
                    .get(id)
                    .map(|(space, line)| (*space, (*line).clone()))
            };
            let was = of(self, |all| all.b);
            let (mine, theirs) = (of(self, |all| all.m), of(self, |all| all.t));
            let now = of(self, |all| all.now);
            let together = |line: &Link| {
                let ends = (self.now.end(line.from), self.now.end(line.to));
                ends.0.is_some() && ends.0 == ends.1 && line.from != line.to
            };
            let pair = |line: &Link| (line.from.min(line.to), line.from.max(line.to));
            let another = |line: &Link| {
                self.now
                    .lines
                    .values()
                    .any(|(_, one)| pair(one) == pair(line))
            };
            let line = match (&mine, &theirs) {
                (Some((_, mine)), Some((_, theirs))) => match &was {
                    Some((_, was)) => pick(was, mine, theirs).clone(),
                    None => theirs.clone(),
                },
                (Some((space, own)), None) | (None, Some((space, own))) => {
                    let gone = if mine.is_some() { self.t } else { self.m };
                    match &was {
                        Some((home, was)) if gone.spaces.contains_key(home) => {
                            // Taken out for its own sake, and not since one end went elsewhere.
                            let ends = (gone.end(was.from), gone.end(was.to));
                            if ends == (Some(*home), Some(*home))
                                && space == home
                                && was == own
                                && now.is_some()
                            {
                                wrong.push(format!("line {id} was taken out and is there"));
                            }
                            continue;
                        }
                        // Taken out there, where its ends were by then.
                        Some((_, was))
                            if gone.end(was.from).is_some() && gone.end(was.to).is_some() =>
                        {
                            continue;
                        }
                        _ => own.clone(),
                    }
                }
                (None, None) => {
                    if now.is_some() {
                        wrong.push(format!("line {id} comes from nowhere"));
                    }
                    continue;
                }
            };
            match now {
                Some((_, now)) if now != line => {
                    wrong.push(format!("line {id} is not {line:?}"));
                }
                None if together(&line) && !another(&line) => {
                    wrong.push(format!("line {id} is lost: {line:?}"));
                }
                _ => {}
            }
        }
    }
}
