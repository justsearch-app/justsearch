//! One state out of two that began as the same: what two windows of a profile each did to it,
//! or what is left when one earlier step is taken back.
use super::made::{free, number, numbered};
use super::{Drawn, Group, Kept, Link, Made, Space, Spaces, Spot, drawn, plant};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub struct Merged {
    pub spaces: Spaces,
    /// Spaces of this window whose number the other one had given away: from, to.
    pub renumbered: Vec<(u32, u32)>,
    /// Cards of this window that the other one kept too: this number, and theirs that stays.
    pub twins: Vec<(u64, u64)>,
}

/// What this window did and what is saved now. Where the person changed a Space that an assistant
/// corrected meanwhile, both stay whole: theirs where it is, the correction beside it, with
/// numbers from `random`: a step back can still bring any earlier one. A card of which `added` is
/// true was put in by an assistant: it never becomes one with the person's of the same file.
pub fn meet(
    base: &Spaces,
    mine: &Spaces,
    saved: &Spaces,
    added: impl Fn(u64) -> bool,
    mut random: impl FnMut() -> u64,
) -> Merged {
    let (mut here, mut there) = (mine.clone(), saved.clone());
    let mut beside = Vec::new();
    for was in &base.spaces {
        let same = |space: &&mut Space| space.id == was.id;
        let here = here.spaces.iter_mut().find(same);
        let there = there.spaces.iter_mut().find(same);
        let (Some(here), Some(there)) = (here, there) else {
            continue;
        };
        let (Some(old), Some(ours), Some(new)) = (&was.made, &here.made, &there.made) else {
            continue;
        };
        if new.theirs || new.turn == old.turn || plant("spaces-correction-into-the-persons") {
            continue;
        }
        let untouched = as_it_was(was, here) && !plant("spaces-taken-back-comes-again");
        if ours.theirs && !untouched {
            beside.push(std::mem::replace(there, was.clone()));
        } else {
            // It was only looked at here, and as it is now it has not been yet. What its cards show
            // stays known, and how far they were read, unless the correction gave another place.
            let mut back = was.clone();
            for file in &mut back.files {
                let now = here.files.iter().find(|now| now.id == file.id);
                if let Some(now) = now.filter(|_| !plant("spaces-correction-forgets-the-page")) {
                    file.face.clone_from(&now.face);
                    let new = there.files.iter().find(|new| new.id == file.id);
                    let same = new.is_some_and(|new| new.view == file.view);
                    if same && !plant("spaces-correction-turns-back") {
                        file.view = now.view;
                    }
                }
            }
            *here = back;
        }
    }
    let mut merged = into(base, &here, &there, &added);
    for mut space in beside {
        let all = &mut merged.spaces;
        let old = space.files.first().map_or(0, |file| file.id);
        let old = plant("spaces-copy-with-old-numbers").then_some(old);
        numbered(&mut space, &Space::default(), all, || {
            old.unwrap_or_else(&mut random)
        });
        let first = root(all, space.id);
        space.name = free(all, &first.unwrap_or(space.name));
        if let Some(made) = &mut space.made {
            made.beside = Some(space.id);
        }
        space.id = number(all, &mut random);
        all.spaces.push(space);
    }
    merged
}

/// The name of the one this and those before it were made beside.
fn root(all: &Spaces, mut id: u32) -> Option<String> {
    let of = |id: u32| all.spaces.iter().find(|space| space.id == id);
    for _ in &all.spaces {
        let before = of(id)?.made.as_ref().and_then(|made| made.beside);
        match before.and_then(of) {
            Some(space) => id = space.id,
            None => break,
        }
    }
    of(id).map(|space| space.name.clone())
}

/// What this side changed since `base` goes into what the other one made of it. Where they
/// contradict each other, nothing that was kept is lost.
pub fn merge(base: &Spaces, mine: &Spaces, theirs: &Spaces) -> Merged {
    into(base, mine, theirs, &|_| false)
}

/// The same for a step back or forth. What an assistant put in since stays a card of its own beside
/// the one the step brings: the later steps name theirs, and would miss what became one.
pub fn step(was: &Spaces, goal: &Spaces, now: &Spaces, added: impl Fn(u64) -> bool) -> Spaces {
    into(was, goal, now, &added).spaces
}

fn into(base: &Spaces, mine: &Spaces, theirs: &Spaces, alone: &dyn Fn(u64) -> bool) -> Merged {
    let of = |all: &Spaces, id: u32| all.spaces.iter().find(|space| space.id == id).cloned();
    let mut merged = theirs.clone();
    let mut renumbered = Vec::new();
    let mut twins = Vec::new();
    let inked = inked(base, mine, theirs);
    for was in &base.spaces {
        // Removed here, and nothing new went into it there.
        let there = of(theirs, was.id);
        if of(mine, was.id).is_none() && there.is_some_and(|there| as_it_was(was, &there)) {
            merged.spaces.retain(|space| space.id != was.id);
        }
    }
    for space in &mine.spaces {
        match (of(base, space.id), of(theirs, space.id)) {
            (Some(was), Some(there)) => {
                if let Some(slot) = merged.spaces.iter_mut().find(|s| s.id == space.id) {
                    *slot = joined(&was, space, there, &inked, alone, &mut twins);
                }
            }
            // Removed there. It comes back only if something was changed here since.
            (Some(was), None) if as_it_was(&was, space) => {}
            (Some(_), None) => merged.spaces.push(space.clone()),
            // Taken back into a Space the other side kept on with: only what it lacks comes.
            (None, Some(there)) if together(space, &there) => {
                if let Some(slot) = merged.spaces.iter_mut().find(|s| s.id == space.id) {
                    let name = there.name.clone();
                    let was = Space {
                        id: there.id,
                        name,
                        ..Space::default()
                    };
                    *slot = joined(
                        &was,
                        &Space {
                            name: there.name.clone(),
                            ..space.clone()
                        },
                        there,
                        &inked,
                        alone,
                        &mut twins,
                    );
                }
            }
            (None, there) => {
                let mut added = space.clone();
                if there.is_some() || merged.spaces.iter().any(|s| s.id == added.id) {
                    let taken = merged.spaces.iter().chain(&mine.spaces).map(|s| s.id);
                    let id = taken.max().unwrap_or(0).saturating_add(1);
                    renumbered.push((added.id, id));
                    added.id = id;
                }
                merged.spaces.push(added);
            }
        }
    }
    once(base, mine, &mut merged, &renumbered);
    if merged.spaces.is_empty() {
        merged = Spaces::default();
    }
    let here = renumbered
        .iter()
        .find(|(from, _)| *from == mine.current)
        .map_or(mine.current, |(_, to)| *to);
    merged.current = if merged.spaces.iter().any(|space| space.id == here) {
        here
    } else {
        merged.spaces.first().map_or(1, |space| space.id)
    };
    Merged {
        spaces: merged,
        renumbered,
        twins,
    }
}

/// Two Spaces of one number are the same one if a card or a drawing is in both, or nothing would
/// be lost.
fn together(here: &Space, there: &Space) -> bool {
    let of = |card: &Kept| there.files.iter().any(|file| file.id == card.id);
    let drawn = |one: &Arc<Drawn>| there.drawn.iter().any(|other| other.id == one.id);
    here.files.is_empty() && (here.drawn.is_empty() || plant("spaces-drawn-in-as-one"))
        || here.files.iter().any(of)
        || here.drawn.iter().any(drawn)
}

/// What is drawn on each card that both sides have, in whichever Space it is on each.
type Inked = HashMap<u64, Vec<Arc<Drawn>>>;

fn inked(base: &Spaces, mine: &Spaces, theirs: &Spaces) -> Inked {
    let of = |all: &Spaces| -> Inked {
        let files = all.spaces.iter().flat_map(|space| &space.files);
        files.map(|file| (file.id, file.drawn.clone())).collect()
    };
    let (was, here, there) = (of(base), of(mine), of(theirs));
    let both = here.iter().filter_map(|(id, here)| {
        let was = was.get(id).map_or(&[][..], |was| was);
        Some((*id, drawings(was, here, there.get(id)?)))
    });
    both.collect()
}

fn joined(
    was: &Space,
    here: &Space,
    there: Space,
    inked: &Inked,
    alone: &dyn Fn(u64) -> bool,
    twins: &mut Vec<(u64, u64)>,
) -> Space {
    // The same file kept in both windows is one card: the one that was saved first.
    let new = |space: &Space| {
        let fresh = |file: &&Kept| was.files.iter().all(|old| old.id != file.id);
        space
            .files
            .iter()
            .filter(fresh)
            .cloned()
            .collect::<Vec<_>>()
    };
    let (new_here, new_there) = (new(here), new(&there));
    let twin = |id: u64| {
        let own = new_here.iter().find(|file| file.id == id)?;
        let same = |other: &&Kept| {
            other.id != own.id
                && !alone(other.id)
                && !plant("spaces-same-file-twice")
                && other.same(own)
        };
        new_there.iter().find(same).map(|file| file.id)
    };
    twins.extend(
        new_here
            .iter()
            .filter_map(|file| Some((file.id, twin(file.id)?))),
    );
    let one = |id: u64| twin(id).unwrap_or(id);
    let mine: Vec<Kept> = here
        .files
        .iter()
        .filter(|file| twin(file.id).is_none())
        .cloned()
        .collect();
    let groups: Vec<Group> = here
        .groups
        .iter()
        .map(|group| Group {
            cards: group.cards.iter().map(|card| one(*card)).collect(),
            ..group.clone()
        })
        .collect();
    let links: Vec<Link> = here
        .links
        .iter()
        .map(|link| Link {
            from: one(link.from),
            to: one(link.to),
            ..link.clone()
        })
        .collect();
    // What was drawn on a card can't be drawn again: whoever took it out didn't see it.
    let mended = |was: &Kept, now: &Kept| {
        given(was, now) == Given::Mended
            || drawn::more(&was.drawn, &now.drawn) && !plant("spaces-drawn-on-lost-with-its-card")
    };
    let mut space = Space {
        id: there.id,
        name: pick(&was.name, &here.name, &there.name),
        files: each(&was.files, &mine, &there.files, |f| f.id, card, mended),
        groups: each(&was.groups, &groups, &there.groups, |g| g.id, group, grew),
        links: each(
            &was.links,
            &links,
            &there.links,
            |l| l.id,
            link,
            |_, _| false,
        ),
        drawn: drawings(&was.drawn, &here.drawn, &there.drawn),
        made: pick(&was.made, &here.made, &there.made),
    };
    for file in &mut space.files {
        let drawn = inked.get(&file.id);
        if let Some(drawn) = drawn.filter(|_| !plant("spaces-drawn-lost-moved-alike")) {
            file.drawn.clone_from(drawn);
        }
    }
    for file in &new_here {
        let theirs = twin(file.id).filter(|_| !plant("spaces-drawn-lost-with-the-twin"));
        if let Some(one) = (space.files.iter_mut()).find(|one| Some(one.id) == theirs) {
            one.drawn = drawings(&[], &file.drawn, &one.drawn);
        }
    }
    // Only an assistant counts on, and a step back takes none of that back.
    if let (Some(made), Some(there)) = (&mut space.made, &there.made)
        && !plant("spaces-turn-taken-back")
    {
        made.turn = there.turn;
    }
    // Who takes back what made it theirs gives it to the assistant again, unless something of the
    // person's from the other window is in it.
    if let (Some(made), Some(ours), Some(other)) = (&mut space.made, &here.made, &there.made)
        && ours.theirs != other.theirs
        && !plant("spaces-step-back-gives-all-away")
    {
        let still = if ours.theirs { here } else { &there };
        made.theirs = !as_it_was(was, still);
    }
    // A file kept as a new card by a side that did not know yet that the other one gave this
    // file to a card it had lost: it is that card, where it lies, with the lines of both.
    let old = |id: u64| was.files.iter().find(|file| file.id == id);
    let moved: Vec<Kept> = (space.files.iter())
        .filter(|file| old(file.id).is_some_and(|old| given(old, file) != Given::Nothing))
        .cloned()
        .collect();
    for card in moved {
        let again = |file: &&Kept| old(file.id).is_none() && file.same(&card) && !alone(file.id);
        let again: Vec<u64> = (space.files.iter().filter(again).map(|file| file.id))
            .filter(|_| !plant("spaces-one-file-two-cards"))
            .collect();
        for id in again {
            let gone = (space.files.iter().position(|file| file.id == id))
                .map(|at| space.files.remove(at).drawn)
                .filter(|_| !plant("spaces-drawn-lost-with-the-second-card"));
            if let Some(one) = space.files.iter_mut().find(|file| file.id == card.id) {
                one.drawn = drawings(&[], &gone.unwrap_or_default(), &one.drawn);
            }
            for link in &mut space.links {
                for end in [&mut link.from, &mut link.to] {
                    *end = if *end == id { card.id } else { *end };
                }
            }
            let held = (space.groups.iter()).any(|group| group.cards.contains(&card.id));
            for group in &mut space.groups {
                if !held && group.cards.contains(&id) {
                    group.cards.push(card.id);
                }
                group.cards.retain(|one| *one != id);
            }
            if new_here.iter().any(|file| file.id == id) {
                twins.push((id, card.id));
            }
        }
    }
    apart(&mut space, &new_here, &new_there);
    space
}

/// Both windows put a card at the same place, as the first of an empty Space: this side's goes
/// below. Only what is new on both sides; a step back puts each card where it lay.
fn apart(space: &mut Space, new: &[Kept], theirs: &[Kept]) {
    const GAP: i32 = 24;
    for card in new {
        let Some(at) = space.files.iter().position(|file| file.id == card.id) else {
            continue;
        };
        for _ in 0..theirs.len() {
            let spot = space.files[at].spot;
            let over = |other: &&Kept| {
                other.id != card.id && (other.spot.x, other.spot.y) == (spot.x, spot.y)
            };
            let Some(other) = theirs.iter().find(over) else {
                break;
            };
            let below = Spot {
                y: spot.y.saturating_add(other.spot.h).saturating_add(GAP),
                ..spot
            };
            if !below.valid() || plant("spaces-one-over-the-other") {
                break;
            }
            space.files[at].spot = below;
        }
    }
}

/// What was changed on this side, else what the other one has.
fn pick<T: Clone + PartialEq>(was: &T, here: &T, there: &T) -> T {
    if was == here { there } else { here }.clone()
}

/// By the number of each: taken out on one side it goes, unless the other side put something
/// into it; added on one side it comes.
fn each<T: Clone>(
    base: &[T],
    mine: &[T],
    theirs: &[T],
    id: impl Fn(&T) -> u64,
    both: impl Fn(&T, &T, &T) -> T,
    more: impl Fn(&T, &T) -> bool,
) -> Vec<T> {
    let of = |all: &[T], key: u64| all.iter().find(|one| id(one) == key).cloned();
    let mut merged = Vec::new();
    for there in theirs {
        match (of(base, id(there)), of(mine, id(there))) {
            // Taken out here.
            (Some(was), None) if !more(&was, there) => {}
            (Some(was), Some(here)) => merged.push(both(&was, &here, there)),
            _ => merged.push(there.clone()),
        }
    }
    for here in mine {
        if of(theirs, id(here)).is_none() && of(base, id(here)).is_none_or(|was| more(&was, here)) {
            merged.push(here.clone());
        }
    }
    merged
}

/// What was drawn on either side, and nothing that one of them took away, unless the other one
/// changed it since. In the order it was drawn.
pub fn drawings(was: &[Arc<Drawn>], here: &[Arc<Drawn>], there: &[Arc<Drawn>]) -> Vec<Arc<Drawn>> {
    let changed = |was: &Arc<Drawn>, now: &Arc<Drawn>| was != now;
    let mut all = each(was, here, there, |one| one.id, pick, changed);
    all.sort_by_key(|one| one.id);
    all
}

fn card(was: &Kept, here: &Kept, there: &Kept) -> Kept {
    let file = |of: &Kept| Kept {
        spot: there.spot,
        view: there.view,
        face: there.face.clone(),
        // Known by the number of the card, see `inked`.
        drawn: there.drawn.clone(),
        ..of.clone()
    };
    // Known by another chosen folder here is no answer to the new place it was given there.
    let from = if given(was, there) > given(was, here) {
        was
    } else {
        here
    };
    Kept {
        spot: pick(&was.spot, &here.spot, &there.spot),
        view: pick(&was.view, &here.view, &there.view),
        face: pick(&was.face, &here.face, &there.face),
        ..pick(&file(was), &file(from), there)
    }
}

/// What a card was given since: nothing, the new place of its whole chosen folder, or by
/// somebody the file it stands for now.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Given {
    Nothing,
    Folder,
    Mended,
}

/// The same place told by another chosen folder is nothing. A folder that was moved and chosen
/// anew holds its files where the old one did. So does the file of a card that somebody moved
/// alone to the same place in another chosen folder: the two cannot be told apart, and such a
/// card stays taken out if the other side took it out. Whatever else is in doubt counts as given
/// by somebody: a card too many is better than one that is lost.
fn given(was: &Kept, now: &Kept) -> Given {
    if plant("spaces-mended-card-lost") {
        return Given::Nothing;
    }
    if was.place() != now.place() {
        let folder = was.folder != now.folder && was.path == now.path;
        return match folder && !plant("spaces-moved-folder-as-mended") {
            true => Given::Folder,
            false => Given::Mended,
        };
    }
    // Another mail of the same mailbox was put there. Another reader only words the same one anew.
    let (old, new) = match (&was.mail, &now.mail) {
        (Some(old), Some(new)) => (old, new),
        (None, None) => return Given::Nothing,
        _ => return Given::Mended,
    };
    let reworded = old.reader != new.reader
        && (old.number, &old.subject, &old.from, &old.date)
            == (new.number, &new.subject, &new.from, &new.date);
    match old.print == new.print || reworded && !plant("spaces-reworded-as-mended") {
        true => Given::Nothing,
        false => Given::Mended,
    }
}

/// Nobody did anything to this Space. What only came to be known by looking is nothing: the new
/// place of a chosen folder, and of a mail where it stands in its mailbox and how it is read.
fn as_it_was(was: &Space, now: &Space) -> bool {
    let quiet = |file: &Kept| {
        let old = was.files.iter().find(|old| old.id == file.id);
        let seen = !plant("spaces-looked-at-comes-back");
        match old.filter(|old| seen && given(old, file) < Given::Mended) {
            Some(old) => Kept {
                id: file.id,
                spot: file.spot,
                view: file.view,
                face: old.face.clone(),
                folder: old.folder.clone(),
                path: old.path.clone(),
                ..if file.mail.is_some() { old } else { file }.clone()
            },
            None => file.clone(),
        }
    };
    let files = now.files.iter().map(quiet).collect();
    let name = now.name.clone();
    let (groups, links) = (now.groups.clone(), now.links.clone());
    // That the person has seen what an assistant made is not a change of it either.
    let made = now.made.clone().map(|made| Made {
        new: was.made.as_ref().map_or(made.new, |was| was.new),
        ..made
    });
    *was == Space {
        id: now.id,
        name,
        files,
        groups,
        links,
        drawn: now.drawn.clone(),
        made,
    }
}

fn group(was: &Group, here: &Group, there: &Group) -> Group {
    let gone = |card: &u64| was.cards.contains(card) && !here.cards.contains(card);
    let come = |card: &&u64| !was.cards.contains(card) && !there.cards.contains(card);
    let stay = there.cards.iter().filter(|card| !gone(card));
    Group {
        id: there.id,
        name: pick(&was.name, &here.name, &there.name),
        cards: stay
            .chain(here.cards.iter().filter(come))
            .copied()
            .collect(),
    }
}

/// A group somebody put a card into, or named anew.
fn grew(was: &Group, now: &Group) -> bool {
    !plant("spaces-group-lost")
        && (was.name != now.name || now.cards.iter().any(|card| !was.cards.contains(card)))
}

fn link(was: &Link, here: &Link, there: &Link) -> Link {
    pick(was, here, there)
}

/// A card that went to another Space on one side is still in the old one on the other: it
/// stays where this side has it now, or where the other one took it.
fn once(base: &Spaces, mine: &Spaces, merged: &mut Spaces, renumbered: &[(u32, u32)]) {
    let home = |all: &Spaces, id: u64| {
        let space = all
            .spaces
            .iter()
            .find(|space| space.files.iter().any(|file| file.id == id))?;
        Some(space.id)
    };
    let new = |id: u32| {
        renumbered
            .iter()
            .find(|(from, _)| *from == id)
            .map_or(id, |r| r.1)
    };
    let mut places = HashMap::<u64, Vec<u32>>::new();
    for space in &merged.spaces {
        for file in &space.files {
            places.entry(file.id).or_default().push(space.id);
        }
    }
    for (id, spaces) in places.into_iter().filter(|(_, spaces)| spaces.len() > 1) {
        let here = home(mine, id)
            .filter(|here| home(base, id) != Some(*here))
            .map(new);
        let was = home(base, id);
        let stays = here
            .filter(|here| spaces.contains(here))
            .or_else(|| spaces.iter().copied().find(|space| Some(*space) != was))
            .or_else(|| spaces.first().copied());
        // The place its file has now goes with it.
        let card = |all: &Spaces| {
            let all = all.spaces.iter().flat_map(|space| space.files.clone());
            all.filter(|file| file.id == id).collect::<Vec<_>>()
        };
        let before = card(base).pop();
        // It can have been drawn on where it no longer is.
        let old = before.as_ref().map_or(&[][..], |was| &was.drawn);
        let mut all = card(merged).into_iter().map(|now| now.drawn);
        let first = all.next().unwrap_or_default();
        let drawn = all.fold(first, |all, more| drawings(old, &more, &all));
        let new_place = |was: &Kept| {
            let all = card(merged).into_iter().map(|now| (given(was, &now), now));
            all.filter(|(given, _)| *given > Given::Nothing)
                .max_by_key(|(given, _)| *given)
        };
        let now = before.as_ref().and_then(|was| Some(new_place(was)?.1));
        for space in &mut merged.spaces {
            let here = space.files.iter_mut().filter(|file| file.id == id);
            for file in here.filter(|_| !plant("spaces-drawn-lost-on-the-way")) {
                file.drawn.clone_from(&drawn);
            }
            if Some(space.id) != stays {
                space.files.retain(|file| file.id != id);
            } else if let Some(now) = &now {
                for file in space.files.iter_mut().filter(|file| file.id == id) {
                    *file = Kept {
                        spot: file.spot,
                        view: file.view,
                        drawn: std::mem::take(&mut file.drawn),
                        ..now.clone()
                    };
                }
            }
        }
    }
    if !plant("spaces-tie-in-two") {
        ties_once(mine, merged, &new);
    }
    if !plant("spaces-loose-ends") {
        merged.spaces.iter_mut().for_each(Space::tidy);
    }
}

/// A group or a line that both sides took to another Space is one: it stands where its cards
/// are now, and with this side where they went apart.
fn ties_once(mine: &Spaces, merged: &mut Spaces, new: &impl Fn(u32) -> u32) {
    let mut home = HashMap::<u64, u32>::new();
    for space in &merged.spaces {
        home.extend(space.files.iter().map(|file| (file.id, space.id)));
    }
    let own: HashMap<u64, u32> = (mine.spaces.iter())
        .flat_map(|space| space.groups.iter().map(|g| (g.id, new(space.id))))
        .collect();
    let mut groups = HashMap::<u64, (Group, Vec<u32>)>::new();
    for space in &merged.spaces {
        for group in &space.groups {
            let (one, spaces) = groups
                .entry(group.id)
                .or_insert_with(|| (group.clone(), Vec::new()));
            spaces.push(space.id);
            let more = group.cards.iter().filter(|card| !one.cards.contains(card));
            let more: Vec<u64> = more.copied().collect();
            one.cards.extend(more);
        }
    }
    for (id, (group, spaces)) in groups.iter().filter(|(_, (_, spaces))| spaces.len() > 1) {
        let held = |space: &u32| {
            let here = group
                .cards
                .iter()
                .filter(|card| home.get(card) == Some(space));
            (here.count(), own.get(id) == Some(space))
        };
        let stays = spaces.iter().copied().max_by_key(held);
        for space in &mut merged.spaces {
            if Some(space.id) == stays {
                for one in space.groups.iter_mut().filter(|one| one.id == *id) {
                    one.cards.clone_from(&group.cards);
                }
            } else {
                space.groups.retain(|one| one.id != *id);
            }
        }
    }
    for space in &merged.spaces {
        home.extend(space.groups.iter().map(|group| (group.id, space.id)));
    }
    let mut drawn = HashSet::new();
    let links: Vec<Link> = (merged.spaces.iter_mut())
        .flat_map(|space| std::mem::take(&mut space.links))
        .filter(|link| drawn.insert(link.id))
        .collect();
    for space in &mut merged.spaces {
        let here = |end: &u64| home.get(end) == Some(&space.id);
        let own = links
            .iter()
            .filter(|link| here(&link.from) && here(&link.to));
        space.links = own.cloned().collect();
    }
}
