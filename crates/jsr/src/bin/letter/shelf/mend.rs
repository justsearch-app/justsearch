//! A card whose file was moved or renamed takes the place the file has now, and stays the card
//! it was: where it lies, how far it was read, its group and its lines. By itself only when the
//! contents are the same without doubt, never by a name.
use super::{Board, State};
use jsr_settings::spaces::Kept;

/// Whether both name one file, or one mail, whichever chosen folder says so.
pub(super) fn one_place(one: &Kept, other: &Kept) -> bool {
    let print = |of: &Kept| of.mail.as_ref().map(|mail| mail.print.clone());
    one.place() == other.place() && print(one) == print(other)
}

/// What says that two files hold the same: all bytes of a file, or the text of one mail.
/// Nothing says it of an empty one.
fn contents(kept: &Kept) -> Option<&str> {
    match &kept.mail {
        Some(mail) => Some(&mail.print),
        None => kept.fingerprint.as_deref().filter(|_| kept.size > 0),
    }
}

/// The card goes on with what `found` is, as it is now.
fn take(card: &mut Kept, found: &Kept) {
    let said = card.said.take();
    *card = Kept {
        id: card.id,
        // What an assistant wrote on it hangs on the card, not on the file.
        said: if jsr_engine::plant("shelf-mending-loses-the-note") {
            found.said.clone()
        } else {
            said.or_else(|| found.said.clone())
        },
        view: card.view,
        spot: card.spot,
        passage: card.passage.take(),
        drawn: if jsr_engine::plant("shelf-mending-loses-the-drawing") {
            Vec::new()
        } else {
            std::mem::take(&mut card.drawn)
        },
        ..found.clone()
    };
}

impl Board {
    /// What a passing file is now, not what it was in the list it came from.
    fn found(&self, n: u64) -> Option<Kept> {
        let file = self.files.get(&n).filter(|file| file.state.open())?;
        let now = file.now.as_ref()?;
        Some(Kept {
            fingerprint: now.fingerprint.clone(),
            size: now.size,
            mtime: now.mtime,
            mail: now.mail.as_ref().map(|stand| stand.mail.clone()),
            passage: None,
            ..file.kept.clone()
        })
    }

    /// The cards of this Space whose file is gone, the one of the same name first.
    fn gone(&self, space: u32, found: &Kept, passages: bool) -> Vec<u64> {
        let name = |kept: &Kept| {
            kept.path
                .0
                .rsplit(|b| *b == b'/')
                .next()
                .map(<[u8]>::to_vec)
        };
        let mut all: Vec<_> = self
            .files
            .iter()
            .filter(|(_, file)| file.space == Some(space) && file.state == State::Gone)
            .filter(|(_, file)| file.kept.passage.is_some() == passages)
            .map(|(n, file)| (name(&file.kept) != name(found), *n))
            .collect();
        all.sort_unstable();
        all.into_iter().map(|(_, n)| n).collect()
    }

    /// Kept is the file `n`, which had no card. The card that lost exactly this file takes it;
    /// false when there is none, and it becomes a card of its own.
    pub(super) fn mend_by_content(&mut self, space: u32, n: u64) -> bool {
        // Words taken out of a file are no file, and stay a card of their own.
        let whole =
            |kept: &Kept| kept.passage.is_none() || jsr_engine::plant("shelf-quote-mends-a-card");
        let passing =
            (self.files.get(&n)).is_some_and(|file| file.space.is_none() && whole(&file.kept));
        let Some(found) = self.found(n).filter(|_| passing) else {
            return false;
        };
        let own = contents(&found);
        let same = |board: &Self, n: &u64| {
            board.files.get(n).is_some_and(|file| {
                file.kept.mail.is_some() == found.mail.is_some()
                    && (own.is_some() && contents(&file.kept) == own
                        || jsr_engine::plant("shelf-mends-by-name")
                            && file.kept.path.0.rsplit(|b| *b == b'/').next()
                                == found.path.0.rsplit(|b| *b == b'/').next())
            })
        };
        let here = |file: &super::File| file.space == Some(space) && file.kept.same(&found);
        let card = (self.gone(space, &found, false).into_iter())
            .find(|n| same(self, n))
            // It is on a card already: the other one is left as it is.
            .filter(|_| !self.files.values().any(here));
        let mut words = self.gone(space, &found, true);
        words.retain(|n| same(self, n));
        for one in card.iter().chain(&words) {
            self.give(*one, n, &found);
        }
        if let Some(card) = card {
            self.mended.push((n, card));
        }
        self.list |= card.is_some() || !words.is_empty();
        card.is_some()
    }

    /// The card stands for the file of `n` from now on, which was just looked at.
    fn give(&mut self, card: u64, n: u64, found: &Kept) {
        let Some(from) = self.files.get(&n).cloned() else {
            return;
        };
        if let Some(file) = self.files.get_mut(&card) {
            take(&mut file.kept, found);
            (file.item, file.now, file.last) = (from.item, from.now, None);
            (file.stood, file.found) = (from.stood, None);
            file.state = State::Same;
            // A look at the old place that is still under way counts no more.
            file.turn = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::mail::tests::{opened, stand};
    use super::super::tests::{SPOT, handle, item, keep, now, open, shown};
    use super::super::{Action, Looked};
    use super::*;
    use jsr_settings::spaces::{Passage, Said, Spot};

    fn look(board: &mut Board, n: u64, state: State, path: &str, print: &str, size: u64) {
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let now = state.open().then(|| now(Some(print), size, 5));
        let looked = Looked {
            item: Some(item(path)),
            now,
            ..state.into()
        };
        assert!(board.looked(n, turn, looked).is_some());
    }

    /// A file with these contents, opened from the results.
    fn opens(board: &mut Board, path: &str, print: &str, size: u64) -> u64 {
        let n = shown(board, path, State::Same);
        if let Some(file) = board.files.get_mut(&n) {
            (file.kept.fingerprint, file.kept.size) = (Some(print.repeat(32)), size);
        }
        look(board, n, State::Same, path, print, size);
        n
    }

    fn quote(board: &mut Board, n: u64, words: &str) -> u64 {
        let excerpt = Action::Excerpt {
            id: 1,
            handle: handle(n),
            space: 1,
            spot: SPOT,
            passage: Passage {
                words: words.into(),
                before: String::new(),
                after: String::new(),
                page: None,
                line: None,
            },
            group: None,
        };
        assert!(board.change(excerpt).is_ok());
        board.next
    }

    fn keeping(n: u64) -> Action {
        Action::Keep {
            handle: handle(n),
            space: 1,
            spot: SPOT,
        }
    }

    fn paths(board: &Board) -> Vec<String> {
        let all = board.whole();
        let files = all.spaces[0].files.iter();
        files
            .map(|f| String::from_utf8_lossy(&f.path.0).into_owned())
            .collect()
    }

    #[test]
    fn what_was_drawn_on_a_lost_card_is_on_it_when_its_file_is_found_again() {
        use super::super::drawn::tests::stroke;
        let mut board = open();
        let a = opens(&mut board, "old/a.pdf", "a1", 9);
        assert!(keep(&mut board, a, 1).is_ok());
        let draw = Action::Draw {
            card: Some(handle(a)),
            space: 1,
            turn: 1,
            more: false,
            gone: Vec::new(),
            put: vec![stroke(5, Some(1))],
        };
        assert!(board.change(draw).is_ok());
        look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
        let found = opens(&mut board, "new/x.pdf", "a1", 9);
        assert!(keep(&mut board, found, 1).is_ok());
        for _ in 0..2 {
            assert_eq!(paths(&board), ["new/x.pdf"]);
            assert_eq!(board.whole().spaces[0].files[0].drawn.len(), 1);
            assert!(board.back(true).is_ok());
            assert_eq!(board.whole().spaces[0].files[0].drawn.len(), 1);
            assert!(board.back(false).is_ok());
        }
    }

    #[test]
    fn a_kept_file_with_the_same_contents_mends_the_card_and_all_that_hangs_on_it() {
        let mut board = open();
        let a = opens(&mut board, "old/a.pdf", "a1", 9);
        let b = opens(&mut board, "b.pdf", "b2", 9);
        assert!(keep(&mut board, a, 1).is_ok() && keep(&mut board, b, 1).is_ok());
        let words = quote(&mut board, a, "in the spring");
        let spot = Spot { x: 700, ..SPOT };
        let (cards, name) = (vec![handle(a)], "Birds".to_owned());
        let (from, to, word) = (handle(a), handle(b), String::new());
        for action in [
            Action::Spot {
                handle: handle(a),
                spot,
            },
            Action::Group { cards, name },
            Action::Link { from, to, word },
        ] {
            assert!(board.change(action).is_ok());
        }
        look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
        look(&mut board, words, State::Gone, "old/a.pdf", "", 0);
        let before = board.whole();
        let found = opens(&mut board, "new/x.pdf", "a1", 9);
        assert!(keep(&mut board, found, 1).is_ok());
        assert_eq!(std::mem::take(&mut board.mended), [(found, a)]);
        let after = board.whole();
        let (was, is) = (&before.spaces[0], &after.spaces[0]);
        assert_eq!((&is.groups, &is.links), (&was.groups, &was.links));
        assert_eq!(paths(&board), ["new/x.pdf", "b.pdf", "new/x.pdf"]);
        assert_eq!((is.files[0].id, is.files[0].spot), (was.files[0].id, spot));
        assert!(board.files[&a].state.open() && board.files[&a].item.is_some());
        assert!(board.files[&found].space.is_none(), "it is no second card");
        // Let go on another group, it is the card that goes there; all of it one step.
        assert!(board.back(true).is_ok());
        look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
        let group = Action::Group {
            cards: vec![handle(b)],
            name: "Bees".into(),
        };
        assert!(board.change(group).is_ok());
        let bees = board.groups.iter().find(|(_, g)| g.name == "Bees");
        let group = bees.map_or(String::new(), |(_, g)| format!("g:{}", g.id));
        let (put, cards) = (keeping(found), vec![handle(found)]);
        let actions = vec![put, Action::Join { group, cards }];
        assert!(board.change(Action::Many { actions }).is_ok());
        let both = board.whole().spaces[0].clone();
        assert!(
            both.groups
                .iter()
                .any(|g| g.name == "Bees" && g.cards.len() == 2)
        );
        for _ in 0..2 {
            assert!(board.back(true).is_ok());
        }
        look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
        assert_eq!(board.whole(), before);
        board.mended.clear();
        assert!(keep(&mut board, found, 1).is_ok());
        let after = board.whole();
        // One step, there and back.
        assert!(board.back(true).is_ok());
        assert_eq!(board.whole(), before);
        assert!(
            !board.files[&a].state.open(),
            "the found file is not handed out for it"
        );
        assert!(board.looks.iter().any(|(n, _)| *n == a), "looked at again");
        assert!(board.back(false).is_ok());
        assert_eq!(board.whole(), after);
    }

    #[test]
    fn what_an_assistant_said_stays_on_a_card_whose_file_is_kept_again() {
        let said = |day: &str, note: &str| Said {
            day: Some(day.into()),
            note: note.into(),
        };
        let day_of = |n: u64| Action::Day {
            handle: handle(n),
            day: "2025-02-03".into(),
        };
        let mut board = open();
        let a = opens(&mut board, "old/a.pdf", "a1", 9);
        assert!(keep(&mut board, a, 1).is_ok());
        board.files.get_mut(&a).unwrap().kept.said = Some(said("2024-02", "Asks for the form"));
        look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
        let found = opens(&mut board, "new/a.pdf", "a1", 9);
        let actions = vec![day_of(found), keeping(found)];
        assert!(board.change(Action::Many { actions }).is_ok());
        assert_eq!(paths(&board), ["new/a.pdf"]);
        let card = &board.whole().spaces[0].files[0];
        assert_eq!(card.said, Some(said("2024-02", "Asks for the form")));
        // One that nothing was said of shows the day of the file.
        look(&mut board, a, State::Gone, "new/a.pdf", "", 0);
        board.files.get_mut(&a).unwrap().kept.said = None;
        let found = opens(&mut board, "third/a.pdf", "a1", 9);
        let actions = vec![day_of(found), keeping(found)];
        assert!(board.change(Action::Many { actions }).is_ok());
        assert_eq!(paths(&board), ["third/a.pdf"]);
        let card = &board.whole().spaces[0].files[0];
        assert_eq!(card.said, Some(said("2025-02-03", "")));
    }

    #[test]
    fn nothing_makes_room_for_a_card_that_is_there_already() {
        let mut board = open();
        let a = opens(&mut board, "old/a.pdf", "a1", 9);
        let b = opens(&mut board, "b.pdf", "b2", 9);
        assert!(keep(&mut board, a, 1).is_ok() && keep(&mut board, b, 1).is_ok());
        let group = Action::Group {
            cards: vec![handle(b)],
            name: "Feb 2024".into(),
        };
        assert!(board.change(group).is_ok());
        let group = format!("g:{}", board.groups[0].1.id);
        // The page works the place out for a new card, and moves the others for it.
        let month = |n: u64| {
            let (group, cards) = (group.clone(), vec![handle(n)]);
            let (handle, spot) = (handle(b), Spot { y: 900, ..SPOT });
            let actions = vec![Action::Join { group, cards }, Action::Spot { handle, spot }];
            let actions = vec![keeping(n), Action::Fit { actions }];
            Action::Many { actions }
        };
        look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
        let before = board.whole();
        let found = opens(&mut board, "new/a.pdf", "a1", 9);
        assert!(board.change(month(found)).is_ok());
        let after = board.whole();
        assert_eq!(paths(&board), ["new/a.pdf", "b.pdf"]);
        assert_eq!(after.spaces[0].groups, before.spaces[0].groups);
        assert_eq!(after.spaces[0].files[1], before.spaces[0].files[1]);
        // A card of its own takes the place.
        let new = opens(&mut board, "c.pdf", "c3", 9);
        assert!(board.change(month(new)).is_ok());
        let after = &board.whole().spaces[0];
        assert_eq!(after.groups[0].cards.len(), 2);
        assert_eq!(after.files[1].spot.y, 900);
        // Nothing else passes as making room, and never alone.
        let alone = || Action::Fit { actions: vec![] };
        assert!(board.change(alone()).is_err());
        let actions = vec![Action::Fit {
            actions: vec![Action::TakeOut {
                handle: handle(new),
            }],
        }];
        assert!(board.change(Action::Many { actions }).is_err());
    }

    #[test]
    fn words_taken_out_of_a_file_are_never_the_file_of_a_lost_card() {
        let mut board = open();
        let a = opens(&mut board, "old/a.pdf", "a1", 9);
        assert!(keep(&mut board, a, 1).is_ok());
        look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
        // The file is open at its new place, and only a sentence of it is kept.
        let found = opens(&mut board, "new/a.pdf", "a1", 9);
        let words = quote(&mut board, found, "in the spring");
        look(&mut board, words, State::Same, "new/a.pdf", "a1", 9);
        let quotes = |board: &Board| {
            let all = board.whole();
            let files = all.spaces[0].files.iter();
            (
                files.filter(|file| file.passage.is_some()).count(),
                paths(board),
            )
        };
        let both = (1, vec!["old/a.pdf".to_owned(), "new/a.pdf".to_owned()]);
        assert_eq!(quotes(&board), both);
        // Taken out and kept again.
        let handle = handle(words);
        assert!(board.change(Action::TakeOut { handle }).is_ok());
        assert!(board.change(keeping(words)).is_ok());
        assert_eq!(quotes(&board), both);
    }

    #[test]
    fn only_contents_known_to_be_the_same_mend_a_card_never_a_name() {
        // What was kept, and what is kept now under the same name.
        for (kept, found) in [(("a1", 9), ("c3", 9)), (("a1", 0), ("a1", 0))] {
            let mut board = open();
            let a = opens(&mut board, "old/a.pdf", kept.0, kept.1);
            assert!(keep(&mut board, a, 1).is_ok());
            look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
            let n = opens(&mut board, "new/a.pdf", found.0, found.1);
            assert!(keep(&mut board, n, 1).is_ok());
            assert_eq!(paths(&board), ["old/a.pdf", "new/a.pdf"], "{kept:?}");
        }
        // Not known at all.
        let mut board = open();
        let a = opens(&mut board, "old/a.mp4", "a1", 9);
        assert!(keep(&mut board, a, 1).is_ok());
        look(&mut board, a, State::Gone, "old/a.mp4", "", 0);
        let n = opens(&mut board, "new/a.mp4", "a1", 9);
        for n in [a, n] {
            let file = board.files.get_mut(&n);
            let file = file.map(|file| (&mut file.kept.fingerprint, &mut file.now));
            if let Some((print, now)) = file {
                *print = None;
                now.iter_mut().for_each(|now| now.fingerprint = None);
            }
        }
        assert!(keep(&mut board, n, 1).is_ok());
        assert_eq!(paths(&board).len(), 2);
    }

    #[test]
    fn a_card_that_is_not_gone_is_left_as_it_is() {
        // Its drive is away, it is only changed, or left out; or the file has a card already.
        for state in [State::Same, State::Away, State::Waiting, State::LeftOut] {
            let mut board = open();
            let a = opens(&mut board, "old/a.pdf", "a1", 9);
            assert!(keep(&mut board, a, 1).is_ok());
            look(&mut board, a, state, "old/a.pdf", "a1", 9);
            let copy = opens(&mut board, "new/a.pdf", "a1", 9);
            assert!(keep(&mut board, copy, 1).is_ok());
            assert_eq!(paths(&board), ["old/a.pdf", "new/a.pdf"], "{state:?}");
            look(&mut board, a, State::Gone, "old/a.pdf", "", 0);
            let again = opens(&mut board, "new/a.pdf", "a1", 9);
            assert!(keep(&mut board, again, 1).is_ok());
            assert_eq!(paths(&board)[0], "old/a.pdf", "{state:?}");
        }
    }

    #[test]
    fn a_kept_mail_is_mended_by_the_same_mail_in_another_mailbox_only() {
        let mut board = open();
        let a = opened(&mut board, stand(1, "Swifts", "b1"));
        assert!(keep(&mut board, a, 1).is_ok());
        look(&mut board, a, State::Gone, "Mail/Inbox.mbox", "", 0);
        // The mailbox has the same bytes and the subject is the same: another mail all the same.
        let other = opened(&mut board, stand(2, "Swifts", "b2"));
        assert!(keep(&mut board, other, 1).is_ok());
        assert!(board.mended.is_empty());
        let same = opened(&mut board, stand(7, "Swifts", "b1"));
        if let Some(file) = board.files.get_mut(&same) {
            file.kept.path.0 = b"Mail/Archive.mbox".to_vec();
        }
        assert!(keep(&mut board, same, 1).is_ok());
        assert_eq!(board.mended, [(same, a)]);
        let mail = board.files[&a].kept.mail.as_ref().map(|mail| mail.number);
        assert_eq!(
            (paths(&board)[0].as_str(), mail),
            ("Mail/Archive.mbox", Some(7))
        );
    }
}
