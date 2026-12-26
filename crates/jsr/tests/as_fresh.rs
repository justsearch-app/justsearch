//! However an index came to be, it answers like a fresh one of the same files.
//!
//! Files are written, changed, moved and deleted at random, the chosen folders made wider and
//! narrower, one folder goes away and comes back like a drive, and a run is killed. After every
//! run that ended, the same questions go to an index that was made of the same files at once.
//! So nobody has to know beforehand what may go wrong. After a change to what an index keeps or
//! how it is searched play more: `JSR_GAMES=100` takes about a minute.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use jsr_api::{Request, SearchIndex, SearchSession};
use personal_support::{Home, lines, name, success};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::{BufRead, BufReader, Write as _},
    path::Path,
    process::Stdio,
};

/// Words that are one word in other spellings, or one inside the other.
const WORDS: [&[&str]; 4] = [
    &["Frühstück", "Fruehstueck", "Fruehstueckstisch"],
    &["Markt", "Märkte", "Maerkte"],
    &["Straße", "Strasse", "Strassenbahn"],
    &["note", "notes", "not", "willow"],
];
const QUESTIONS: [&str; 11] = [
    "Fruehstueck",
    "Frühstück",
    "Markt",
    "Maerkte",
    "Märkte",
    "note",
    "notes",
    "Strasse",
    "Straße",
    "\"note willow\"",
    "willow Markt",
];
/// The first folder is the one that goes away. All stand in `outer`.
const FOLDERS: [&str; 2] = ["C", "C2"];
const FILES: usize = 4;
/// What the person can choose, as the names below the home: each folder, and both at once.
const CHOICES: [&str; 3] = ["outer/C", "outer/C2", "outer"];
const OUTER: usize = 2;

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Write(usize, usize, String),
    Delete(usize, usize),
    /// From one name to another one, in the same folder or the other.
    Move([usize; 2], [usize; 2]),
    /// One of `CHOICES` is chosen or not any more.
    Choose(usize, bool),
    /// The first folder, a drive, goes away. An empty folder can stay in its place.
    Leaves(bool),
    Returns,
    Run,
    /// A run is killed after it has saved something.
    Killed,
}

struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % sides as u64).unwrap()
    }
}

/// How often it is played; more of it by hand.
fn games() -> u64 {
    let more = std::env::var("JSR_GAMES").ok();
    more.and_then(|n| n.parse().ok()).unwrap_or(4)
}

fn text(dice: &mut Dice, words: &[&str]) -> String {
    let words = (0..1 + dice.throw(3)).map(|_| words[dice.throw(words.len())]);
    words.collect::<Vec<_>>().join(" ")
}

fn game(dice: &mut Dice, drive: bool) -> Vec<Step> {
    // Few words in each game, so that they meet more often.
    let words = [(); 2].map(|()| WORDS[dice.throw(WORDS.len())]).concat();
    // A folder is chosen first; one around it can be chosen later.
    let mut steps = vec![Step::Choose([0, 0, 1, OUTER][dice.throw(4)], true)];
    for folder in 0..2 {
        for file in 0..2 {
            steps.push(Step::Write(folder, file, text(dice, &words)));
        }
    }
    steps.push(Step::Run);
    let mut away = false;
    for _ in 0..16 {
        let (folder, file) = (dice.throw(2), dice.throw(FILES));
        steps.push(match dice.throw(12) {
            0..=2 => Step::Write(folder, file, text(dice, &words)),
            3 | 4 => Step::Delete(folder, file),
            5 => Step::Move([folder, file], [dice.throw(2), dice.throw(FILES)]),
            6 | 7 => Step::Choose([0, 1, OUTER, OUTER][dice.throw(4)], dice.throw(2) == 0),
            8 | 9 if drive => {
                away = !away;
                match away {
                    true => Step::Leaves(dice.throw(2) == 0),
                    false => Step::Returns,
                }
            }
            10 => Step::Killed,
            _ => Step::Run,
        });
    }
    steps.push(Step::Run);
    steps
}

/// What both ways of asking say, with the files by the names they have below `outer`.
fn answers(home: &Home) -> Vec<String> {
    let args = ["search", "mine", "-", "--words", "--all", "--json"];
    let mut child = home
        .command(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{}", QUESTIONS.join("\n")).unwrap();
    let found = lines(&success(child.wait_with_output().unwrap(), &args));
    let outer = home.root.join("outer");
    let place = |one: &Value| {
        let path = Path::new(one["folder"].as_str().unwrap()).join(one["path"].as_str().unwrap());
        path.strip_prefix(&outer).unwrap().display().to_string()
    };
    // Which of several equal files speaks for them can depend on which one is there now.
    let of = |hit: &Value| {
        let copies = hit["copies"].as_array().into_iter().flatten();
        let mut all: Vec<_> = copies.map(place).collect();
        let one = &hit["representative"];
        all.push(place(if one.is_null() { hit } else { one }));
        all.sort();
        format!("{} {}", all.join("="), hit["score"])
    };
    let mut told = Vec::new();
    for (question, result) in QUESTIONS.iter().zip(found) {
        let mut hits: Vec<_> = result["hits"].as_array().unwrap().iter().map(of).collect();
        hits.sort();
        told.push(format!("{question}: {hits:?}"));
    }
    let index = SearchIndex::open(&home.index()).unwrap();
    let discovery = index.discovery();
    for question in QUESTIONS {
        // As it is typed, and with a space after it, which ends the word.
        // Not compared: whether other spellings were looked for. That is still true after a file
        // that alone held a longer word is deleted.
        for question in [question.to_owned(), format!("{question} ")] {
            let request = Request::new(&question);
            let page = discovery.typing(&request, &mut SearchSession::default(), false);
            let page = page.unwrap();
            told.push(format!("typed {question:?}: {} files", page.word_matches));
        }
    }
    told
}

fn path(outer: &Path, [folder, file]: [usize; 2]) -> std::path::PathBuf {
    outer.join(FOLDERS[folder]).join(format!("{file}.txt"))
}

/// Files that nothing happens to. Beside them what one deleted file held stays in the index.
fn others(outer: &Path) {
    for n in 0..6 {
        fs::write(outer.join(format!("C2/tulip-{n}.txt")), "tulip").unwrap();
    }
}

/// What an index made at once of these files says.
fn fresh(files: &BTreeMap<[usize; 2], String>, chosen: &[usize]) -> Vec<String> {
    let home = Home::new();
    let outer = home.folder("outer");
    for folder in FOLDERS {
        fs::create_dir(outer.join(folder)).unwrap();
    }
    others(&outer);
    for (at, text) in files {
        fs::write(path(&outer, *at), text).unwrap();
    }
    for choice in chosen {
        home.ok(&["folders", "add", name(&home.root.join(CHOICES[*choice]))]);
    }
    home.ok(&["run", "--light"]);
    answers(&home)
}

/// Where the first folder is a drive of its own. Only the build for planted faults reads this.
fn mounts(home: &Home, drive: bool) {
    let mut table = "1 0 8:1 / / rw - ext4 /dev/test rw\n".to_owned();
    if drive {
        let place = home.root.join(CHOICES[0]);
        writeln!(table, "2 1 0:80 / {} rw - tmpfs tmpfs rw", place.display()).unwrap();
    }
    fs::write(home.root.join("mounts"), table).unwrap();
}

fn run(home: &Home) {
    let args = ["run", "--light"];
    let mut command = home.command(&args);
    command.env("JSR_TEST_MOUNTINFO", home.root.join("mounts"));
    success(command.output().unwrap(), &args);
}

/// What is wrong first, if anything is.
fn play(steps: &[Step]) -> Option<String> {
    let home = Home::new();
    let outer = home.folder("outer");
    for folder in FOLDERS {
        fs::create_dir(outer.join(folder)).unwrap();
    }
    others(&outer);
    let drive = outer.join(FOLDERS[0]);
    let put_away = home.root.join("away");
    let mut files = BTreeMap::new();
    let mut chosen = Vec::new();
    let (mut away, mut known) = (false, true);
    mounts(&home, true);
    if !matches!(steps[0], Step::Choose(..)) {
        chosen.push(OUTER);
        home.ok(&["folders", "add", name(&outer)]);
    }
    for (n, step) in steps.iter().enumerate() {
        // What is on the drive nobody changes while it is away.
        let gone = |folder: usize| away && folder == 0;
        match step {
            Step::Write(folder, file, text) if !gone(*folder) => {
                fs::write(path(&outer, [*folder, *file]), text).unwrap();
                files.insert([*folder, *file], text.clone());
            }
            Step::Delete(folder, file) if !gone(*folder) => {
                if files.remove(&[*folder, *file]).is_some() {
                    fs::remove_file(path(&outer, [*folder, *file])).unwrap();
                }
            }
            Step::Move(from, to) if from != to && !gone(from[0]) && !gone(to[0]) => {
                if let Some(text) = files.remove(from) {
                    fs::rename(path(&outer, *from), path(&outer, *to)).unwrap();
                    files.insert(*to, text);
                }
            }
            Step::Choose(choice, true) if !chosen.contains(choice) => {
                let folder = home.root.join(CHOICES[*choice]);
                // One that can't be reached, or stands in a chosen one, may be refused.
                if home
                    .jsr(&["folders", "add", name(&folder)])
                    .status
                    .success()
                {
                    chosen.push(*choice);
                    chosen.sort_unstable();
                }
            }
            Step::Choose(choice, false) if chosen.contains(choice) && chosen.len() > 1 => {
                let folder = home.root.join(CHOICES[*choice]);
                home.ok(&["folders", "remove", name(&folder)]);
                chosen.retain(|one| one != choice);
            }
            Step::Leaves(empty) if !away => {
                // It is known as it was when it left.
                run(&home);
                known = chosen != [1];
                fs::rename(&drive, &put_away).unwrap();
                if *empty {
                    fs::create_dir(&drive).unwrap();
                }
                away = true;
                mounts(&home, false);
            }
            Step::Returns if away => {
                let _ = fs::remove_dir(&drive);
                fs::rename(&put_away, &drive).unwrap();
                away = false;
                mounts(&home, true);
            }
            Step::Run => {
                run(&home);
                // What is not chosen any more is forgotten by then.
                known &= chosen != [1];
                let mut there = files.clone();
                there.retain(|at, _| at[0] == 1 || !away || known);
                let (got, right) = (answers(&home), fresh(&there, &chosen));
                let wrong = got.iter().zip(&right).find(|(got, right)| got != right);
                if let Some((got, right)) = wrong {
                    return Some(format!("after step {n}\n  {got}\n  fresh: {right}"));
                }
            }
            // Whether a killed run forgot it already is left open.
            Step::Killed if !away || chosen != [1] => {
                let mut child = home
                    .command(&["run", "--light"])
                    .env("JSR_TEST_MOUNTINFO", home.root.join("mounts"))
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut said = BufReader::new(child.stdout.take().unwrap()).lines();
                let _ = said.find(|line| line.as_ref().is_ok_and(|l| l.starts_with("committed ")));
                let _ = child.kill();
                child.wait().unwrap();
            }
            _ => {}
        }
    }
    home.ok(&["check", "mine"]);
    None
}

/// The same with every step left out that it doesn't need to go wrong.
fn shorter(mut steps: Vec<Step>) -> Vec<Step> {
    let mut at = steps.len();
    while at > 0 {
        at -= 1;
        let mut less = steps.clone();
        less.remove(at);
        if play(&less).is_some() {
            steps = less;
        }
    }
    steps
}

fn played(drive: bool) {
    // Two real faults of the past show in the first four.
    for seed in 60..60 + games() {
        let steps = game(&mut Dice(0x9E37_79B9_7F4A_7C15 ^ seed), drive);
        if play(&steps).is_some() {
            let steps = shorter(steps);
            let mut told = play(&steps).unwrap_or_default();
            for step in &steps {
                write!(told, "\n  {step:?}").unwrap();
            }
            panic!("game {seed}, {told}");
        }
    }
}

#[test]
fn after_whatever_became_of_the_files_an_index_answers_like_a_fresh_one() {
    played(false);
}

#[cfg(all(target_os = "linux", feature = "planted"))]
#[test]
fn a_drive_that_leaves_and_returns_meanwhile_changes_no_answer() {
    played(true);
}
