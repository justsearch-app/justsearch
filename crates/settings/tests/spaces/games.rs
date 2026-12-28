//! Random games on `merge`, `meet` and `step`: what two windows, or a window and an assistant, each did
//! to the same Spaces, joined in memory. A person found by hand on 26 December 2026 that a new place
//! was dropped by a change the other window had only noticed. These games find such a thing alone.
//!
//! What must always hold, whichever of the two saved first:
//! - What only one side did is there afterwards. What neither took out is there, and what one took out
//!   is gone, unless the other one put something into it: a file for a lost card, a drawing, a card
//!   into a group. A removed Space stays removed unless something was done in it, and to look at its
//!   files is nothing.
//! - Where both did something to the same thing, this side's counts. Of the file of a card the stronger
//!   one does: given by somebody, then the new place of its folder, then new contents that were used,
//!   then a change that was only noticed. Of a stroke the changed one before the one taken away.
//! - Nothing is there twice: no number, no file kept on both sides, no card over another new one.
//! - The Space of the person's that an assistant corrected meanwhile stays whole, and so does the
//!   correction beside it.
//! - What comes out can be saved, and joined once more with either side it is the same.
//! - A step back takes back what it did and nothing of the other side's, and so does a step forth.
//!
//! Where `merge.rs` says nothing the games ask nothing: which of two groups a card is in, or which of
//! two places it has, when both sides put it into one. `open` lists what else it leaves open.
//!
//! A failing game names its seed and is cut to the fewest deeds that still fail. After a change to
//! merging play more: `JSR_GAMES=400` takes about two minutes.
use super::*;
mod deeds;
mod holds;
use deeds::{ALL, Deed, What, Window, added, asked_for, one_file};
use holds::{Came, Done, asked, done, renamed, wrongs};
use jsr_settings::spaces::Merged;

struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % sides as u64).unwrap()
    }
}

/// More of it by hand after a change to merging.
fn games() -> u64 {
    let more = std::env::var("JSR_GAMES").ok();
    more.and_then(|n| n.parse().ok()).unwrap_or(4)
}

#[derive(Clone, Debug)]
struct Game {
    /// What both begin with, then what each of them does.
    before: Vec<Deed>,
    here: Vec<Deed>,
    there: Vec<Deed>,
}

/// One place for many saves. In memory where there is such a place: nothing here is about the disk,
/// and waiting for it would take most of the time.
struct Disk(Home);

impl Disk {
    fn new() -> Self {
        let memory = std::path::Path::new("/dev/shm");
        Self(if memory.is_dir() {
            Home::within(memory)
        } else {
            Home::new()
        })
    }

    fn savable(&self, all: &Spaces) -> bool {
        let mut all = plain(all.clone());
        // As the window lists them, before it saves.
        let groups = all.spaces.iter_mut().flat_map(|space| &mut space.groups);
        groups.for_each(|group| group.cards.sort_unstable());
        let _ = fs::remove_file(self.0.file());
        save(&self.0.1, Some(0), &all).is_ok()
            && matches!(read(&self.0.1), Ok(Found::Saved { spaces, .. }) if plain(spaces.clone()) == all)
    }
}

/// In no order: the Spaces of two windows are the same if all in them is.
fn sorted(mut all: Spaces) -> Spaces {
    all.spaces.sort_by_key(|space| space.id);
    for space in &mut all.spaces {
        space.files.sort_by_key(|file| file.id);
        space.groups.sort_by_key(|group| group.id);
        (space.groups.iter_mut()).for_each(|group| group.cards.sort_unstable());
        space.links.sort_by_key(|line| line.id);
    }
    // A correction that was put beside its Space is counted on in that one the next time.
    for made in all
        .spaces
        .iter_mut()
        .filter_map(|space| space.made.as_mut())
    {
        made.turn = 0;
    }
    all.current = 0;
    all
}

fn play(disk: &Disk, game: &Game) -> Vec<String> {
    let base = Window::new().plays(1, &game.before);
    let (here, there) = (base.plays(2, &game.here), base.plays(3, &game.there));
    let base = base.now();
    // With what both began with once more only where they can't have been at odds in between.
    let one = game.here.len() == 1 && game.there.len() == 1;
    let mut wrong = joined(disk, base, &here, &there, one);
    // What an assistant does comes from the disk, never out of the window.
    if game.there.iter().all(|deed| !deed.what.assistants()) {
        let other = joined(disk, base, &there, &here, one);
        wrong.extend(
            other
                .into_iter()
                .map(|one| format!("the other way round: {one}")),
        );
    }
    wrong
}

fn joined(disk: &Disk, base: &Spaces, here: &Window, there: &Window, one: bool) -> Vec<String> {
    let (mine, theirs) = (here.now(), there.now());
    let met = meet(base, mine, theirs, added, numbers());
    let mut wrong = met_wrongs(base, mine, theirs, &met);
    if !disk.savable(&met.spaces) {
        wrong.push("it can't be saved".into());
    }
    let now = &met.spaces;
    let made = |all: &Spaces| {
        all.spaces
            .iter()
            .any(|space| space.made.is_some() || space.files.iter().any(|file| added(file.id)))
    };
    let own = renamed(mine, &met.renumbered, &[]);
    let mut again = vec![
        ("theirs", theirs, now, theirs),
        ("theirs to ours", theirs, theirs, now),
    ];
    if ![base, mine, theirs].into_iter().any(made) {
        let merged = merge(base, mine, theirs);
        if (&merged.spaces, &merged.renumbered, &merged.twins) != (now, &met.renumbered, &met.twins)
        {
            wrong.push("merge and meet differ".into());
        }
        if !one {
            again.truncate(2);
        } else {
            again.extend([
                ("ours again", base, &own, now),
                ("theirs again", base, now, theirs),
            ]);
        }
    }
    // Two cards of one file there are one the next time.
    let twice = |space: &Space| {
        let mut all = space.files.iter().enumerate();
        all.any(|(n, one)| {
            space.files[n + 1..]
                .iter()
                .any(|other| one_file(other, one))
        })
    };
    if now.spaces.iter().any(twice) {
        again.clear();
    }
    for (what, base, mine, theirs) in again {
        if sorted(meet(base, mine, theirs, added, numbers()).spaces) != sorted(now.clone()) {
            wrong.push(format!("joined once more with {what} it is another one"));
        }
    }
    wrong.extend(back(disk, here, &met));
    wrong
}

fn met_wrongs(base: &Spaces, mine: &Spaces, theirs: &Spaces, met: &Merged) -> Vec<String> {
    let mut wrong = Vec::new();
    let (mut here, mut there, mut now) = (mine.clone(), theirs.clone(), met.spaces.clone());
    for was in &base.spaces {
        let of = |all: &Spaces| all.spaces.iter().find(|space| space.id == was.id).cloned();
        let (Some(ours), Some(new)) = (of(mine), of(theirs)) else {
            continue;
        };
        let (Some(old), Some(own), Some(made)) = (&was.made, &ours.made, &new.made) else {
            continue;
        };
        if made.theirs || made.turn == old.turn {
            continue;
        }
        let put = |all: &mut Spaces, one: Space| {
            for space in all.spaces.iter_mut().filter(|space| space.id == one.id) {
                space.clone_from(&one);
            }
        };
        if own.theirs && done(was, &ours) != Done::Nothing {
            // Both stay whole: the person's where it is, the correction beside it.
            // What was taken out of it there before the correction is where it was taken.
            let mut left = was.clone();
            let others = theirs.spaces.iter().filter(|space| space.id != was.id);
            left.files.retain(|file| {
                let mut others = others.clone().flat_map(|space| &space.files);
                others.all(|one| one.id != file.id)
            });
            left.tidy();
            put(&mut there, left);
            let beside = |space: &Space| {
                space
                    .made
                    .as_ref()
                    .is_some_and(|made| made.beside == Some(was.id))
            };
            let had = |id: u32| {
                base.spaces
                    .iter()
                    .chain(&mine.spaces)
                    .chain(&theirs.spaces)
                    .any(|space| space.id == id)
            };
            let all: Vec<_> = now
                .spaces
                .iter()
                .filter(|space| beside(space) && !had(space.id))
                .cloned()
                .collect();
            now.spaces
                .retain(|space| all.iter().all(|one| one.id != space.id));
            let bare = |space: &Space| {
                let files: Vec<_> = space
                    .files
                    .iter()
                    .map(|file| Kept {
                        id: 0,
                        ..file.clone()
                    })
                    .collect();
                let groups: Vec<_> = space
                    .groups
                    .iter()
                    .map(|group| (group.name.clone(), group.cards.len()))
                    .collect();
                (files, groups)
            };
            match &all[..] {
                [one] if bare(one) == bare(&new) => {
                    let taken = met
                        .spaces
                        .spaces
                        .iter()
                        .filter(|space| space.name == one.name);
                    let ids = |all: &Spaces| -> Vec<u64> {
                        let files = all.spaces.iter().flat_map(|space| &space.files);
                        files.map(|file| file.id).collect()
                    };
                    let had = [base, mine, theirs].map(ids).concat();
                    if one.files.iter().any(|file| had.contains(&file.id)) {
                        wrong.push("the correction has numbers that are another card's".into());
                    }
                    if taken.count() > 1 || !one.name.starts_with(&ours.name) {
                        wrong.push(format!("the correction is named {:?}", one.name));
                    }
                }
                _ => wrong.push(format!(
                    "not one whole correction beside Space {}: {}",
                    was.id,
                    all.len()
                )),
            }
        } else {
            // It was only looked at. What its cards show and how far they were read stays.
            let mut back = was.clone();
            for file in &mut back.files {
                if let Some(seen) = ours.files.iter().find(|one| one.id == file.id) {
                    file.face.clone_from(&seen.face);
                    if new
                        .files
                        .iter()
                        .any(|one| one.id == file.id && one.view == file.view)
                    {
                        file.view = seen.view;
                    }
                }
            }
            put(&mut here, back);
        }
    }
    let came = Came {
        all: &now,
        renumbered: &met.renumbered,
        twins: Some(&met.twins),
    };
    wrong.extend(wrongs(base, &here, &there, &came));
    wrong
}

/// All steps of this window back, and forth again: each takes back what it did, and nothing else.
fn back(disk: &Disk, here: &Window, met: &Merged) -> Vec<String> {
    let mut wrong = Vec::new();
    let named = |one: &Spaces| renamed(one, &met.renumbered, &met.twins);
    let steps: Vec<_> = here
        .steps()
        .iter()
        .map(|(before, after)| [named(before), named(after)])
        .collect();
    let twice = |all: &Spaces| {
        let mut ids: Vec<_> = all
            .spaces
            .iter()
            .flat_map(|space| space.files.iter().map(|file| file.id))
            .collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        ids.len() != count
    };
    if steps.iter().flatten().any(twice) {
        return wrong;
    }
    let mut now = met.spaces.clone();
    let back = steps
        .iter()
        .rev()
        .map(|[before, after]| ("back", after, before));
    let forth = steps.iter().map(|[before, after]| ("forth", before, after));
    for (way, was, goal) in back.chain(forth) {
        let (was, goal) = &asked_for(was, goal, &now);
        let after = step(was, goal, &now, added);
        let renumbered = merge(was, goal, &now).renumbered;
        let came = Came {
            all: &after,
            renumbered: &renumbered,
            twins: None,
        };
        let found = wrongs(was, goal, &now, &came);
        wrong.extend(found.iter().map(|one| format!("a step {way}: {one}")));
        if !wrong.is_empty() {
            return wrong;
        }
        now = after;
    }
    if !steps.is_empty() && !disk.savable(&now) {
        wrong.push("after steps back and forth it can't be saved".into());
    }
    wrong
}

/// The fewest deeds of this game that still go wrong.
fn cut(disk: &Disk, mut game: Game) -> Game {
    let lists: [fn(&mut Game) -> &mut Vec<Deed>; 3] = [
        |game| &mut game.there,
        |game| &mut game.here,
        |game| &mut game.before,
    ];
    loop {
        let mut less = false;
        for list in lists {
            let mut at = 0;
            while at < list(&mut game).len() {
                let mut fewer = game.clone();
                list(&mut fewer).remove(at);
                if play(disk, &fewer).is_empty() {
                    at += 1;
                } else {
                    (game, less) = (fewer, true);
                }
            }
        }
        if !less {
            return game;
        }
    }
}

fn right(disk: &Disk, name: &str, game: Game) {
    if play(disk, &game).is_empty() {
        return;
    }
    let game = cut(disk, game);
    let wrong = play(disk, &game);
    panic!("{name}, cut to the fewest deeds:\n{game:#?}\n{wrong:#?}");
}

fn deed(what: What, on: usize, way: usize) -> Deed {
    Deed { what, on, way }
}

fn game(
    before: &[(What, usize, usize)],
    here: &[(What, usize, usize)],
    there: &[(What, usize, usize)],
) -> Game {
    let deeds = |all: &[(What, usize, usize)]| -> Vec<Deed> {
        let all = all.iter();
        all.map(|(what, on, way)| deed(*what, *on, *way)).collect()
    };
    Game {
        before: deeds(before),
        here: deeds(here),
        there: deeds(there),
    }
}

/// What went wrong until 27 December 2026, found by these games, each with the fewest deeds.
#[test]
fn what_one_window_did_to_a_card_goes_along_to_where_the_other_took_it() {
    use What::*;
    let (one, two) = ([(Put, 0, 0), (Make, 0, 0)], [(Put, 0, 3), (Make, 0, 0)]);
    let pair = [
        (Put, 0, 0),
        (Put, 0, 1),
        (Make, 0, 0),
        (Gather, 0, 0),
        (Line, 0, 0),
    ];
    let sent = [(Send, 0, 1)];
    let group = [(SendGroup, 0, 1)];
    let all = [
        ("read", game(&one, &[(Read, 0, 0)], &sent)),
        ("used", game(&one, &[(Use, 0, 0)], &sent)),
        ("grouped", game(&one, &[(Gather, 0, 0)], &sent)),
        ("named", game(&pair, &[(NameGroup, 0, 0)], &group)),
        ("worded", game(&pair, &[(WordLine, 0, 0)], &group)),
        ("taken apart", game(&pair, &[(Ungroup, 0, 0)], &group)),
        (
            "rubbed",
            game(
                &[(Put, 0, 0), (Draw, 0, 0)],
                &[(Rub, 0, 0)],
                &[(Make, 0, 0), (Send, 0, 1)],
            ),
        ),
        (
            "given, and sent by both",
            game(&one, &[(Give, 0, 2), (Send, 0, 1)], &sent),
        ),
        (
            "given by both",
            game(&one, &[(Give, 0, 2)], &[(Give, 0, 3), (Send, 0, 1)]),
        ),
        // The file kept there was one with the card that stands for another one by now.
        (
            "gone on to another file",
            game(&two, &sent, &[(Put, 1, 3), (Give, 0, 1)]),
        ),
        (
            "given, and kept there where it was sent",
            game(&two, &[(Give, 0, 2)], &[(Send, 0, 1), (Put, 1, 2)]),
        ),
        // One that an assistant put in stays a card of its own.
        (
            "an assistant's",
            game(
                &[(Make, 0, 0), (Add, 1, 0)],
                &[(Send, 0, 0)],
                &[(Put, 0, 0)],
            ),
        ),
        // The card of the file that was kept there went on to a third Space.
        (
            "sent to two Spaces, and kept in one",
            game(
                &[(Put, 0, 0), (Make, 0, 0), (Make, 0, 0)],
                &[(Send, 0, 2), (PutDrawn, 1, 0)],
                &[(Send, 0, 1)],
            ),
        ),
        (
            "given by both, and kept there where it was sent",
            game(
                &one,
                &[(GiveCopied, 0, 1), (Send, 0, 1)],
                &[(Put, 1, 1), (GiveCopied, 0, 2)],
            ),
        ),
        // The correction leaves the group where the person took it.
        (
            "taken back and corrected, and given",
            game(
                &[
                    (Put, 1, 7),
                    (Put, 5, 2),
                    (Gather, 2, 4),
                    (Collect, 0, 1),
                    (Collect, 9, 8),
                    (Put, 3, 11),
                    (SendGroup, 9, 7),
                ],
                &[(Give, 10, 2)],
                &[(Back, 0, 0), (Correct, 0, 2)],
            ),
        ),
        // A step brings back a card whose group, or line, is there with others.
        (
            "back into its group",
            game(
                &[(Put, 0, 0), (Put, 0, 1), (Gather, 0, 1)],
                &[(TakeOut, 0, 0)],
                &[(Join, 1, 0)],
            ),
        ),
        (
            "back to its line",
            game(
                &[
                    (Collect, 0, 0),
                    (SendGroup, 0, 0),
                    (Line, 0, 0),
                    (Put, 1, 3),
                ],
                &[(Remove, 0, 0), (Give, 0, 1)],
                &group,
            ),
        ),
    ];
    let disk = Disk::new();
    let wrong = all.map(|(name, game)| (name, play(&disk, &game)));
    let wrong: Vec<_> = wrong
        .iter()
        .filter(|(_, wrong)| !wrong.is_empty())
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_removed_space_stays_removed_in_whatever_order_the_other_window_lists_it() {
    use What::*;
    let full = [(Put, 0, 0), (Put, 0, 1), (Make, 0, 0), (Gather, 0, 0)];
    let game = game(&full, &[(Order, 0, 0)], &[(Remove, 0, 0)]);
    assert_eq!(play(&Disk::new(), &game), [""; 0]);
}

/// The other window sent the card to where that file was kept as well. Taking back only a name
/// joins no cards.
#[test]
fn a_step_back_leaves_two_cards_of_one_file_as_they_are() {
    use What::*;
    let deeds = |all: &[(What, usize, usize)]| -> Vec<Deed> {
        let all = all.iter();
        all.map(|(what, on, way)| deed(*what, *on, *way)).collect()
    };
    let base = Window::new().plays(1, &deeds(&[(Put, 0, 0), (Make, 0, 0)]));
    let named = base.plays(2, &deeds(&[(Name, 1, 0)]));
    let mut now = named.now().clone();
    let card = now.spaces[0].files.remove(0);
    let other = Kept {
        id: card.id + 1,
        ..card.clone()
    };
    now.spaces[1].files = vec![card, other];
    let after = step(named.now(), base.now(), &now, added);
    assert_eq!(after.spaces[1].files, now.spaces[1].files);
    assert_eq!(after.spaces[1].name, base.now().spaces[1].name);
}

/// What `merge.rs` leaves open, each with few deeds that show it. The games leave out what comes of
/// these and nothing else. Whoever settles one takes it out here and in `holds.rs`, where its name
/// stands.
fn open() -> Vec<(&'static str, Game)> {
    use What::*;
    vec![
        // Two windows of a JustSearch from before gave one number to a new Space: the name of this
        // side's is lost if nothing is in it yet.
        (
            "empty and of one number",
            game(&[], &[(MakeNext, 0, 0)], &[(MakeNext, 0, 0)]),
        ),
        // Taken out and put in again here, drawn on there: two cards of one file.
        (
            "put in again",
            game(
                &[(Put, 0, 1)],
                &[(TakeOut, 0, 0), (Put, 0, 1)],
                &[(Draw, 0, 0)],
            ),
        ),
    ]
}

#[test]
fn what_is_known_to_go_wrong_still_does_and_nothing_else_comes_of_it() {
    let disk = Disk::new();
    for (fault, game) in open() {
        assert_eq!(play(&disk, &game), [""; 0], "{fault}");
        let wrong = asked(fault, || play(&disk, &game));
        assert!(
            !wrong.is_empty(),
            "{fault}: repaired? Then take it out of the list"
        );
    }
}

/// Two Spaces with files, a passage and a mail, tied and drawn on, and one an assistant made.
fn full() -> Vec<Deed> {
    use What::*;
    let all = [
        (Put, 0, 0),
        (Put, 0, 1),
        (Put, 0, 4),
        (Put, 0, 5),
        (Make, 0, 0),
        (Put, 1, 3),
        (Gather, 0, 0),
        (Line, 0, 1),
        (LineToGroup, 2, 0),
        (Draw, 0, 0),
        (DrawGround, 0, 0),
        (Collect, 0, 0),
    ];
    all.map(|(what, on, way)| deed(what, on, way)).to_vec()
}

/// In turn by four at once: `play` says of each whether it was one of its own.
fn by_four(run: impl Fn(&Disk, usize) + Sync) {
    std::thread::scope(|scope| {
        for part in 0..4 {
            let run = &run;
            scope.spawn(move || run(&Disk::new(), part));
        }
    });
}

/// In a fixed order, so that the common pairs never depend on luck: to the same card, there also
/// to another place, to two cards, and to the same mail.
#[test]
fn each_deed_there_leaves_each_deed_here_as_it_is() {
    let aims = [
        ((0, 10), (0, 10)),
        ((0, 10), (0, 2)),
        ((0, 10), (1, 10)),
        ((3, 10), (3, 10)),
    ];
    let base = Window::new().plays(1, &full());
    let does = |deed: Deed| *base.now() != *base.plays(2, &[deed]).now();
    for what in ALL {
        let mut own = aims.iter().map(|((on, way), _)| deed(what, *on, *way));
        assert!(own.any(does), "{what:?} does nothing");
    }
    // Also to a card that goes to a Space made for it, and to one of a Space that is corrected.
    let more = [
        (
            (0, 10),
            vec![deed(What::Make, 0, 0), deed(What::Send, 0, 3)],
        ),
        ((5, 10), vec![deed(What::Correct, 0, 2)]),
    ];
    by_four(|disk, part| {
        let own = ALL.into_iter().skip(part).step_by(4);
        for here in own.filter(|what| !what.assistants()) {
            let pair = |(on, way), there: Vec<Deed>| {
                let here = vec![deed(here, on, way)];
                let (before, does) = (full(), does(here[0]) && there.iter().any(|one| does(*one)));
                let game = Game {
                    before,
                    here,
                    there,
                };
                if does {
                    right(disk, "pair", game);
                }
            };
            for there in ALL {
                // Each game is played the other way round as well.
                let place = |one| ALL.iter().position(|what| *what == one);
                let again = place(there) < place(here);
                for (own, other) in aims {
                    if own != other || !again {
                        pair(own, vec![deed(there, other.0, other.1)]);
                    }
                }
            }
            for (own, there) in more.clone() {
                pair(own, there);
            }
        }
    });
}

fn any(dice: &mut Dice, assistant: bool) -> Deed {
    loop {
        let what = ALL[dice.throw(ALL.len())];
        if assistant || !what.assistants() {
            return deed(what, dice.throw(12), dice.throw(12));
        }
    }
}

/// Up to five deeds on each side, in every third game also by an assistant.
fn dealt(seed: u64) -> Game {
    use What::*;
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ (seed * 7_919 + 1));
    let assistant = dice.throw(3) == 0;
    let mut before = Vec::new();
    for _ in 0..4 + dice.throw(10) {
        let common = [
            Put,
            Put,
            Put,
            Put,
            Make,
            Gather,
            Line,
            LineToGroup,
            Draw,
            Collect,
        ];
        let what = common[dice.throw(common.len())];
        if dice.throw(4) == 0 {
            before.push(any(&mut dice, assistant));
        } else if assistant || what != Collect {
            before.push(deed(what, dice.throw(12), dice.throw(12)));
        }
    }
    let mut side = |assistant| {
        // The person takes back what made a Space theirs, and it is corrected.
        if assistant && dice.throw(3) == 0 {
            return vec![deed(Back, 0, 0), deed(Correct, 0, dice.throw(12))];
        }
        let count = 1 + dice.throw(5);
        (0..count).map(|_| any(&mut dice, assistant)).collect()
    };
    Game {
        before,
        here: side(false),
        there: side(assistant),
    }
}

#[test]
fn whatever_two_did_to_the_same_spaces_nothing_of_it_is_lost_or_there_twice() {
    by_four(|disk, part| {
        for seed in (part as u64..games() * 500).step_by(4) {
            right(disk, &format!("seed {seed}"), dealt(seed));
        }
    });
}
