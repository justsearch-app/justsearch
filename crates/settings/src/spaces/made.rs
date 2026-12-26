//! What an assistant puts into the Spaces as Spaces of its own. What it adds to one of the
//! person's is in `added`. It goes the way a second window's changes go, so an open window takes it in.
use super::{
    FILES, FRESH, Found, Kept, Refused, SPACES, Space, Spaces, TITLE, fits, plant, read, title,
    write,
};
use jsr_sys::Places;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const NOTE: usize = 120;

/// The day a card is about and what it is, as an assistant said it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Said {
    /// `YYYY-MM-DD` or `YYYY-MM`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// Whether this is a day as cards write it.
pub fn is_day(day: &str) -> bool {
    let bytes = day.as_bytes();
    let digits = |from: usize, to: usize| -> Option<u32> {
        let part = bytes.get(from..to)?;
        part.iter()
            .all(u8::is_ascii_digit)
            .then(|| part.iter().fold(0, |n, b| n * 10 + u32::from(b - b'0')))
    };
    let month = digits(0, 4).is_some_and(|year| year > 0)
        && bytes.get(4) == Some(&b'-')
        && digits(5, 7).is_some_and(|month| (1..=12).contains(&month));
    let whole =
        || bytes.get(7) == Some(&b'-') && digits(8, 10).is_some_and(|day| (1..=31).contains(&day));
    month && (bytes.len() == 7 || bytes.len() == 10 && whole())
}

impl Said {
    pub fn valid(&self) -> bool {
        self.day.as_deref().is_none_or(is_day)
            && self.note.chars().count() <= NOTE
            && !self.note.chars().any(char::is_control)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Made {
    /// The assistant's own name for itself; empty when it gave none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// The person has not looked at it yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new: bool,
    /// The person changed it: it is theirs, and no assistant changes it any more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub theirs: bool,
    /// How often an assistant made it anew or corrected it.
    #[serde(default, skip_serializing_if = "zero")]
    pub turn: u32,
    /// The periods its headings were asked to be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorted: Option<Sorted>,
    /// The one of the person it was made beside, as a correction of that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<u32>,
}

fn zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sorted {
    Month,
    Quarter,
    Year,
}

impl Made {
    pub(super) fn valid(&self) -> bool {
        title(&self.by)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    pub id: u32,
    pub name: String,
    /// It took the place of the one with this number, which an assistant had made.
    pub again: bool,
}

#[derive(Debug)]
pub enum NoRoom {
    Spaces,
    Cards,
    Damaged,
    /// The Spaces are no longer what this one was made from.
    Moved,
    Saving(Refused),
}

/// The Spaces as they are saved.
pub fn all(places: &Places) -> Result<Spaces, NoRoom> {
    Ok(loaded(places)?.1)
}

pub(super) fn loaded(places: &Places) -> Result<(u64, Spaces), NoRoom> {
    match read(places).map_err(|e| NoRoom::Saving(e.into()))? {
        Found::Saved { change, spaces } => Ok((change, spaces)),
        Found::Damaged => Err(NoRoom::Damaged),
        Found::Newer => Err(NoRoom::Saving(Refused::Newer)),
    }
}

/// Put `space` beside the others, or in the place of the one an assistant made with its number.
/// `still` tells whether the saved Spaces are what it was made from, `random` gives the new
/// numbers.
pub fn add(
    places: &Places,
    space: &Space,
    still: impl Fn(&Spaces) -> bool,
    mut random: impl FnMut() -> u64,
) -> Result<Added, NoRoom> {
    if space.files.len() > FILES {
        return Err(NoRoom::Cards);
    }
    // A window can save in between. What it saved is read and kept.
    for _ in 0..8 {
        let (change, mut all) = loaded(places)?;
        if !still(&all) && !plant("made-over-another-correction") {
            return Err(NoRoom::Moved);
        }
        let added = put(&mut all, space, &mut random)?;
        if !fits(&all) {
            return Err(NoRoom::Cards);
        }
        match write(places, (change > 0).then_some(change), &all, false) {
            Ok(_) => return Ok(added),
            Err(Refused::Elsewhere) => {}
            Err(why) => return Err(NoRoom::Saving(why)),
        }
    }
    Err(NoRoom::Saving(Refused::Elsewhere))
}

fn put(all: &mut Spaces, space: &Space, random: &mut impl FnMut() -> u64) -> Result<Added, NoRoom> {
    let mut space = space.clone();
    let own = |one: &Space| {
        one.id == space.id
            && one
                .made
                .as_ref()
                .is_some_and(|made| !made.theirs || plant("made-over-the-persons-own"))
    };
    let again = all.spaces.iter().position(own);
    let before = again.map(|at| all.spaces[at].clone()).unwrap_or_default();
    numbered(&mut space, &before, all, &mut *random);
    space.links.clear();
    if let Some(made) = &mut space.made {
        let turn = before.made.map_or(0, |made| made.turn);
        made.turn = turn.saturating_add(1);
    }
    if again.is_some() {
        space.name = before.name;
    } else {
        if all.spaces.len() >= SPACES {
            return Err(NoRoom::Spaces);
        }
        space.name = free(all, &space.name);
        space.id = number(all, random);
    }
    space.tidy();
    // A window that opens next begins with it. One that is open stays where it is.
    all.current = space.id;
    let added = Added {
        id: space.id,
        name: space.name.clone(),
        again: again.is_some(),
    };
    match again {
        Some(at) => all.spaces[at] = space,
        None => all.spaces.push(space),
    }
    Ok(added)
}

/// A number for a new Space.
pub(super) fn number(all: &Spaces, mut random: impl FnMut() -> u64) -> u32 {
    let mut id = (random() % u64::from(u32::MAX - 1)) as u32 + 1;
    while all.spaces.iter().any(|one| one.id == id) {
        id = id % (u32::MAX - 1) + 1;
    }
    id
}

/// Every card and heading gets a number nothing else has. What was there `before` keeps its own:
/// a window that is open goes on with the same card.
pub(super) fn numbered(
    space: &mut Space,
    before: &Space,
    all: &Spaces,
    mut random: impl FnMut() -> u64,
) {
    let mut taken: HashSet<u64> = all.spaces.iter().flat_map(numbers).collect();
    let mut fresh = || {
        let mut id = random() % FRESH + FRESH;
        while !taken.insert(id) {
            id = (id + 1) % FRESH + FRESH;
        }
        id
    };
    let mut old: Vec<&Kept> = before.files.iter().collect();
    old.retain(|_| !plant("made-with-new-numbers"));
    let mut renamed = HashMap::new();
    for file in &mut space.files {
        let same = old.iter().position(|had| had.same(file));
        let id = same.map_or_else(&mut fresh, |at| old.remove(at).id);
        renamed.insert(file.id, id);
        file.id = id;
    }
    let mut old: Vec<_> = before.groups.iter().collect();
    for group in &mut space.groups {
        let same = old.iter().position(|had| had.name == group.name);
        group.id = same.map_or_else(&mut fresh, |at| old.remove(at).id);
        for card in &mut group.cards {
            *card = renamed.get(card).copied().unwrap_or_default();
        }
    }
}

fn numbers(space: &Space) -> Vec<u64> {
    let files = space.files.iter().map(|file| file.id);
    let groups = space.groups.iter().map(|group| group.id);
    let links = space.links.iter().map(|link| link.id);
    files.chain(groups).chain(links).collect()
}

/// The title, with a number behind it when a Space has it already.
pub(super) fn free(all: &Spaces, wanted: &str) -> String {
    let had = |name: &str| all.spaces.iter().any(|one| one.name == name);
    if !had(wanted) {
        return wanted.to_owned();
    }
    (2..)
        .map(|n| {
            let end = format!(" {n}");
            let room = TITLE - end.chars().count();
            let start: String = wanted.chars().take(room).collect();
            format!("{}{end}", start.trim_end())
        })
        .find(|name| !had(name))
        .unwrap_or_default()
}
