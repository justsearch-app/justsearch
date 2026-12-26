//! What an assistant adds to a Space of the person's: cards under a heading of their own, below
//! everything that lies there. Nothing that is there is moved, changed or taken out. Which cards
//! these were stands in a file beside the Spaces until the person was told: without it nothing is
//! lost but that word.
use super::made::{NoRoom, loaded, numbered};
use super::{
    Drawn, FILES, Group, Kept, Kind, LOCK, Refused, Space, Spaces, Spot, TITLE, fits, plant, title,
    write,
};
use jsr_sys::{Places, owned};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};

pub const NAME: &str = "added.json";
const FORM: u64 = 1;
const MAX_BYTES: u64 = 1024 * 1024;
/// So many are told at most, the last ones.
const MOST: usize = 16;

/// Cards an assistant put into a Space of the person's, by their numbers.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct News {
    /// The first of its headings.
    pub id: u64,
    pub space: u32,
    /// The assistant's own name for itself.
    pub by: String,
    pub cards: Vec<u64>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    form: u64,
    added: Vec<News>,
}

/// None where there is none, or a newer JustSearch wrote it.
fn read(places: &Places) -> Option<Vec<News>> {
    let bytes = || -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        owned::open_read(&places.data.join(NAME))?
            .take(MAX_BYTES)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let value: serde_json::Value = match bytes() {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => return Some(Vec::new()),
    };
    if value["form"].as_u64().is_some_and(|form| form > FORM) {
        return None;
    }
    let record: Record = serde_json::from_value(value).unwrap_or_default();
    let named = |news: &News| title(&news.by) && news.cards.len() <= FILES;
    Some(record.added.into_iter().filter(named).collect())
}

/// What the person was not told yet.
pub fn news(places: &Places) -> Vec<News> {
    read(places).unwrap_or_default()
}

/// Tells without reading it whether there is something new.
pub fn mark(places: &Places) -> Option<(u64, std::time::SystemTime)> {
    let about = std::fs::symlink_metadata(places.data.join(NAME)).ok()?;
    Some((about.len(), about.modified().ok()?))
}

fn change(places: &Places, with: impl FnOnce(&mut Vec<News>)) -> io::Result<()> {
    let _hold = owned::lock(&places.data.join(LOCK), true)?;
    let Some(mut added) = read(places) else {
        return Ok(());
    };
    let before = added.clone();
    with(&mut added);
    if added == before {
        return Ok(());
    }
    let old = added.len().saturating_sub(MOST);
    added.drain(..old);
    let bytes = serde_json::to_vec(&Record { form: FORM, added })?;
    owned::replace(&places.data.join(NAME), &bytes)
}

/// The person answered: these are told no more.
pub fn heard(places: &Places, ids: &[u64]) -> io::Result<()> {
    change(places, |added| added.retain(|one| !ids.contains(&one.id)))
}

/// What came of adding to a Space of the person's.
#[derive(Debug, PartialEq, Eq)]
pub struct Joined {
    pub name: String,
    /// How many cards are new, and how many of the files were there already.
    pub new: usize,
    pub there: usize,
    pub headings: Vec<String>,
}

/// The cards of `more` go into the Space of the person's with this number, those under no heading
/// under `heading`. What is there already is left as it lies.
pub fn join(
    places: &Places,
    id: u32,
    more: &Space,
    heading: &str,
    still: impl Fn(&Spaces) -> bool,
    mut random: impl FnMut() -> u64,
) -> Result<Joined, NoRoom> {
    // A window can save in between. What it saved is read and kept.
    for _ in 0..8 {
        let (change_no, mut all) = loaded(places)?;
        let at = all.spaces.iter().position(|space| space.id == id);
        let Some(at) = at.filter(|_| still(&all)) else {
            return Err(NoRoom::Moved);
        };
        let mut more = more.clone();
        let had = &all.spaces[at].files;
        let there = |file: &Kept| {
            had.iter().any(|had| had.same(file)) && !plant("added-what-is-there-already")
        };
        let count = more.files.len();
        more.files.retain(|file| !there(file));
        let mut joined = Joined {
            name: all.spaces[at].name.clone(),
            new: more.files.len(),
            there: count - more.files.len(),
            headings: Vec::new(),
        };
        if more.files.is_empty() {
            return Ok(joined);
        }
        if had.len() + more.files.len() > FILES {
            return Err(NoRoom::Cards);
        }
        more.tidy();
        let held = |id: u64| more.groups.iter().any(|group| group.cards.contains(&id));
        let loose = more.files.iter().map(|file| file.id);
        let loose: Vec<u64> = loose.filter(|id| !held(*id)).collect();
        if !loose.is_empty() {
            more.groups.push(Group {
                id: 0,
                name: free(&all.spaces[at], heading),
                cards: loose,
            });
        }
        numbered(&mut more, &Space::default(), &all, &mut random);
        lay(&mut more, &all.spaces[at]);
        if !more.files.iter().all(|file| file.spot.valid()) {
            return Err(NoRoom::Cards);
        }
        joined.headings = more.groups.iter().map(|group| group.name.clone()).collect();
        let news = News {
            id: more.groups.first().map_or(0, |group| group.id),
            space: id,
            by: more.made.map(|made| made.by).unwrap_or_default(),
            cards: more.files.iter().map(|file| file.id).collect(),
        };
        let space = &mut all.spaces[at];
        space.files.extend(more.files);
        space.groups.extend(more.groups);
        space.tidy();
        // A window that opens next begins with it. One that is open stays where it is.
        all.current = id;
        if !fits(&all) {
            return Err(NoRoom::Cards);
        }
        // The word of it comes first: a window that sees the cards then knows whose they are. Of
        // cards that are not there nothing is told. Without the word they can still be taken out.
        let of = news.id;
        let _ = change(places, |added| added.push(news));
        let written = write(places, (change_no > 0).then_some(change_no), &all, false);
        if written.is_err() {
            let _ = heard(places, &[of]);
        }
        match written {
            Ok(_) => return Ok(joined),
            Err(Refused::Elsewhere) => {}
            Err(why) => return Err(NoRoom::Saving(why)),
        }
    }
    Err(NoRoom::Saving(Refused::Elsewhere))
}

/// A heading this Space has none of yet.
fn free(space: &Space, wanted: &str) -> String {
    let wanted: String = wanted.chars().take(TITLE - 6).collect();
    let had = |name: &String| space.groups.iter().any(|group| group.name == *name);
    let more = (2..1000).map(|n| format!("{wanted} ({n})"));
    let mut names = std::iter::once(wanted.clone()).chain(more);
    names.find(|name| !had(name)).unwrap_or(wanted)
}

/// Below everything that lies there, in rows under each heading. A card with something said on it
/// gets no higher than a row.
fn lay(more: &mut Space, there: &Space) {
    const ACROSS: i32 = 328;
    const DOWN: i32 = 290;
    const ROW: usize = 4;
    /// Between what is there and the first card stands the heading.
    const GAP: i32 = 120;
    let cards = || there.files.iter().map(|file| file.spot);
    let left = cards().map(|spot| spot.x).min().unwrap_or(0);
    let low = cards().map(|spot| spot.y.saturating_add(spot.h)).max();
    let drawn = there.drawn.iter().map(|one| lowest(one)).max();
    let drawn = drawn.filter(|_| !plant("added-over-what-is-drawn"));
    let mut top = low.max(drawn).map_or(0, |low| low.saturating_add(GAP));
    for group in &more.groups {
        let mut cards: Vec<&mut Kept> = (more.files.iter_mut())
            .filter(|file| group.cards.contains(&file.id))
            .collect();
        for (n, file) in cards.iter_mut().enumerate() {
            let at = |n: usize| i32::try_from(n).unwrap_or(0);
            file.spot = Spot {
                x: left.saturating_add(at(n % ROW) * ACROSS),
                y: top.saturating_add(at(n / ROW) * DOWN),
                w: 300,
                h: 236,
                own: false,
            };
        }
        let rows = i32::try_from(cards.len().div_ceil(ROW)).unwrap_or(1);
        top = top.saturating_add(rows * DOWN + GAP);
    }
}

/// How far down on the ground something drawn reaches, in points; of a text about.
fn lowest(one: &Drawn) -> i32 {
    let low = one.at.iter().skip(1).step_by(2).max().copied().unwrap_or(0);
    let wide = i32::try_from(one.wide).unwrap_or(0);
    let text = match one.kind {
        Kind::Text => {
            // A letter is seldom wider than two thirds of its height.
            let most = one.most.map_or(usize::MAX, |most| {
                (most as usize * 3 / 2 / (one.wide as usize).max(1)).max(1)
            });
            let lines = one.text.split('\n');
            let lines = lines.map(|line| line.chars().count().div_ceil(most).max(1));
            i32::try_from(lines.sum::<usize>()).unwrap_or(i32::MAX)
        }
        _ => 1,
    };
    low.saturating_add(wide.saturating_mul(text).saturating_mul(3) / 2) / 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_on_the_ground_reaches_as_far_down_as_its_lines() {
        let one = |kind, text: &str, most| Drawn {
            id: 1,
            kind,
            page: None,
            at: vec![0, 1000, 500, 4000],
            press: Vec::new(),
            ink: 1,
            wide: 200,
            light: false,
            word: None,
            text: text.into(),
            most,
            turn: 0,
        };
        assert_eq!(lowest(&one(Kind::Line, "", None)), 430);
        assert_eq!(lowest(&one(Kind::Text, "a\nb\nc", None)), 490);
        assert!(lowest(&one(Kind::Text, &"word ".repeat(40), Some(3000))) > 600);
    }
}
