//! How cards belong together: groups and the lines a person drew. The page names a card by
//! its handle, a group as `g:<number>` and a line as `l:<number>`.
use super::{Action, Board, CLOSED, File, GONE, PREFIX, State, number, told};
use jsr_settings::spaces::{self, FRESH, Group, Kept, Link, Space, Spaces};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type Done<T> = Result<T, &'static str>;
const FULL: &str = "This Space is full. Take a card out first.";
pub(super) const NO_ROOM: &str = "There is no room for more. Take some cards out first.";
const NO_GROUP: &str = "This group is no longer there.";
const NO_LINK: &str = "This link is no longer there.";
const APART: &str = "Only what is in the same Space can be put together.";

fn marked(key: &str, mark: &str) -> Option<u64> {
    key.strip_prefix(mark)?.strip_prefix(':')?.parse().ok()
}

fn word(word: &str) -> Done<String> {
    let word = word.trim();
    if spaces::title(word) {
        Ok(word.to_owned())
    } else {
        Err("Use up to 80 characters.")
    }
}

impl Board {
    /// A number nothing here has, and no other window can come upon.
    pub(super) fn fresh(&self) -> u64 {
        let mut bytes = [0; 8];
        // Without the system's random numbers the clock and what is here tell it apart.
        if getrandom::getrandom(&mut bytes).is_err() {
            let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let nanos = time.map_or(0, |time| time.as_nanos());
            bytes = ((nanos as u64) ^ (self.next << 40)).to_le_bytes();
        }
        let mut id = u64::from_le_bytes(bytes) % FRESH + FRESH;
        while self.files.values().any(|file| file.kept.id == id)
            || self.groups.iter().any(|(_, group)| group.id == id)
            || self.links.iter().any(|(_, link)| link.id == id)
        {
            id = (id + 1) % FRESH + FRESH;
        }
        id
    }

    /// A Space's number is never given twice either: another window can still hold the old one.
    pub(super) fn fresh_space(&self) -> u32 {
        if jsr_engine::plant("shelf-number-again") {
            return self.spaces.iter().map(|(id, _)| *id).max().unwrap_or(0) + 1;
        }
        let mut id = (self.fresh() % u64::from(u32::MAX - 1)) as u32 + 1;
        while self.spaces.iter().any(|(space, _)| *space == id) {
            id = id % (u32::MAX - 1) + 1;
        }
        id
    }

    /// Everything that is here, also what is left out of Search. Never for the disk.
    pub(super) fn whole(&self) -> Spaces {
        self.shape(|_| true)
    }

    pub(super) fn shape(&self, with: impl Fn(&File) -> bool) -> Spaces {
        let of = |space: u32| {
            let files = self.files.values();
            files
                .filter(|file| file.space == Some(space) && with(file))
                .map(|file| file.kept.clone())
                .collect::<Vec<Kept>>()
        };
        let mut all = Spaces {
            current: self.current,
            spaces: Vec::new(),
        };
        for (id, name) in &self.spaces {
            let here = |space: &u32| space == id;
            let groups = self.groups.iter().filter(|(space, _)| here(space));
            let links = self.links.iter().filter(|(space, _)| here(space));
            let mut space = Space {
                id: *id,
                name: name.clone(),
                files: of(*id),
                groups: groups.map(|(_, group)| group.clone()).collect(),
                links: links.map(|(_, link)| link.clone()).collect(),
                drawn: self.ground_of(*id),
                made: self.made.get(id).cloned(),
            };
            space.tidy();
            all.spaces.push(space);
        }
        all
    }

    /// What is left out of Search stands beside what another window saved, as it did before.
    pub(super) fn hidden_into(&self, now: &mut Spaces) {
        let hidden: HashSet<u64> = self
            .files
            .values()
            .filter(|file| file.space.is_some() && file.state == State::LeftOut)
            .map(|file| file.kept.id)
            .collect();
        if hidden.is_empty() {
            return;
        }
        // The other window can have taken part of it to another Space: each is there once, and a
        // card stands with its group.
        let of = |space: &Space| -> Vec<u64> {
            let files = space.files.iter().map(|file| file.id);
            files
                .chain(space.groups.iter().map(|group| group.id))
                .collect()
        };
        let mut home: HashMap<u64, u32> = now
            .spaces
            .iter()
            .flat_map(|space| of(space).into_iter().map(|id| (id, space.id)))
            .collect();
        // What is gone together with a card that is gone was left out there, not taken away.
        let there: HashSet<u64> = home.keys().copied().collect();
        let left =
            |id: &u64| !there.contains(id) && !jsr_engine::plant("shelf-ties-left-out-for-good");
        for file in self.files.values() {
            let id = file.kept.id;
            let Some(space) = file.space.filter(|_| hidden.contains(&id) && left(&id)) else {
                continue;
            };
            let group = self.groups.iter().find(|(_, g)| g.cards.contains(&id));
            let with = group.and_then(|(_, group)| home.get(&group.id).copied());
            let space = with
                .filter(|_| !jsr_engine::plant("shelf-back-beside-its-group"))
                .unwrap_or(space);
            // Whoever removed the Space didn't see that this was still in it: it stays.
            if now.spaces.iter().all(|one| one.id != space)
                && !jsr_engine::plant("shelf-space-gone-with-what-is-left-out")
                && let Some((_, name)) = self.spaces.iter().find(|(id, _)| *id == space)
            {
                now.spaces.push(Space {
                    id: space,
                    name: name.clone(),
                    files: Vec::new(),
                    groups: Vec::new(),
                    links: Vec::new(),
                    drawn: Vec::new(),
                    made: self.made.get(&space).cloned(),
                });
            }
            if let Some(space) = now.spaces.iter_mut().find(|one| one.id == space) {
                space.files.push(file.kept.clone());
                home.insert(id, space.id);
            }
        }
        for (space, group) in &self.groups {
            let mut cards = group.cards.clone();
            // One that stands in what came in is where the other window put it.
            let stale = jsr_engine::plant("shelf-hidden-back-in-its-old-group");
            cards.retain(|card| hidden.contains(card) && (left(card) || stale));
            let mut groups = now.spaces.iter_mut().flat_map(|space| &mut space.groups);
            if let Some(there) = groups.find(|other| other.id == group.id) {
                there.cards.extend(cards);
            } else if group.cards.iter().all(left)
                && let Some(space) = now.spaces.iter_mut().find(|one| one.id == *space)
            {
                let group = group.clone();
                home.insert(group.id, space.id);
                space.groups.push(Group { cards, ..group });
            }
        }
        for (_, link) in &self.links {
            let mut drawn = now.spaces.iter().flat_map(|space| &space.links);
            if drawn.any(|other| other.id == link.id) || !(left(&link.from) || left(&link.to)) {
                continue;
            }
            let space = home.get(&link.from).copied();
            if let Some(space) = now.spaces.iter_mut().find(|one| Some(one.id) == space) {
                space.links.push(link.clone());
            }
        }
        now.spaces.iter_mut().for_each(Space::tidy);
    }

    /// After a change: what belongs together goes along to another Space when all of it went,
    /// and ends where a card is gone.
    pub(super) fn follow(&mut self) {
        let left = jsr_engine::plant("shelf-group-left-behind");
        let mut home: HashMap<u64, u32> = self
            .files
            .values()
            .filter_map(|file| Some((file.kept.id, file.space?)))
            .collect();
        for (space, group) in &mut self.groups {
            let homes: HashSet<_> = group.cards.iter().filter_map(|c| home.get(c)).collect();
            if homes.len() == 1
                && !left
                && let Some(one) = homes.into_iter().next()
            {
                *space = *one;
            }
            group.cards.retain(|card| home.get(card) == Some(space));
        }
        self.groups.retain(|(_, group)| !group.cards.is_empty());
        home.extend(self.groups.iter().map(|(space, group)| (group.id, *space)));
        self.links.retain_mut(|(space, link)| {
            let ends = (home.get(&link.from), home.get(&link.to));
            if let (Some(from), Some(to)) = ends
                && from == to
            {
                *space = *from;
                return true;
            }
            false
        });
    }

    /// Whether one more card may go into this Space.
    pub(super) fn room(&self, space: u32, but: u64) -> Done<()> {
        let held = |(n, file): &(&u64, &File)| **n != but && file.space == Some(space);
        if self.files.iter().filter(held).count() >= spaces::FILES {
            return Err(FULL);
        }
        Ok(())
    }

    pub(super) fn card(&self, handle: &str) -> Done<(u64, u32)> {
        let n = number(handle).ok_or(GONE)?;
        // Kept in the same step, it went to the card that had lost it.
        let card = self.mended.iter().find(|(file, _)| *file == n);
        let file = card.map_or(n, |(_, card)| *card);
        let file = self.files.get(&file).ok_or(GONE)?;
        Ok((file.kept.id, file.space.ok_or(GONE)?))
    }

    /// All of one Space, each once.
    fn cards(&self, handles: &[String]) -> Done<(Vec<u64>, u32)> {
        let mut cards = Vec::new();
        let mut space = None;
        for handle in handles {
            let (id, here) = self.card(handle)?;
            if *space.get_or_insert(here) != here {
                return Err(APART);
            }
            if !cards.contains(&id) {
                cards.push(id);
            }
        }
        Ok((cards, space.ok_or(GONE)?))
    }

    fn group(&mut self, key: &str) -> Done<&mut (u32, Group)> {
        let id = marked(key, "g").ok_or(NO_GROUP)?;
        let mut groups = self.groups.iter_mut();
        groups.find(|(_, group)| group.id == id).ok_or(NO_GROUP)
    }

    fn end(&mut self, key: &str) -> Done<(u64, u32)> {
        if key.starts_with("g:") {
            return self.group(key).map(|(space, group)| (group.id, *space));
        }
        self.card(key)
    }

    fn part(&mut self, cards: &[u64]) {
        for (_, group) in &mut self.groups {
            group.cards.retain(|card| !cards.contains(card));
        }
    }

    pub(super) fn tie(&mut self, action: Action) -> Done<()> {
        match action {
            Action::Excerpt {
                id,
                handle,
                space,
                spot,
                passage,
                group,
            } => {
                self.known(space)?;
                if let Some(group) = &group
                    && self.group(group)?.0 != space
                {
                    return Err(APART);
                }
                if !spot.valid() {
                    return Err("That place is outside the Space.");
                }
                if !passage.valid() {
                    return Err("This passage is too long to keep. Mark a shorter one.");
                }
                self.room(space, 0)?;
                self.belongs(space, number(&handle).ok_or(GONE)?)?;
                let from = number(&handle)
                    .and_then(|n| self.files.get(&n))
                    .ok_or(GONE)?;
                if !from.state.open() {
                    return Err(CLOSED);
                }
                let (state, item, now) = (from.state, from.item.clone(), from.now.clone());
                let kept = Kept {
                    id: 0,
                    view: None,
                    face: None,
                    spot,
                    passage: Some(passage),
                    drawn: if jsr_engine::plant("shelf-words-with-the-drawing") {
                        from.kept.drawn.clone()
                    } else {
                        Vec::new()
                    },
                    ..from.kept.clone()
                };
                let n = self.add(kept, Some(space));
                if let Some(group) = group
                    && !jsr_engine::plant("shelf-passage-beside-its-group")
                {
                    let card = self.files.get(&n).map(|file| file.kept.id);
                    self.group(&group)?.1.cards.extend(card);
                    self.list = true;
                }
                if let Some(file) = self.files.get_mut(&n) {
                    (file.state, file.item, file.now) = (state, item, now);
                    let mut said = json!({"kind":"space","file":told(n, file)});
                    said["id"] = json!(id);
                    self.said = Some(said);
                }
                return self.fits();
            }
            Action::Group { cards, name } => {
                let (cards, space) = self.cards(&cards)?;
                let name = word(&name)?;
                self.part(&cards);
                let id = self.fresh();
                self.groups.push((space, Group { id, name, cards }));
            }
            Action::Join { group, cards } => {
                let (cards, space) = self.cards(&cards)?;
                if self.group(&group)?.0 != space {
                    return Err(APART);
                }
                self.part(&cards);
                self.group(&group)?.1.cards.extend(cards);
            }
            Action::Leave { cards } => {
                let (cards, _) = self.cards(&cards)?;
                self.part(&cards);
            }
            Action::Ungroup { group } => {
                let id = self.group(&group)?.1.id;
                self.groups.retain(|(_, group)| group.id != id);
            }
            Action::NameGroup { group, name } => self.group(&group)?.1.name = word(&name)?,
            Action::Link {
                from,
                to,
                word: said,
            } => {
                let ((from, space), (to, there)) = (self.end(&from)?, self.end(&to)?);
                if space != there || from == to {
                    return Err(APART);
                }
                let same = |(_, link): &(u32, Link)| {
                    (link.from, link.to) == (from, to) || (link.to, link.from) == (from, to)
                };
                if self.links.iter().any(same) {
                    return Err("These are linked already.");
                }
                let (id, word) = (self.fresh(), word(&said)?);
                let link = Link { id, from, to, word };
                self.links.push((space, link));
            }
            Action::WordLink { link, word: said } => {
                let id = marked(&link, "l").ok_or(NO_LINK)?;
                let said = word(&said)?;
                let mut links = self.links.iter_mut();
                let (_, link) = links.find(|(_, link)| link.id == id).ok_or(NO_LINK)?;
                link.word = said;
            }
            Action::Unlink { link } => {
                let id = marked(&link, "l").ok_or(NO_LINK)?;
                let before = self.links.len();
                self.links.retain(|(_, link)| link.id != id);
                if self.links.len() == before {
                    return Err(NO_LINK);
                }
            }
            _ => return Ok(()),
        }
        self.list = true;
        self.fits()
    }

    pub(super) fn fits(&self) -> Done<()> {
        if spaces::fits(&self.whole()) {
            Ok(())
        } else {
            Err(NO_ROOM)
        }
    }

    /// Groups and lines by the handles the page knows. Of a card that is left out of Search
    /// nothing is told, so neither is a line to it nor what the line says.
    pub(super) fn tell_ties(&self, told: &mut Value) {
        let handles: HashMap<u64, String> = self
            .files
            .iter()
            .filter(|(_, file)| file.space.is_some())
            .map(|(n, file)| (file.kept.id, format!("{PREFIX}{n}")))
            .collect();
        let open = if jsr_engine::plant("shelf-ties-told") {
            self.whole()
        } else {
            self.spaces()
        };
        let end = |id: &u64| {
            handles
                .get(id)
                .cloned()
                .unwrap_or_else(|| format!("g:{id}"))
        };
        let (mut groups, mut links) = (Vec::new(), Vec::new());
        for space in &open.spaces {
            for Group { id, name, cards } in &space.groups {
                let cards: Vec<_> = cards.iter().map(end).collect();
                groups.push(
                    json!({"id":format!("g:{id}"),"space":space.id,"name":name,"cards":cards}),
                );
            }
            for link in &space.links {
                links.push(json!({"id":format!("l:{}", link.id),"space":space.id,
                    "from":end(&link.from),"to":end(&link.to),"word":link.word}));
            }
        }
        let (undo, redo) = self.past.open();
        told["groups"] = json!(groups);
        told["links"] = json!(links);
        told["undo"] = json!(undo);
        told["redo"] = json!(redo);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{SPOT, handle, keep, open, second, shown};
    use super::*;
    use jsr_settings::spaces::{Passage, Spot};

    /// A Space with these files kept in it.
    fn with(names: &[&str]) -> (Board, Vec<u64>) {
        let mut board = open();
        let mut cards = Vec::new();
        for name in names {
            let n = shown(&mut board, name, State::Same);
            assert!(keep(&mut board, n, 1).is_ok());
            cards.push(n);
        }
        (board, cards)
    }

    fn all(cards: &[u64]) -> Vec<String> {
        cards.iter().map(|n| handle(*n)).collect()
    }

    fn group(board: &mut Board, cards: &[u64], name: &str) -> Done<String> {
        let (cards, name) = (all(cards), name.to_owned());
        board.change(Action::Group { cards, name })?;
        Ok(format!("g:{}", board.groups.last().map_or(0, |g| g.1.id)))
    }

    fn link(board: &mut Board, from: &str, to: &str, word: &str) -> Done<String> {
        let (from, to, word) = (from.to_owned(), to.to_owned(), word.to_owned());
        board.change(Action::Link { from, to, word })?;
        Ok(format!("l:{}", board.links.last().map_or(0, |l| l.1.id)))
    }

    fn passage(words: &str) -> Passage {
        Passage {
            words: words.to_owned(),
            before: "Before it ".to_owned(),
            after: " and after".to_owned(),
            page: Some(3),
            line: None,
        }
    }

    fn excerpt(board: &mut Board, n: u64, passage: Passage) -> Done<u64> {
        board.change(Action::Excerpt {
            group: None,
            id: 41,
            handle: handle(n),
            space: 1,
            spot: SPOT,
            passage,
        })?;
        Ok(board.next)
    }

    fn cards_of(board: &Board, group: &str) -> usize {
        let told = board.listing();
        let groups = told["groups"].as_array().cloned().unwrap_or_default();
        let one = groups.iter().find(|one| one["id"] == *group);
        one.and_then(|one| one["cards"].as_array().map(Vec::len))
            .unwrap_or(0)
    }

    #[test]
    fn a_passage_joins_the_group_of_its_file_in_the_same_step() -> Done<()> {
        let (mut board, cards) = with(&["thesis.pdf"]);
        let own = group(&mut board, &cards, "Rings")?;
        let take = |group: &str| Action::Excerpt {
            group: Some(group.to_owned()),
            id: 41,
            handle: handle(cards[0]),
            space: 1,
            spot: SPOT,
            passage: passage("The rings are young."),
        };
        board.change(take(&own))?;
        assert_eq!(cards_of(&board, &own), 2);
        board.change(Action::Undo)?;
        assert_eq!(cards_of(&board, &own), 1);
        let before = board.whole();
        assert_eq!(board.change(take("g:1")), Err(NO_GROUP));
        assert_eq!(board.whole(), before);
        Ok(())
    }

    #[test]
    fn a_passage_is_a_card_of_its_own_with_its_words_and_its_file() -> Done<()> {
        let (mut board, cards) = with(&["thesis.pdf"]);
        let n = excerpt(&mut board, cards[0], passage("The rings are young."))?;
        let said = board.said.take().unwrap_or_default();
        assert_eq!(said["id"], 41);
        assert_eq!(said["file"]["handle"], handle(n));
        assert_eq!(said["file"]["passage"]["words"], "The rings are young.");
        assert_eq!(said["file"]["name"], "thesis.pdf");
        let saved = board.spaces();
        let files = &saved.spaces[0].files;
        assert_eq!(files.len(), 2, "beside its file, not instead of it");
        assert_ne!(files[0].id, files[1].id);
        assert_eq!(files[0].path, files[1].path);
        // The file is gone: its words are still there to read, and it says so.
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let place = board.files.get(&n).and_then(|file| file.item.clone());
        let mut looked: super::super::Looked = State::Gone.into();
        looked.item = place;
        let told = board.looked(n, turn, looked).unwrap_or_default();
        assert_eq!(told["file"]["state"], "gone");
        assert_eq!(told["file"]["passage"]["words"], "The rings are young.");
        assert_eq!(
            excerpt(&mut board, n, passage("More")),
            Err(CLOSED),
            "nothing new comes out of a file that can't be read"
        );
        Ok(())
    }

    #[test]
    fn groups_and_lines_are_made_changed_and_end_with_their_cards() -> Done<()> {
        let (mut board, c) = with(&["a.pdf", "b.pdf", "c.pdf"]);
        let one = group(&mut board, &c[..2], " Rings ")?;
        assert_eq!(board.groups[0].1.name, "Rings");
        let two = group(&mut board, &c[1..], "Moons")?;
        assert_eq!((cards_of(&board, &one), cards_of(&board, &two)), (1, 2));
        let cards = all(&c[..1]);
        let into = two.clone();
        board.change(Action::Join { group: into, cards })?;
        assert_eq!(cards_of(&board, &two), 3);
        assert_eq!(board.groups.len(), 1, "an empty group is gone");
        let cards = all(&c[..1]);
        board.change(Action::Leave { cards })?;
        let line = link(&mut board, &handle(c[0]), &two, "against")?;
        assert!(link(&mut board, &two, &handle(c[0]), "").is_err(), "twice");
        let word = "for".to_owned();
        let key = line.clone();
        board.change(Action::WordLink { link: key, word })?;
        assert_eq!(board.listing()["links"][0]["word"], "for");
        let (name, key) = ("Ice".to_owned(), two.clone());
        board.change(Action::NameGroup { group: key, name })?;
        assert_eq!(board.listing()["groups"][0]["name"], "Ice");
        let handle_a = handle(c[0]);
        board.change(Action::TakeOut { handle: handle_a })?;
        assert!(board.links.is_empty(), "a line ends with its card");
        let line = link(&mut board, &handle(c[1]), &handle(c[2]), "")?;
        board.change(Action::Ungroup { group: two })?;
        assert_eq!((board.groups.len(), board.links.len()), (0, 1));
        let again = line.clone();
        board.change(Action::Unlink { link: line })?;
        assert!(board.change(Action::Unlink { link: again }).is_err());
        assert_eq!(board.spaces().spaces[0].files.len(), 2);
        Ok(())
    }

    #[test]
    fn what_goes_to_another_space_together_stays_together() -> Done<()> {
        let (mut board, c) = with(&["a.pdf", "b.pdf", "c.pdf"]);
        let name = "School".to_owned();
        board.change(Action::Add { name })?;
        let other = second(&board);
        let key = group(&mut board, &c[..2], "Rings")?;
        link(&mut board, &handle(c[0]), &handle(c[1]), "same")?;
        link(&mut board, &handle(c[2]), &key, "far")?;
        let to = |n: u64, space| Action::Keep {
            handle: handle(n),
            space,
            spot: SPOT,
        };
        let actions = vec![to(c[0], other), to(c[1], other)];
        board.change(Action::Many { actions })?;
        let now = board.whole();
        let space = &now.spaces[1];
        assert_eq!(
            (space.files.len(), space.groups.len(), space.links.len()),
            (2, 1, 1)
        );
        assert!(now.spaces[0].links.is_empty(), "no line between two Spaces");
        // One alone leaves the group and the line behind.
        board.change(to(c[0], 1))?;
        assert_eq!(cards_of(&board, &key), 1);
        assert!(board.links.is_empty());
        Ok(())
    }

    #[test]
    fn nothing_wrong_or_only_half_is_ever_done() -> Done<()> {
        let (mut board, c) = with(&["a.pdf", "b.pdf"]);
        let name = "School".to_owned();
        board.change(Action::Add { name })?;
        let other = second(&board);
        let far = shown(&mut board, "far.pdf", State::Same);
        keep(&mut board, far, other)?;
        let key = group(&mut board, &c, "Rings")?;
        let loose = shown(&mut board, "loose.pdf", State::Same);
        let before = board.whole();
        let steps = board.past.open();
        let long = "x".repeat(81);
        let (a, b) = (handle(c[0]), handle(c[1]));
        for (from, to, word) in [
            (&a, &a, ""),
            (&a, &handle(far), ""),
            (&a, &handle(loose), ""),
            (&a, &"s:999".to_owned(), ""),
            (&a, &"g:1".to_owned(), ""),
            (&a, &"l:1".to_owned(), ""),
            (&a, &b, long.as_str()),
            (&a, &b, "a\nb"),
        ] {
            assert!(link(&mut board, from, to, word).is_err(), "{to} {word}");
        }
        for wrong in [
            passage(""),
            passage(&"x".repeat(spaces::WORDS + 1)),
            Passage {
                before: "x".repeat(spaces::BESIDE + 1),
                ..passage("a")
            },
            Passage {
                page: Some(0),
                ..passage("a")
            },
        ] {
            assert!(excerpt(&mut board, c[0], wrong).is_err());
        }
        assert!(group(&mut board, &[c[0], far], "").is_err());
        assert!(group(&mut board, &[], "").is_err());
        assert!(group(&mut board, &c, &long).is_err());
        let spot = |handle: &str, x| Action::Spot {
            handle: handle.to_owned(),
            spot: Spot { x, ..SPOT },
        };
        // The first of them would do, the last one can't.
        for last in [
            spot("s:999", 5),
            Action::Undo,
            Action::Many { actions: vec![] },
            Action::Join {
                group: key.clone(),
                cards: vec![handle(far)],
            },
        ] {
            let take = Action::TakeOut { handle: b.clone() };
            let ungroup = Action::Ungroup { group: key.clone() };
            let actions = vec![spot(&a, 500), take, ungroup, last];
            assert!(board.change(Action::Many { actions }).is_err());
            assert_eq!(board.whole(), before);
        }
        assert_eq!(board.whole(), before);
        assert_eq!(board.past.open(), steps);
        Ok(())
    }

    #[test]
    fn a_left_out_card_takes_its_lines_and_words_along_and_brings_them_back() -> Done<()> {
        let (mut board, c) = with(&["a.pdf", "Secret/b.pdf", "c.pdf"]);
        let n = excerpt(&mut board, c[1], passage("Anna is ill."))?;
        let key = group(&mut board, &[c[0], n], "Notes")?;
        let alone = group(&mut board, &[c[1]], "About Anna")?;
        link(&mut board, &handle(c[0]), &handle(n), "Anna again")?;
        link(&mut board, &handle(c[2]), &alone, "her too")?;
        let full = board.whole();
        let looks = |board: &mut Board, state: State| {
            for card in [c[1], n] {
                board.look(card);
                let turn = board.looks.pop_back().unwrap_or_default().1;
                let looked = if state.open() {
                    super::super::tests::same("Secret/b.pdf")
                } else {
                    state.into()
                };
                assert!(board.looked(card, turn, looked).is_some());
            }
        };
        looks(&mut board, State::LeftOut);
        assert!(board.list, "the page is told anew what belongs together");
        let hidden = |text: &str| {
            ["Anna", "Secret", "her too"]
                .iter()
                .all(|word| !text.contains(word))
        };
        assert!(hidden(&board.listing().to_string()));
        let saved = board.spaces();
        assert!(hidden(&format!("{saved:?}")));
        assert_eq!(saved.spaces[0].groups[0].cards.len(), 1);
        // Another window saves meanwhile, and something else is done here.
        board.base = saved.clone();
        let mut theirs = saved;
        theirs.spaces[0].name = "Physics".into();
        board.adopt(5, theirs);
        board.change(Action::Spot {
            handle: handle(c[2]),
            spot: Spot { x: 77, ..SPOT },
        })?;
        assert!(hidden(&board.listing().to_string()));
        looks(&mut board, State::Same);
        let now = board.whole();
        let count = |all: &Spaces| {
            let space = &all.spaces[0];
            let cards: usize = space.groups.iter().map(|group| group.cards.len()).sum();
            (
                space.files.len(),
                space.groups.len(),
                space.links.len(),
                cards,
            )
        };
        assert_eq!(count(&now), count(&full));
        assert_eq!(cards_of(&board, &key), 2);
        assert!(board.listing().to_string().contains("Anna again"));
        Ok(())
    }

    #[test]
    fn numbers_given_here_are_never_given_twice() {
        let (mut board, _) = with(&["a.pdf"]);
        let mut seen = HashSet::new();
        for _ in 0..200 {
            let id = board.fresh();
            assert!((FRESH..2 * FRESH).contains(&id) && seen.insert(id));
        }
        // A removed Space's number doesn't come back for the next one.
        let mut spaces = HashSet::new();
        for _ in 0..20 {
            let name = "School".to_owned();
            assert!(board.change(Action::Add { name }).is_ok());
            let space = second(&board);
            assert!(spaces.insert(space));
            assert!(board.change(Action::Remove { space }).is_ok());
        }
    }
}
