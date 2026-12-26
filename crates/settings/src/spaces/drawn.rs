//! What a person drew: on the pages of a kept file, never into the file itself, and on the ground of
//! a Space. A few numbers for each stroke and the words they typed. It can't be made again, so of two
//! windows both keep what they drew, and what one changed stays when the other one took it away.
use super::{FRESH, plant};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

/// Of one stroke, more than a hand draws in one go. The page sends fewer.
pub const POINTS: usize = 4000;
/// Of one text.
pub const LETTERS: usize = 4000;
/// On one file, or on the ground of one Space.
pub const DRAWN: usize = 5000;
/// So many colours there are. Which one each is, the window decides.
const INKS: u8 = 4;
const FAR: i32 = 10_000_000;
const WIDEST: u32 = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// As the hand drew it.
    Free,
    Line,
    Arrow,
    /// Its middle, and where two of its axes end.
    Oval,
    Rect,
    Tri,
    /// Both ends, and between them the two points that pull on it.
    Curve,
    Text,
}

/// One stroke, one shape or one text. On a page everything is told in ten-thousandths of the width
/// of the page as it stands in the file, whichever way it is turned; on the ground in tenths of a point.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Drawn {
    /// Its own on this file or ground, later ones higher.
    pub id: u64,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// Across and down, in turn.
    pub at: Vec<i32>,
    /// How thick it is at each point, in hundredths of `wide`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub press: Vec<u8>,
    pub ink: u8,
    /// How thick it is; of a text, how large.
    pub wide: u32,
    /// Drawn with the highlighter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub light: bool,
    /// Strokes written one after the other are one word, and are taken up together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<u64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// A text goes on in the next line here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<u32>,
    /// How often a page lay turned to the right when a text was typed on it, to be read upright.
    #[serde(default, skip_serializing_if = "straight")]
    pub turn: u8,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks so")]
fn straight(turn: &u8) -> bool {
    *turn == 0
}

impl Drawn {
    /// `page`: it is on a file, not on the ground.
    pub fn valid(&self, page: bool) -> bool {
        let number = |id: u64| (1..2 * FRESH).contains(&id);
        let points = self.at.len() / 2;
        let few = match self.kind {
            Kind::Free => (1..=POINTS).contains(&points),
            Kind::Line | Kind::Arrow => points == 2,
            Kind::Oval | Kind::Tri => points == 3,
            Kind::Rect | Kind::Curve => points == 4,
            Kind::Text => points == 1,
        };
        let typed = self.kind == Kind::Text;
        let said = |c: char| !c.is_control() || c == '\n';
        number(self.id)
            && self.word.is_none_or(number)
            && self.page.is_some() == page
            && self.page != Some(0)
            && few
            && self.at.len().is_multiple_of(2)
            && self.at.iter().all(|n| (-FAR..=FAR).contains(n))
            && (self.press.is_empty() || self.kind == Kind::Free && self.press.len() == points)
            && self.ink < INKS
            && (1..=WIDEST).contains(&self.wide)
            && typed != self.text.trim().is_empty()
            && self.text.chars().count() <= LETTERS
            && self.text.chars().all(said)
            && (typed || self.most.is_none() && self.text.is_empty())
            && !(typed && self.light)
            && (self.turn == 0 || typed && self.page.is_some() && self.turn < 4)
            && self.most.is_none_or(|most| (1..=WIDEST).contains(&most))
    }
}

/// Whether all of it can be kept, `times` as much as one window puts there.
pub(super) fn valid(all: &[Arc<Drawn>], page: bool, times: usize) -> bool {
    let mut given = HashSet::new();
    all.len() <= DRAWN * times
        && all
            .iter()
            .all(|one| given.insert(one.id) && one.valid(page))
}

/// Takes `gone` away and puts `new` there, over what has its number. False: it can't be kept so, and
/// nothing was changed. Two windows can have brought together more than one may draw: then there
/// can only be fewer.
pub fn change(all: &mut Vec<Arc<Drawn>>, gone: &[u64], new: Vec<Drawn>, page: bool) -> bool {
    let mut now = all.clone();
    let mut own = HashSet::new();
    if !new.iter().all(|one| own.insert(one.id)) {
        return false;
    }
    now.retain(|one| !gone.contains(&one.id) && !own.contains(&one.id));
    now.extend(new.into_iter().map(Arc::new));
    now.sort_by_key(|one| one.id);
    let room = if plant("spaces-drawn-full-for-good") {
        DRAWN
    } else {
        DRAWN.max(all.len())
    };
    let kept = now.len() <= room && valid(&now, page, super::TOGETHER);
    if kept {
        *all = now;
    }
    kept
}

/// Something was drawn here, or changed; taking away is neither.
pub(super) fn more(was: &[Arc<Drawn>], now: &[Arc<Drawn>]) -> bool {
    now.iter().any(|one| !was.contains(one))
}
