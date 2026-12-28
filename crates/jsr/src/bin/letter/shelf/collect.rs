//! A collection is one change of the person's own. The numbers the layout gave its cards
//! mean something only inside it. Give them lasting ones before they meet any other card.
use super::*;

impl Board {
    pub(super) fn collect(
        &mut self,
        mut space: spaces::Space,
        another: bool,
    ) -> std::result::Result<(), &'static str> {
        if self.spaces.len() >= spaces::SPACES && !jsr_engine::plant("collect-too-many-spaces") {
            return Err("There are 32 Spaces already. Remove one first.");
        }
        let name = named(&space.name)?;
        if !another
            && self
                .spaces
                .iter()
                .any(|(_, n)| n.to_lowercase() == name.to_lowercase())
        {
            return Err("A Space with that name already exists. Choose whether to make another.");
        }
        if space.files.is_empty() || space.files.len() > spaces::FILES {
            return Err("Choose up to 200 files.");
        }
        let id = self.fresh_space();
        self.spaces.push((id, name));
        let mut ids = HashMap::new();
        for mut file in space.files {
            let old = file.id;
            file.id = self.fresh();
            ids.insert(old, file.id);
            let n = self.add(file, Some(id));
            self.look(n);
        }
        for mut group in space.groups.drain(..) {
            group.id = self.fresh();
            for card in &mut group.cards {
                *card = *ids.get(card).ok_or(GONE)?;
            }
            self.groups.push((id, group));
        }
        self.current = id;
        if !spaces::fits(&self.whole()) {
            return Err(ties::NO_ROOM);
        }
        self.unlaid.insert(id);
        self.list = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::open;
    use super::*;
    use jsr_api::gather::{Item, Shown};

    fn collected(another: bool) -> Action {
        let mut rows = Vec::new();
        for n in 1..=3 {
            let mut item = Item::default();
            item.folder = b"/docs".to_vec();
            item.path = format!("letter{n}.txt").into_bytes();
            item.day.day = Some((2024, n, 10));
            rows.push(item);
        }
        let mut space = Shown::collected("Harbour Clinic".into(), rows)
            .unwrap()
            .space("");
        space.made = None;
        Action::Collect {
            space: Box::new(space),
            another,
        }
    }

    #[test]
    fn one_personal_space_survives_saving_and_one_step_takes_it_back()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut board = open();
        let before = board.whole();
        board.change(collected(false))?;
        let id = board.current;
        assert_eq!(board.listing()["spaces"][1]["new"], true);
        let spots = board
            .files
            .iter()
            .map(|(n, f)| {
                (
                    handle(*n),
                    Spot {
                        x: 88,
                        ..f.kept.spot
                    },
                )
            })
            .collect();
        board.change(Action::Met { space: id, spots })?;
        let now = board.spaces();
        let s = &now.spaces[1];
        assert_eq!(s.files.len(), 3);
        assert!(s.made.is_none());
        assert_eq!(s.groups.len(), 3);
        assert_eq!(
            s.files[0].said.as_ref().and_then(|s| s.day.as_deref()),
            Some("2024-01-10")
        );
        assert_eq!(s.files[0].spot.x, 88);
        let (dir, places) = crate::tests::profile("collect-save", &[])?;
        spaces::save(&places, None, &now).map_err(|why| format!("{why:?}"))?;
        let mut again = Board::default();
        again.take(spaces::read(&places)?);
        assert_eq!(again.whole(), now);
        assert!(board.change(collected(false)).is_err());
        board.change(Action::Undo)?;
        assert_eq!(board.whole(), before);
        board.change(Action::Redo)?;
        assert_eq!(board.spaces().spaces[1].files.len(), 3);
        board.change(collected(true))?;
        assert_eq!(board.spaces.len(), 3);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_card_that_was_collected_has_no_note_the_person_did_not_write() {
        let mut item = Item::default();
        item.folder = b"/docs".to_vec();
        item.path = b"scan001.txt".to_vec();
        item.head = "Invoice of Harbour Clinic".into();
        let shown = Shown::collected("Harbour Clinic".into(), vec![item]).unwrap();
        let space = shown.space("");
        let said = space.files[0].said.as_ref();
        assert_eq!(said.map_or("", |said| said.note.as_str()), "");
    }

    #[test]
    fn a_full_shelf_has_no_room_even_for_another_of_the_same_name() {
        let mut board = open();
        for n in 1..spaces::SPACES {
            board
                .change(Action::Add {
                    name: n.to_string(),
                })
                .unwrap();
        }
        assert!(board.change(collected(true)).is_err());
        assert_eq!(board.spaces.len(), spaces::SPACES);
    }
}
