//! The Space "How it works" among the person's own Spaces.
use super::*;
use crate::guide::SPACE;
use jsr_settings::spaces::Space;

type Done = std::result::Result<(), &'static str>;

impl Board {
    /// The person goes to the guide. `anew`: what was kept in it goes, and its cards are as at the
    /// beginning; otherwise one that is there stays as it is. A file of it that is open, or was
    /// taken out, is the same card again.
    pub(super) fn lay(&mut self, folder: &Bytes, anew: bool) -> Done {
        if !self.guides.contains(folder) {
            self.guides.push(folder.clone());
        }
        let anew = anew || jsr_engine::plant("shelf-guide-asked-starts-over");
        let mut now = self.whole();
        let known = now.spaces.iter().position(|space| space.id == SPACE);
        if known.is_none() || anew {
            let (name, files, groups) = crate::guide::cards(folder);
            let mut guide = Space {
                id: SPACE,
                name,
                files,
                groups,
                ..Space::default()
            };
            if let Some(old) = known.and_then(|n| now.spaces.get_mut(n)) {
                // A name the person gave stays.
                if !crate::guide::NAMES.contains(&old.name.as_str())
                    || jsr_engine::plant("guide-keeps-the-name-of-the-other")
                {
                    guide.name.clone_from(&old.name);
                }
                *old = guide;
            } else if now.spaces.len() >= spaces::SPACES {
                return Err("There are 32 Spaces already. Remove one first.");
            } else {
                now.spaces.push(guide);
            }
        }
        now.current = SPACE;
        if jsr_engine::plant("shelf-guide-doubles-a-card") {
            for file in self.files.values_mut().filter(|file| file.space.is_none()) {
                file.kept.id = 0;
            }
        }
        self.stand(now);
        self.current = SPACE;
        let cards = self
            .files
            .iter()
            .filter(|(_, file)| file.space == Some(SPACE));
        for n in cards.map(|(n, _)| *n).collect::<Vec<_>>() {
            self.look(n);
        }
        self.list = true;
        Ok(())
    }

    /// Laid out anew, the guide takes nothing of the person's with it: only its own files and
    /// what was taken out of them lie there, and they lie nowhere else.
    pub(super) fn belongs(&self, space: u32, n: u64) -> Done {
        let from = self.files.get(&n).ok_or(GONE)?;
        let own = self.guides.contains(&from.kept.folder);
        if own != (space == SPACE) && !jsr_engine::plant("shelf-guide-takes-any-file") {
            return Err(if own {
                "The files of “How it works” can only be kept there."
            } else {
                "Only the files of “How it works” can be kept there."
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{SPOT, handle, keep, open, same, shown};
    use super::*;
    use crate::tests::{choose, profile};
    use jsr_settings::spaces::Passage;

    type Done = std::result::Result<(), Box<dyn std::error::Error>>;

    fn guide() -> Bytes {
        Bytes(b"/home/a/data/how-it-works/files".to_vec())
    }

    fn laid(board: &mut Board, first: bool) -> std::result::Result<(), &'static str> {
        board.change(Action::Guide {
            folder: guide(),
            first,
            anew: !first,
        })
    }

    fn here(board: &Board, space: u32) -> Vec<u64> {
        let of = |(n, file): (&u64, &File)| (file.space == Some(space)).then_some(*n);
        board.files.iter().filter_map(of).collect()
    }

    fn excerpt(from: u64, space: u32) -> Action {
        Action::Excerpt {
            id: 1,
            handle: handle(from),
            space,
            spot: SPOT,
            passage: Passage {
                words: "One sentence is often enough.".into(),
                before: String::new(),
                after: String::new(),
                page: Some(1),
                line: None,
            },
            group: None,
        }
    }

    /// Its cards as they are once the files were looked at.
    fn seen(board: &mut Board) {
        while let Some((n, turn)) = board.looks.pop_front() {
            let mut looked = same("");
            if let (Some(file), Some(item)) = (board.files.get(&n), &mut looked.item) {
                item.root = file.kept.folder.0.clone();
                item.path = file.kept.path.0.clone();
            }
            board.looked(n, turn, looked);
        }
    }

    #[test]
    fn started_over_the_guide_is_as_at_the_beginning_and_undo_gives_back_what_was_there() -> Done {
        let mut board = open();
        let own = shown(&mut board, "a.pdf", State::Same);
        keep(&mut board, own, 1)?;
        laid(&mut board, false)?;
        let cards = here(&board, SPACE);
        assert_eq!((cards.len(), board.current), (8, SPACE));
        assert_eq!(board.groups.len(), 2);
        seen(&mut board);
        let first = *cards.first().ok_or("no card")?;
        board.change(Action::TakeOut {
            handle: handle(first),
        })?;
        board.change(excerpt(cards[1], SPACE))?;
        let before = here(&board, SPACE);
        laid(&mut board, false)?;
        assert_eq!(here(&board, SPACE).len(), 8);
        assert_eq!(here(&board, 1), [own], "nothing of the person's is touched");
        board.change(Action::Undo)?;
        assert_eq!(here(&board, SPACE).len(), before.len());
        assert!(
            board
                .files
                .values()
                .any(|file| file.space == Some(SPACE) && file.kept.passage.is_some())
        );
        assert_eq!(here(&board, 1), [own]);
        Ok(())
    }

    /// The person's own Spaces are saved together with it: a number given twice stops all of them.
    #[test]
    fn a_card_taken_out_and_still_open_is_the_same_card_when_the_guide_starts_over() -> Done {
        let (root, places) = profile("guide-open-card", &["Docs"])?;
        let shelf = Shelf::default();
        shelf.load(&places);
        laid(&mut shelf.board(), false)?;
        seen(&mut shelf.board());
        let open = *here(&shelf.board(), SPACE).first().ok_or("no card")?;
        let out = Action::TakeOut {
            handle: handle(open),
        };
        shelf.board().change(out)?;
        laid(&mut shelf.board(), false)?;
        seen(&mut shelf.board());
        assert_eq!(here(&shelf.board(), SPACE).len(), 8);
        assert!(here(&shelf.board(), SPACE).contains(&open));
        keep(&mut shelf.board(), open, SPACE)?;
        assert_eq!(here(&shelf.board(), SPACE).len(), 8);
        shelf.save(&places);
        let Found::Saved { spaces, .. } = spaces::read(&places)? else {
            return Err("nothing saved".into());
        };
        let saved = spaces.spaces.iter().find(|space| space.id == SPACE);
        assert_eq!(saved.map(|space| space.files.len()), Some(8));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn asked_for_in_help_a_guide_that_is_there_stays_as_it_is() -> Done {
        let mut board = open();
        laid(&mut board, false)?;
        seen(&mut board);
        let first = *here(&board, SPACE).first().ok_or("no card")?;
        board.change(Action::TakeOut {
            handle: handle(first),
        })?;
        board.change(Action::Choose { space: 1 })?;
        board.change(Action::Guide {
            folder: guide(),
            first: false,
            anew: false,
        })?;
        assert_eq!((here(&board, SPACE).len(), board.current), (7, SPACE));
        Ok(())
    }

    #[test]
    fn started_over_in_another_language_it_has_its_name_unless_the_person_gave_one() -> Done {
        let mut board = open();
        let anew = |board: &mut Board, at: &str| {
            let folder = Bytes(format!("/home/a/data/{at}/files").into_bytes());
            board.change(Action::Guide {
                folder,
                first: false,
                anew: true,
            })
        };
        let name = |board: &Board| {
            let all = board.whole().spaces.into_iter();
            all.filter(|space| space.id == SPACE)
                .map(|s| s.name)
                .collect::<String>()
        };
        laid(&mut board, false)?;
        assert_eq!(name(&board), "How it works");
        anew(&mut board, "so-funktioniert-es")?;
        assert_eq!(
            (&*name(&board), here(&board, SPACE).len()),
            ("So funktioniert es", 8)
        );
        let own = "Mein Anfang".to_owned();
        board.change(Action::Rename {
            space: SPACE,
            name: own.clone(),
        })?;
        laid(&mut board, false)?;
        assert_eq!((name(&board), here(&board, SPACE).len()), (own, 8));
        Ok(())
    }

    #[test]
    fn a_first_start_is_no_step_to_take_back() -> Done {
        let mut board = open();
        laid(&mut board, true)?;
        assert_eq!(board.current, SPACE);
        let _ = board.change(Action::Undo);
        assert_eq!(here(&board, SPACE).len(), 8);
        Ok(())
    }

    #[test]
    fn own_files_and_those_of_the_guide_are_never_kept_beside_each_other() -> Done {
        let mut board = open();
        laid(&mut board, false)?;
        seen(&mut board);
        let own = shown(&mut board, "a.pdf", State::Same);
        let theirs = *here(&board, SPACE).first().ok_or("no card")?;
        assert!(keep(&mut board, own, SPACE).is_err());
        assert!(board.change(excerpt(own, SPACE)).is_err());
        assert!(keep(&mut board, theirs, 1).is_err());
        assert!(board.change(excerpt(theirs, 1)).is_err());
        assert_eq!(here(&board, 1), [0_u64; 0]);
        keep(&mut board, own, 1)?;
        board.change(excerpt(theirs, SPACE))?;
        assert_eq!((here(&board, 1).len(), here(&board, SPACE).len()), (1, 9));
        Ok(())
    }

    #[test]
    fn no_choice_of_folders_leaves_the_guide_out() -> Done {
        let (root, places) = profile("guide-stays", &["Docs"])?;
        choose(&places, jsr_settings::Edit::Add(root.join("Docs")))?;
        let settings = jsr_api::Settings::read(&places)?;
        let mut board = open();
        let own = shown(&mut board, "a.pdf", State::Same);
        keep(&mut board, own, 1)?;
        laid(&mut board, false)?;
        seen(&mut board);
        board.leave_out(&settings);
        let state = |n: &u64| board.files.get(n).map(|file| file.state);
        assert_eq!(state(&own), Some(State::LeftOut));
        for n in here(&board, SPACE) {
            assert_eq!(state(&n), Some(State::Same));
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn two_windows_that_make_it_at_once_have_made_one() -> Done {
        let (root, places) = profile("guide-twice", &["Docs"])?;
        let windows = [Shelf::default(), Shelf::default()];
        for shelf in &windows {
            shelf.load(&places);
        }
        for shelf in &windows {
            laid(&mut shelf.board(), true)?;
        }
        for shelf in &windows {
            shelf.save(&places);
        }
        let Found::Saved { spaces, .. } = spaces::read(&places)? else {
            return Err("nothing saved".into());
        };
        let guides: Vec<_> = spaces.spaces.iter().filter(|s| s.id == SPACE).collect();
        assert_eq!(guides.len(), 1);
        assert_eq!(guides[0].groups.len(), 2);
        assert_eq!(
            (guides[0].files.len(), guides[0].name.as_str()),
            (8, "How it works")
        );
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
