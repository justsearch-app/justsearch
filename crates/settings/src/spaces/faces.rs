//! What a card shows of its file, and that a person made it as high as it is: numbers only, in a
//! file of their own beside the Spaces. An older JustSearch reads the Spaces as before, and
//! nothing that goes wrong here changes them: without this file each card shows the beginning of
//! its file, as high as it comes, and nothing is said.
use super::{Spaces, plant, print};
use jsr_sys::{Places, owned};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{self, Read},
    path::Path,
};

const FORM: u64 = 1;
pub const NAME: &str = "cards.json";
const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// Found places on the page that are marked on the card.
const MARKS: usize = 24;
/// A part is never as narrow as this. To fill a card with less, its page would grow beyond measure.
const NARROW: f32 = 0.1;

/// A part of a page: where it begins and ends, and what was found there, in shares of the page.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub page: u32,
    /// How high the page is for its width.
    pub ratio: f32,
    /// Left, top, right and bottom of what stands on it.
    pub cut: [f32; 4],
    /// So much is empty left and right of it before something else begins that is not to be seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<[f32; 2]>,
    /// The same of each found place, and 1 where the page is dark there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<[f32; 5]>,
    /// The contents these numbers are true of: the fingerprint of the file. Of any other they
    /// would mark the wrong words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub print: String,
}

impl Face {
    pub fn valid(&self) -> bool {
        let share = |all: &[f32]| all.iter().all(|n| (0. ..=1.).contains(n));
        let ends = |all: &[f32]| all[0] <= all[2] && all[1] <= all[3];
        self.page > 0
            && (0.01..=100.).contains(&self.ratio)
            && share(&self.cut)
            && (self.cut[2] - self.cut[0] >= NARROW || plant("cards-part-of-no-width"))
            && self.cut[1] < self.cut[3]
            && self.beside.is_none_or(|beside| share(&beside))
            && self.marks.len() <= MARKS
            && self.marks.iter().all(|mark| share(mark) && ends(mark))
            && (self.print.is_empty() || print(&self.print))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Card {
    /// The height a person gave it. It counts only while the card is that high: an older
    /// JustSearch may have made it another one since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    high: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    face: Option<Face>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record<C> {
    form: u64,
    cards: BTreeMap<u64, C>,
}

/// None of a file that a newer JustSearch wrote: it stays as it is.
fn read(path: &Path) -> Option<BTreeMap<u64, Card>> {
    let bytes = || -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        owned::open_read(path)?
            .take(MAX_BYTES)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let value: serde_json::Value = bytes()
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if value["form"].as_u64().is_some_and(|form| form > FORM) && !plant("cards-newer-lost") {
        return None;
    }
    let cards = serde_json::from_value::<Record<serde_json::Value>>(value)
        .map(|record| record.cards)
        .unwrap_or_default();
    // What can't be read of one card costs that one its place and no other.
    let card = |(id, card)| {
        let mut card: Card = serde_json::from_value(card).ok()?;
        card.face = card.face.take().filter(Face::valid);
        Some((id, card))
    };
    if plant("cards-one-costs-all") && cards.clone().into_iter().any(|one| card(one).is_none()) {
        return Some(BTreeMap::new());
    }
    Some(cards.into_iter().filter_map(card).collect())
}

/// The cards of these Spaces get what is known of them.
pub(super) fn tell(places: &Places, spaces: &mut Spaces) {
    let mut cards = read(&places.data.join(NAME)).unwrap_or_default();
    for file in spaces.spaces.iter_mut().flat_map(|space| &mut space.files) {
        let Some(card) = cards.remove(&file.id) else {
            continue;
        };
        file.spot.own = card.high == Some(file.spot.h) || plant("cards-old-height-kept");
        file.face = card.face;
    }
}

/// Of the cards in these Spaces, and of no other. What this window doesn't know of one stays. Only
/// for the holder of the lock; where it can't be written, a place in a file is lost and no card.
/// `seen`: by a window, which knows what its cards show. An assistant knows nothing of that:
/// what stands there of a card stays, also if it came a moment ago.
pub(super) fn write(places: &Places, spaces: &Spaces, seen: bool) {
    let path = places.data.join(NAME);
    let Some(mut cards) = read(&path) else {
        return;
    };
    let written = |cards| serde_json::to_vec(&Record { form: FORM, cards });
    let old = written(cards.clone());
    let mut stays = HashSet::new();
    for file in spaces.spaces.iter().flat_map(|space| &space.files) {
        stays.insert(file.id);
        if !seen && cards.contains_key(&file.id) && !plant("made-cards-written-over") {
            continue;
        }
        let had = cards.remove(&file.id).and_then(|card| card.face);
        let had = had.filter(|_| !plant("cards-unknown-forgotten"));
        let face = file.face.clone().filter(Face::valid).or(had);
        let high = file.spot.own.then_some(file.spot.h);
        if face.is_some() || high.is_some() {
            cards.insert(file.id, Card { high, face });
        }
    }
    cards.retain(|id, _| stays.contains(id) || plant("cards-of-gone-cards-stay"));
    let new = written(cards);
    if let (Ok(old), Ok(new)) = (old, new)
        && old != new
        && new.len() as u64 <= MAX_BYTES
    {
        let _ = owned::replace(&path, &new);
    }
}
