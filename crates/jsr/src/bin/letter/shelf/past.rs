//! Steps back and forward through what the person did in the Spaces. A step holds the Spaces
//! before and after it, and is taken back like the change of another window: only what it
//! changed, whatever came since. Steps end with the window and are never on the disk.
use super::{Board, SOON, mend::one_place};
use jsr_settings::spaces::{self, Kept, Space, Spaces};
use std::{collections::HashMap, mem, sync::Arc};

const STEPS: usize = 50;
/// Steps through very full Spaces are fewer, so that they never fill the memory.
const HELD: usize = 48 << 20;

/// Strokes follow each other quickly. They have more steps of their own, so that a page of notes does
/// not end the way back to what was done before it.
const STROKES: usize = 200;

struct Step {
    before: Arc<Spaces>,
    after: Arc<Spaces>,
    drew: bool,
}

#[derive(Default)]
pub(super) struct Past {
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl Past {
    pub fn did(&mut self, before: Spaces, after: Spaces) {
        self.step(before, after, false);
    }

    /// The page measures a collection after it arrives. Its first places belong to the
    /// step that made it. Otherwise Undo sees a Space changed since, and leaves it there.
    pub fn laid(&mut self, id: u32, spots: &HashMap<u64, spaces::Spot>) {
        for step in self.done.iter_mut().rev() {
            if !step.after.spaces.iter().any(|s| s.id == id) {
                break;
            }
            for all in [&mut step.after, &mut step.before] {
                if let Some(space) = Arc::make_mut(all).spaces.iter_mut().find(|s| s.id == id) {
                    for card in &mut space.files {
                        if let Some(spot) = spots.get(&card.id) {
                            card.spot = *spot;
                        }
                    }
                }
            }
        }
    }

    pub fn drew(&mut self, before: Spaces, after: Spaces) {
        self.step(
            before,
            after,
            !jsr_engine::plant("shelf-strokes-end-the-steps"),
        );
    }

    /// More of the same act: taken back together with the step before it.
    pub fn more(&mut self, before: Spaces, after: Spaces) {
        let first = self.done.pop_if(|last| last.drew && *last.after == before);
        let first = first.filter(|_| !jsr_engine::plant("shelf-one-act-in-pieces"));
        let before = first.map_or(before, |first| Arc::unwrap_or_clone(first.before));
        self.drew(before, after);
    }

    fn step(&mut self, before: Spaces, after: Spaces, drew: bool) {
        self.undone.clear();
        // Most steps begin where the last one ended: the same Spaces are held once.
        let before = match self.done.last() {
            Some(last) if *last.after == before => last.after.clone(),
            _ => Arc::new(before),
        };
        self.done.push(Step {
            before,
            after: Arc::new(after),
            drew,
        });
        let (mut held, mut steps, mut strokes) = (0, 0, 0);
        let fit = self.done.iter().rev().take_while(|step| {
            held += weight(&step.after);
            *(if step.drew { &mut strokes } else { &mut steps }) += 1;
            held <= HELD && steps <= STEPS && strokes <= STROKES
        });
        let fit = fit.count().max(1);
        self.done.drain(..self.done.len() - fit);
    }

    /// The other window's numbers stand now for what was the same: the steps name them too.
    pub fn renumber(&mut self, spaces: &[(u32, u32)], cards: &[(u64, u64)]) {
        if spaces.is_empty() && cards.is_empty() || jsr_engine::plant("shelf-steps-old-numbers") {
            return;
        }
        let cards: HashMap<u64, u64> = cards.iter().copied().collect();
        let card = |id: &mut u64| *id = cards.get(id).copied().unwrap_or(*id);
        for step in self.done.iter_mut().chain(&mut self.undone) {
            for all in [&mut step.before, &mut step.after] {
                let all = Arc::make_mut(all);
                let place = |id: u32| {
                    spaces
                        .iter()
                        .find(|(from, _)| *from == id)
                        .map_or(id, |to| to.1)
                };
                all.current = place(all.current);
                for space in &mut all.spaces {
                    space.id = place(space.id);
                    space.files.iter_mut().for_each(|file| card(&mut file.id));
                    for group in &mut space.groups {
                        group.cards.iter_mut().for_each(card);
                    }
                    for link in &mut space.links {
                        card(&mut link.from);
                        card(&mut link.to);
                    }
                }
            }
        }
    }

    pub fn open(&self) -> (bool, bool) {
        (!self.done.is_empty(), !self.undone.is_empty())
    }
}

/// About what these Spaces take in memory.
fn weight(all: &Spaces) -> usize {
    // Each drawing itself is held once, however many steps know it.
    let drawn = |all: &[Arc<spaces::Drawn>]| size_of_val(all);
    let ground = all.spaces.iter().map(|space| drawn(&space.drawn)).sum();
    let files = all.spaces.iter().flat_map(|space| &space.files);
    files.fold(ground, |sum, file| {
        let passage = file.passage.as_ref().map_or(0, |passage| {
            passage.words.len() + passage.before.len() + passage.after.len()
        });
        let mail = file.mail.as_ref().map_or(0, |mail| {
            mail.subject.len() + mail.from.len() + mail.print.len() + 200
        });
        let face = file
            .face
            .as_ref()
            .map_or(0, |face| 100 + face.marks.len() * 20);
        sum + passage
            + mail
            + face
            + drawn(&file.drawn)
            + file.folder.0.len()
            + file.path.0.len()
            + 400
    })
}

/// How far a file was read, and that its new contents were seen, is no part of a step. The new
/// place of a mended card is, unless somebody did something else to that card since.
fn read_on(was: &mut Spaces, goal: &mut Spaces, now: &Spaces) {
    let of = |all: &Spaces| -> HashMap<u64, Kept> {
        let files = all.spaces.iter().flat_map(|space| &space.files);
        files.map(|file| (file.id, file.clone())).collect()
    };
    let (old, new, now) = (of(was), of(goal), of(now));
    let stale = jsr_engine::plant("shelf-undo-leaves-the-mended-place");
    for all in [was, goal] {
        for file in all.spaces.iter_mut().flat_map(|space| &mut space.files) {
            let id = file.id;
            let mended = match (old.get(&id), new.get(&id)) {
                (Some(old), Some(new)) if !one_place(old, new) && !stale => Some(old),
                _ => None,
            };
            let is = match (now.get(&id), mended) {
                (Some(now), Some(old)) if one_place(now, old) => {
                    file.view = now.view;
                    continue;
                }
                (Some(now), _) => now,
                // Taken out since: a step back is no reason for it to be there again.
                (None, Some(old)) if !jsr_engine::plant("shelf-undo-brings-what-was-taken-out") => {
                    old
                }
                (None, _) => continue,
            };
            *file = Kept {
                id,
                spot: file.spot,
                passage: file.passage.take(),
                drawn: if jsr_engine::plant("shelf-undo-leaves-the-drawing") {
                    is.drawn.clone()
                } else {
                    mem::take(&mut file.drawn)
                },
                ..is.clone()
            };
        }
    }
}

/// A step back can't bring a card to a Space that was removed since: the card keeps the place,
/// the group and the lines the step gave it. And a card that the step took away and that is
/// here again was put here since.
fn stay(was: &Spaces, goal: &mut Spaces, now: &Spaces, there: impl Fn(u32) -> bool) {
    if jsr_engine::plant("shelf-undo-loses-moved-cards") {
        return;
    }
    let holds = |space: &Space, id: u64| space.files.iter().any(|file| file.id == id);
    let mut gone = Vec::new();
    for space in goal.spaces.iter().filter(|space| !there(space.id)) {
        gone.push(space.clone());
    }
    for old in &gone {
        for card in &old.files {
            let after = was.spaces.iter().filter(|space| there(space.id));
            let Some(after) = after.into_iter().find(|space| holds(space, card.id)) else {
                continue;
            };
            let Some(space) = goal.spaces.iter_mut().find(|one| one.id == after.id) else {
                continue;
            };
            space
                .files
                .extend(after.files.iter().find(|file| file.id == card.id).cloned());
            for group in &old.groups {
                let along = after.groups.iter().find(|one| one.id == group.id);
                if let Some(along) = along.filter(|_| group.cards.contains(&card.id))
                    && space.groups.iter().all(|one| one.id != group.id)
                {
                    space.groups.push(along.clone());
                }
            }
        }
    }
    for old in &gone {
        for link in &old.links {
            for after in &was.spaces {
                if let Some(drawn) = after.links.iter().find(|one| one.id == link.id)
                    && let Some(space) = goal.spaces.iter_mut().find(|one| one.id == after.id)
                {
                    space.links.push(drawn.clone());
                }
            }
        }
    }
    let taken = |id: u64, from: u32| {
        let mut elsewhere = now.spaces.iter().filter(|space| space.id != from);
        was.spaces.iter().all(|space| !holds(space, id)) && elsewhere.any(|space| holds(space, id))
    };
    for space in &mut goal.spaces {
        let from = space.id;
        space.files.retain(|file| !taken(file.id, from));
    }
}

/// A Space this step brings back can be here again already, for what the other window still held
/// in it: it is the same one, and the step adds what it lacks.
fn came_back(was: &mut Spaces, goal: &Spaces, now: &Spaces) {
    if jsr_engine::plant("shelf-undo-doubles-the-space") {
        return;
    }
    let had: Vec<u32> = was.spaces.iter().map(|space| space.id).collect();
    for old in goal.spaces.iter().filter(|space| !had.contains(&space.id)) {
        let Some(mut here) = now.spaces.iter().find(|one| one.id == old.id).cloned() else {
            continue;
        };
        // What came into it since is no part of the step and stays.
        here.files
            .retain(|file| old.files.iter().any(|one| one.id == file.id));
        here.groups
            .retain(|group| old.groups.iter().any(|one| one.id == group.id));
        here.links
            .retain(|link| old.links.iter().any(|one| one.id == link.id));
        was.spaces.push(here);
    }
}

/// Nothing changes where nobody looks: a step that did nothing in the Space in front goes to the
/// one it changed.
fn follow(now: &Spaces, after: &mut Spaces) {
    let same = |space: &spaces::Space| now.spaces.contains(space);
    let front = after.spaces.iter().find(|one| one.id == after.current);
    if front.is_some_and(same)
        && !jsr_engine::plant("shelf-undo-out-of-sight")
        && let Some(space) = after.spaces.iter().find(|one| !same(one))
    {
        after.current = space.id;
    }
}

impl Board {
    pub(super) fn back(&mut self, undo: bool) -> Result<(), &'static str> {
        let past = &mut self.past;
        let (from, to) = if undo {
            (&mut past.done, &mut past.undone)
        } else {
            (&mut past.undone, &mut past.done)
        };
        let Some(step) = from.pop() else {
            return Err(if undo {
                "There is nothing to undo."
            } else {
                "There is nothing to redo."
            });
        };
        let (mut was, mut goal) = (step.after.clone(), step.before.clone());
        if !undo {
            mem::swap(&mut was, &mut goal);
        }
        to.push(step);
        let now = self.whole();
        if jsr_engine::plant("shelf-undo-takes-all-back") {
            self.current = goal.current;
            self.stand((*goal).clone());
        } else {
            let (mut was, mut goal) = ((*was).clone(), (*goal).clone());
            if !jsr_engine::plant("shelf-reading-stops-a-step") {
                read_on(&mut was, &mut goal, &now);
            }
            // A Space removed since stays so: the step only did something inside it.
            let ids = |all: &Spaces| all.spaces.iter().map(|space| space.id).collect::<Vec<_>>();
            let (before, after, here) = (ids(&was), ids(&goal), ids(&now));
            let lost = |id: &u32| before.contains(id) && after.contains(id) && !here.contains(id);
            // Its cards were taken elsewhere by this step or since, and stay there.
            stay(&was, &mut goal, &now, |id| !lost(&id));
            if !jsr_engine::plant("shelf-undo-brings-the-space") {
                for all in [&mut was, &mut goal] {
                    all.spaces.retain(|space| !lost(&space.id));
                }
            }
            came_back(&mut was, &goal, &now);
            // Which Space is in front changes only if the step itself did that.
            if goal.current == was.current {
                goal.current = now.current;
            }
            let mut merged = spaces::step(&was, &goal, &now, |card| {
                self.brought.contains(&card) && !jsr_engine::plant("shelf-step-makes-one-card")
            });
            follow(&now, &mut merged);
            self.current = merged.current;
            self.stand(merged);
        }
        self.list = true;
        self.write_within(SOON);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{SPOT, handle, keep, open, second, shown};
    use super::super::{Action, State};
    use super::*;
    use jsr_settings::spaces::Spot;

    fn group(board: &mut Board, cards: &[u64]) -> Result<(), &'static str> {
        let cards = cards.iter().map(|n| handle(*n)).collect();
        let name = "Rings".to_owned();
        board.change(Action::Group { cards, name })
    }

    #[test]
    fn a_step_back_takes_one_whole_change_and_a_step_forward_brings_it_again() {
        let mut board = open();
        assert!(board.back(true).is_err() && board.back(false).is_err());
        let a = shown(&mut board, "a.pdf", State::Same);
        let b = shown(&mut board, "b.pdf", State::Same);
        assert!(keep(&mut board, a, 1).is_ok() && keep(&mut board, b, 1).is_ok());
        let start = board.whole();
        let to = |n, x| Action::Spot {
            handle: handle(n),
            spot: Spot { x, ..SPOT },
        };
        let actions = vec![to(a, 500), to(b, 900)];
        assert!(board.change(Action::Many { actions }).is_ok());
        let moved = board.whole();
        assert!(group(&mut board, &[a, b]).is_ok());
        let grouped = board.whole();
        assert!(board.back(true).is_ok());
        assert_eq!(board.whole(), moved);
        assert!(board.back(true).is_ok());
        assert_eq!(board.whole(), start, "both cards in one step");
        assert!(board.back(false).is_ok() && board.back(false).is_ok());
        assert_eq!(board.whole(), grouped);
        assert!(board.back(false).is_err());
        // Something new ends the way forward.
        assert!(board.back(true).is_ok() && board.change(to(a, 10)).is_ok());
        assert!(board.back(false).is_err());
        assert!(
            board.files.contains_key(&a),
            "the open file keeps its handle"
        );
    }

    #[test]
    fn a_step_back_leaves_what_came_since_from_reading_or_another_window() {
        let mut board = open();
        let a = shown(&mut board, "a.pdf", State::Same);
        assert!(keep(&mut board, a, 1).is_ok());
        let saved = board.spaces();
        board.base = saved.clone();
        let spot = Spot { x: 500, ..SPOT };
        let handle = handle(a);
        assert!(board.change(Action::Spot { handle, spot }).is_ok());
        // The other window has added a card and named the Space.
        let mut theirs = saved;
        let mut more = theirs.spaces[0].files[0].clone();
        (more.id, more.path.0) = (77, b"theirs.pdf".to_vec());
        theirs.spaces[0].files.push(more);
        theirs.spaces[0].name = "Physics".into();
        board.adopt(9, theirs);
        assert_eq!(board.whole().spaces[0].files.len(), 2);
        assert!(board.back(true).is_ok());
        let now = board.whole();
        assert_eq!(now.spaces[0].name, "Physics");
        assert_eq!(now.spaces[0].files.len(), 2);
        let mine = now.spaces[0].files.iter().find(|file| file.id != 77);
        assert_eq!(mine.map(|file| file.spot), Some(SPOT));
    }

    #[test]
    fn a_step_in_another_space_goes_there() {
        let mut board = open();
        let name = "School".to_owned();
        assert!(board.change(Action::Add { name }).is_ok());
        let (home, school) = (board.spaces[0].0, second(&board));
        let a = shown(&mut board, "a.pdf", State::Same);
        let b = shown(&mut board, "b.pdf", State::Same);
        assert!(keep(&mut board, b, home).is_ok() && keep(&mut board, a, school).is_ok());
        assert!(board.change(Action::Choose { space: home }).is_ok());
        assert!(board.back(true).is_ok());
        assert_eq!(board.current, school, "its card went from there");
        assert!(board.change(Action::Choose { space: home }).is_ok());
        assert!(board.back(false).is_ok());
        assert_eq!(board.current, school);
        assert!(board.back(true).is_ok() && board.change(Action::Choose { space: home }).is_ok());
        assert!(board.back(true).is_ok());
        assert_eq!(board.current, home, "what is in front changed itself");
        // A card moved from here to there is seen going: nothing else needs to be shown.
        assert!(keep(&mut board, b, home).is_ok() && keep(&mut board, b, school).is_ok());
        assert!(board.change(Action::Choose { space: home }).is_ok());
        assert!(board.back(true).is_ok());
        assert_eq!(board.current, home);
    }

    #[test]
    fn a_removed_space_comes_back_with_all_that_was_in_it() {
        let mut board = open();
        let name = "School".to_owned();
        assert!(board.change(Action::Add { name }).is_ok());
        let space = second(&board);
        let a = shown(&mut board, "a.pdf", State::Same);
        let b = shown(&mut board, "b.pdf", State::Same);
        assert!(keep(&mut board, a, space).is_ok() && keep(&mut board, b, space).is_ok());
        assert!(group(&mut board, &[a]).is_ok());
        let from = format!("g:{}", board.groups[0].1.id);
        let (to, word) = (handle(b), "against".to_owned());
        assert!(board.change(Action::Link { from, to, word }).is_ok());
        let full = board.whole();
        assert!(board.change(Action::Remove { space }).is_ok());
        assert_eq!(board.whole().spaces.len(), 1);
        assert!(board.back(true).is_ok());
        assert_eq!(board.whole(), full);
        assert_eq!(board.looks.len(), 2, "its files are looked at again");
    }

    #[test]
    fn steps_through_very_full_spaces_never_fill_the_memory() {
        let mut past = Past::default();
        let full = |n: u32| {
            let mut all = Spaces::default();
            let file = |id: u64| jsr_settings::spaces::Kept {
                id,
                folder: jsr_settings::spaces::Bytes(vec![b'a'; 4000]),
                path: jsr_settings::spaces::Bytes(vec![b'b'; 4000]),
                fingerprint: None,
                size: 0,
                mtime: 0,
                view: None,
                spot: SPOT,
                passage: None,
                said: None,
                mail: None,
                drawn: Vec::new(),
                face: None,
            };
            all.spaces[0].files = (1..=500).map(file).collect();
            all.spaces[0].name = n.to_string();
            all
        };
        for n in 0..30 {
            past.did(full(n), full(n + 1));
        }
        assert!(past.done.len() > 5 && past.done.len() < 15);
        for n in 0..80 {
            let mut named = Spaces::default();
            named.spaces[0].name = n.to_string();
            past.did(named.clone(), Spaces::default());
        }
        assert_eq!(past.done.len(), STEPS);
    }
}
