//! What the person draws and types, on the pages of a kept file and on the ground of a Space. The
//! page shows it at once and says it afterwards; here it is kept, with the steps back and the rest.
use super::{Action, Board, GONE};
use jsr_settings::spaces::{self, Drawn, Space, Spaces};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::Arc};

const NOT_THERE: &str = "This can’t be drawn on.";
const TOO_MUCH: &str = "There is no room for more drawings here.";

impl Board {
    pub(super) fn draw(&mut self, action: Action) -> Result<(), &'static str> {
        let Action::Draw {
            card,
            space,
            turn,
            gone,
            put,
            ..
        } = action
        else {
            return Ok(());
        };
        // Also when it is refused: what the page is told next is what counts for it.
        self.drew = turn;
        let all = match &card {
            Some(card) => {
                let (id, _) = self.card(card)?;
                let mut files = self.files.values_mut();
                let file = files.find(|file| file.kept.id == id).ok_or(GONE)?;
                // Words and mails have no pages of their own.
                if file.kept.passage.is_some() || file.kept.mail.is_some() || !file.state.open() {
                    return Err(NOT_THERE);
                }
                &mut file.kept.drawn
            }
            None => {
                self.known(space)?;
                self.ground.entry(space).or_default()
            }
        };
        if !spaces::change(all, &gone, put, card.is_some()) {
            return Err(TOO_MUCH);
        }
        self.fits()
    }

    /// What this window saved or read last.
    pub(super) fn based(&mut self, saved: Spaces) {
        for file in saved.spaces.iter().flat_map(|space| &space.files) {
            self.inked.insert(file.id, file.drawn.clone());
        }
        self.base = saved;
    }

    /// A card whose folder was left out for a while was on no disk meanwhile, and both windows bring
    /// it back as they have it. What each drew since it last lay there is on it then.
    pub(super) fn redrawn(&mut self, theirs: &Spaces) -> Spaces {
        let mut saved = theirs.clone();
        if jsr_engine::plant("shelf-chosen-again-without-the-drawing") {
            return saved;
        }
        let base = self.base.spaces.iter().flat_map(|space| &space.files);
        let known: HashSet<u64> = base.map(|file| file.id).collect();
        let mut more = false;
        for one in saved.spaces.iter_mut().flat_map(|space| &mut space.files) {
            let here = |file: &&mut super::File| file.space.is_some() && file.kept.id == one.id;
            if known.contains(&one.id) {
                continue;
            }
            if let Some(file) = self.files.values_mut().find(here) {
                // Rubbed out here is known. What the other one lacks it may never have seen.
                let here = |old: &&Arc<Drawn>| file.kept.drawn.iter().any(|now| now.id == old.id);
                let was = self.inked.get(&one.id).into_iter().flatten();
                let was: Vec<_> = was.filter(|old| !here(old)).cloned().collect();
                let both = spaces::drawings(&was, &file.kept.drawn, &one.drawn);
                more |= both != one.drawn;
                file.kept.drawn.clone_from(&both);
                one.drawn = both;
            }
        }
        if more {
            self.write_within(super::REST);
        }
        saved
    }

    /// The grounds of the Spaces that are there.
    pub(super) fn grounds(&mut self, spaces: &[Space]) {
        self.ground.clear();
        for space in spaces.iter().filter(|space| !space.drawn.is_empty()) {
            self.ground.insert(space.id, space.drawn.clone());
        }
    }

    pub(super) fn ground_of(&self, space: u32) -> Vec<Arc<Drawn>> {
        self.ground.get(&space).cloned().unwrap_or_default()
    }

    /// `drew` is the last thing drawn that this already holds: the page knows of later ones itself.
    pub(super) fn tell_drawn(&self, told: &mut Value) {
        let here = |(space, _): &(&u32, _)| self.spaces.iter().any(|(id, _)| id == *space);
        let grounds = self.ground.iter().filter(here);
        let one = |(space, drawn)| json!({"space":space,"strokes":drawn});
        told["grounds"] = json!(grounds.map(one).collect::<Vec<_>>());
        told["drew"] = json!(self.drew);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{keep, open, second, shown};
    use super::super::{Action, File, State, handle, told};
    use super::*;
    use jsr_settings::spaces::{Kind, Passage, Spot, View};

    pub fn stroke(id: u64, page: Option<u32>) -> Drawn {
        Drawn {
            id,
            kind: Kind::Free,
            page,
            at: vec![100, 200, 300, 250, 500, 220],
            press: Vec::new(),
            ink: 2,
            wide: 54,
            light: false,
            word: None,
            text: String::new(),
            most: None,
            turn: 0,
        }
    }

    fn on(card: Option<u64>, gone: &[u64], put: Vec<Drawn>) -> Action {
        Action::Draw {
            card: card.map(handle),
            space: 1,
            turn: 3,
            more: false,
            gone: gone.to_vec(),
            put,
        }
    }

    fn ids(all: &[Arc<Drawn>]) -> Vec<u64> {
        all.iter().map(|one| one.id).collect()
    }

    fn of(board: &Board, n: u64) -> Vec<u64> {
        board.files.get(&n).map_or(vec![0], |f| ids(&f.kept.drawn))
    }

    fn one(names: &str) -> (Board, u64) {
        let mut board = open();
        let n = shown(&mut board, names, State::Same);
        assert!(keep(&mut board, n, 1).is_ok());
        (board, n)
    }

    #[test]
    fn what_is_drawn_is_kept_told_and_taken_back_one_act_at_a_time() -> Result<(), &'static str> {
        let (mut board, n) = one("a.pdf");
        board.dirty = None;
        board.change(on(Some(n), &[], vec![stroke(5, Some(1))]))?;
        assert!(board.dirty.is_some(), "on the disk soon");
        board.change(on(None, &[], vec![stroke(5, None)]))?;
        // The clean shape takes the place of the stroke, as a step of its own.
        let shape = Drawn {
            kind: Kind::Line,
            at: vec![100, 200, 500, 200],
            ..stroke(6, Some(1))
        };
        board.change(on(Some(n), &[5], vec![shape]))?;
        // Reading on is no part of a step.
        let view = View {
            v: 1,
            form: jsr_settings::spaces::Form::Pages,
            page: Some(9),
            line: None,
            column: None,
            top: 0.,
            zoom: 0.,
        };
        let handle = handle(n);
        board.change(Action::View { handle, view })?;
        assert_eq!(
            (of(&board, n), ids(&board.ground_of(1))),
            (vec![6], vec![5])
        );
        let all = board.listing();
        assert_eq!(
            (&all["drew"], &all["grounds"][0]["space"]),
            (&json!(3), &json!(1))
        );
        let here = &all["files"][0]["strokes"][0];
        assert_eq!((&here["id"], &here["kind"]), (&json!(6), &json!("line")));
        board.back(true)?;
        assert_eq!(of(&board, n), [5], "as the hand drew it");
        board.back(true)?;
        assert_eq!((of(&board, n), board.ground_of(1).len()), (vec![5], 0));
        board.back(true)?;
        assert!(of(&board, n).is_empty() && board.spaces().spaces[0].files.len() == 1);
        for _ in 0..3 {
            board.back(false)?;
        }
        assert_eq!(
            (of(&board, n), ids(&board.ground_of(1))),
            (vec![6], vec![5])
        );
        let page = board.files.get(&n).and_then(|f| f.kept.view?.page);
        assert_eq!(page, Some(9), "and nobody was turned back in the file");
        Ok(())
    }

    #[test]
    fn drawings_go_where_their_card_goes_and_never_into_another_one() -> Result<(), &'static str> {
        let (mut board, n) = one("a.pdf");
        board.change(on(Some(n), &[], vec![stroke(5, Some(1))]))?;
        board.change(on(None, &[], vec![stroke(7, None)]))?;
        // Words taken out of the file are a card without them.
        board.change(Action::Excerpt {
            id: 1,
            handle: handle(n),
            space: 1,
            spot: super::super::tests::SPOT,
            passage: Passage {
                words: "so".into(),
                before: String::new(),
                after: String::new(),
                page: None,
                line: None,
            },
            group: None,
        })?;
        let words = board.next;
        assert!(of(&board, words).is_empty());
        assert!(
            board
                .change(on(Some(words), &[], vec![stroke(8, Some(1))]))
                .is_err()
        );
        board.change(Action::Add { name: "Two".into() })?;
        let two = second(&board);
        keep(&mut board, n, two)?;
        assert_eq!(of(&board, n), [5]);
        assert_eq!(ids(&board.whole().spaces[0].drawn), [7], "the ground stays");
        board.change(Action::TakeOut { handle: handle(n) })?;
        assert!(board.whole().spaces[1].files.is_empty());
        board.back(true)?;
        assert_eq!(of(&board, n), [5]);
        // With its Space the ground goes, and comes back.
        board.change(Action::Remove { space: 1 })?;
        assert!(
            board
                .whole()
                .spaces
                .iter()
                .all(|space| space.drawn.is_empty())
        );
        board.back(true)?;
        assert_eq!(ids(&board.ground_of(1)), [7]);
        Ok(())
    }

    #[test]
    fn what_can_not_be_kept_is_refused_and_costs_nothing() -> Result<(), &'static str> {
        let (mut board, n) = one("a.pdf");
        board.change(on(Some(n), &[], vec![stroke(5, Some(1))]))?;
        let before = board.whole();
        let wrong = [
            stroke(0, Some(1)),
            stroke(6, None),
            stroke(6, Some(0)),
            Drawn {
                at: vec![1, 2, 3],
                ..stroke(6, Some(1))
            },
            Drawn {
                at: vec![],
                ..stroke(6, Some(1))
            },
            Drawn {
                at: vec![i32::MAX, 0],
                ..stroke(6, Some(1))
            },
            Drawn {
                at: vec![0; 2 * spaces::POINTS + 2],
                ..stroke(6, Some(1))
            },
            Drawn {
                kind: Kind::Oval,
                ..stroke(6, Some(1))
            }
            .clone(),
            Drawn {
                kind: Kind::Rect,
                ..stroke(6, Some(1))
            },
            Drawn {
                ink: 4,
                ..stroke(6, Some(1))
            },
            Drawn {
                wide: 0,
                ..stroke(6, Some(1))
            },
            Drawn {
                press: vec![9],
                ..stroke(6, Some(1))
            },
            Drawn {
                text: "a".into(),
                ..stroke(6, Some(1))
            },
            Drawn {
                turn: 1,
                ..stroke(6, Some(1))
            },
            Drawn {
                kind: Kind::Text,
                at: vec![1, 1],
                text: "a".into(),
                turn: 4,
                ..stroke(6, Some(1))
            },
            Drawn {
                kind: Kind::Text,
                at: vec![1, 1],
                text: " ".into(),
                ..stroke(6, Some(1))
            },
            Drawn {
                kind: Kind::Text,
                at: vec![1, 1],
                text: "a\u{7}".into(),
                ..stroke(6, Some(1))
            },
        ];
        for (at, one) in wrong.into_iter().enumerate() {
            let oval = one.kind == Kind::Oval;
            let done = board.change(on(Some(n), &[5], vec![one]));
            // Three points are an oval.
            assert_eq!(done.is_ok(), oval, "{at}");
            if oval {
                board.back(true)?;
            }
            assert!(board.whole() == before, "{at}");
        }
        assert!(
            board
                .change(on(
                    Some(n),
                    &[],
                    vec![stroke(6, Some(1)), stroke(6, Some(1))]
                ))
                .is_err()
        );
        assert!(
            board
                .change(on(Some(n + 90), &[], vec![stroke(6, Some(1))]))
                .is_err()
        );
        // Full, and one more.
        let many = (0..spaces::DRAWN as u64)
            .map(|id| stroke(id + 10, None))
            .collect();
        board.change(on(None, &[], many))?;
        assert!(board.change(on(None, &[], vec![stroke(9, None)])).is_err());
        assert_eq!(board.ground_of(1).len(), spaces::DRAWN);
        assert!(spaces::fits(&board.whole()));
        Ok(())
    }

    #[test]
    fn of_what_is_left_out_no_drawing_is_told_or_saved() -> Result<(), &'static str> {
        let (mut board, n) = one("a.pdf");
        board.change(on(Some(n), &[], vec![stroke(5, Some(1))]))?;
        let file = |board: &Board| -> Option<File> { board.files.get(&n).cloned() };
        if let Some(file) = board.files.get_mut(&n) {
            file.forget(State::LeftOut);
        }
        let now = file(&board).ok_or(GONE)?;
        assert!(told(n, &now).get("strokes").is_none_or(Value::is_null));
        assert!(board.spaces().spaces[0].files.is_empty());
        assert_eq!(of(&board, n), [5], "and is there when it is chosen again");
        assert!(
            board
                .change(on(Some(n), &[], vec![stroke(6, Some(1))]))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn a_file_kept_by_the_first_stroke_is_one_step() -> Result<(), &'static str> {
        let mut board = open();
        let n = shown(&mut board, "a.pdf", State::Same);
        assert!(
            board
                .change(on(Some(n), &[], vec![stroke(5, Some(1))]))
                .is_err()
        );
        let keep = Action::Keep {
            handle: handle(n),
            space: 1,
            spot: Spot {
                x: 0,
                y: 0,
                w: 300,
                h: 236,
                own: false,
            },
        };
        let draw = on(Some(n), &[], vec![stroke(5, Some(1))]);
        board.change(Action::Many {
            actions: vec![keep, draw],
        })?;
        assert_eq!(of(&board, n), [5]);
        board.back(true)?;
        assert!(board.whole().spaces[0].files.is_empty());
        board.back(false)?;
        assert_eq!(board.whole().spaces[0].files[0].drawn.len(), 1);
        Ok(())
    }

    #[test]
    fn a_file_kept_anew_begins_without_what_was_on_its_card() -> Result<(), &'static str> {
        for out in [true, false] {
            let mut board = open();
            let n = shown(&mut board, "a.pdf", State::Same);
            keep(&mut board, n, 1)?;
            board.change(on(Some(n), &[], vec![stroke(5, Some(1))]))?;
            // Taken out, or its keeping taken back: it goes on as a file that is only looked at.
            if out {
                board.change(Action::TakeOut { handle: handle(n) })?;
            } else {
                board.back(true)?;
                board.back(true)?;
            }
            assert!(board.whole().spaces[0].files.is_empty());
            assert!(of(&board, n).is_empty());
            keep(&mut board, n, 1)?;
            board.change(on(Some(n), &[], vec![stroke(6, Some(1))]))?;
            assert_eq!(ids(&board.whole().spaces[0].files[0].drawn), [6]);
            if out {
                for _ in 0..3 {
                    board.back(true)?;
                }
                assert_eq!(ids(&board.whole().spaces[0].files[0].drawn), [5]);
            }
        }
        Ok(())
    }

    #[test]
    fn a_page_of_notes_does_not_end_the_way_back_to_what_was_done_before_it()
    -> Result<(), &'static str> {
        let (mut board, n) = one("a.pdf");
        board.change(on(Some(n), &[], vec![stroke(5, Some(1))]))?;
        board.change(Action::TakeOut { handle: handle(n) })?;
        for id in 0..120 {
            board.change(on(None, &[], vec![stroke(id + 10, None)]))?;
        }
        for _ in 0..121 {
            board.back(true)?;
        }
        assert_eq!(board.ground_of(1).len(), 0);
        assert_eq!(board.whole().spaces[0].files[0].drawn.len(), 1);
        Ok(())
    }

    #[test]
    fn what_was_moved_in_several_messages_goes_back_in_one_step() -> Result<(), &'static str> {
        let (mut board, n) = one("a.pdf");
        let all = (5..9).map(|id| stroke(id, Some(1))).collect();
        board.change(on(Some(n), &[], all))?;
        let before = board.whole();
        for (id, goes_on) in [(5, false), (6, true), (7, true)] {
            let mut moved = on(Some(n), &[], vec![]);
            if let Action::Draw { more, put, .. } = &mut moved {
                *more = goes_on;
                put.push(Drawn {
                    at: vec![1, 2],
                    ..stroke(id, Some(1))
                });
            }
            board.change(moved)?;
        }
        let after = board.whole();
        board.back(true)?;
        assert!(board.whole() == before);
        board.back(false)?;
        assert!(board.whole() == after);
        Ok(())
    }

    #[test]
    fn a_space_an_assistant_made_is_the_persons_once_they_drew_in_it() -> Result<(), &'static str> {
        let (mut board, n) = one("a.pdf");
        for card in [Some(n), None] {
            let made = jsr_settings::spaces::Made::default();
            board.made.insert(1, made);
            let page = card.map(|_| 1);
            board.change(on(card, &[], vec![stroke(5, page)]))?;
            assert!(board.made.get(&1).is_some_and(|made| made.theirs));
        }
        Ok(())
    }

    #[test]
    fn a_card_that_was_left_out_for_a_while_has_what_both_windows_drew() -> Result<(), &'static str>
    {
        for hidden in [true, false] {
            let (mut board, n) = one("a.pdf");
            board.change(on(
                Some(n),
                &[],
                vec![stroke(5, Some(1)), stroke(7, Some(1))],
            ))?;
            let saved = board.whole();
            board.based(saved.clone());
            // Left out, it goes from the disk. Then this window draws, and the other one is first
            // to bring it back.
            let mut bare = saved.clone();
            bare.spaces[0].files.clear();
            board.based(bare);
            board.change(on(Some(n), &[7], vec![stroke(8, Some(1))]))?;
            if let Some(file) = board.files.get_mut(&n).filter(|_| hidden) {
                file.forget(State::LeftOut);
            }
            let mut theirs = saved;
            let card = &mut theirs.spaces[0].files[0];
            card.drawn = vec![stroke(6, Some(1)).into(), stroke(7, Some(1)).into()];
            board.dirty = None;
            board.adopt(9, theirs);
            assert_eq!(of(&board, n), [5, 6, 8], "hidden: {hidden}");
            assert!(board.dirty.is_some(), "and that is written");
        }
        Ok(())
    }
}
