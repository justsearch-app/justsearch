//! What two windows and the choice of folders do to the same Spaces.
use super::tests::{SPOT, handle, kept_at, same, second};
use super::*;
use crate::tests::{choose, profile};
use jsr_settings::spaces::Passage;

mod played;
mod turns;

type Done = std::result::Result<(), Box<dyn std::error::Error>>;

struct Home(PathBuf, jsr_sys::Places, PathBuf);

#[cfg(test)]
impl Home {
    fn new(name: &str) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let (root, places) = profile(&format!("two-{name}"), &["Docs/Private"])?;
        let docs = root.join("Docs");
        let home = Self(root, places, docs);
        home.edit(jsr_settings::Edit::Add(home.2.clone()))?;
        Ok(home)
    }

    fn edit(&self, edit: jsr_settings::Edit) -> Done {
        choose(&self.1, edit)?;
        Ok(())
    }

    fn private(&self, leave_out: bool) -> Done {
        self.edit(jsr_settings::Edit::Exclusion {
            folder: Some(self.2.clone()),
            entry: "Private/".into(),
            leave_out,
        })
    }

    fn window(&self) -> Shelf {
        let shelf = Shelf::default();
        shelf.load(&self.1);
        shelf
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.1.data.join("spaces.json")).unwrap_or_default()
    }

    fn act(&self, shelf: &Shelf, action: Action) {
        let out: Out = Arc::new(|told| assert!(told["refused"].is_null(), "{told}"));
        let back = matches!(action, Action::Undo | Action::Redo);
        let choice = back.then(|| chosen(&self.1)).flatten();
        shelf.act(action, choice, |_| Err(GONE.into()), &out);
    }

    /// The folder gets another name on the disk, and the person says where it is now.
    fn moves(&mut self, name: &str) -> Done {
        let to = self.0.join(name);
        std::fs::rename(&self.2, &to)?;
        let from = std::mem::replace(&mut self.2, to.clone());
        self.edit(jsr_settings::Edit::Relocate { from, to })?;
        Ok(())
    }
}

#[cfg(test)]
impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn card(home: &Home, shelf: &Shelf, path: &str, space: u32) -> String {
    let kept = kept_at(&home.2.to_string_lossy(), path);
    let mut board = shelf.board();
    let n = board.add(Kept { id: 0, ..kept }, Some(space));
    handle(n)
}

fn named(cards: &[&String], name: &str) -> Action {
    Action::Group {
        cards: cards.iter().map(|card| (*card).clone()).collect(),
        name: name.into(),
    }
}

fn line(from: &str, to: &str, word: &str) -> Action {
    Action::Link {
        from: from.into(),
        to: to.into(),
        word: word.into(),
    }
}

/// Every file is found again where it was.
fn looks(shelf: &Shelf) {
    let mut board = shelf.board();
    let all: Vec<_> = board.files.keys().copied().collect();
    board.looks.clear();
    for n in all {
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let kept = board.files.get(&n).map(|file| file.kept.clone());
        let mut looked = same(&String::from_utf8_lossy(
            &kept.map_or(Vec::new(), |k| k.path.0),
        ));
        looked.item = None;
        board.looked(n, turn, looked);
    }
}

#[test]
fn what_belongs_to_a_folder_left_out_for_a_while_is_there_again_in_the_window_that_stayed() -> Done
{
    let home = Home::new("again")?;
    let first = home.window();
    let (a, b) = (
        card(&home, &first, "a.pdf", 1),
        card(&home, &first, "Private/b.pdf", 1),
    );
    home.act(&first, line(&a, &b, "about Anna"));
    home.act(&first, named(&[&b], "Notes on Anna"));
    first.save(&home.1);
    let stays = home.window();
    home.private(true)?;
    // Neither of them has looked again; both do something else and save.
    for (shelf, name) in [(&first, "One"), (&stays, "Two")] {
        let name = name.to_owned();
        home.act(shelf, Action::Rename { space: 1, name });
        shelf.save(&home.1);
    }
    assert!(!home.text().contains("Anna") && !home.text().contains("Private"));
    drop(first);
    home.private(false)?;
    looks(&stays);
    stays.save(&home.1);
    let text = home.text();
    for word in ["Private/b.pdf", "about Anna", "Notes on Anna"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    Ok(())
}

#[test]
fn an_opened_window_takes_left_out_names_from_the_disk_by_itself() -> Done {
    let home = Home::new("opened")?;
    let shelf = home.window();
    card(&home, &shelf, "Private/a.pdf", 1);
    shelf.save(&home.1);
    assert!(home.text().contains("Private/a.pdf"));
    assert!(home.window().board().dirty.is_none(), "nothing to change");
    home.private(true)?;
    let next = home.window();
    assert!(next.board().dirty.is_some());
    next.save(&home.1);
    assert!(!home.text().contains("Private"));
    Ok(())
}

#[test]
fn what_comes_back_or_in_is_not_told_while_its_folder_is_left_out() -> Done {
    let home = Home::new("untold")?;
    let shelf = home.window();
    let name = "Two".to_owned();
    home.act(&shelf, Action::Add { name });
    let space = second(&shelf.board());
    let a = card(&home, &shelf, "Private/a.pdf", space);
    let b = card(&home, &shelf, "b.pdf", space);
    home.act(&shelf, line(&a, &b, "Anna again"));
    home.act(&shelf, named(&[&a], "About Anna"));
    shelf.save(&home.1);
    let other = home.window();
    home.act(&shelf, Action::Remove { space });
    home.private(true)?;
    home.act(&shelf, Action::Undo);
    let told = shelf.board().listing().to_string();
    assert!(told.contains("Two") && !told.contains("Anna"), "{told}");
    // The other window kept a name in it before it was left out.
    home.private(false)?;
    looks(&other);
    let cards = other.board().files.keys().copied().collect::<Vec<_>>();
    home.act(&other, named(&[&handle(cards[0])], "Anna, her doctor"));
    other.save(&home.1);
    assert!(home.text().contains("her doctor"));
    home.private(true)?;
    let name = "One".to_owned();
    home.act(&shelf, Action::Rename { space: 1, name });
    shelf.save(&home.1);
    let told = shelf.board().listing().to_string();
    assert!(!told.contains("Anna"), "{told}");
    Ok(())
}

#[test]
fn a_step_names_what_it_did_also_after_the_other_window() -> Done {
    let home = Home::new("steps")?;
    let (here, there) = (home.window(), home.window());
    // The same file kept in both: the card has their number from then on.
    let theirs = card(&home, &there, "a.pdf", 1);
    home.act(
        &there,
        Action::Spot {
            handle: theirs,
            spot: SPOT,
        },
    );
    there.save(&home.1);
    let (a, b) = (
        card(&home, &here, "a.pdf", 1),
        card(&home, &here, "b.pdf", 1),
    );
    home.act(&here, line(&a, &b, "both"));
    here.save(&home.1);
    assert_eq!(here.board().whole().spaces[0].files.len(), 2);
    home.act(&here, Action::Undo);
    assert!(here.board().links.is_empty());
    home.act(&here, Action::Redo);
    assert_eq!(here.board().links.len(), 1, "with the number it has now");
    // A Space removed there does not come back for one card that was moved in it.
    let name = "Two".to_owned();
    home.act(&here, Action::Add { name });
    let space = here.board().current;
    let c = card(&home, &here, "c.pdf", space);
    here.save(&home.1);
    let there = home.window();
    let spot = Spot { x: 900, ..SPOT };
    home.act(&here, Action::Spot { handle: c, spot });
    here.save(&home.1);
    let name = "One".to_owned();
    home.act(&there, Action::Rename { space: 1, name });
    there.save(&home.1);
    home.act(&there, Action::Remove { space });
    there.save(&home.1);
    let name = "First".to_owned();
    home.act(&here, Action::Rename { space: 1, name });
    here.save(&home.1);
    assert_eq!(here.board().spaces.len(), 1);
    home.act(&here, Action::Undo);
    home.act(&here, Action::Undo);
    assert_eq!(here.board().spaces.len(), 1);
    Ok(())
}

#[test]
fn reading_on_does_not_stop_a_step_forward() -> Done {
    let home = Home::new("reading")?;
    let shelf = home.window();
    let name = "Two".to_owned();
    home.act(&shelf, Action::Add { name });
    let space = shelf.board().current;
    card(&home, &shelf, "a.pdf", space);
    home.act(&shelf, Action::Remove { space });
    home.act(&shelf, Action::Undo);
    let n = shelf.board().files.keys().copied().max().unwrap_or(0);
    let view = View {
        v: 1,
        form: jsr_settings::spaces::Form::Pages,
        page: Some(4),
        line: None,
        column: None,
        top: 0.,
        zoom: 0.,
    };
    let handle = handle(n);
    home.act(&shelf, Action::View { handle, view });
    home.act(&shelf, Action::Redo);
    assert_eq!(shelf.board().spaces.len(), 1);
    Ok(())
}

#[test]
fn of_several_changes_that_fail_together_nothing_is_left() -> Done {
    let home = Home::new("failed")?;
    let shelf = home.window();
    let name = "Two".to_owned();
    home.act(&shelf, Action::Add { name });
    let space = shelf.board().current;
    let a = card(&home, &shelf, "a.pdf", space);
    let state = |board: &Board| {
        let files: Vec<_> = board.files.keys().copied().collect();
        (board.whole(), files, board.current)
    };
    let before = state(&shelf.board());
    let name = "Three".to_owned();
    for first in [
        Action::Choose { space: 1 },
        Action::Add { name },
        Action::Remove { space },
    ] {
        let wrong = Action::TakeOut {
            handle: "s:999".into(),
        };
        let actions = vec![first, wrong];
        assert!(shelf.board().change(Action::Many { actions }).is_err());
        assert_eq!(state(&shelf.board()), before);
    }
    let (space, name) = (77, "Nowhere".to_owned());
    assert!(
        shelf
            .board()
            .change(Action::Rename { space, name })
            .is_err()
    );
    let words = "kept".to_owned();
    let passage = Passage {
        words,
        before: String::new(),
        after: String::new(),
        page: None,
        line: None,
    };
    let one = Action::Excerpt {
        group: None,
        id: 1,
        handle: a,
        space: 1,
        spot: SPOT,
        passage,
    };
    assert!(shelf.board().change(one).is_err(), "not looked at yet");
    assert_eq!(state(&shelf.board()), before);
    Ok(())
}

#[test]
fn a_card_that_comes_back_stands_with_its_group_in_the_space_the_other_window_took_it_to() -> Done {
    // Saved there before its folder was left out, or only after.
    for before in [true, false] {
        followed(before)?;
    }
    Ok(())
}

fn followed(before: bool) -> Done {
    let home = Home::new("followed")?;
    let first = home.window();
    let name = "Two".to_owned();
    home.act(&first, Action::Add { name });
    let two = second(&first.board());
    let (a, b) = (
        card(&home, &first, "a.pdf", 1),
        card(&home, &first, "Private/b.pdf", 1),
    );
    home.act(&first, named(&[&a, &b], "Mine"));
    home.act(&first, line(&a, &b, "both"));
    first.save(&home.1);
    let other = home.window();
    let cards: Vec<_> = other.board().files.keys().copied().collect();
    looks(&other);
    let keep = |n: &u64| Action::Keep {
        handle: handle(*n),
        space: two,
        spot: SPOT,
    };
    let actions = cards.iter().map(keep).collect();
    home.act(&other, Action::Many { actions });
    if before {
        other.save(&home.1);
    }
    home.private(true)?;
    other.save(&home.1);
    let rename = |name: &str| Action::Rename {
        space: 1,
        name: name.to_owned(),
    };
    home.act(&first, rename("One"));
    first.save(&home.1);
    home.private(false)?;
    looks(&first);
    home.act(&first, rename("First"));
    assert!(first.write(&home.1), "it can still save");
    let all = first.board().whole();
    let ids = |space: usize| all.spaces[space].files.len();
    assert_eq!((ids(0), ids(1)), (0, 2), "{all:?}");
    assert_eq!(all.spaces[1].groups[0].cards.len(), 2);
    assert_eq!(all.spaces[1].links.len(), 1);
    assert!(home.text().contains("First") && home.text().contains("Private/b.pdf"));
    Ok(())
}

fn moves(shelf: &Shelf, names: &[&str], space: u32) -> Action {
    let board = shelf.board();
    let named = |file: &File| names.iter().any(|name| file.kept.path.0 == name.as_bytes());
    let all = board.files.iter().filter(|(_, file)| named(file));
    let keep = |(n, _): (&u64, _)| Action::Keep {
        handle: handle(*n),
        space,
        spot: SPOT,
    };
    Action::Many {
        actions: all.map(keep).collect(),
    }
}

fn of(shelf: &Shelf, name: &str) -> String {
    let board = shelf.board();
    let mut all = board.files.iter();
    let found = all.find(|(_, file)| file.space.is_some() && file.kept.path.0 == name.as_bytes());
    found.map_or(String::new(), |(n, _)| handle(*n))
}

/// The cards of each Space, by name.
fn lies(shelf: &Shelf) -> Vec<Vec<String>> {
    let all = shelf.board().whole();
    let mut found = Vec::new();
    for space in &all.spaces {
        let names = space.files.iter().map(|file| &file.path.0);
        let mut names: Vec<_> = names
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .collect();
        names.sort();
        found.push(names);
    }
    found
}

#[test]
fn a_step_back_leaves_moved_cards_where_they_are_when_their_old_space_is_gone() -> Done {
    let home = Home::new("oldspace")?;
    let first = home.window();
    let name = "Two".to_owned();
    home.act(&first, Action::Add { name });
    let two = second(&first.board());
    let (x, y) = (
        card(&home, &first, "x.pdf", 1),
        card(&home, &first, "y.pdf", 1),
    );
    home.act(&first, line(&x, &y, "both"));
    home.act(&first, named(&[&x, &y], "Mine"));
    first.save(&home.1);
    let other = home.window();
    looks(&other);
    home.act(&other, moves(&other, &["x.pdf", "y.pdf"], two));
    other.save(&home.1);
    first.news(&home.1);
    home.act(&first, Action::Remove { space: 1 });
    first.save(&home.1);
    other.news(&home.1);
    home.act(&other, Action::Undo);
    let all = other.board().whole();
    assert_eq!(lies(&other), [["x.pdf", "y.pdf"]], "{all:?}");
    assert_eq!(all.spaces[0].links.len(), 1);
    assert_eq!(all.spaces[0].groups[0].cards.len(), 2);
    Ok(())
}

#[test]
fn bringing_back_a_space_takes_no_card_from_where_the_other_window_put_it() -> Done {
    let home = Home::new("putsince")?;
    let first = home.window();
    let name = "Two".to_owned();
    home.act(&first, Action::Add { name });
    let two = second(&first.board());
    card(&home, &first, "a.pdf", 1);
    card(&home, &first, "x.pdf", two);
    card(&home, &first, "z.pdf", two);
    first.save(&home.1);
    let other = home.window();
    looks(&other);
    home.act(&first, Action::Remove { space: two });
    home.act(&other, moves(&other, &["x.pdf"], 1));
    home.act(&other, line(&of(&other, "a.pdf"), &of(&other, "x.pdf"), ""));
    other.save(&home.1);
    first.news(&home.1);
    home.act(&first, Action::Undo);
    assert_eq!(lies(&first), [vec!["a.pdf", "x.pdf"], vec!["z.pdf"]]);
    assert_eq!(first.board().links.len(), 1);
    Ok(())
}

#[test]
fn what_was_last_done_to_a_card_outlasts_its_folder_being_left_out_for_a_while() -> Done {
    // Which window looks first after each choice. Every few seconds a window takes in what others
    // saved; in the last two rounds it is told of the choice before that.
    let orders = [[0, 1], [1, 0]];
    let rounds = (0..4).map(|n| (n, true)).chain([(0, false), (1, false)]);
    for (n, heard) in rounds {
        for what in ["group", "out", "word"] {
            if what == "out" && !heard {
                continue;
            }
            let home = Home::new(&format!("last{n}{heard}{what}"))?;
            let first = home.window();
            let (x, c, p) = (
                card(&home, &first, "x.pdf", 1),
                card(&home, &first, "c.pdf", 1),
                card(&home, &first, "Private/p.pdf", 1),
            );
            home.act(&first, named(&[&x, &p], "Old"));
            home.act(&first, line(&c, &p, "old"));
            first.save(&home.1);
            let other = home.window();
            looks(&other);
            let (c, p) = (of(&other, "c.pdf"), of(&other, "Private/p.pdf"));
            let done = match what {
                "group" => named(&[&c, &p], "New"),
                "out" => Action::TakeOut { handle: p },
                _ => {
                    let link = format!("l:{}", other.board().links[0].1.id);
                    let word = "new".to_owned();
                    Action::WordLink { link, word }
                }
            };
            home.act(&other, done);
            other.save(&home.1);
            let windows = [first, other];
            if heard {
                windows[0].news(&home.1);
            }
            for (hidden, late) in [(true, orders[n / 2]), (false, orders[n % 2])] {
                home.private(hidden)?;
                for turn in late {
                    windows[turn].news(&home.1);
                    looks(&windows[turn]);
                    windows[turn].save(&home.1);
                    assert!(!hidden || !home.text().contains("Private/p"));
                }
            }
            for shelf in &windows {
                shelf.news(&home.1);
                let all = shelf.board().whole();
                let names: Vec<_> = all.spaces[0]
                    .groups
                    .iter()
                    .map(|g| g.name.as_str())
                    .collect();
                let words: Vec<_> = all.spaces[0]
                    .links
                    .iter()
                    .map(|l| l.word.as_str())
                    .collect();
                let cards = all.spaces[0].files.len();
                match what {
                    "group" => assert_eq!((names, cards), (vec!["Old", "New"], 3), "{n} {all:?}"),
                    "out" => assert_eq!((names, cards), (vec!["Old"], 2), "{n} {all:?}"),
                    _ => assert_eq!((words, cards), (vec!["new"], 3), "{n} {all:?}"),
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_space_stays_whose_left_out_cards_the_other_window_could_not_see() -> Done {
    let home = Home::new("unseen")?;
    let first = home.window();
    let name = "Two".to_owned();
    home.act(&first, Action::Add { name });
    let space = second(&first.board());
    let card = card(&home, &first, "Private/p.pdf", space);
    home.act(&first, named(&[&card], "Letters"));
    first.save(&home.1);
    home.private(true)?;
    looks(&first);
    first.save(&home.1);
    // In a window opened now that Space is empty.
    let other = home.window();
    assert_eq!(lies(&other), [[""; 0]; 2]);
    home.act(&other, Action::Remove { space });
    other.save(&home.1);
    first.news(&home.1);
    first.save(&home.1);
    assert!(!home.text().contains("Private/p"));
    home.private(false)?;
    for shelf in [&first, &other, &first] {
        looks(shelf);
        shelf.save(&home.1);
    }
    for shelf in [&first, &other] {
        shelf.news(&home.1);
        assert_eq!(lies(shelf), [vec![], vec!["Private/p.pdf"]]);
        let all = shelf.board().whole();
        assert_eq!(
            (&*all.spaces[1].name, all.spaces[1].groups.len()),
            ("Two", 1)
        );
    }
    Ok(())
}

/// The groups of the second Space, or of the only one, with the files in them.
fn together(shelf: &Shelf, space: usize) -> Vec<(String, Vec<String>)> {
    let all = shelf.board().whole();
    let space = &all.spaces[space];
    let name = |id: &u64| {
        let file = space.files.iter().find(|file| file.id == *id);
        file.map_or(String::new(), |f| {
            String::from_utf8_lossy(&f.path.0).into_owned()
        })
    };
    let of = |group: &Group| {
        let mut cards: Vec<_> = group.cards.iter().map(name).collect();
        cards.sort();
        (group.name.clone(), cards)
    };
    space.groups.iter().map(of).collect()
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_window_that_looks_later_leaves_a_card_in_the_group_the_other_one_gave_it() -> Done {
    // Chosen again, or left out before the other window has heard of the new group.
    for early in [false, true] {
        let home = Home::new(&format!("later{early}"))?;
        let first = home.window();
        let (x, _, p) = (
            card(&home, &first, "x.pdf", 1),
            card(&home, &first, "c.pdf", 1),
            card(&home, &first, "Private/p.pdf", 1),
        );
        home.act(&first, named(&[&x, &p], "Old"));
        first.save(&home.1);
        let other = home.window();
        let regroup = || {
            let (c, p) = (of(&other, "c.pdf"), of(&other, "Private/p.pdf"));
            home.act(&other, named(&[&c, &p], "New"));
            other.save(&home.1);
        };
        looks(&other);
        if early {
            regroup();
        }
        home.private(true)?;
        for shelf in [&first, &other] {
            shelf.news(&home.1);
            looks(shelf);
            shelf.save(&home.1);
        }
        home.private(false)?;
        looks(&other);
        if !early {
            regroup();
        }
        for shelf in [&first, &other, &first, &other] {
            shelf.news(&home.1);
            looks(shelf);
            shelf.save(&home.1);
        }
        for shelf in [&first, &other] {
            shelf.news(&home.1);
            let mut all = together(shelf, 0);
            all.sort();
            let new = ("New".to_owned(), strings(&["Private/p.pdf", "c.pdf"]));
            let old = ("Old".to_owned(), strings(&["x.pdf"]));
            assert_eq!(all, [new, old], "early {early}");
        }
    }
    Ok(())
}

#[test]
fn a_card_chosen_again_is_looked_at_without_anybody_going_to_the_window() -> Done {
    let home = Home::new("chosen-again")?;
    let first = home.window();
    card(&home, &first, "Private/p.pdf", 1);
    first.save(&home.1);
    home.private(true)?;
    first.save(&home.1);
    first.board().looks.clear();
    first.news(&home.1);
    assert!(first.board().looks.is_empty(), "still left out");
    home.private(false)?;
    first.news(&home.1);
    assert_eq!(first.board().looks.len(), 1);
    Ok(())
}

#[test]
fn a_name_taken_in_from_a_folder_left_out_since_goes_from_the_disk() -> Done {
    let home = Home::new("name")?;
    let first = home.window();
    let p = card(&home, &first, "Private/p.pdf", 1);
    home.act(&first, named(&[&p], "About Anna"));
    first.save(&home.1);
    let other = home.window();
    looks(&other);
    let name = "Letters".to_owned();
    home.act(&other, Action::Rename { space: 1, name });
    other.save(&home.1);
    drop(other);
    home.private(true)?;
    first.board().dirty = None;
    first.news(&home.1);
    assert!(home.text().contains("Private/p") && home.text().contains("Anna"));
    assert!(first.board().dirty.is_some(), "a save is due");
    first.save(&home.1);
    assert!(!home.text().contains("Private/p") && !home.text().contains("Anna"));
    Ok(())
}

#[test]
fn a_removed_space_that_was_here_again_comes_back_once_with_all_that_was_in_it() -> Done {
    for again in [false, true] {
        let home = Home::new(&format!("once{again}"))?;
        let first = home.window();
        let name = "Two".to_owned();
        home.act(&first, Action::Add { name });
        let space = second(&first.board());
        let (x, _, p) = (
            card(&home, &first, "x.pdf", space),
            card(&home, &first, "y.pdf", space),
            card(&home, &first, "Private/p.pdf", space),
        );
        home.act(&first, named(&[&x, &p], "Letters"));
        first.save(&home.1);
        let other = home.window();
        let windows = [&first, &other];
        let hear = || {
            for shelf in windows.iter().chain(&windows) {
                shelf.news(&home.1);
                looks(shelf);
                shelf.save(&home.1);
            }
        };
        home.private(true)?;
        hear();
        home.act(&other, Action::Remove { space });
        other.save(&home.1);
        hear();
        if again {
            home.private(false)?;
            hear();
        }
        home.act(&other, Action::Undo);
        other.save(&home.1);
        if !again {
            home.private(false)?;
        }
        hear();
        for shelf in windows {
            let cards = strings(&["Private/p.pdf", "x.pdf", "y.pdf"]);
            assert_eq!(lies(shelf), [vec![], cards], "again {again}");
            let group = ("Letters".to_owned(), strings(&["Private/p.pdf", "x.pdf"]));
            assert_eq!(together(shelf, 1), [group], "again {again}");
        }
    }
    Ok(())
}

#[test]
fn a_card_still_to_come_is_no_twin_of_the_one_before_it() -> Done {
    let home = Home::new("twin")?;
    let first = home.window();
    let name = "Two".to_owned();
    home.act(&first, Action::Add { name });
    let two = second(&first.board());
    first.save(&home.1);
    let other = home.window();
    // Theirs stands before mine in what is saved.
    let theirs = card(&home, &other, "same.pdf", two);
    let mine = card(&home, &first, "same.pdf", 1);
    first.save(&home.1);
    other.news(&home.1);
    looks(&other);
    let cards = other.board().whole();
    let keep = cards.spaces[0].files[0].id;
    let keep = other
        .board()
        .files
        .iter()
        .find(|(_, file)| file.kept.id == keep)
        .map(|(n, _)| format!("s:{n}"))
        .ok_or("the first card")?;
    home.act(&other, named(&[&keep], "First"));
    let (handle, spot) = (theirs.clone(), SPOT);
    let space = 1;
    home.act(
        &other,
        Action::Keep {
            handle,
            space,
            spot,
        },
    );
    home.act(&other, named(&[&theirs], "Second"));
    other.save(&home.1);
    first.news(&home.1);
    let all = first.board().whole();
    assert_eq!(all.spaces[0].files.len(), 2, "{mine}: {all:?}");
    assert_eq!(all.spaces[0].groups.len(), 2, "{all:?}");
    Ok(())
}

/// Always the same numbers, so that a failure can be looked at again.
struct Dice(u64);

/// How often it is played; more of it by hand after a change to merging.
fn games() -> u64 {
    let more = std::env::var("JSR_GAMES").ok();
    more.and_then(|n| n.parse().ok()).unwrap_or(4)
}

impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % sides as u64).unwrap_or(0)
    }
}

#[test]
fn whatever_two_windows_do_in_turn_both_can_save_and_nothing_kept_is_lost() -> Done {
    // The first of these once left a window unable to save.
    for seed in 269..269 + games() {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed);
        let home = Home::new(&format!("dice{seed}"))?;
        let first = home.window();
        for space in ["Two", "Three"] {
            let name = space.to_owned();
            home.act(&first, Action::Add { name });
        }
        let spaces: Vec<_> = first.board().spaces.iter().map(|(id, _)| *id).collect();
        for n in 0..6 {
            let folder = if n % 2 == 0 { "" } else { "Private/" };
            let path = format!("{folder}{n}.pdf");
            card(&home, &first, &path, spaces[dice.throw(3)]);
        }
        first.save(&home.1);
        let windows = [first, home.window()];
        windows.iter().for_each(looks);
        let mut hidden = false;
        for step in 0..40 {
            let shelf = &windows[dice.throw(2)];
            let cards: Vec<_> = {
                let board = shelf.board();
                let open = board.files.iter().filter(|(_, file)| file.state.open());
                open.filter(|(_, file)| file.space.is_some())
                    .map(|(n, _)| handle(*n))
                    .collect()
            };
            let groups: Vec<_> = {
                let board = shelf.board();
                let ids = board.groups.iter().map(|(_, group)| group.id);
                ids.map(|id| format!("g:{id}")).collect()
            };
            if cards.is_empty() {
                continue;
            }
            let one = |dice: &mut Dice| cards[dice.throw(cards.len())].clone();
            // Some of these are refused, as cards of two Spaces in one group.
            let action = match dice.throw(11) {
                0 | 1 => named(&[&one(&mut dice), &one(&mut dice)], "Group"),
                2 | 3 => Action::Keep {
                    handle: one(&mut dice),
                    space: spaces[dice.throw(3)],
                    spot: SPOT,
                },
                4 => line(&one(&mut dice), &one(&mut dice), "line"),
                5 if !groups.is_empty() => {
                    let space = spaces[dice.throw(3)];
                    let group = &groups[dice.throw(groups.len())];
                    let board = shelf.board();
                    let mine = board
                        .groups
                        .iter()
                        .find(|g| format!("g:{}", g.1.id) == *group);
                    let inside = |card: u64| mine.is_some_and(|g| g.1.cards.contains(&card));
                    let all = board.files.iter().filter(|(_, f)| inside(f.kept.id));
                    let actions = all
                        .filter(|(_, file)| file.state.open())
                        .map(|(n, _)| Action::Keep {
                            handle: handle(*n),
                            space,
                            spot: SPOT,
                        })
                        .collect();
                    Action::Many { actions }
                }
                6 => {
                    hidden = !hidden;
                    home.private(hidden)?;
                    windows.iter().for_each(looks);
                    continue;
                }
                7 => Action::Undo,
                8 => Action::Redo,
                9 => {
                    // Only one that is empty here: then no card may ever be missing.
                    let all = shelf.board().whole();
                    let bare = all.spaces.iter().find(|space| space.files.is_empty());
                    let Some(space) = bare.map(|space| space.id) else {
                        continue;
                    };
                    Action::Remove { space }
                }
                _ => {
                    if dice.throw(2) == 0 {
                        shelf.news(&home.1);
                        continue;
                    }
                    let saved = shelf.write(&home.1);
                    assert!(
                        saved,
                        "seed {seed}, step {step}: {:?}",
                        shelf.board().whole()
                    );
                    continue;
                }
            };
            let choice = chosen(&home.1);
            shelf.act(
                action,
                choice,
                |_| Err(GONE.into()),
                &(Arc::new(|_| ()) as Out),
            );
        }
        if hidden {
            home.private(false)?;
        }
        for shelf in windows.iter().chain(&windows) {
            looks(shelf);
            assert!(shelf.write(&home.1), "seed {seed}");
        }
        for shelf in &windows {
            let all = shelf.board().whole();
            let files = all.spaces.iter().flat_map(|space| &space.files);
            let mut names: Vec<_> = files.map(|file| file.path.0.clone()).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), 6, "seed {seed}: {all:?}");
        }
        windows.iter().for_each(|shelf| shelf.news(&home.1));
        let both = windows.each_ref().map(|shelf| {
            let all = shelf.board().whole().spaces.len();
            let ties: Vec<_> = (0..all).map(|space| together(shelf, space)).collect();
            (lies(shelf), ties)
        });
        assert_eq!(both[0], both[1], "seed {seed}");
    }
    Ok(())
}

/// Every stroke, by the file it is on or the Space whose ground it is on.
fn strokes(all: &Spaces) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    for space in &all.spaces {
        found.extend(space.drawn.iter().map(|one| (space.id.to_string(), one.id)));
        for file in &space.files {
            let name = String::from_utf8_lossy(&file.path.0).into_owned();
            found.extend(file.drawn.iter().map(|one| (name.clone(), one.id)));
        }
    }
    found.sort();
    found
}

#[test]
fn whatever_two_windows_draw_in_turn_nothing_is_lost_that_nobody_took_away() -> Done {
    for seed in 407..407 + games() * 3 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed);
        let home = Home::new(&format!("ink{seed}"))?;
        let first = home.window();
        let name = "Two".to_owned();
        home.act(&first, Action::Add { name });
        let spaces: Vec<_> = first.board().spaces.iter().map(|(id, _)| *id).collect();
        for n in 0..4 {
            let folder = if n % 2 == 0 { "" } else { "Private/" };
            card(
                &home,
                &first,
                &format!("{folder}{n}.pdf"),
                spaces[dice.throw(2)],
            );
        }
        first.save(&home.1);
        let windows = [first, home.window()];
        windows.iter().for_each(looks);
        let (mut next, mut hidden) = (100, false);
        let mut there = std::collections::BTreeSet::new();
        // What was taken away here stays away, also if the other window, which took away the
        // same, goes its own step back.
        let mut away = [(); 2].map(|()| std::collections::BTreeSet::new());
        for step in 0..60 {
            let at = dice.throw(2);
            let shelf = &windows[at];
            let cards: Vec<_> = {
                let board = shelf.board();
                let open = board.files.iter().filter(|(_, file)| file.state.open());
                open.filter(|(_, file)| file.space.is_some())
                    .map(|(n, file)| (handle(*n), file.kept.drawn.clone()))
                    .collect()
            };
            if cards.is_empty() {
                continue;
            }
            let (card, drawn) = cards[dice.throw(cards.len())].clone();
            let space = spaces[dice.throw(2)];
            let ground = dice.throw(3) == 0;
            let drawn = if ground {
                shelf.board().ground_of(space)
            } else {
                drawn
            };
            let draw = |gone: Vec<u64>, put: Vec<spaces::Drawn>| Action::Draw {
                card: (!ground).then(|| card.clone()),
                space,
                turn: 1,
                more: false,
                gone,
                put,
            };
            let action = match dice.throw(12) {
                0..=3 => {
                    next += 1;
                    draw(
                        vec![],
                        vec![super::drawn::tests::stroke(next, (!ground).then_some(1))],
                    )
                }
                4 if !drawn.is_empty() => draw(vec![drawn[dice.throw(drawn.len())].id], vec![]),
                5 if !drawn.is_empty() => {
                    let mut one = (*drawn[dice.throw(drawn.len())]).clone();
                    one.at[0] += 7;
                    draw(vec![], vec![one])
                }
                6 | 7 => Action::Keep {
                    handle: card,
                    space,
                    spot: SPOT,
                },
                8 => Action::Undo,
                9 => Action::Redo,
                10 if step % 3 == 0 => {
                    hidden = !hidden;
                    home.private(hidden)?;
                    windows.iter().for_each(looks);
                    continue;
                }
                _ if dice.throw(2) == 0 => {
                    shelf.news(&home.1);
                    continue;
                }
                _ => {
                    assert!(shelf.write(&home.1), "seed {seed}, step {step}");
                    continue;
                }
            };
            let before = strokes(&shelf.board().whole());
            let out: Out = Arc::new(|_| ());
            shelf.act(action, chosen(&home.1), |_| Err(GONE.into()), &out);
            let after = strokes(&shelf.board().whole());
            for one in &before {
                if !after.contains(one) {
                    there.remove(one);
                    away[at].insert(one.clone());
                }
            }
            for one in after.into_iter().filter(|one| !before.contains(one)) {
                away[at].remove(&one);
                if !away[1 - at].contains(&one) {
                    there.insert(one);
                }
            }
        }
        if hidden {
            home.private(false)?;
        }
        for shelf in windows.iter().chain(&windows) {
            looks(shelf);
            assert!(shelf.write(&home.1), "seed {seed}");
        }
        windows.iter().for_each(|shelf| shelf.news(&home.1));
        let both = windows
            .each_ref()
            .map(|shelf| strokes(&shelf.board().whole()));
        assert_eq!(both[0], both[1], "seed {seed}");
        for one in &there {
            assert!(both[0].contains(one), "seed {seed}: {one:?} of {both:?}");
        }
        let mut once = both[0].clone();
        once.dedup();
        assert_eq!(once, both[0], "seed {seed}");
        assert!(!there.is_empty(), "seed {seed}");
    }
    Ok(())
}

/// In which order a Space names its parts says nothing.
fn ordered(space: &mut spaces::Space) {
    space.files.sort_by_key(|file| file.id);
    space.groups.sort_by_key(|group| group.id);
    space.links.sort_by_key(|link| link.id);
    for group in &mut space.groups {
        group.cards.sort_unstable();
    }
    if let Some(made) = &mut space.made {
        made.turn = 0;
    }
}

/// The Space an assistant would correct now: once the person changed it, the one beside it.
fn assistants(all: &Spaces, id: u32) -> Option<&spaces::Space> {
    let mut now = all.spaces.iter().find(|space| space.id == id)?;
    for _ in &all.spaces {
        let of = |space: &spaces::Space| space.made.as_ref().and_then(|made| made.beside);
        let next = all.spaces.iter().rfind(|space| of(space) == Some(now.id));
        match next.filter(|_| now.made.as_ref().is_some_and(|made| made.theirs)) {
            Some(space) => now = space,
            None => break,
        }
    }
    Some(now)
}

fn page(page: u32) -> Face {
    Face {
        page,
        ratio: 1.4,
        cut: [0.1, 0.2, 0.9, 1.],
        beside: None,
        marks: Vec::new(),
        print: String::new(),
    }
}

#[test]
fn whatever_an_assistant_corrects_meanwhile_the_persons_space_stays_as_it_is() -> Done {
    use jsr_settings::spaces::{self as made, Found, Said, Space, read};
    for seed in 71..71 + games() * 4 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed);
        let home = Home::new(&format!("third{seed}"))?;
        let folder = home.2.to_string_lossy().into_owned();
        let card = |id: u64, path: &str, note: usize| Kept {
            id,
            said: Some(Said {
                note: format!("n{note}"),
                ..Said::default()
            }),
            ..kept_at(&folder, path)
        };
        let first = Space {
            name: "Clinic".into(),
            files: (1..5).map(|n| card(n, &format!("{n}.pdf"), 0)).collect(),
            made: Some(Made {
                by: "Claude".into(),
                new: true,
                ..Made::default()
            }),
            ..Space::default()
        };
        let mut n = 0;
        let mut random = || {
            n += 7;
            n
        };
        let said = |e| format!("{e:?}");
        let id = made::add(&home.1, &first, |_| true, &mut random)
            .map_err(said)?
            .id;
        let on_disk = || match read(&home.1) {
            Ok(Found::Saved { spaces, .. }) => spaces,
            _ => Spaces::default(),
        };
        // Their order in the file says nothing: each has its place.
        let words = |space: &Space| -> Vec<(Vec<u8>, String)> {
            let note = |file: &Kept| file.said.clone().unwrap_or_default().note;
            let files = space.files.iter();
            let mut all: Vec<_> = files
                .map(|file| (file.path.0.clone(), note(file)))
                .collect();
            all.sort();
            all
        };
        let shelf = home.window();
        looks(&shelf);
        let theirs = |all: &Spaces| -> Vec<Space> {
            let own = |space: &&Space| space.made.as_ref().is_none_or(|made| made.theirs);
            let mut own: Vec<Space> = all.spaces.iter().filter(own).cloned().collect();
            own.iter_mut().for_each(ordered);
            own
        };
        // What assistants put into the person's, cards and headings.
        let mut added: HashSet<u64> = HashSet::new();
        // As it was, but for what was added to it since.
        let stands = |now: &[Space], was: &Space, added: &HashSet<u64>| {
            now.iter().any(|now| {
                let mut now = now.clone();
                let had = |id: &u64, all: &[u64]| !added.contains(id) || all.contains(id);
                let files: Vec<u64> = was.files.iter().map(|file| file.id).collect();
                let groups: Vec<u64> = was.groups.iter().map(|group| group.id).collect();
                now.files.retain(|file| had(&file.id, &files));
                now.groups.retain(|group| had(&group.id, &groups));
                now == *was
            })
        };
        for step in 0..30 {
            let cards: Vec<(u32, String)> = {
                let board = shelf.board();
                let cards = board.files.iter();
                cards
                    .filter_map(|(n, file)| Some((file.space?, handle(*n))))
                    .collect()
            };
            if cards.is_empty() {
                break;
            }
            let any = |dice: &mut Dice| cards[dice.throw(cards.len())].clone();
            let (space, one) = any(&mut dice);
            let read = {
                let board = shelf.board();
                let file = number(&one).and_then(|n| board.files.get(&n));
                let now = file.and_then(|file| file.now.as_ref());
                now.map_or(String::new(), |now| now.read.clone())
            };
            let action = match dice.throw(14) {
                0 => named(&[&one, &any(&mut dice).1], "Group"),
                1 => line(&one, &any(&mut dice).1, "line"),
                2 => Action::TakeOut { handle: one },
                3 => Action::Keep {
                    handle: one,
                    space,
                    // Now and then a hand gives it its height.
                    spot: Spot {
                        x: 40 * i32::try_from(step)?,
                        h: 200 + 10 * i32::try_from(dice.throw(3))?,
                        own: dice.throw(2) == 0,
                        ..SPOT
                    },
                },
                4 => Action::Undo,
                5 => Action::Redo,
                6 => Action::Met {
                    space,
                    spots: vec![(one, SPOT)],
                },
                12 | 13 => Action::Face {
                    handle: one,
                    read,
                    face: page(u32::try_from(step)? + 1),
                },
                7 | 8 => {
                    let mine = theirs(&shelf.board().whole());
                    let seen = shelf.board().base.clone();
                    let turn = |space: &Space| space.made.as_ref().map(|made| made.turn);
                    let unseen = |space: &Space| {
                        let here = seen.spaces.iter().find(|one| one.id == space.id);
                        here.is_none_or(|here| turn(here) != turn(space))
                    };
                    let there = on_disk();
                    let unseen = there.spaces.iter().filter(|space| unseen(space));
                    let unseen: Vec<_> = unseen.map(words).collect();
                    let ids = |all: &Spaces| -> HashSet<u64> {
                        let files = all.spaces.iter().flat_map(|space| &space.files);
                        files.map(|file| file.id).collect()
                    };
                    let (known, there) = (ids(&seen), ids(&there));
                    let fresh = added.intersection(&there);
                    let fresh: Vec<u64> = fresh.filter(|id| !known.contains(id)).copied().collect();
                    if dice.throw(2) == 0 {
                        shelf.news(&home.1);
                    } else {
                        assert!(shelf.write(&home.1), "seed {seed}, step {step}");
                    }
                    looks(&shelf);
                    let now = shelf.board().whole();
                    for was in unseen {
                        let there = now.spaces.iter().any(|space| words(space) == was);
                        assert!(there, "seed {seed}, step {step}: {was:?} {now:?}");
                    }
                    let here = ids(&now);
                    assert!(
                        fresh.iter().all(|id| here.contains(id)),
                        "seed {seed}, step {step}: {fresh:?} {now:?}"
                    );
                    let now = theirs(&now);
                    for was in mine {
                        assert!(
                            stands(&now, &was, &added),
                            "seed {seed}, step {step}: {was:?} {now:?}"
                        );
                    }
                    continue;
                }
                // And one puts something into a Space that is the person's.
                9 => {
                    let all = on_disk();
                    let own = |space: &&Space| space.made.as_ref().is_none_or(|made| made.theirs);
                    let own: Vec<&Space> = all.spaces.iter().filter(own).collect();
                    let into = own[dice.throw(own.len())];
                    let was = theirs(&all);
                    let new = |n: usize| card(n as u64 + 1, &format!("a{step}{n}.pdf"), step);
                    let there = into.files.first().map(|file| Kept {
                        id: 90,
                        ..file.clone()
                    });
                    let more = Space {
                        files: (0..1 + dice.throw(3)).map(new).chain(there).collect(),
                        made: first.made.clone(),
                        ..Space::default()
                    };
                    let id = into.id;
                    let known = u64::from(!into.files.is_empty());
                    let done = made::join(&home.1, id, &more, "Added", |_| true, &mut random)
                        .map_err(said)?;
                    assert_eq!(done.there as u64, known, "seed {seed}, step {step}");
                    // All that was there stands as it did, first of all in its own Space.
                    let now = on_disk();
                    let mut left = theirs(&now);
                    let to = left.iter_mut().find(|space| space.id == id).ok_or("gone")?;
                    let news = made::news(&home.1).pop().ok_or("untold")?;
                    assert_eq!((news.space, news.cards.len()), (id, done.new));
                    added.extend(news.cards.iter().chain([&news.id]));
                    to.files.retain(|file| !news.cards.contains(&file.id));
                    to.groups.retain(|group| group.id != news.id);
                    assert_eq!(left, was, "seed {seed}, step {step}");
                    continue;
                }
                _ => {
                    let all = on_disk();
                    let Some(now) = assistants(&all, id) else {
                        continue;
                    };
                    let mut space = now.clone();
                    if now.made.as_ref().is_some_and(|made| made.theirs) {
                        space.id = 0;
                        space.groups.clear();
                    }
                    space.links.clear();
                    space.made = Some(Made {
                        by: "Claude".into(),
                        new: true,
                        beside: match space.id {
                            0 => Some(now.id),
                            _ => now.made.as_ref().and_then(|made| made.beside),
                        },
                        ..Made::default()
                    });
                    match dice.throw(3) {
                        0 if space.files.len() > 1 => _ = space.files.pop(),
                        1 if !space.files.is_empty() => {
                            let at = dice.throw(space.files.len());
                            space.files[at].said = card(1, "", step).said;
                        }
                        _ => {
                            let path = format!("s{step}.pdf");
                            space.files.push(card(step as u64 + 1, &path, step));
                        }
                    }
                    made::add(&home.1, &space, |_| true, &mut random).map_err(said)?;
                    continue;
                }
            };
            let choice = chosen(&home.1);
            shelf.act(
                action,
                choice,
                |_| Err(GONE.into()),
                &(Arc::new(|_| ()) as Out),
            );
        }
        let mine = theirs(&shelf.board().whole());
        assert!(shelf.write(&home.1), "seed {seed}");
        let all = on_disk();
        for was in mine {
            let there = stands(&theirs(&all), &was, &added);
            assert!(there, "seed {seed}: {was:?} {all:?}");
        }
        let numbers = all.spaces.iter().flat_map(|space| {
            let files = space.files.iter().map(|file| file.id);
            files.chain(space.groups.iter().map(|group| group.id))
        });
        let numbers: Vec<u64> = numbers.collect();
        let each: HashSet<&u64> = numbers.iter().collect();
        assert_eq!(each.len(), numbers.len(), "seed {seed}: {all:?}");
    }
    Ok(())
}

#[test]
fn what_an_assistant_added_comes_into_the_open_window_and_is_told_until_it_is_answered() -> Done {
    use jsr_settings::spaces::{self as made, Space};
    let home = Home::new("adds")?;
    let folder = home.2.to_string_lossy().into_owned();
    let own = Spaces {
        current: 1,
        spaces: vec![Space {
            id: 1,
            files: vec![kept_at(&folder, "own.pdf")],
            ..Space::default()
        }],
    };
    spaces::save(&home.1, Some(0), &own).map_err(|e| format!("{e:?}"))?;
    let shelf = home.window();
    assert!(shelf.board().listing().get("added").is_none());
    let more = Space {
        files: vec![kept_at(&folder, "a.pdf"), kept_at(&folder, "b.pdf")],
        made: Some(Made {
            by: "Claude".into(),
            ..Made::default()
        }),
        ..Space::default()
    };
    let mut more = more;
    more.files
        .iter_mut()
        .zip(1..)
        .for_each(|(file, n)| file.id = n);
    let mut n = 0;
    let random = || {
        n += 7;
        n
    };
    made::join(&home.1, 1, &more, "Added", |_| true, random).map_err(|e| format!("{e:?}"))?;
    shelf.news(&home.1);
    assert!(shelf.board().list, "the page hears of it at once");
    let other = home.window();
    for window in [&shelf, &other] {
        let told = window.board().listing();
        let files = told["files"].as_array().ok_or("no files")?.iter();
        let new = files.filter(|file| file["handle"] != "s:1");
        let new: Vec<_> = new.map(|file| file["handle"].clone()).collect();
        assert_eq!(new.len(), 2, "{told}");
        let added = &told["added"][0];
        assert_eq!(
            (&added["by"], &added["space"]),
            (&json!("Claude"), &json!(1))
        );
        assert_eq!(added["cards"], json!(new));
    }
    // One that was taken out is no longer spoken of.
    let told = shelf.board().listing()["added"][0].clone();
    let first = told["cards"][0].as_str().ok_or("no card")?.to_owned();
    home.act(&shelf, Action::TakeOut { handle: first });
    let left = shelf.board().listing()["added"][0]["cards"].clone();
    assert_eq!(left, json!([told["cards"][1]]));
    let id = told["id"].as_u64().ok_or("no number")?;
    home.act(&shelf, Action::Heard { id });
    assert!(shelf.board().listing().get("added").is_none());
    // Answered in one window it is over in the other, too.
    made::heard(&home.1, &[id])?;
    other.news(&home.1);
    assert!(other.board().listing().get("added").is_none());
    Ok(())
}

/// Cards of these files, as an assistant adds them to the first Space.
#[cfg(test)]
fn adds(home: &Home, first: u64, paths: &[&str]) -> Done {
    use jsr_settings::spaces::{self as made, Space};
    let folder = home.2.to_string_lossy().into_owned();
    let files = paths.iter().zip(1..);
    let files = files.map(|(path, id)| Kept {
        id,
        ..kept_at(&folder, path)
    });
    let more = Space {
        files: files.collect(),
        made: Some(Made {
            by: "Claude".into(),
            ..Made::default()
        }),
        ..Space::default()
    };
    let mut n = first;
    let random = || {
        n += 7;
        n
    };
    made::join(&home.1, 1, &more, "Added", |_| true, random).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

/// Each card of this file: its handle, where it lies, and whether it goes when the person takes
/// back what was added.
#[cfg(test)]
fn both(window: &Shelf, path: &str) -> Vec<(String, Spot, bool)> {
    let board = window.board();
    let added = board.listing()["added"].clone();
    let added: Vec<Value> = (added.as_array().into_iter().flatten())
        .flat_map(|news| news["cards"].as_array().cloned().unwrap_or_default())
        .collect();
    let kept = board.files.iter();
    let kept = kept.filter(|(_, file)| file.space.is_some() && file.kept.path.0 == path.as_bytes());
    let kept = kept.map(|(n, file)| {
        let handle = handle(*n);
        let goes = added.contains(&json!(handle));
        (handle, file.kept.spot, goes)
    });
    kept.collect()
}

/// It may lie there twice then: theirs, and the assistant's under its heading.
#[test]
fn a_file_the_person_puts_in_as_well_stays_theirs_and_goes_with_nothing_an_assistant_added() -> Done
{
    let away = Spot {
        x: 900,
        y: 50,
        ..SPOT
    };
    // Taken out, added by an assistant, and taken out no longer.
    for looked in [false, true] {
        let home = Home::new(&format!("adds-back-{looked}"))?;
        let shelf = home.window();
        let own = card(&home, &shelf, "own.pdf", 1);
        let handle = card(&home, &shelf, "x.pdf", 1);
        let to = |handle: &str| Action::Spot {
            handle: handle.into(),
            spot: away,
        };
        home.act(&shelf, to(&handle));
        home.act(&shelf, named(&[&own, &handle], "Bills"));
        home.act(&shelf, line(&handle, &own, "pays"));
        shelf.save(&home.1);
        let was = stands(&shelf);
        home.act(&shelf, Action::TakeOut { handle });
        shelf.save(&home.1);
        adds(&home, 100, &["a.pdf", "x.pdf"])?;
        let other = home.window();
        looks(&other);
        shelf.news(&home.1);
        assert_eq!(both(&shelf, "x.pdf").len(), 1);
        home.act(&shelf, Action::Undo);
        shelf.save(&home.1);
        if looked {
            other.news(&home.1);
            assert_eq!(both(&other, "x.pdf").len(), 2);
        }
        // All that was added goes, in another window.
        for path in ["a.pdf", "x.pdf"] {
            let goes = both(&other, path).into_iter().find(|one| one.2);
            let handle = goes.ok_or("nothing goes")?.0;
            home.act(&other, Action::TakeOut { handle });
        }
        other.save(&home.1);
        shelf.news(&home.1);
        for window in [&shelf, &home.window()] {
            assert_eq!(stands(window), was, "{looked}");
        }
    }
    // Put in at the same time, whether the window hears of the other first or saves first.
    for saves in [false, true] {
        let home = Home::new(&format!("adds-same-{saves}"))?;
        let shelf = home.window();
        card(&home, &shelf, "own.pdf", 1);
        shelf.save(&home.1);
        let theirs = card(&home, &shelf, "both.pdf", 1);
        adds(&home, 100, &["both.pdf"])?;
        if saves {
            shelf.save(&home.1);
        } else {
            shelf.news(&home.1);
        }
        let of = |window: &Shelf| -> Vec<bool> {
            let mut all: Vec<_> = both(window, "both.pdf").iter().map(|one| one.2).collect();
            all.sort_unstable();
            all
        };
        assert_eq!(of(&shelf), [false, true]);
        let stays = both(&shelf, "both.pdf").into_iter().find(|one| !one.2);
        assert_eq!(stays.ok_or("nothing stays")?.0, theirs);
        shelf.save(&home.1);
        assert_eq!(of(&home.window()), [false, true]);
    }
    Ok(())
}

/// Where each file lies, with how much is drawn on it, and what is grouped and linked.
#[cfg(test)]
type Stands = (Vec<(String, Spot, usize)>, Vec<String>);

#[cfg(test)]
fn stands(shelf: &Shelf) -> Stands {
    let all = shelf.board().whole();
    let Some(space) = all.spaces.into_iter().find(|space| space.id == 1) else {
        return Stands::default();
    };
    let name = |id: u64| {
        let file = space.files.iter().find(|file| file.id == id);
        file.map(|file| String::from_utf8_lossy(&file.path.0).into_owned())
    };
    let files = space.files.iter();
    let files = files.map(|file| {
        (
            name(file.id).unwrap_or_default(),
            file.spot,
            file.drawn.len(),
        )
    });
    let mut files: Vec<_> = files.collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let groups = space.groups.iter().map(|group| {
        let mut cards: Vec<_> = group.cards.iter().filter_map(|id| name(*id)).collect();
        cards.sort();
        format!("{} {cards:?}", group.name)
    });
    let links = space.links.iter();
    let links = links.map(|one| format!("{:?} {:?} {}", name(one.from), name(one.to), one.word));
    let mut ties: Vec<_> = groups.chain(links).collect();
    ties.sort();
    (files, ties)
}

#[cfg(test)]
fn of_file(shelf: &Shelf, path: &str) -> String {
    let board = shelf.board();
    let mut files = board.files.iter();
    let found = files.find(|(_, file)| file.space.is_some() && file.kept.path.0 == path.as_bytes());
    found.map_or_else(String::new, |(n, _)| handle(*n))
}

/// The person took a file out, an assistant put it in again, and the person worked with that card.
#[test]
fn all_steps_back_and_forth_bring_the_card_an_assistant_put_in_and_what_was_done_with_it() -> Done {
    let far = Spot {
        x: -700,
        y: -700,
        ..SPOT
    };
    for work in 0..4 {
        let home = Home::new(&format!("adds-forth-{work}"))?;
        let shelf = home.window();
        card(&home, &shelf, "own.pdf", 1);
        let out = card(&home, &shelf, "x.pdf", 1);
        shelf.save(&home.1);
        home.act(&shelf, Action::TakeOut { handle: out });
        shelf.save(&home.1);
        adds(&home, 100, &["x.pdf", "y.pdf"])?;
        shelf.news(&home.1);
        looks(&shelf);
        let (own, put) = (of_file(&shelf, "own.pdf"), of_file(&shelf, "x.pdf"));
        let steps = match work {
            0 => vec![],
            1 => vec![
                Action::Spot {
                    handle: put.clone(),
                    spot: far,
                },
                named(&[&put, &own], "My pile"),
            ],
            2 => vec![line(&put, &own, "pays")],
            _ => {
                let ink = json!({"id":5,"kind":"text","page":1,"at":[100,100],"ink":0,"wide":200,"text":"a note"});
                vec![Action::Draw {
                    card: Some(put),
                    space: 1,
                    turn: 1,
                    more: false,
                    gone: vec![],
                    put: vec![serde_json::from_value(ink)?],
                }]
            }
        };
        let many = steps.len() + 1;
        for step in steps {
            home.act(&shelf, step);
        }
        let worked = stands(&shelf);
        for turn in 0..2 {
            (0..many).for_each(|_| home.act(&shelf, Action::Undo));
            let now = stands(&shelf).0;
            let now: Vec<_> = now.iter().map(|(name, ..)| name.as_str()).collect();
            assert_eq!(now, ["own.pdf", "x.pdf", "x.pdf", "y.pdf"], "{work} {turn}");
            (0..many).for_each(|_| home.act(&shelf, Action::Redo));
            assert_eq!(stands(&shelf), worked, "{work} {turn}");
        }
        shelf.save(&home.1);
        assert_eq!(stands(&home.window()), worked);
    }
    Ok(())
}

/// Steps are taken back, an assistant puts the same file in, and they are taken forth again.
#[test]
fn a_step_forth_finds_the_persons_card_whatever_an_assistant_put_in_meanwhile() -> Done {
    let ink =
        json!({"id":5,"kind":"text","page":1,"at":[100,100],"ink":0,"wide":200,"text":"a note"});
    for work in 0..3 {
        for out in [false, true] {
            let home = Home::new(&format!("adds-between-{work}-{out}"))?;
            let shelf = home.window();
            let own = card(&home, &shelf, "own.pdf", 1);
            shelf.save(&home.1);
            let x = {
                let kept = kept_at(&home.2.to_string_lossy(), "x.pdf");
                handle(shelf.board().add(Kept { id: 0, ..kept }, None))
            };
            looks(&shelf);
            let puts = Action::Keep {
                handle: x.clone(),
                space: 1,
                spot: Spot { x: 900, ..SPOT },
            };
            home.act(&shelf, puts);
            let does = match work {
                0 => line(&x, &own, "pays"),
                1 => named(&[&x, &own], "My pile"),
                _ => Action::Draw {
                    card: Some(x.clone()),
                    space: 1,
                    turn: 1,
                    more: false,
                    gone: vec![],
                    put: vec![serde_json::from_value(ink.clone())?],
                },
            };
            home.act(&shelf, does);
            let worked = stands(&shelf);
            // Back past the work; or it was taken out first, and that is taken back as well.
            if out {
                home.act(&shelf, Action::TakeOut { handle: x });
            } else {
                (0..2).for_each(|_| home.act(&shelf, Action::Undo));
            }
            shelf.save(&home.1);
            adds(&home, 100, &["x.pdf"])?;
            shelf.news(&home.1);
            looks(&shelf);
            if out {
                (0..3).for_each(|_| home.act(&shelf, Action::Undo));
            }
            (0..2).for_each(|_| home.act(&shelf, Action::Redo));
            let goes = both(&shelf, "x.pdf").into_iter().find(|one| one.2);
            let handle = goes.ok_or("nothing goes")?.0;
            home.act(&shelf, Action::TakeOut { handle });
            shelf.save(&home.1);
            for window in [&shelf, &home.window()] {
                assert_eq!(stands(window), worked, "{work} {out}");
            }
        }
    }
    Ok(())
}

#[test]
fn what_an_assistant_put_together_is_laid_out_once_and_the_persons_after_their_first_change() -> Done
{
    use jsr_settings::spaces::{self as made, Found, Said, Space, read};
    let home = Home::new("made")?;
    let folder = home.2.to_string_lossy().into_owned();
    let card = |id: u64, path: &str| Kept {
        id,
        said: Some(Said {
            day: Some("2024-03-04".into()),
            ..Said::default()
        }),
        ..kept_at(&folder, path)
    };
    let mut space = Space {
        id: 1,
        name: "Clinic".into(),
        files: vec![card(1, "a.pdf"), card(2, "b.pdf")],
        groups: Vec::new(),
        links: Vec::new(),
        drawn: Vec::new(),
        made: Some(Made {
            beside: None,
            by: "Claude".into(),
            new: true,
            theirs: false,
            turn: 0,
            sorted: None,
        }),
    };
    let mut n = 0;
    let mut random = || {
        n += 1;
        n
    };
    let said = |e| format!("{e:?}");
    let id = made::add(&home.1, &space, |_| true, &mut random)
        .map_err(said)?
        .id;
    let on_disk = || match read(&home.1) {
        Ok(Found::Saved { spaces, .. }) => spaces.spaces.into_iter().find(|one| one.id == id),
        _ => None,
    };
    let shelf = home.window();
    let told = shelf.board().listing().to_string();
    assert!(told.contains(r#""by":"Claude""#) && told.contains(r#""new":true"#));
    let cards: Vec<_> = shelf.board().files.keys().copied().map(handle).collect();
    let met = |x: i32| Action::Met {
        space: id,
        spots: cards
            .iter()
            .map(|card| (card.clone(), Spot { x, ..SPOT }))
            .collect(),
    };
    home.act(&shelf, met(70));
    // A second one, from a window that was slower, moves nothing.
    home.act(&shelf, met(900));
    shelf.save(&home.1);
    let now = on_disk().ok_or("no Space")?;
    assert!(now.files.iter().all(|file| file.spot.x == 70));
    assert!(now.files.iter().all(|file| file.said.is_some()));
    let made_now = now.made.ok_or("whose is it?")?;
    assert!(!made_now.new && !made_now.theirs, "looking changes nothing");
    let told = shelf.board().listing();
    assert_eq!(told["undo"], false, "and is no step to take back");
    // The assistant may still put it right; the window that is open hears of it.
    space.files.push(card(3, "c.pdf"));
    space.id = id;
    let again = made::add(&home.1, &space, |_| true, &mut random).map_err(said)?;
    assert!(again.again && again.id == id);
    shelf.news(&home.1);
    assert_eq!(shelf.board().files.len(), 3);
    let first = shelf.board().files.keys().next_back().copied();
    home.act(
        &shelf,
        Action::TakeOut {
            handle: first.map(handle).unwrap_or_default(),
        },
    );
    shelf.save(&home.1);
    let now = on_disk().ok_or("no Space")?;
    assert!(now.made.ok_or("whose is it?")?.theirs);
    let other = made::add(&home.1, &space, |_| true, &mut random).map_err(said)?;
    assert!(!other.again && other.name == "Clinic 2", "{other:?}");
    assert_eq!(on_disk().ok_or("no Space")?.files, now.files);
    Ok(())
}

#[test]
fn a_correction_at_the_same_moment_leaves_the_persons_change_whole_and_stands_beside_it() -> Done {
    use jsr_settings::spaces::{self as made, Found, Space, read};
    // The person's change before the window hears of the correction, and after.
    for heard in [false, true] {
        let home = Home::new("meet")?;
        let folder = home.2.to_string_lossy().into_owned();
        let card = |id: u64, path: &str| Kept {
            id,
            ..kept_at(&folder, path)
        };
        let mut space = Space {
            name: "Clinic".into(),
            files: vec![card(1, "a.pdf"), card(2, "b.pdf"), card(3, "c.pdf")],
            made: Some(Made {
                by: "Claude".into(),
                new: true,
                ..Made::default()
            }),
            ..Space::default()
        };
        let mut n = 0;
        let mut random = || {
            n += 1;
            n
        };
        let said = |e| format!("{e:?}");
        space.id = made::add(&home.1, &space, |_| true, &mut random)
            .map_err(said)?
            .id;
        let on_disk = || match read(&home.1) {
            Ok(Found::Saved { spaces, .. }) => spaces.spaces,
            _ => Vec::new(),
        };
        let paths = |space: &Space| -> Vec<String> {
            let of = |file: &Kept| String::from_utf8_lossy(&file.path.0).into_owned();
            space.files.iter().map(of).collect()
        };
        let shelf = home.window();
        let ids = |space: &Space| -> Vec<u64> { space.files.iter().map(|file| file.id).collect() };
        let before = on_disk().pop().ok_or("no Space")?;
        // Only looked at here: the correction comes in as the assistant left it.
        let cards: Vec<String> = shelf.board().files.keys().copied().map(handle).collect();
        let spots = cards.iter().map(|card| (card.clone(), SPOT)).collect();
        home.act(
            &shelf,
            Action::Met {
                space: space.id,
                spots,
            },
        );
        space.files.push(card(4, "d.pdf"));
        made::add(&home.1, &space, |_| true, &mut random).map_err(said)?;
        shelf.save(&home.1);
        let there = on_disk().pop().ok_or("no Space")?;
        assert_eq!(paths(&there), ["a.pdf", "b.pdf", "c.pdf", "d.pdf"]);
        assert_eq!(ids(&there)[..3], ids(&before)[..], "the same cards");
        assert!(there.made.ok_or("whose is it?")?.new, "to be laid out anew");
        // What stood there before is the same card in the window.
        let now: Vec<String> = shelf.board().files.keys().copied().map(handle).collect();
        assert_eq!(now[..3], cards[..], "{heard}");

        space.files.remove(0);
        space.files.push(card(5, "e.pdf"));
        if !heard {
            made::add(&home.1, &space, |_| true, &mut random).map_err(said)?;
        }
        home.act(&shelf, named(&[&cards[0], &cards[1]], "To do"));
        home.act(&shelf, line(&cards[0], &cards[1], "pays"));
        home.act(
            &shelf,
            Action::TakeOut {
                handle: cards[2].clone(),
            },
        );
        if heard {
            made::add(&home.1, &space, |_| true, &mut random).map_err(said)?;
            shelf.news(&home.1);
        }
        shelf.save(&home.1);
        let all = on_disk();
        let [theirs, beside] = &all[all.len() - 2..] else {
            return Err("two Spaces".into());
        };
        assert_eq!(paths(theirs), ["a.pdf", "b.pdf", "d.pdf"]);
        assert_eq!((theirs.name.as_str(), theirs.links.len()), ("Clinic", 1));
        assert_eq!(theirs.groups[0].name, "To do");
        assert_eq!(theirs.groups[0].cards.len(), 2);
        assert!(theirs.made.as_ref().is_some_and(|made| made.theirs));
        assert_eq!(beside.name, "Clinic 2");
        assert_eq!(paths(beside), ["b.pdf", "c.pdf", "d.pdf", "e.pdf"]);
        let made = beside.made.as_ref().ok_or("whose is it?")?;
        assert!(made.new && !made.theirs && made.beside == Some(theirs.id));
        let ids: HashSet<u64> = all.iter().flat_map(ids).collect();
        assert_eq!(ids.len(), 7, "no card has the number of another");
        // It settled: saving again changes nothing.
        shelf.news(&home.1);
        shelf.save(&home.1);
        assert_eq!(on_disk(), all);
        // A step back brings the card that was taken out, and takes none from the other.
        home.act(&shelf, Action::Undo);
        shelf.save(&home.1);
        let now = on_disk();
        let [theirs, other] = &now[now.len() - 2..] else {
            return Err("two Spaces".into());
        };
        assert_eq!(theirs.files.len(), 4);
        assert_eq!(paths(other), paths(beside));
        // Nor does a step forward say that an assistant wrote less often than it did.
        let mut more = other.clone();
        home.act(&shelf, Action::Choose { space: other.id });
        let one = shelf.board().files.iter().find_map(|(n, file)| {
            let its = file.space == Some(other.id);
            its.then(|| handle(*n))
        });
        let handle = one.ok_or("no card")?;
        home.act(&shelf, Action::TakeOut { handle });
        home.act(&shelf, Action::Undo);
        shelf.save(&home.1);
        more.files.push(card(6, "f.pdf"));
        made::add(&home.1, &more, |_| true, &mut random).map_err(said)?;
        shelf.news(&home.1);
        home.act(&shelf, Action::Redo);
        shelf.save(&home.1);
        let turn = |space: &Space| space.made.as_ref().map_or(0, |made| made.turn);
        let now = on_disk().pop().ok_or("no Space")?;
        assert_eq!(turn(&now), turn(other) + 1);
    }
    Ok(())
}

/// What the person did in one window is still there when they take back what they did in the other.
#[test]
fn a_space_with_anything_of_the_persons_in_it_is_theirs_whichever_window_steps_back() -> Done {
    use jsr_settings::spaces::{self as made, Found, Space, read};
    const MOVED: i32 = 777;
    let said = |e| format!("{e:?}");
    let begun = |name: &str| -> std::result::Result<_, Box<dyn std::error::Error>> {
        let home = Home::new(name)?;
        let folder = home.2.to_string_lossy().into_owned();
        let files = (1..5).map(|n| Kept {
            id: n,
            ..kept_at(&folder, &format!("{n}.pdf"))
        });
        let first = Space {
            name: "Clinic".into(),
            files: files.collect(),
            made: Some(Made {
                by: "Claude".into(),
                ..Made::default()
            }),
            ..Space::default()
        };
        let mut n = 0;
        made::add(
            &home.1,
            &first,
            |_| true,
            || {
                n += 7;
                n
            },
        )
        .map_err(said)?;
        let windows = [home.window(), home.window()];
        windows.iter().for_each(looks);
        Ok((home, windows))
    };
    let on_disk = |home: &Home| -> Vec<Space> {
        let Ok(Found::Saved { spaces, .. }) = read(&home.1) else {
            return Vec::new();
        };
        let all = spaces.spaces.into_iter();
        all.filter(|space| space.made.is_some()).collect()
    };
    let moved = |handle: String, space: u32| Action::Keep {
        handle,
        space,
        spot: Spot { y: MOVED, ..SPOT },
    };
    let cards = |shelf: &Shelf| -> Vec<(u32, String)> {
        let board = shelf.board();
        let of = board.files.iter();
        of.filter_map(|(n, file)| Some((file.space?, handle(*n))))
            .collect()
    };
    let theirs = |space: &Space| space.made.as_ref().is_none_or(|made| made.theirs);

    // Moved here, a line drawn there, the move taken back here, whoever saves first.
    for late in [false, true] {
        let (home, [here, there]) = begun(&format!("stepback{late}"))?;
        let all = cards(&here);
        home.act(&here, moved(all[0].1.clone(), all[0].0));
        here.save(&home.1);
        there.news(&home.1);
        let all = cards(&there);
        home.act(&there, line(&all[1].1, &all[2].1, "pays"));
        if !late {
            there.save(&home.1);
            here.news(&home.1);
        }
        home.act(&here, Action::Undo);
        here.save(&home.1);
        there.save(&home.1);
        let now = on_disk(&home);
        assert_eq!((now[0].links.len(), theirs(&now[0])), (1, true), "{late}");
        // With the line taken back too nothing of the person's is in it.
        home.act(&there, Action::Undo);
        there.save(&home.1);
        here.news(&home.1);
        assert_eq!(on_disk(&home)[0].links.len(), 0);
    }
    // What was taken back there does not come again here, where nobody did anything.
    let (home, [here, there]) = begun("stepback-heard")?;
    let all = cards(&here);
    home.act(&here, moved(all[0].1.clone(), all[0].0));
    here.save(&home.1);
    there.news(&home.1);
    home.act(&here, Action::Undo);
    here.save(&home.1);
    let mut space = on_disk(&home).remove(0);
    space.files.pop();
    made::add(&home.1, &space, |_| true, || 5).map_err(said)?;
    there.news(&home.1);
    let made = |all: &Spaces| all.spaces.iter().filter(|one| one.made.is_some()).count();
    assert_eq!(made(&there.board().whole()), 1);
    // Alone, a step back gives it to the assistant again.
    let (home, [here, _]) = begun("stepback-alone")?;
    let all = cards(&here);
    home.act(&here, moved(all[0].1.clone(), all[0].0));
    here.save(&home.1);
    assert!(theirs(&on_disk(&home)[0]));
    home.act(&here, Action::Undo);
    here.save(&home.1);
    assert!(!theirs(&on_disk(&home)[0]));

    for seed in 171..171 + games() * 4 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed);
        let (home, windows) = begun(&format!("either{seed}"))?;
        let mut n = 1000;
        let mut random = || {
            n += 7;
            n
        };
        for step in 0..30 {
            let shelf = &windows[dice.throw(2)];
            let all = cards(shelf);
            if all.is_empty() {
                break;
            }
            let (space, one) = all[dice.throw(all.len())].clone();
            let other = all[dice.throw(all.len())].1.clone();
            let action = match dice.throw(10) {
                0 => named(&[&one, &other], "Group"),
                1 => line(&one, &other, "line"),
                2 => moved(one, space),
                3 | 4 => Action::Undo,
                5 => Action::Redo,
                6 => {
                    shelf.news(&home.1);
                    continue;
                }
                7 | 8 => {
                    shelf.save(&home.1);
                    continue;
                }
                _ => {
                    let its = on_disk(&home).into_iter().find(|space| !theirs(space));
                    if let Some(mut space) = its {
                        let mut more = space.files[0].clone();
                        (more.id, more.path.0) = (1, format!("s{step}.pdf").into_bytes());
                        space.files.push(more);
                        made::add(&home.1, &space, |_| true, &mut random).map_err(said)?;
                    }
                    continue;
                }
            };
            let choice = chosen(&home.1);
            let out: Out = Arc::new(|_| ());
            shelf.act(action, choice, |_| Err(GONE.into()), &out);
            for space in on_disk(&home).iter().filter(|space| !theirs(space)) {
                let own = !space.links.is_empty()
                    || !space.groups.is_empty()
                    || space.files.iter().any(|file| file.spot.y == MOVED);
                assert!(!own, "seed {seed}, step {step}: {space:?}");
            }
        }
    }
    Ok(())
}

/// The files that are there, by their contents: the first three are files, the others mails. And
/// how often each of the files was written to.
struct Files([String; 6], Mails, Option<jsr_api::Settings>, [u8; 3]);

/// The mails of the mailbox as it is now, all of one name, and who reads it in which wording.
struct Mails {
    there: Vec<usize>,
    bytes: usize,
    reader: usize,
    wording: usize,
}

impl Files {
    fn new(paths: [String; 6]) -> Self {
        let mails = Mails {
            there: vec![3, 4, 5],
            bytes: 0,
            reader: 0,
            wording: 0,
        };
        Self(paths, mails, None, [0; 3])
    }

    /// The first letter says which it is, whatever the reader makes of its words.
    fn own(&self, what: usize) -> String {
        let wording = if what > 3 { self.1.wording % 9 } else { 0 };
        format!("{what}{:x}", 15 - wording).repeat(32)
    }

    fn contents(&self, what: usize) -> String {
        match what {
            0..=2 => format!("{what}{:x}", 15 - self.3[what] % 16).repeat(32),
            // The mailbox has the same bytes for all of them.
            _ => format!("{:02x}", 160 + self.1.bytes % 90).repeat(32),
        }
    }

    fn mail(&self, what: usize) -> Option<spaces::Mail> {
        let at = self.1.there.iter().position(|mail| *mail == what)?;
        Some(spaces::Mail {
            number: at as u64 + 1,
            subject: "Swifts".into(),
            from: String::new(),
            date: None,
            print: self.own(what),
            reader: format!("mbox 15-r{}", self.1.reader),
        })
    }

    /// As the engine finds a mail again (view/mails.rs), by nothing but what the card says.
    fn again(&self, kept: &Kept) -> Option<spaces::Mail> {
        let seen = kept.mail.as_ref()?;
        let mut all = self.1.there.iter().filter_map(|what| self.mail(*what));
        let own = all.clone().find(|mail| mail.print == seen.print);
        let same = kept.fingerprint == Some(self.contents(3));
        own.or_else(|| {
            all.find(|mail| same && mail.reader != seen.reader && mail.number == seen.number)
        })
    }

    /// Mails go and come, and readers of another name or wording read them.
    fn mailbox(&mut self, dice: &mut Dice) {
        let mails = &mut self.1;
        match dice.throw(4) {
            0 => {
                let what = 3 + dice.throw(3);
                match mails.there.iter().position(|mail| *mail == what) {
                    Some(at) => drop(mails.there.remove(at)),
                    None => mails.there.insert(dice.throw(mails.there.len() + 1), what),
                }
                mails.bytes += 1;
            }
            1 if !mails.there.is_empty() => {
                mails.there.rotate_left(1);
                mails.bytes += 1;
            }
            2 => mails.reader += 1,
            _ => (mails.reader, mails.wording) = (mails.reader + 1, mails.wording + 1),
        }
    }

    /// One look at a card or a file, as the disk is now.
    fn look(&self, board: &mut Board, n: u64, hidden: bool) {
        let Some(kept) = board.files.get(&n).map(|file| file.kept.clone()) else {
            return;
        };
        let path = String::from_utf8_lossy(&kept.path.0).into_owned();
        let what = which(&kept);
        let mail = self.again(&kept);
        let state = match () {
            () if hidden && path.starts_with("Private/") => State::LeftOut,
            () if self.0[what] != path => State::Gone,
            () if kept.mail.is_some() && mail.is_none() => State::Gone,
            () if what < 3 && kept.fingerprint != Some(self.contents(what)) => State::Changed,
            () => State::Same,
        };
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let mail = mail.map(|mail| mail::Stand {
            mail,
            lines: (1, 2),
        });
        let print = match (&kept.mail, what) {
            (None, 3..) => kept.fingerprint.clone(),
            _ => Some(self.contents(what)),
        };
        let time = match state {
            State::Changed => 100 + i64::from(self.3[what]),
            _ => kept.mtime,
        };
        let now = Now {
            fingerprint: print,
            mail,
            ..super::tests::now(None, kept.size, time)
        };
        let place = self.2.as_ref().and_then(|chosen| admitted(&kept, chosen));
        let looked = Looked {
            now: state.open().then_some(now),
            item: place.map(|(item, _)| item),
            ..state.into()
        };
        board.looked(n, turn, looked);
    }

    fn looks(&self, shelf: &Shelf, hidden: bool) {
        let mut board = shelf.board();
        let all: Vec<_> = board.files.keys().copied().collect();
        for n in all {
            self.look(&mut board, n, hidden);
        }
        board.looks.clear();
    }

    /// Opened from the results, not kept.
    fn open(&self, home: &Home, shelf: &Shelf, what: usize) -> u64 {
        let mut kept = kept_at(&home.2.to_string_lossy(), &self.0[what]);
        kept.id = 0;
        kept.fingerprint = Some(self.contents(what));
        kept.mail = self.mail(what).filter(|_| what > 2);
        let mut board = shelf.board();
        let n = board.add(kept, None);
        self.look(&mut board, n, false);
        n
    }
}

/// Which file or mail a card is of.
fn which(kept: &Kept) -> usize {
    let own = match &kept.mail {
        Some(mail) => Some(&mail.print),
        None => kept.fingerprint.as_ref(),
    };
    let first = own.and_then(|print| print.chars().next());
    first.and_then(|c| c.to_digit(10)).unwrap_or(0) as usize
}

/// Each card by its number, and what it is of.
fn held(shelf: &Shelf) -> BTreeMap<u64, usize> {
    let all = shelf.board().whole();
    let files = all.spaces.iter().flat_map(|space| &space.files);
    files.map(|file| (file.id, which(file))).collect()
}

/// What each card of each Space is of.
fn contents(shelf: &Shelf) -> Vec<Vec<String>> {
    let all = shelf.board().whole();
    let of = |file: &Kept| format!("{:?}", which(file));
    let mut found = Vec::new();
    for space in &all.spaces {
        let mut cards: Vec<_> = space.files.iter().map(of).collect();
        cards.sort();
        found.push(cards);
    }
    found
}

#[test]
fn whatever_two_windows_do_with_moved_files_and_mails_no_card_is_lost_or_there_twice() -> Done {
    let (mut mended, mut written) = (0, 0);
    for seed in 500..500 + games() * 4 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed);
        let home = Home::new(&format!("moved{seed}"))?;
        let first = home.window();
        let name = "Two".to_owned();
        home.act(&first, Action::Add { name });
        let spaces: Vec<_> = first.board().spaces.iter().map(|(id, _)| *id).collect();
        let mut files = Files::new(std::array::from_fn(|what| match what {
            0..=2 => format!("{what}.pdf"),
            _ => "in.mbox".to_owned(),
        }));
        for what in 0..6 {
            // Put there without a step: one that is taken back would take the card.
            let n = files.open(&home, &first, what);
            let mut board = first.board();
            if let Some(file) = board.files.get_mut(&n) {
                file.space = Some(spaces[dice.throw(2)]);
            }
        }
        first.save(&home.1);
        let kept = held(&first);
        let windows = [first, home.window()];
        let mut hidden = false;
        for step in 0..60 {
            let shelf = &windows[dice.throw(2)];
            let what = dice.throw(6);
            let out: Out = Arc::new(|_| ());
            let act = |action| shelf.act(action, chosen(&home.1), |_| Err(GONE.into()), &out);
            let cards: Vec<_> = {
                let board = shelf.board();
                let kept = board.files.iter().filter(|(_, file)| file.space.is_some());
                kept.map(|(n, file)| (*n, file.state, file.space, file.kept.clone()))
                    .collect()
            };
            match dice.throw(13) {
                0 | 1 => {
                    let folder = ["", "Old/", "Private/"][dice.throw(3)];
                    files.0[what] = match what {
                        0..=2 => format!("{folder}{what}-{step}.pdf"),
                        _ => format!("{folder}{step}.mbox"),
                    };
                }
                2..=4 => {
                    files.looks(shelf, hidden);
                    let gone = what > 2 && files.mail(what).is_none();
                    if gone || hidden && files.0[what].starts_with("Private/") {
                        continue;
                    }
                    let n = files.open(&home, shelf, what);
                    let own = shelf.board().files[&n].kept.clone();
                    let print = |kept: &Kept| match &kept.mail {
                        Some(mail) => Some(mail.print.clone()),
                        None => kept.fingerprint.clone(),
                    };
                    let board = shelf.board();
                    let mut lost = board.files.values().filter(|file| {
                        file.state == State::Gone && print(&file.kept) == print(&own)
                    });
                    let Some(space) = lost.find_map(|file| file.space) else {
                        continue;
                    };
                    drop(board);
                    act(Action::Keep {
                        handle: handle(n),
                        space,
                        spot: SPOT,
                    });
                    let board = shelf.board();
                    assert!(board.files[&n].space.is_none(), "seed {seed}, step {step}");
                    mended += 1;
                }
                5 => act(Action::Undo),
                6 => act(Action::Redo),
                7 => {
                    hidden = !hidden;
                    home.private(hidden)?;
                }
                8 => {
                    let Some((n, ..)) = cards.get(what) else {
                        continue;
                    };
                    act(Action::Keep {
                        handle: handle(*n),
                        space: spaces[dice.throw(2)],
                        spot: SPOT,
                    });
                }
                9 | 10 => {
                    files.mailbox(&mut dice);
                    files.looks(shelf, hidden);
                }
                // Also one that was given a new place is written to afterwards. A window only
                // notices that, or the person uses what is in it now.
                11 => {
                    files.3[what % 3] += 1;
                    files.looks(shelf, hidden);
                    let changed = |(n, ..): &&(u64, _, _, _)| {
                        shelf.board().files[n].state == State::Changed && what > 2
                    };
                    for (n, ..) in cards.iter().filter(changed) {
                        written += 1;
                        act(Action::Seen { handle: handle(*n) });
                    }
                }
                _ if dice.throw(2) == 0 => shelf.news(&home.1),
                _ => assert!(shelf.write(&home.1), "seed {seed}, step {step}"),
            }
            // One that the other window gave a file that is left out by now is missing for a
            // while, as its name is nowhere on the disk; none is ever another one.
            for (id, what) in held(shelf) {
                assert_eq!(kept.get(&id), Some(&what), "seed {seed}, step {step}");
            }
            assert!(!hidden || !shelf.write(&home.1) || !home.text().contains("Private/"));
        }
        if hidden {
            home.private(false)?;
        }
        for shelf in windows.iter().chain(&windows) {
            shelf.news(&home.1);
            files.looks(shelf, false);
            assert!(shelf.write(&home.1), "seed {seed}");
        }
        for shelf in &windows {
            shelf.news(&home.1);
            let mut all: Vec<_> = contents(shelf).concat();
            all.sort();
            let each: Vec<_> = (0..6).map(|what| what.to_string()).collect();
            assert_eq!(all, each, "seed {seed}: {:?}", shelf.board().whole());
        }
        assert_eq!(contents(&windows[0]), contents(&windows[1]), "seed {seed}");
        assert_eq!(lies(&windows[0]), lies(&windows[1]), "seed {seed}");
    }
    assert!(mended > 0 && written > 0);
    Ok(())
}

/// Looking is nothing a person does: whatever became of the folder and of the mailbox since, a
/// card that was taken out does not come back, and no other one goes.
#[test]
fn whatever_moved_or_is_read_anew_a_card_taken_out_stays_out_and_the_others_stay() -> Done {
    let mut out = 0;
    for seed in 900..900 + games() * 4 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed);
        let mut home = Home::new(&format!("out{seed}"))?;
        let first = home.window();
        let mut files = Files::new(std::array::from_fn(|what| match what {
            0..=2 => format!("{what}.pdf"),
            _ => "in.mbox".to_owned(),
        }));
        for what in 0..6 {
            let n = files.open(&home, &first, what);
            if let Some(file) = first.board().files.get_mut(&n) {
                file.space = Some(1);
            }
        }
        first.save(&home.1);
        let mut kept = held(&first);
        let windows = [first, home.window()];
        for step in 0..40 {
            let shelf = &windows[dice.throw(2)];
            files.2 = chosen(&home.1);
            match dice.throw(8) {
                0 => {
                    home.moves(&format!("Docs{step}"))?;
                }
                1 => files.mailbox(&mut dice),
                2 | 3 => files.looks(shelf, false),
                4 if kept.len() > 1 && dice.throw(2) == 0 => {
                    let all: Vec<_> = {
                        let board = shelf.board();
                        let kept = board.files.iter().filter(|(_, file)| file.space.is_some());
                        kept.map(|(n, file)| (*n, file.kept.id)).collect()
                    };
                    let (n, id) = all[dice.throw(all.len())];
                    home.act(shelf, Action::TakeOut { handle: handle(n) });
                    kept.remove(&id);
                    out += 1;
                }
                5 => shelf.news(&home.1),
                _ => assert!(shelf.write(&home.1), "seed {seed}, step {step}"),
            }
        }
        for shelf in windows.iter().chain(&windows) {
            shelf.news(&home.1);
            assert!(shelf.write(&home.1), "seed {seed}");
        }
        for shelf in &windows {
            shelf.news(&home.1);
            assert_eq!(held(shelf), kept, "seed {seed}");
        }
    }
    assert!(out > 0);
    Ok(())
}

#[test]
fn a_mended_card_stays_mended_in_both_windows_and_a_step_back_undoes_only_that() -> Done {
    let home = Home::new("mended")?;
    let first = home.window();
    let mut files = Files::new(std::array::from_fn(|what| format!("{what}.pdf")));
    let keep = |shelf: &Shelf, n: u64| {
        let (handle, space, spot) = (handle(n), 1, SPOT);
        home.act(
            shelf,
            Action::Keep {
                handle,
                space,
                spot,
            },
        );
    };
    for what in [0, 1] {
        keep(&first, files.open(&home, &first, what));
    }
    first.save(&home.1);
    let other = home.window();
    files.looks(&other, false);
    let theirs = of(&other, "0.pdf");
    files.0[0] = "new.pdf".into();
    files.looks(&first, false);
    let ours = of(&first, "0.pdf");
    // Taken out there and mended here: it stays, as the person here has just seen it.
    home.act(
        &other,
        Action::TakeOut {
            handle: theirs.clone(),
        },
    );
    other.save(&home.1);
    keep(&first, files.open(&home, &first, 0));
    assert_eq!(of(&first, "new.pdf"), ours);
    first.save(&home.1);
    assert_eq!(lies(&first), [["1.pdf", "new.pdf"]]);
    // There the card comes back under the handle it had, and its old file is not handed out.
    other.news(&home.1);
    assert_eq!(of(&other, "new.pdf"), theirs);
    let n = number(&theirs).ok_or("a handle")?;
    let state = other.board().files[&n].state;
    assert_eq!(state, State::Checking);
    assert!(other.board().looks.iter().any(|(one, _)| *one == n));
    // Now it is taken out there: a step back here is no reason for it to come back.
    files.looks(&other, false);
    home.act(&other, Action::TakeOut { handle: theirs });
    other.save(&home.1);
    first.news(&home.1);
    assert_eq!(lies(&first), [["1.pdf"]]);
    home.act(&first, Action::Undo);
    assert_eq!(lies(&first), [["1.pdf"]]);
    Ok(())
}

fn keeps(home: &Home, shelf: &Shelf, n: u64) {
    let (handle, space, spot) = (handle(n), 1, SPOT);
    let keep = Action::Keep {
        handle,
        space,
        spot,
    };
    home.act(shelf, keep);
}

#[test]
fn a_lost_card_mended_here_and_its_file_kept_there_unseen_are_one_card() -> Done {
    let home = Home::new("one-card")?;
    let first = home.window();
    let mut files = Files::new(std::array::from_fn(|what| format!("{what}.pdf")));
    keeps(&home, &first, files.open(&home, &first, 0));
    first.save(&home.1);
    let card = held(&first);
    let other = home.window();
    files.looks(&other, false);
    files.0[0] = "new.pdf".into();
    files.looks(&first, false);
    keeps(&home, &first, files.open(&home, &first, 0));
    // The other window has not noticed yet that its card lost its file.
    keeps(&home, &other, files.open(&home, &other, 0));
    assert_eq!(held(&other).len(), 2);
    assert!(first.write(&home.1) && other.write(&home.1));
    first.news(&home.1);
    for shelf in [&first, &other] {
        assert_eq!(held(shelf), card);
        assert_eq!(lies(shelf), [["new.pdf"]]);
    }
    Ok(())
}
