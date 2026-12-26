//! The faults that were found in the Space, played again and gone on with at random.
//!
//! Each case below once lost something. It is played as it was reported, and then many times cut
//! off somewhere and gone on with other steps: a repair that only fits the reported steps shows
//! here. Every game runs in two worlds side by side, with an assistant that puts files in and
//! without one, and a list is kept of what the person made. So nobody has to know beforehand
//! what may go wrong.
//!
//! A new fault of the Space gets its steps into `cases` before it is repaired. After the repair,
//! and after any change to merging or steps, play more: `JSR_GAMES=40` takes about a minute. The
//! few games of an ordinary run miss what goes wrong in one of a thousand.
//!
//! Known and open: with 150 games one still fails. An assistant adds a file, the person puts the
//! same one in and groups it in a window that has not looked yet, then answers Keep in the other
//! one: the file is no longer in the group.
use super::*;
use std::collections::BTreeSet;

/// What can happen, with the window it happens in and the file it is done to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Put(usize, usize),
    Out(usize, usize),
    Move(usize, usize),
    /// To `own.pdf`, as `Group`.
    Line(usize, usize),
    Group(usize, usize),
    Draw(usize, usize),
    Undo(usize),
    Redo(usize),
    /// All steps back, and as many forth.
    Back(usize),
    Forth(usize),
    Save(usize),
    Look(usize),
    Restart(usize),
    /// An assistant puts in this file, or this one and another.
    Adds(usize),
    AddsTwo(usize),
    /// The person's answers to that.
    Keep(usize),
    TakeBack(usize),
}
use Step::*;

const FILES: [&str; 3] = ["x.pdf", "own.pdf", "y.pdf"];
/// The file a case is about, the one that always lies there, and another.
const X: usize = 0;
const OWN: usize = 1;
const Y: usize = 2;

fn cases() -> Vec<(&'static str, Vec<Step>)> {
    let taken_out = [Put(0, X), Save(0), Out(0, X), Save(0)];
    let from = |more: &[Step]| [&taken_out[..], more].concat();
    vec![
        (
            "taking back what was added takes the person's card that came back",
            vec![
                Put(0, X),
                Group(0, X),
                Draw(0, X),
                Save(0),
                Out(0, X),
                Save(0),
                AddsTwo(X),
                Look(0),
                Undo(0),
                Save(0),
                TakeBack(0),
            ],
        ),
        (
            "taking back what was added takes a card put in at the same time",
            vec![Put(0, X), AddsTwo(X), Save(0), Look(0), TakeBack(0)],
        ),
        (
            "all back and forth loses the card an assistant put in, and its group",
            from(&[
                AddsTwo(X),
                Look(0),
                Move(0, X),
                Group(0, X),
                Back(0),
                Forth(0),
            ]),
        ),
        (
            "a line made in a window that has not looked yet is lost",
            vec![
                Put(0, X),
                Save(0),
                Look(1),
                Out(0, X),
                Save(0),
                AddsTwo(X),
                Look(1),
                Undo(0),
                Save(0),
                Line(1, X),
                Save(1),
                Look(0),
            ],
        ),
        (
            "all back and forth loses a line after the same file was added twice",
            vec![
                Adds(X),
                Look(0),
                Line(0, X),
                Out(0, X),
                Save(0),
                Adds(X),
                Look(0),
                Line(0, X),
                Back(0),
                Forth(0),
            ],
        ),
        (
            "steps forth miss the person's card after an assistant put the file in",
            vec![
                Put(0, X),
                Line(0, X),
                Undo(0),
                Undo(0),
                Save(0),
                Adds(X),
                Look(0),
                Redo(0),
                Redo(0),
                Save(0),
            ],
        ),
        (
            "two back and one forth lose a line in the same way",
            vec![
                Put(0, X),
                Line(0, X),
                Save(0),
                Out(0, X),
                Save(0),
                Adds(X),
                Look(0),
                Undo(0),
                Undo(0),
                Redo(0),
                Save(0),
            ],
        ),
        (
            "a window that has not looked yet takes back the person's card as well",
            vec![
                Put(0, X),
                Save(0),
                Look(1),
                Out(0, X),
                Save(0),
                Look(1),
                AddsTwo(X),
                Look(1),
                Undo(0),
                Save(0),
                TakeBack(1),
            ],
        ),
    ]
}

/// Any step, whatever the case is about.
fn any(dice: &mut Dice, windows: usize) -> Step {
    let w = dice.throw(windows);
    let f = if dice.throw(4) == 0 { Y } else { X };
    let all = [
        Put(w, f),
        Out(w, f),
        Out(w, f),
        Move(w, f),
        Line(w, f),
        Group(w, f),
        Draw(w, f),
        Undo(w),
        Undo(w),
        Redo(w),
        Back(w),
        Forth(w),
        Save(w),
        Save(w),
        Look(w),
        Look(w),
        Restart(w),
        Adds(f),
        AddsTwo(f),
        Keep(w),
        TakeBack(w),
    ];
    all[dice.throw(all.len())]
}

/// The person's two windows, with an assistant or without.
struct World {
    home: Home,
    windows: [Shelf; 2],
    assistant: bool,
    numbers: u64,
    /// The cards an assistant put in.
    added: HashSet<u64>,
    kept: bool,
    /// How many steps `Back` went, for `Forth`.
    forth: [usize; 2],
}

#[cfg(test)]
impl World {
    fn new(name: &str, assistant: bool) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        // Nothing here is about the disk, and waiting for it takes most of the time.
        let memory = std::path::Path::new("/dev/shm");
        let temp = std::env::temp_dir();
        let temp = if memory.is_dir() { memory } else { &temp };
        let root = temp.join(format!("letter-{name}-{assistant}-{}", std::process::id()));
        let docs = root.join("Docs");
        std::fs::create_dir_all(&docs)?;
        let places = jsr_sys::Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("models"),
            run: root.join("run"),
        };
        let home = Home(root, places, docs);
        home.edit(jsr_settings::Edit::Add(home.2.clone()))?;
        let first = home.window();
        card(&home, &first, FILES[OWN], 1);
        assert!(first.write(&home.1));
        let windows = [home.window(), home.window()];
        windows.iter().for_each(looks);
        Ok(Self {
            home,
            windows,
            assistant,
            numbers: 1_000_003,
            added: HashSet::new(),
            kept: false,
            forth: [0, 0],
        })
    }

    /// Whether it was done.
    fn act(&self, w: usize, action: Action) -> bool {
        let done = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let told = done.clone();
        let out: super::Out = Arc::new(move |answer| {
            if !answer["refused"].is_null() {
                told.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let back = matches!(action, Action::Undo | Action::Redo);
        let choice = back.then(|| chosen(&self.home.1)).flatten();
        self.windows[w].act(action, choice, |_| Err(GONE.into()), &out);
        done.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn save(&self, w: usize) {
        assert!(self.windows[w].write(&self.home.1));
    }

    fn look(&self, w: usize) {
        self.windows[w].news(&self.home.1);
        looks(&self.windows[w]);
    }

    fn settle(&self) {
        for w in [0, 1, 0, 1, 0, 1] {
            self.look(w);
            self.save(w);
        }
    }

    /// The card the person takes for this file: their own, where both lie there.
    fn find(&self, w: usize, file: usize) -> Option<String> {
        let board = self.windows[w].board();
        let here = board
            .files
            .iter()
            .filter(|(_, one)| one.space.is_some() && one.kept.path.0 == FILES[file].as_bytes());
        here.min_by_key(|(n, one)| (self.added.contains(&one.kept.id), **n))
            .map(|(n, _)| handle(*n))
    }

    fn put(&self, w: usize, file: usize, x: i32) {
        let kept = kept_at(&self.home.2.to_string_lossy(), FILES[file]);
        let mut board = self.windows[w].board();
        let n = board.add(Kept { id: 0, ..kept }, None);
        if let Some(file) = board.files.get_mut(&n) {
            file.state = State::Same;
        }
        drop(board);
        let spot = Spot { x, y: 50, ..SPOT };
        let handle = handle(n);
        self.act(
            w,
            Action::Keep {
                handle,
                space: 1,
                spot,
            },
        );
    }

    fn saved(&self) -> Spaces {
        match spaces::read(&self.home.1) {
            Ok(Found::Saved { spaces, .. }) => spaces,
            _ => Spaces::default(),
        }
    }

    fn adds(&mut self, files: &[usize]) -> Done {
        if self.assistant {
            let ids = |all: &Spaces| -> HashSet<u64> {
                let files = all.spaces.iter().flat_map(|space| &space.files);
                files.map(|file| file.id).collect()
            };
            let before = ids(&self.saved());
            self.numbers += 1000;
            let paths: Vec<_> = files.iter().map(|file| FILES[*file]).collect();
            adds(&self.home, self.numbers, &paths)?;
            self.added.extend(ids(&self.saved()).difference(&before));
        }
        Ok(())
    }

    /// Whether anything was there to be taken back.
    fn take_back(&self, w: usize) -> bool {
        let told = self.windows[w].board().listing()["added"].clone();
        let told = told.as_array().into_iter().flatten();
        let cards = told.flat_map(|one| one["cards"].as_array().cloned().unwrap_or_default());
        let actions: Vec<_> = cards
            .filter_map(|card| Some(card.as_str()?.to_owned()))
            .map(|handle| Action::TakeOut { handle })
            .collect();
        !actions.is_empty() && self.act(w, Action::Many { actions })
    }

    fn keep(&mut self, w: usize) -> Done {
        let told: Vec<_> = self.windows[w].board().added.iter().map(|n| n.id).collect();
        for id in &told {
            self.act(w, Action::Heard { id: *id });
        }
        self.kept |= !told.is_empty();
        Ok(spaces::heard(&self.home.1, &told)?)
    }

    fn steps(&self, w: usize, action: fn() -> Action) -> usize {
        (0..60).take_while(|_| self.act(w, action())).count()
    }

    fn shown(&self, w: usize) -> Vec<String> {
        facts(&self.windows[w].board().whole())
    }
}

/// All that lies in the Spaces, by the names of the files.
pub(super) fn facts(all: &Spaces) -> Vec<String> {
    let mut facts = Vec::new();
    for space in &all.spaces {
        let name = |id: u64| {
            let file = space.files.iter().find(|file| file.id == id);
            file.map_or_else(String::new, |file| {
                String::from_utf8_lossy(&file.path.0).into_owned()
            })
        };
        for file in &space.files {
            facts.push(format!("card {}", name(file.id)));
            let drawn = file.drawn.iter();
            facts.extend(drawn.map(|one| format!("{} on {}", one.text, name(file.id))));
        }
        let links = space.links.iter();
        facts.extend(links.map(|one| format!("{} {}-{}", one.word, name(one.from), name(one.to))));
        // The assistant's own heading is no work of the person's.
        for group in space.groups.iter().filter(|one| one.name != "Added") {
            let cards = group.cards.iter();
            facts.extend(cards.map(|card| format!("{} in {}", name(*card), group.name)));
        }
    }
    facts.sort();
    facts
}

/// What the first has and the second lacks, each as often as it is there.
pub(super) fn less(all: &[String], other: &[String]) -> Vec<String> {
    let mut other = other.to_vec();
    let lacks = |one: &&String| match other.iter().position(|there| there == *one) {
        Some(at) => {
            other.remove(at);
            false
        }
        None => true,
    };
    all.iter().filter(lacks).cloned().collect()
}

/// What the person made and nobody took away.
struct Made {
    fact: String,
    files: [usize; 2],
    window: usize,
    group: bool,
}

/// What a window did to files that the other one can't know yet. What is done to them there
/// meanwhile can go.
#[derive(Default)]
struct Unseen {
    unsaved: [Vec<usize>; 2],
    open: [Vec<usize>; 2],
}

impl Unseen {
    fn takes_out(&mut self, w: usize, file: usize) {
        self.unsaved[w].push(file);
        self.open[1 - w].push(file);
    }

    fn looks(&mut self, w: usize) {
        let unsaved = &self.unsaved[1 - w];
        self.open[w].retain(|file| unsaved.contains(file));
    }
}

/// What is wrong in the end; nothing if all the person made is there.
/// `round`: all steps of a window that worked alone go back and forth at last. Else what was added
/// is taken back, and what lies there then is what lies there without an assistant.
fn play(
    name: &str,
    steps: &[Step],
    round: bool,
) -> std::result::Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut wrong = Vec::new();
    let mut with = World::new(name, true)?;
    let mut without = World::new(name, false)?;
    // The person sees the same in both worlds and so does the same.
    let mut alike = true;
    let mut taken_back = false;
    let mut made: Vec<Made> = Vec::new();
    let mut unseen = Unseen::default();
    // A card is in one group: of two windows that both grouped it unseen, one has its way.
    let mut grouped = Unseen::default();
    let mut before: [Option<Vec<String>>; 2] = [None, None];
    let mut worked = BTreeSet::new();
    for (at, step) in steps.iter().enumerate() {
        match *step {
            Adds(file) => with.adds(&[file])?,
            AddsTwo(file) => with.adds(&[file, if file == X { Y } else { X }])?,
            Save(w) => {
                with.save(w);
                without.save(w);
                unseen.unsaved[w].clear();
                grouped.unsaved[w].clear();
            }
            Look(w) => {
                with.look(w);
                without.look(w);
                unseen.looks(w);
                grouped.looks(w);
            }
            Keep(w) => with.keep(w)?,
            Restart(w) => {
                for world in [&mut with, &mut without] {
                    world.save(w);
                    world.windows[w] = world.home.window();
                    looks(&world.windows[w]);
                    world.forth[w] = 0;
                }
                unseen.unsaved[w].clear();
                grouped.unsaved[w].clear();
                unseen.looks(w);
                grouped.looks(w);
                before = [None, None];
            }
            TakeBack(w) => {
                before = [None, None];
                with.forth[w] = 0;
                without.forth[w] = 0;
                if with.take_back(w) {
                    // Work on the assistant's card goes with it.
                    taken_back = true;
                    made.clear();
                    unseen.takes_out(w, X);
                    unseen.takes_out(w, Y);
                }
            }
            Undo(w) | Redo(w) | Back(w) | Forth(w) => {
                worked.insert(w);
                // Taking back is a step in one of the worlds only.
                alike &= !taken_back;
                let shown = with.shown(w);
                match *step {
                    Back(_) => {
                        before[w].get_or_insert_with(|| shown.clone());
                    }
                    Forth(_) => {}
                    _ => before = [None, None],
                }
                for world in [&mut with, &mut without] {
                    match *step {
                        Undo(_) => _ = world.act(w, Action::Undo),
                        Redo(_) => _ = world.act(w, Action::Redo),
                        Back(_) => world.forth[w] += world.steps(w, || Action::Undo),
                        _ => {
                            for _ in 0..std::mem::take(&mut world.forth[w]) {
                                world.act(w, Action::Redo);
                            }
                        }
                    }
                }
                if let (Forth(_), Some(was), None) = (step, &before[w], &before[1 - w]) {
                    let gone = less(was, &with.shown(w));
                    wrong.extend(gone.iter().map(|one| format!("back and forth: {one}")));
                } else {
                    // What a step back takes away is not asked for.
                    for file in [X, OWN, Y] {
                        grouped.takes_out(w, file);
                    }
                    made.retain(|one| one.window != w);
                    let gone = less(&shown, &with.shown(w));
                    for file in [X, OWN, Y] {
                        if gone.contains(&format!("card {}", FILES[file])) {
                            made.retain(|one| !one.files.contains(&file));
                            unseen.takes_out(w, file);
                        }
                    }
                }
            }
            Put(w, file) => {
                worked.insert(w);
                before = [None, None];
                with.forth[w] = 0;
                without.forth[w] = 0;
                // Nobody puts in what they see lying there.
                match (with.find(w, file), without.find(w, file)) {
                    (None, None) => {
                        let x = 300 + 400 * i32::try_from(at)?;
                        with.put(w, file, x);
                        without.put(w, file, x);
                    }
                    (Some(_), Some(_)) => {}
                    _ => alike = false,
                }
            }
            Out(w, file) | Move(w, file) | Line(w, file) | Group(w, file) | Draw(w, file) => {
                worked.insert(w);
                before = [None, None];
                with.forth[w] = 0;
                without.forth[w] = 0;
                looks(&with.windows[w]);
                looks(&without.windows[w]);
                let word = match step {
                    Line(..) => format!("line{at}"),
                    Group(..) => format!("group{at}"),
                    _ => format!("note{at}"),
                };
                let act = |world: &World, handle: &str| -> std::result::Result<bool, _> {
                    let own = world.find(w, OWN).unwrap_or_default();
                    let handle = handle.to_owned();
                    let action = match step {
                        Out(..) => Action::TakeOut { handle },
                        Move(..) => Action::Spot {
                            handle,
                            spot: Spot {
                                x: -700 - i32::try_from(at).unwrap_or(0),
                                y: -700,
                                ..SPOT
                            },
                        },
                        Line(..) => line(&handle, &own, &word),
                        Group(..) => named(&[&handle, &own], &word),
                        _ => Action::Draw {
                            card: Some(handle),
                            space: 1,
                            turn: 1,
                            more: false,
                            gone: vec![],
                            put: vec![serde_json::from_value(json!({
                                "id": 1000 + at, "kind": "text", "page": 1, "at": [100, 100],
                                "ink": 0, "wide": 200, "text": word,
                            }))?],
                        },
                    };
                    Ok::<_, serde_json::Error>(world.act(w, action))
                };
                let (here, there) = (with.find(w, file), without.find(w, file));
                if alike && here.is_none() && there.is_some() {
                    wrong.push(format!("step {at}: no card {}", FILES[file]));
                }
                alike &= here.is_some() == there.is_some();
                let done = here.is_some_and(|card| act(&with, &card).unwrap_or(false));
                if let Some(card) = there {
                    act(&without, &card)?;
                }
                if matches!(step, Out(..)) {
                    made.retain(|one| !one.files.contains(&file));
                    unseen.takes_out(w, file);
                }
                let known = [file, OWN].iter().all(|one| !unseen.open[w].contains(one));
                let name = FILES[file];
                let (fact, files) = match step {
                    Line(..) => (format!("{word} {name}-{}", FILES[OWN]), [file, OWN]),
                    Group(..) => (format!("{name} in {word}"), [file, OWN]),
                    Draw(..) => (format!("{word} on {name}"), [file, file]),
                    _ => continue,
                };
                let group = matches!(step, Group(..));
                let known =
                    known && !(group && files.iter().any(|one| grouped.open[w].contains(one)));
                if group {
                    for file in files {
                        grouped.takes_out(w, file);
                    }
                }
                // A card is in one group at a time; own.pdf goes along into the new one.
                made.retain(|one| !(done && group && one.group));
                if done && known {
                    made.push(Made {
                        fact,
                        files,
                        window: w,
                        group,
                    });
                }
            }
        }
    }
    with.settle();
    without.settle();
    let end = facts(&with.saved());
    // Between two cards there is one line: of two that both windows drew, either stays.
    let tie = |fact: &str| Some(fact.strip_prefix("line")?.split_once(' ')?.1.to_owned());
    let lost = made.iter().filter(|one| {
        let another = |fact: &String| tie(fact).is_some() && tie(fact) == tie(&one.fact);
        !end.contains(&one.fact) && !end.iter().any(another)
    });
    wrong.extend(lost.map(|one| format!("made and gone: {}", one.fact)));
    if round && worked.len() == 1 {
        let w = usize::from(worked.contains(&1));
        let end = with.shown(w);
        for _ in 0..2 {
            let many = with.steps(w, || Action::Undo);
            for _ in 0..many {
                with.act(w, Action::Redo);
            }
        }
        let now = with.shown(w);
        for (what, one, other) in [("lost", &end, &now), ("too much", &now, &end)] {
            let differs = less(one, other);
            wrong.extend(
                differs
                    .iter()
                    .map(|one| format!("all back and forth, {what}: {one}")),
            );
        }
    }
    if !round && alike {
        with.take_back(steps.len() % 2);
        with.settle();
        let (here, there) = (facts(&with.saved()), facts(&without.saved()));
        let lost = less(&there, &here);
        wrong.extend(
            lost.iter()
                .map(|one| format!("only without an assistant: {one}")),
        );
        // What the person said yes to stays.
        if !with.kept {
            let more = less(&here, &there);
            wrong.extend(
                more.iter()
                    .map(|one| format!("left of what was added: {one}")),
            );
        }
    }
    Ok(wrong)
}

fn right(name: &str, case: &str, steps: &[Step]) {
    for round in [false, true] {
        let wrong = play(name, steps, round).unwrap_or_else(|error| vec![error.to_string()]);
        assert!(
            wrong.is_empty(),
            "{case}
{steps:?}
{wrong:#?}"
        );
    }
}

#[test]
fn what_was_once_lost_in_the_space_is_there() {
    for (n, (case, steps)) in cases().iter().enumerate() {
        right(&format!("case{n}"), case, steps);
    }
}

#[test]
fn whatever_else_is_done_in_such_a_case_nothing_the_person_made_is_lost() {
    std::thread::scope(|threads| {
        for (n, (case, steps)) in cases().into_iter().enumerate() {
            threads.spawn(move || {
                for game in 0..games() * 25 {
                    let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ (game * 7_919 + n as u64 + 1));
                    let mut steps = steps[..=dice.throw(steps.len())].to_vec();
                    let windows = 1 + usize::from(dice.throw(3) == 0);
                    for _ in 0..=dice.throw(8) {
                        steps.push(any(&mut dice, windows));
                    }
                    right(&format!("on{n}-{game}"), case, &steps);
                }
            });
        }
    });
}
