//! What a person, their other window or an assistant can do to the Spaces, one deed at a time.
use super::super::*;
use jsr_settings::spaces::FRESH;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Put,
    /// Kept by the first stroke on it.
    PutDrawn,
    TakeOut,
    Lay,
    Send,
    SendGroup,
    /// The card gets its lost file at a new place: as it was, with another time, or changed.
    Give,
    GiveCopied,
    GiveChanged,
    /// Another mail of the mailbox is put in the place of a lost one.
    GiveMail,
    /// The chosen folder was moved and chosen anew.
    Folder,
    /// The same place, told by another chosen folder.
    Told,
    /// Only that the file has another time by now, and then that its new contents were used.
    Notice,
    Use,
    Read,
    Show,
    Reword,
    Stand,
    /// Each window lists the cards as it came to know them, and saves them so.
    Order,
    Gather,
    NameGroup,
    Join,
    Leave,
    Ungroup,
    Line,
    LineToGroup,
    WordLine,
    Unline,
    Make,
    /// As a JustSearch from before numbered a new Space: two windows can give the same number.
    MakeNext,
    /// The same, and something is drawn on its ground.
    MakeDrawn,
    Name,
    Remove,
    Draw,
    Redraw,
    Rub,
    DrawGround,
    RubGround,
    /// One step back.
    Back,
    /// By an assistant: a Space of its own, a correction of it, a card in one of the person's.
    Collect,
    Correct,
    Add,
}
use What::*;

pub const ALL: [What; 42] = [
    Put,
    PutDrawn,
    TakeOut,
    Lay,
    Send,
    SendGroup,
    Give,
    GiveCopied,
    GiveChanged,
    GiveMail,
    Folder,
    Told,
    Notice,
    Use,
    Read,
    Show,
    Reword,
    Stand,
    Order,
    Gather,
    NameGroup,
    Join,
    Leave,
    Ungroup,
    Line,
    LineToGroup,
    WordLine,
    Unline,
    Make,
    MakeNext,
    MakeDrawn,
    Name,
    Remove,
    Draw,
    Redraw,
    Rub,
    DrawGround,
    RubGround,
    Back,
    Collect,
    Correct,
    Add,
];

impl What {
    pub fn assistants(self) -> bool {
        matches!(self, Collect | Correct | Add)
    }

    /// No step, and it makes no Space the person's.
    fn looks(self) -> bool {
        matches!(
            self,
            Folder | Told | Notice | Use | Read | Show | Reword | Stand | Order
        )
    }
}

/// `on`: which of the things that are there, counted round. `way`: where to, or which other one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Deed {
    pub what: What,
    pub on: usize,
    pub way: usize,
}

impl std::fmt::Debug for Deed {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{:?}({}, {})", self.what, self.on, self.way)
    }
}

/// Cards from here on were put in by an assistant.
const ADDED: u64 = 1 << 40;

pub fn added(card: u64) -> bool {
    (ADDED..2 * ADDED).contains(&card)
}

/// The files there are: four, a passage of the first, and three mails of one mailbox.
fn file(which: usize, id: u64) -> Kept {
    let which = which % 8;
    let name = ["a", "b", "c", "d", "a", "in.mbox", "in.mbox", "in.mbox"][which];
    let mut card = match which {
        4 => passage(name.as_bytes(), "a few words"),
        5.. => Kept {
            path: Bytes(name.into()),
            ..mail(id, which as u64, "Swifts")
        },
        _ => kept(name.as_bytes()),
    };
    card.id = id;
    card.fingerprint = Some(format!("{:02x}", 16 + which % 4).repeat(32));
    card.view = None;
    card.spot.own = false;
    card
}

/// One window: how it is now, and the steps it can take back, before and after each.
#[derive(Clone)]
pub struct Window {
    now: Spaces,
    past: Vec<(Spaces, Spaces)>,
    /// How many of these steps were there when it began.
    old: usize,
    /// The mails were read in other words, and none is there in the old ones any more.
    reworded: bool,
}

impl Window {
    pub fn new() -> Self {
        Self {
            now: Spaces::default(),
            past: Vec::new(),
            old: 0,
            reworded: false,
        }
    }

    pub fn now(&self) -> &Spaces {
        &self.now
    }

    /// Those of its own.
    pub fn steps(&self) -> &[(Spaces, Spaces)] {
        &self.past[self.old.min(self.past.len())..]
    }

    /// One that begins as this one is now, and goes on with these deeds.
    pub fn plays(&self, side: u64, deeds: &[Deed]) -> Self {
        let mut window = Self {
            old: self.past.len(),
            ..self.clone()
        };
        for (deed, n) in deeds.iter().zip(1..) {
            window.does(*deed, side * 1_000_000 + n * 100);
        }
        window
    }

    /// `new`: this deed's own numbers begin here.
    fn does(&mut self, deed: Deed, new: u64) {
        let mail = || deed.what == GiveMail || file(deed.way, 0).mail.is_some();
        if self.reworded && matches!(deed.what, Put | PutDrawn | GiveMail) && mail() {
            return;
        }
        let before = self.now.clone();
        let after = if deed.what == Back {
            match self.past.pop() {
                Some((goal, was)) => {
                    let (was, goal) = asked_for(&was, &goal, &before);
                    step(&was, &goal, &before, added)
                }
                None => before,
            }
        } else {
            let mut after = before.clone();
            change_one(&mut after, deed, new);
            follow(&before, &mut after);
            if !deed.what.looks() && !deed.what.assistants() {
                theirs(&before, &mut after);
                if after != before {
                    self.past.push((before.clone(), after.clone()));
                }
            }
            self.reworded |= deed.what == Reword && after != before;
            after
        };
        self.now = after;
    }
}

/// A step as the window asks for it (`shelf/past.rs`): from what to what.
pub fn asked_for(was: &Spaces, goal: &Spaces, now: &Spaces) -> (Spaces, Spaces) {
    let sides = (was, goal);
    let (was, mut goal) = (read_on(was, sides, now), read_on(goal, sides, now));
    // A card that the step took away and that is here again was put here since.
    for space in &mut goal.spaces {
        let elsewhere = |id| home(now, id).is_some_and(|there| there != space.id);
        let taken = |id| home(&was, id).is_none() && elsewhere(id);
        space.files.retain(|file| !taken(file.id));
    }
    (came_back(&was, &goal, now), goal)
}

/// The Space this card is in.
fn home(all: &Spaces, card: u64) -> Option<u32> {
    let mut spaces = all.spaces.iter();
    let space = spaces.find(|space| space.files.iter().any(|file| file.id == card));
    space.map(|space| space.id)
}

/// How far a file was read, and what was seen of it since, is no part of a step. The place it gave
/// a card is.
fn read_on(all: &Spaces, (was, goal): (&Spaces, &Spaces), now: &Spaces) -> Spaces {
    let of = |all: &Spaces, id: u64| {
        let mut files = all.spaces.iter().flat_map(|space| &space.files);
        files.find(|file| file.id == id).cloned()
    };
    let one_place = |one: &Kept, other: &Kept| {
        let print = |of: &Kept| of.mail.as_ref().map(|mail| mail.print.clone());
        one.place() == other.place() && print(one) == print(other)
    };
    let mut all = all.clone();
    for file in all.spaces.iter_mut().flat_map(|space| &mut space.files) {
        let old = of(was, file.id);
        let gave = old.filter(|old| of(goal, file.id).is_some_and(|new| !one_place(old, &new)));
        let is = match (of(now, file.id), gave) {
            (Some(now), Some(old)) if one_place(&now, &old) => {
                file.view = now.view;
                continue;
            }
            (Some(now), _) => now,
            (None, Some(old)) => old,
            (None, None) => continue,
        };
        *file = Kept {
            id: file.id,
            spot: file.spot,
            passage: file.passage.take(),
            drawn: std::mem::take(&mut file.drawn),
            ..is
        };
    }
    all
}

/// A Space it brings back can be here again already, and then it adds what that one lacks.
fn came_back(was: &Spaces, goal: &Spaces, now: &Spaces) -> Spaces {
    let mut all = was.clone();
    let of = |all: &Spaces, id: u32| all.spaces.iter().find(|one| one.id == id).cloned();
    for old in &goal.spaces {
        let (None, Some(mut here)) = (of(was, old.id), of(now, old.id)) else {
            continue;
        };
        let had = |id: u64| {
            let cards = old.files.iter().map(|file| file.id);
            let groups = old.groups.iter().map(|group| group.id);
            let mut all = cards
                .chain(groups)
                .chain(old.links.iter().map(|line| line.id));
            all.any(|one| one == id)
        };
        here.files.retain(|file| had(file.id));
        here.groups.retain(|group| had(group.id));
        here.links.retain(|line| had(line.id));
        here.tidy();
        all.spaces.push(here);
    }
    all
}

/// As the window does it after each change: groups and lines go along when all their cards went,
/// and end where one is gone.
fn follow(before: &Spaces, after: &mut Spaces) {
    let mut groups: Vec<(Option<u32>, Group)> = Vec::new();
    let mut lines: Vec<Link> = Vec::new();
    for space in &mut after.spaces {
        let all = std::mem::take(&mut space.groups);
        groups.extend(all.into_iter().map(|group| (Some(space.id), group)));
        lines.append(&mut space.links);
    }
    for (space, group) in &mut groups {
        let homes: Vec<_> = (group.cards.iter())
            .filter_map(|card| home(after, *card))
            .collect();
        if homes.windows(2).all(|two| two[0] == two[1]) {
            *space = homes.first().copied();
        }
    }
    let end = |id: u64| {
        let group = groups.iter().find(|(_, group)| group.id == id);
        group.map_or_else(|| home(after, id), |(space, _)| *space)
    };
    let lines: Vec<_> = (lines.into_iter())
        .map(|line| {
            (
                end(line.from).filter(|one| Some(*one) == end(line.to)),
                line,
            )
        })
        .collect();
    for space in &mut after.spaces {
        let of = |id: &Option<u32>| *id == Some(space.id);
        let own = groups.iter().filter(|(id, _)| of(id));
        space.groups = own.map(|(_, group)| group.clone()).collect();
        let own = lines.iter().filter(|(id, _)| of(id));
        space.links = own.map(|(_, line)| line.clone()).collect();
        space.tidy();
    }
    if !after.spaces.iter().any(|one| one.id == after.current) {
        after.current = after.spaces[0].id;
    }
    debug_assert!(!before.spaces.is_empty());
}

/// What the person changed is theirs from now on.
fn theirs(before: &Spaces, after: &mut Spaces) {
    for space in &mut after.spaces {
        let was = before.spaces.iter().find(|one| one.id == space.id);
        if was.is_some_and(|was| was != space)
            && let Some(made) = &mut space.made
        {
            (made.theirs, made.new) = (true, false);
        }
    }
}

/// The `n`th card, group or line of all, counted round: its Space, and its place there.
fn nth(all: &Spaces, n: usize, count: impl Fn(&Space) -> usize) -> Option<(usize, usize)> {
    let every = all.spaces.iter().enumerate();
    let every: Vec<_> = every
        .flat_map(|(space, one)| (0..count(one)).map(move |at| (space, at)))
        .collect();
    every.get(n % every.len().max(1)).copied()
}

/// Two cards of one file, one mail of it, one passage. Not asked of `Kept::same`, which is played here.
pub fn one_file(one: &Kept, other: &Kept) -> bool {
    let of = |card: &Kept| {
        let print = card.mail.as_ref().map(|mail| mail.print.clone());
        (
            card.folder.clone(),
            card.path.clone(),
            card.passage.clone(),
            print,
        )
    };
    of(one) == of(other)
}

/// Also when another chosen folder tells its place.
fn has(space: &Space, file: &Kept) -> bool {
    let told = |one: &Kept| Kept {
        folder: Bytes(b"/".to_vec()),
        path: Bytes(one.place()),
        ..one.clone()
    };
    let mut files = space.files.iter().filter(|one| one.id != file.id);
    files.any(|one| one_file(&told(one), &told(file)))
}

/// Every first card of an empty Space gets the same place, and no other one.
fn free(space: &Space, spot: Spot, far: i32) -> Spot {
    let x = if space.files.is_empty() { 0 } else { far };
    Spot { x, y: 0, ..spot }
}

/// Nothing happens where there is nothing to do it to.
fn change_one(all: &mut Spaces, deed: Deed, new: u64) {
    let (on, way) = (deed.on, deed.way);
    let card = nth(all, on, |space| space.files.len());
    let group = nth(all, on, |space| space.groups.len());
    let line = nth(all, on, |space| space.links.len());
    let count = all.spaces.len();
    let far = i32::try_from(new % 900_000).unwrap();
    match deed.what {
        Put | PutDrawn => {
            let mut file = file(way, new);
            if deed.what == PutDrawn && file.passage.is_none() && file.mail.is_none() {
                file.drawn.push(stroke(new, Some(1)));
            }
            let space = &mut all.spaces[on % count];
            file.spot = free(space, file.spot, far);
            if !has(space, &file) {
                space.files.push(file);
            }
        }
        TakeOut | Send | Gather | Join | Leave | Line | LineToGroup => {
            if let Some((space, at)) = card {
                with_card(all, deed, (space, at), new);
            }
        }
        SendGroup | NameGroup | Ungroup => {
            let Some((space, at)) = group else {
                return;
            };
            match deed.what {
                Ungroup => drop(all.spaces[space].groups.remove(at)),
                NameGroup => all.spaces[space].groups[at].name = format!("Named {new}"),
                _ => {
                    let cards = all.spaces[space].groups[at].cards.clone();
                    let to = way % count;
                    if to == space {
                        return;
                    }
                    let there = &all.spaces[to];
                    let (first, held) = (there.files.is_empty(), there.clone());
                    let (mut go, stay): (Vec<_>, Vec<_>) =
                        std::mem::take(&mut all.spaces[space].files)
                            .into_iter()
                            .partition(|file| cards.contains(&file.id) && !has(&held, file));
                    for (file, n) in go.iter_mut().zip(0..) {
                        let first = first && n == 0;
                        file.spot.x = if first { 0 } else { far + n };
                        file.spot.y = 0;
                    }
                    all.spaces[space].files = stay;
                    all.spaces[to].files.extend(go);
                }
            }
        }
        WordLine => {
            if let Some((space, at)) = line {
                all.spaces[space].links[at].word = format!("word {new}");
            }
        }
        Unline => {
            if let Some((space, at)) = line {
                all.spaces[space].links.remove(at);
            }
        }
        Make | MakeNext | MakeDrawn | Collect => {
            let next = all.spaces.iter().map(|space| space.id).max().unwrap_or(0) + 1;
            let id = match deed.what {
                MakeNext | MakeDrawn => next,
                _ => u32::try_from(new).unwrap(),
            };
            let mut space = Space {
                id,
                name: format!("Space {new}"),
                ..Space::default()
            };
            if deed.what == MakeDrawn {
                space.drawn.push(stroke(new, None));
            }
            if deed.what == Collect {
                let new = new + FRESH;
                space = Space {
                    id,
                    ..collected(&space.name, &[b"a", b"b"])
                };
                for (file, n) in space.files.iter_mut().zip(1..) {
                    file.id = new + n;
                    (file.spot.x, file.spot.y) = (i32::try_from(n).unwrap() * 300, 0);
                }
                space.groups[0].id = new;
                space.groups[0].cards = vec![new + 1, new + 2];
                space.made.as_mut().unwrap().turn = 1;
            }
            all.current = id;
            all.spaces.push(space);
        }
        Order => all.spaces[on % count].files.reverse(),
        Name => all.spaces[on % count].name = format!("Name {new}"),
        Remove => {
            if count > 1 {
                all.spaces.remove(on % count);
            }
        }
        DrawGround => all.spaces[on % count].drawn.push(stroke(new, None)),
        RubGround => drop(all.spaces[on % count].drawn.pop()),
        Correct => {
            let own = |space: &&mut Space| space.made.as_ref().is_some_and(|made| !made.theirs);
            if let Some(space) = all.spaces.iter_mut().find(own) {
                corrected(space, way, new + FRESH);
            }
        }
        Add => {
            let mut file = file(way, new + ADDED);
            file.spot.y = 5000 + far;
            let space = &mut all.spaces[on % count];
            if space.made.is_none() && !has(space, &file) {
                space.files.push(file);
            }
        }
        Back => {}
        _ => {
            if let Some((space, at)) = card {
                let space = &mut all.spaces[space];
                let now = on_card(&space.files[at], deed.what, way, new, far);
                if !has(space, &now) {
                    space.files[at] = now;
                }
            }
        }
    }
}

fn with_card(all: &mut Spaces, deed: Deed, (space, at): (usize, usize), new: u64) {
    let to = deed.way % all.spaces.len();
    let here = &mut all.spaces[space];
    let card = here.files[at].id;
    let other = here.files[(at + 1 + deed.way) % here.files.len()].id;
    let groups = here.groups.len();
    let leave = |space: &mut Space, cards: &[u64]| {
        for group in &mut space.groups {
            group.cards.retain(|one| !cards.contains(one));
        }
    };
    match deed.what {
        TakeOut => drop(here.files.remove(at)),
        Send => {
            let mut file = here.files[at].clone();
            file.spot = free(
                &all.spaces[to],
                file.spot,
                i32::try_from(new % 900_000).unwrap(),
            );
            if !has(&all.spaces[to], &file) {
                all.spaces[space].files.remove(at);
                all.spaces[to].files.push(file);
            }
        }
        Gather => {
            leave(here, &[card, other]);
            here.groups.push(Group {
                id: new,
                name: format!("Group {new}"),
                cards: if card == other {
                    vec![card]
                } else {
                    vec![card, other]
                },
            });
        }
        Leave => leave(here, &[card]),
        Join if groups > 0 => {
            leave(here, &[card]);
            here.groups[deed.way % groups].cards.push(card);
        }
        Line => here.links.push(Link {
            id: new,
            ..link(card, other)
        }),
        LineToGroup if groups > 0 => {
            let group = here.groups[deed.way % groups].id;
            here.links.push(Link {
                id: new,
                ..link(card, group)
            });
        }
        _ => {}
    }
}

fn on_card(file: &Kept, what: What, way: usize, new: u64, far: i32) -> Kept {
    let mut now = file.clone();
    let time = i64::try_from(new).unwrap();
    let changed = |now: &mut Kept| {
        now.fingerprint = Some(format!("{new:064x}"));
        (now.size, now.mtime) = (new, now.mtime + time);
    };
    match (what, &mut now.mail) {
        (Lay, _) => (now.spot.x, now.spot.y) = (far, way as i32),
        (Read, _) => {
            now.view = Some(View {
                v: 1,
                form: Form::Pages,
                page: Some(u32::try_from(new).unwrap()),
                line: None,
                column: None,
                top: 0.5,
                zoom: 1.,
            });
        }
        (Show, _) => now.face = Some(face(u32::try_from(new).unwrap(), "a1")),
        // Words and mails have no pages of their own.
        (Draw, None) if now.passage.is_none() => now.drawn.push(stroke(new, Some(1))),
        (Redraw, _) => {
            if let Some(one) = now.drawn.first_mut() {
                Arc::make_mut(one).at[0] = far;
            }
        }
        (Rub, _) => drop((!now.drawn.is_empty()).then(|| now.drawn.remove(0))),
        // Often where the other window keeps a file as well.
        (Give | GiveCopied | GiveChanged, None) => {
            now.path.0 = match way % 6 {
                n @ 0..=3 => vec![b'a' + n as u8],
                _ => format!("new/{new}").into_bytes(),
            };
            match what {
                GiveCopied => now.mtime += time,
                GiveChanged => changed(&mut now),
                _ => {}
            }
        }
        (Give | GiveCopied | GiveChanged, Some(_)) => {
            now.path.0 = format!("new/{new}.mbox").into_bytes();
        }
        (GiveMail, Some(mail)) => {
            let other = self::file(5 + way % 3, 0).mail.unwrap();
            if other.print != mail.print {
                *mail = other;
            }
        }
        (Folder, _) => now.folder.0 = format!("/media/{}/Documents", way % 2).into_bytes(),
        (Told, _) if file.folder.0 == b"/home/a/Documents" => {
            now.folder.0 = b"/home/a".to_vec();
            now.path.0 = [b"Documents/", &now.path.0[..]].concat();
        }
        (Notice, None) => now.mtime += time,
        (Use, None) => changed(&mut now),
        (Reword, Some(mail)) => {
            mail.reader = format!("mbox {new}");
            mail.print = format!("{new:064x}");
        }
        (Stand, Some(mail)) => mail.number = new,
        _ => {}
    }
    now
}

/// As `add` puts it there: the cards of the same files keep their numbers, the lines go.
fn corrected(space: &mut Space, way: usize, new: u64) {
    let files = [&[b"a", b"c"], &[b"b", b"d"], &[b"a", b"b"]][way % 3];
    let more = collected(&space.name, &files.map(|name| &name[..]));
    let old = std::mem::take(&mut space.files);
    for (mut file, n) in more.files.into_iter().zip(new + 1..) {
        let same = old.iter().find(|one| one_file(one, &file));
        file.id = same.map_or(n, |one| one.id);
        file.spot.y = i32::try_from(n % FRESH % 900_000).unwrap();
        space.files.push(file);
    }
    let cards = space.files.iter().map(|file| file.id).collect();
    let id = space.groups.first().map_or(new, |group| group.id);
    space.groups = vec![Group {
        id,
        cards,
        ..more.groups[0].clone()
    }];
    space.links.clear();
    space.drawn.clear();
    let made = space.made.as_mut().unwrap();
    (made.turn, made.new) = (made.turn + 1, true);
}
