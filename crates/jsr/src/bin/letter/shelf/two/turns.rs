//! One person who works now in this window and now in that one, and always sees what they did
//! before: in the end everything lies as if one window had done it all. What the window they are
//! not at does, and when it looks, is no work of theirs and changes nothing.
use super::played::{facts, less};
use super::*;

/// The last one lies in a folder that is left out for a while.
const FILES: [&str; 4] = ["a.pdf", "b.pdf", "c.pdf", "Private/p.pdf"];

/// Which cards lie in each Space, and what is on them and between them.
type End = (Vec<Vec<String>>, Vec<String>);

fn there(shelf: &Shelf) -> End {
    (lies(shelf), facts(&shelf.board().whole()))
}

/// The window looks at its files. Those of a folder that is left out are not looked at.
fn looks(shelf: &Shelf, hidden: bool) {
    let mut board = shelf.board();
    let files = board.files.iter();
    let seen = files.filter(|(_, file)| !hidden || !file.kept.path.0.starts_with(b"Private/"));
    let seen: Vec<_> = seen
        .map(|(n, file)| (*n, String::from_utf8_lossy(&file.kept.path.0).into_owned()))
        .collect();
    board.looks.clear();
    for (n, path) in seen {
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let mut found = same(&path);
        found.item = None;
        board.looked(n, turn, found);
    }
}

/// What a person at this window sees: what was saved elsewhere, and the files as they are. A
/// save is what puts away the files of a folder that is left out by now.
fn sees(home: &Home, shelf: &Shelf, hidden: bool) {
    shelf.news(&home.1);
    looks(shelf, hidden);
    assert!(shelf.write(&home.1));
}

/// The card of this file, if it can be worked with.
fn open(shelf: &Shelf, file: usize) -> Option<String> {
    let board = shelf.board();
    let mut files = board.files.iter();
    let found = files.find(|(_, one)| {
        one.space.is_some() && one.state.open() && one.kept.path.0 == FILES[file].as_bytes()
    });
    found.map(|(n, _)| handle(*n))
}

struct World {
    home: Home,
    windows: Vec<Shelf>,
    spaces: Vec<u32>,
}

impl World {
    fn new(name: &str, windows: usize) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let home = Home::new(name)?;
        let first = home.window();
        let name = "Two".to_owned();
        home.act(&first, Action::Add { name });
        let spaces: Vec<_> = first.board().spaces.iter().map(|(id, _)| *id).collect();
        for path in FILES {
            card(&home, &first, path, spaces[0]);
        }
        first.save(&home.1);
        let mut all = vec![first];
        all.resize_with(windows, || home.window());
        all.iter().for_each(|shelf| looks(shelf, false));
        Ok(Self {
            home,
            windows: all,
            spaces,
        })
    }
}

/// What the person does, in which window, and what the other one does by itself meanwhile.
#[derive(Clone, Debug)]
struct Turn {
    does: Does,
    window: usize,
    meanwhile: Vec<Own>,
}

/// Files and Spaces by their place in the list.
#[derive(Clone, Copy, Debug)]
enum Does {
    LeaveOut(bool),
    Group(usize, usize),
    Line(usize, usize),
    Draw(usize),
    Move(usize, usize),
}

#[derive(Clone, Copy, Debug)]
enum Own {
    Hears,
    Looks,
    Saves,
}

fn game(dice: &mut Dice) -> Vec<Turn> {
    let (mut hidden, mut window) = (false, 0);
    let mut turn = |_| {
        let (file, other, space) = (dice.throw(4), dice.throw(4), dice.throw(2));
        let does = match dice.throw(8) {
            0 | 1 => {
                hidden = !hidden;
                Does::LeaveOut(hidden)
            }
            2..=4 => Does::Group(file, other),
            5 => Does::Line(file, other),
            6 => Does::Draw(file),
            _ => Does::Move(file, space),
        };
        // A person stays at a window for a while.
        window = [window, window, 1 - window][dice.throw(3)];
        let meanwhile = 0..dice.throw(4).saturating_sub(1);
        let meanwhile = meanwhile.map(|_| [Own::Hears, Own::Looks, Own::Saves][dice.throw(3)]);
        Turn {
            does,
            window,
            meanwhile: meanwhile.collect(),
        }
    };
    (0..25).map(&mut turn).collect()
}

/// The person's step at this window. One that can't be done here is left.
fn act(world: &World, shelf: &Shelf, does: Does, step: u32) {
    let named_so = |kind: &str| format!("{kind}{step}");
    let action = match does {
        Does::LeaveOut(_) => None,
        Does::Group(one, other) => open(shelf, one)
            .zip(open(shelf, other))
            .map(|(one, other)| named(&[&one, &other], &named_so("group "))),
        Does::Line(one, other) => open(shelf, one)
            .zip(open(shelf, other))
            .map(|(one, other)| line(&one, &other, &named_so("line "))),
        Does::Draw(file) => open(shelf, file).map(|card| Action::Draw {
            card: Some(card),
            space: world.spaces[0],
            turn: 1,
            more: false,
            gone: vec![],
            put: vec![super::super::drawn::tests::stroke(
                u64::from(step) + 1,
                Some(1),
            )],
        }),
        Does::Move(file, space) => open(shelf, file).map(|handle| Action::Keep {
            handle,
            space: world.spaces[space],
            spot: SPOT,
        }),
    };
    // What one world refuses, as cards of two Spaces in one group, the other one does too.
    let out: Out = Arc::new(|_| ());
    if let Some(action) = action {
        shelf.act(action, chosen(&world.home.1), |_| Err(GONE.into()), &out);
    }
}

/// What lies there in the end in one window's world, and in both windows of the other.
fn play(turns: &[Turn]) -> std::result::Result<[End; 3], Box<dyn std::error::Error>> {
    let one = World::new("one", 1)?;
    let two = World::new("turns", 2)?;
    let mut hidden = false;
    for (step, turn) in turns.iter().enumerate() {
        let turned = matches!(turn.does, Does::LeaveOut(leave_out) if leave_out != hidden);
        hidden ^= turned;
        for (world, at) in [(&one, 0), (&two, turn.window)] {
            if turned {
                // Every window hears within seconds what was saved: before anybody gets there.
                world.windows.iter().for_each(|s| s.news(&world.home.1));
                world.home.private(hidden)?;
            }
            let shelf = &world.windows[at];
            sees(&world.home, shelf, hidden);
            act(world, shelf, turn.does, u32::try_from(step)?);
            assert!(shelf.write(&world.home.1), "step {step} of {turns:?}");
        }
        let other = &two.windows[1 - turn.window];
        for own in &turn.meanwhile {
            match own {
                Own::Hears => other.news(&two.home.1),
                // A look is due only once it heard that a folder is chosen again.
                Own::Looks => {
                    other.news(&two.home.1);
                    looks(other, hidden);
                }
                // Nobody works there, so it saves by itself only what it found by looking.
                Own::Saves => sees(&two.home, other, hidden),
            }
        }
    }
    for world in [&one, &two] {
        if hidden {
            world.home.private(false)?;
        }
        for shelf in world.windows.iter().chain(&world.windows) {
            sees(&world.home, shelf, false);
        }
        for shelf in &world.windows {
            shelf.news(&world.home.1);
        }
    }
    Ok([&one.windows[0], &two.windows[0], &two.windows[1]].map(there))
}

/// Whether both windows ended as the one did.
/// Known and open: a heading goes that only cards of a folder left out still have, when the last
/// other card is taken from it in the window that didn't make it.
fn alike(turns: &[Turn]) -> std::result::Result<bool, Box<dyn std::error::Error>> {
    let [one, first, second] = play(turns)?;
    let lost = less(&one.1, &first.1);
    let known = lost.iter().all(|fact| {
        let heading = fact.split_once(" in group ").map(|(_, heading)| heading);
        heading.is_some_and(|heading| {
            let mut all = one.1.iter();
            all.all(|one| {
                one.starts_with("Private/") || !one.ends_with(&format!(" in group {heading}"))
            })
        })
    });
    Ok(first == second && one.0 == first.0 && less(&first.1, &one.1).is_empty() && known)
}

/// The same with every turn left out that it doesn't need to go wrong.
fn shorter(mut turns: Vec<Turn>) -> std::result::Result<Vec<Turn>, Box<dyn std::error::Error>> {
    let mut at = turns.len();
    while at > 0 {
        at -= 1;
        let mut less = turns.clone();
        less.remove(at);
        if !alike(&less)? {
            turns = less;
            continue;
        }
        let mut less = turns.clone();
        while less[at].meanwhile.pop().is_some() {
            if !alike(&less)? {
                turns.clone_from(&less);
            }
        }
    }
    Ok(turns)
}

#[test]
fn whatever_is_done_now_here_and_now_there_is_as_if_one_window_had_done_it() -> Done {
    // The first of these found a card back in the group it had been taken from.
    for seed in 3..3 + games() * 5 {
        let turns = game(&mut Dice(0x9E37_79B9_7F4A_7C15 ^ seed));
        if !alike(&turns)? {
            let turns = shorter(turns)?;
            let [one, first, second] = play(&turns)?;
            assert_eq!([&first, &second], [&one; 2], "seed {seed}: {turns:#?}");
        }
    }
    Ok(())
}
