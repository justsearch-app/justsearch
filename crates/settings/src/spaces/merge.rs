//! One state out of two that began as the same: what two windows of a profile each did to it,
//! or what is left when one earlier step is taken back.
use super::made::{free, number, numbered};
use super::{Drawn, Group, Kept, Link, Made, Space, Spaces, Spot, drawn, plant};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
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
            let mut left = was.clone();
            // What was taken out of it there before the correction is where it was taken.
            left.files.retain(|file| {
                let mut others = saved.spaces.iter().filter(|space| space.id != was.id);
                others.all(|space| space.files.iter().all(|one| one.id != file.id))
            });
            left.tidy();
            beside.push(std::mem::replace(there, left));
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
    let mut renumbered = Vec::new();
    let mut twins = Vec::new();
    let (here, there, both) = level(base, mine, theirs);
    let mut merged = there.clone();
    for was in &base.spaces {
        // Removed here, and nothing new went into it there.
        let there = of(theirs, was.id);
        if of(mine, was.id).is_none() && there.is_some_and(|there| as_it_was(was, &there)) {
            merged.spaces.retain(|space| space.id != was.id);
        }
    }
    for (space, raw) in here.spaces.iter().zip(&mine.spaces) {
        let raw_there = of(theirs, space.id);
        match (of(base, space.id), of(&there, space.id)) {
            (Some(was), Some(there)) => {
                if let Some(slot) = merged.spaces.iter_mut().find(|s| s.id == space.id) {
                    let raw = (raw, &raw_there.unwrap_or_default());
                    *slot = joined(&was, space, there, raw, &both, alone, &mut twins);
                }
            }
            // Removed there. It comes back only if something was changed here since.
            (Some(was), None) if as_it_was(&was, raw) => {}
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
                        (raw, &raw_there.unwrap_or_default()),
                        &both,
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
    let new = |id: u32| {
        let own = renumbered.iter().find(|(from, _)| *from == id);
        own.map_or(id, |(_, to)| *to)
    };
    if !plant("spaces-tie-in-two") {
        ties_once(mine, &mut merged, &new);
    }
    if !plant("spaces-loose-ends") {
        merged.spaces.iter_mut().for_each(Space::tidy);
    }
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

/// All of one state by its number, with the Space it is in.
struct Things<'a> {
    cards: HashMap<u64, (u32, &'a Kept)>,
    groups: HashMap<u64, (u32, &'a Group)>,
    links: HashMap<u64, &'a Link>,
}

impl<'a> Things<'a> {
    fn of(all: &'a Spaces) -> Self {
        let mut things = Self {
            cards: HashMap::new(),
            groups: HashMap::new(),
            links: HashMap::new(),
        };
        for space in &all.spaces {
            let id = space.id;
            (things.cards).extend(space.files.iter().map(|one| (one.id, (id, one))));
            (things.groups).extend(space.groups.iter().map(|one| (one.id, (id, one))));
            (things.links).extend(space.links.iter().map(|one| (one.id, one)));
        }
        things
    }

    /// Where a card or a group is.
    fn home(&self, id: u64) -> Option<u32> {
        let card = self.cards.get(&id).map(|(space, _)| *space);
        card.or_else(|| self.groups.get(&id).map(|(space, _)| *space))
    }
}

/// Both sides with one form of each card, group and line that both still have, in whichever Space
/// each has it by now: what one did to it goes along to where the other one took it. A card is then
/// only where it stays: where this side took it, or else the other one. With the cards of both.
fn level(base: &Spaces, mine: &Spaces, theirs: &Spaces) -> (Spaces, Spaces, HashSet<u64>) {
    let (was, here, there) = (Things::of(base), Things::of(mine), Things::of(theirs));
    let one_card = |id: u64| {
        let ((home, here), (other, there)) = (here.cards.get(&id)?, there.cards.get(&id)?);
        if home != other && plant("spaces-drawn-lost-on-the-way") {
            return None;
        }
        let was = was.cards.get(&id).map(|(_, was)| *was);
        let old = was.map_or(&[][..], |was| &was.drawn);
        let drawn = match plant("spaces-drawn-lost-moved-alike") {
            true => there.drawn.clone(),
            false => drawings(old, &here.drawn, &there.drawn),
        };
        Some(Kept {
            drawn,
            ..was.map_or_else(|| (*there).clone(), |was| card(was, here, there))
        })
    };
    let one_group = |id: u64| {
        let of = |all: &Things| {
            let mut group = (*all.groups.get(&id)?.1).clone();
            // A step names cards that it no longer brings.
            group.cards.retain(|card| all.cards.contains_key(card));
            Some(group)
        };
        let (old, own, other) = (of(&was), of(&here), of(&there));
        let name = match (&old, &own, &other) {
            // Taken apart on one side, and something put into it on the other: it stays.
            (Some(old), Some(one), None) | (Some(old), None, Some(one)) if grew(old, one) => {
                return Some(one.clone());
            }
            (Some(old), Some(own), Some(other)) => pick(&old.name, &own.name, &other.name),
            (_, own, other) => other.as_ref().or(own.as_ref())?.name.clone(),
        };
        let holds = |group: &Option<Group>, card: &u64| {
            (group.as_ref()).is_some_and(|group| group.cards.contains(card))
        };
        // Out of it on a side that still has the card. Whoever took the card itself out said
        // nothing of its group.
        let out = |group: &Option<Group>, all: &Things, card: &u64| {
            holds(&old, card) && !holds(group, card) && all.cards.contains_key(card)
        };
        let all = [&other, &own].into_iter().flatten();
        let mut cards: Vec<u64> = all.flat_map(|group| &group.cards).copied().collect();
        cards.sort_unstable();
        cards.dedup();
        cards.retain(|card| !out(&own, &here, card) && !out(&other, &there, card));
        Some(Group { id, name, cards })
    };
    let one_link = |id: u64| {
        let of = |all: &Things| all.links.get(&id).map(|link| (*link).clone());
        // Taken out where both its ends still are in one Space.
        let out = |was: &Link, all: &Things| {
            let from = all.home(was.from);
            from.is_some() && from == all.home(was.to)
        };
        match (of(&was), of(&here), of(&there)) {
            (Some(was), Some(own), Some(other)) => Some(pick(&was, &own, &other)),
            (Some(was), None, Some(_)) if out(&was, &here) => None,
            (Some(was), Some(_), None) if out(&was, &there) => None,
            (_, own, other) => other.or(own),
        }
    };
    let stays = |id: u64| {
        let (own, other) = (here.home(id)?, there.home(id)?);
        let moved = was.home(id) != Some(own);
        Some(if moved { own } else { other })
    };
    let side = |all: &Spaces| {
        let mut all = all.clone();
        for space in &mut all.spaces {
            let id = space.id;
            (space.files).retain(|file| stays(file.id).is_none_or(|stays| stays == id));
            for file in &mut space.files {
                if let Some(one) = one_card(file.id) {
                    let spot = file.spot;
                    *file = Kept { spot, ..one };
                }
            }
            if !plant("spaces-group-left-behind") {
                let groups = space.groups.iter();
                space.groups = groups.filter_map(|group| one_group(group.id)).collect();
            }
            if !plant("spaces-line-left-behind") {
                let links = space.links.iter();
                space.links = links.filter_map(|link| one_link(link.id)).collect();
            }
        }
        all
    };
    let both = (here.cards.keys().copied()).filter(|id| there.cards.contains_key(id));
    (side(mine), side(theirs), both.collect())
}

fn joined(
    was: &Space,
    here: &Space,
    there: Space,
    raw: (&Space, &Space),
    both: &HashSet<u64>,
    alone: &dyn Fn(u64) -> bool,
    twins: &mut Vec<(u64, u64)>,
) -> Space {
    // The same file kept in both windows is one card: the one that was saved first. One that both
    // know is never given up for a new one, see below.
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
        if both.contains(&id) {
            return None;
        }
        let own = new_here.iter().find(|file| file.id == id)?;
        let same = |other: &&Kept| {
            other.id != own.id
                && !alone(own.id)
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
    let groups = |space: &Space| -> Vec<Group> {
        let one = |group: &Group| Group {
            cards: group.cards.iter().map(|card| one(*card)).collect(),
            ..group.clone()
        };
        space.groups.iter().map(one).collect()
    };
    let links = |space: &Space| -> Vec<Link> {
        let one = |link: &Link| Link {
            from: one(link.from),
            to: one(link.to),
            ..link.clone()
        };
        space.links.iter().map(one).collect()
    };
    // What was drawn on a card can't be drawn again: whoever took it out didn't see it.
    let mended = |was: &Kept, now: &Kept| {
        given(was, now) == Given::Mended
            || drawn::more(&was.drawn, &now.drawn) && !plant("spaces-drawn-on-lost-with-its-card")
    };
    // Both have one form of what both have, see `level`.
    let laid = |was: &Kept, here: &Kept, there: &Kept| Kept {
        spot: pick(&was.spot, &here.spot, &there.spot),
        ..there.clone()
    };
    let mut space = Space {
        id: there.id,
        name: pick(&was.name, &here.name, &there.name),
        files: each(&was.files, &mine, &there.files, |f| f.id, laid, mended),
        groups: each(
            &was.groups,
            &groups(here),
            &groups(&there),
            |g| g.id,
            |_, _, there| there.clone(),
            grew,
        ),
        links: each(
            &was.links,
            &links(here),
            &links(&there),
            |l| l.id,
            |_, _, there| there.clone(),
            |_, _| false,
        ),
        drawn: drawings(&was.drawn, &here.drawn, &there.drawn),
        made: pick(&was.made, &here.made, &there.made),
    };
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
        let still = if ours.theirs { raw.0 } else { raw.1 };
        made.theirs = !as_it_was(was, still);
    }
    // A file kept as a new card by a side that did not know yet that the other one gave this file
    // to a card it had lost, or brought its card here: it is that card, where it lies, with the
    // lines of both.
    let old = |id: u64| was.files.iter().find(|file| file.id == id);
    let came = |file: &Kept| match old(file.id) {
        Some(old) => given(old, file) != Given::Nothing,
        None => both.contains(&file.id) && !plant("spaces-one-sent-two-cards"),
    };
    let moved: Vec<Kept> = (space.files.iter())
        .filter(|file| came(file) && !alone(file.id))
        .cloned()
        .collect();
    for card in moved {
        // Whoever has them as two cards of it already keeps two.
        let two = |side: &Space, id: u64| {
            let mut has = [card.id, id].into_iter().map(|id| {
                let mut files = side.files.iter();
                files.any(|file| file.id == id && file.same(&card))
            });
            has.all(|has| has) && !plant("spaces-two-of-one-side-joined")
        };
        let again = |file: &&Kept| {
            let new = !both.contains(&file.id) && file.same(&card) && old(file.id).is_none();
            new && !alone(file.id) && !two(raw.0, file.id) && !two(raw.1, file.id)
        };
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
            // One of them may have become one with this card.
            let still = |other: &&Kept| space.files.iter().any(|file| file.id == other.id);
            let Some(other) = theirs.iter().filter(still).find(over) else {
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
        drawn: there.drawn.clone(),
        ..of.clone()
    };
    // Known by another chosen folder here is no answer to the new place it was given there. Nor is
    // that its file changed, where the change was taken note of there. A new place given here is
    // more than that, even if the file there has another time.
    let only = given(was, here) == Given::Nothing || plant("spaces-new-place-as-seen-change");
    let seen = only && noticed(was, here) && !plant("spaces-seen-change-is-new-again");
    let from = if given(was, there) > given(was, here) || seen && file(there) != file(was) {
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

/// Only that the file of this card has other contents by now, and since when.
fn noticed(was: &Kept, now: &Kept) -> bool {
    now.mtime != was.mtime
        && was.mail.is_none()
        && was.fingerprint.is_some()
        && (&was.fingerprint, was.size) == (&now.fingerprint, now.size)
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
                mtime: match file.mail.is_some()
                    || noticed(old, file) && !plant("spaces-changed-file-comes-back")
                {
                    true => old.mtime,
                    false => file.mtime,
                },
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
    let now = Space {
        id: now.id,
        name,
        files,
        groups,
        links,
        drawn: now.drawn.clone(),
        made,
    };
    in_one_order(was.clone()) == in_one_order(now)
}

/// Each window lists what is in a Space as it came to know it, and that says nothing.
fn in_one_order(mut space: Space) -> Space {
    if !plant("spaces-other-order-comes-back") {
        space.files.sort_by_key(|file| file.id);
        space.groups.sort_by_key(|group| group.id);
        (space.groups.iter_mut()).for_each(|group| group.cards.sort_unstable());
        space.links.sort_by_key(|link| link.id);
        space.drawn.sort_by_key(|drawn| drawn.id);
    }
    space
}

/// A group somebody put a card into, or named anew.
fn grew(was: &Group, now: &Group) -> bool {
    !plant("spaces-group-lost")
        && (was.name != now.name || now.cards.iter().any(|card| !was.cards.contains(card)))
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
    let mut groups = BTreeMap::<u64, (Group, Vec<u32>)>::new();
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
    // A card is in one group at most: in one that is where the card is, if there is such a one.
    let mut held = HashMap::<u64, (bool, u64)>::new();
    let listed = merged.spaces.iter().flat_map(|space| &space.groups);
    for id in listed.map(|group| group.id) {
        let (group, spaces) = &groups[&id];
        for card in &group.cards {
            let here = home.get(card).is_some_and(|home| spaces.contains(home));
            let one = held.entry(*card).or_insert((here, id));
            if here && !one.0 {
                *one = (here, id);
            }
        }
    }
    for (id, (group, _)) in &mut groups {
        group.cards.retain(|card| held[card].1 == *id);
    }
    for (id, (group, spaces)) in &groups {
        let count = |space: &u32| {
            let here = |card: &&u64| home.get(card) == Some(space);
            group.cards.iter().filter(here).count()
        };
        // All its cards went elsewhere: it goes along.
        let mut spaces = spaces.clone();
        if spaces.iter().all(|space| count(space) == 0) && !plant("spaces-group-not-along") {
            spaces.extend(merged.spaces.iter().map(|space| space.id));
        }
        let held = |space: &u32| (count(space), own.get(id) == Some(space));
        let stays = spaces.into_iter().max_by_key(held);
        for space in &mut merged.spaces {
            let here = Some(space.id) == stays;
            match space.groups.iter_mut().find(|one| one.id == *id) {
                Some(one) if here => one.clone_from(group),
                Some(_) => space.groups.retain(|one| one.id != *id),
                None if here => space.groups.push(group.clone()),
                None => {}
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
