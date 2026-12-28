//! The whole way with a real index, a real disk and the shelf's own thread: from the end of a check
//! to what is offered, and from the button to the saved Space.
use super::super::super::tests::kept_at;
use super::*;
use crate::{desk::hear, tests::choose};
use jsr_engine::{
    Bounds, Engine, FolderSource, Options, RunBounds, Slice,
    helper::{Answer, HelperResult, Readers},
};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    process::Command,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

const KEY: &str = "JSR_MOVED_ROOT";
const PROGRAMS: &str = "/nowhere";
const LONG: Duration = Duration::from_secs(20);

type Made<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Plain;

impl Readers for Plain {
    fn read(
        &self,
        _: &[u8],
        file: &mut fs::File,
        _: &str,
        _: &Bounds,
    ) -> jsr_engine::Result<HelperResult> {
        let mut text = Vec::new();
        file.seek(SeekFrom::Start(0))?;
        file.read_to_end(&mut text)?;
        Ok(HelperResult::Answer(Answer {
            parts: vec![("outcome".into(), b"full".to_vec()), ("text".into(), text)],
        }))
    }
}

/// A person's folder with its index, and a window whose shelf hears of both.
struct Window {
    docs: PathBuf,
    places: jsr_sys::Places,
    shelf: Shelf,
    seen: (Value, Value),
    told: mpsc::Receiver<Value>,
}

impl Window {
    fn open(docs: &Path, places: &jsr_sys::Places) -> Made<Self> {
        let (shelf, (say, told)) = (Shelf::default(), mpsc::channel());
        let out: Out = Arc::new(move |one| {
            let _ = say.send(one);
        });
        let clip = Box::new(|_: &[PathBuf], _: &str, _| {});
        shelf.start(PathBuf::from(PROGRAMS), clip, out)?;
        let until = Instant::now() + LONG;
        while !shelf.board().loaded && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(Self {
            docs: docs.to_owned(),
            places: places.clone(),
            shelf,
            seen: Default::default(),
            told,
        })
    }

    fn close(&self) {
        self.shelf.board().stop = true;
        self.shelf.0.changed.notify_all();
    }

    fn check(&self) -> Done {
        check(&self.docs, &self.places)
    }

    /// As the desk does it with each look at the state of the index.
    fn hears(&mut self) -> Done {
        let state = Mine::new(Path::new(PROGRAMS))?.state().json;
        let index = state["index"].clone();
        assert!(!index["commit"].is_null(), "{}", state["index"]);
        hear(&self.shelf, &mut self.seen, &index, &state, false);
        Ok(())
    }

    /// Waits until the page was told this, and what it was offered still stands: an offer made
    /// just before the window heard of a new index is withdrawn and made anew.
    fn until(&self, what: &str, is: impl Fn(&Value) -> bool) -> Made<Value> {
        let stands = |told: &Value| {
            let board = self.shelf.board();
            let offered = |handle: &str| {
                let file = crate::shelf::number(handle).and_then(|n| board.files.get(&n));
                file.is_some_and(|file| file.found.is_some())
            };
            offers(told).iter().all(|(handle, _)| offered(handle))
        };
        loop {
            match self.told.recv_timeout(LONG) {
                Ok(told) if is(&told) && stands(&told) => return Ok(told),
                Ok(_) => {}
                Err(_) => return Err(format!("never told: {what}").into()),
            }
        }
    }

    /// Waits until each card has its file in this folder.
    fn stands(&self, folder: &str) -> Done {
        let until = Instant::now() + LONG;
        let there = || {
            let board = self.shelf.board();
            let mut all = board.files.values().filter(|file| file.space.is_some());
            all.all(|file| {
                file.state == State::Same && file.kept.path.0.starts_with(folder.as_bytes())
            })
        };
        while !there() {
            if Instant::now() > until {
                return Err(format!("not in {folder}").into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn act(&self, action: Action) {
        let out: Out = Arc::new(|told| assert!(told["refused"].is_null(), "{told}"));
        self.shelf
            .act(action, None, |_| Err("no such file".into()), &out);
    }

    /// The button is pressed for all these. How many went on, and how many did not.
    fn takes(&self, told: &Value) -> Made<(Value, Value)> {
        let cards = offers(told).into_iter().map(|one| one.0).collect();
        self.act(Action::Follow { cards });
        let told = self.until("what was done", |told| told["followed"].is_object())?;
        let done = &told["followed"];
        Ok((done["cards"].clone(), done["left"].clone()))
    }

    /// Waits until the saved Spaces have this path.
    fn saves(&self, path: &str) -> Done {
        let until = Instant::now() + LONG;
        let file = self.places.data.join("spaces.json");
        while !fs::read_to_string(&file)?.contains(path) {
            if Instant::now() > until {
                return Err(format!("{path} is not saved").into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

fn check(docs: &Path, places: &jsr_sys::Places) -> Done {
    let slice = Slice::new(
        RunBounds::default(),
        true,
        1,
        Instant::now(),
        Default::default(),
        || false,
        |_| Ok(()),
    )?;
    let mut engine = Engine::open_personal(&places.index(1), Options::default(), slice)?;
    engine.readers = Arc::new(Plain);
    engine.run(&[docs.to_owned()], &FolderSource, &mut std::io::sink())?;
    Ok(())
}

/// The cards that are offered a place, with its folder.
fn offers(told: &Value) -> Vec<(String, String)> {
    let files = told["files"].as_array().into_iter().flatten();
    let found = files.filter(|file| file["elsewhere"].is_object());
    let of = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    found
        .map(|file| (of(&file["handle"]), of(&file["elsewhere"]["parent"])))
        .collect()
}

fn all_in(told: &Value, count: usize, folder: &str) -> bool {
    let all = offers(told);
    all.len() == count && all.iter().all(|(_, parent)| parent.contains(folder))
}

/// In a process of its own: the shelf's thread asks the environment where the person's data is.
#[cfg(test)]
fn apart(name: &str, test: fn(&Path) -> Done) -> Done {
    if let Some(root) = std::env::var_os(KEY) {
        return test(Path::new(&root));
    }
    let root = std::env::temp_dir().join(format!("letter-{name}-{}", std::process::id()));
    fs::create_dir_all(root.join("Docs"))?;
    let root = root.canonicalize()?;
    let name = format!("shelf::moved::tests::whole::{name}");
    let run = Command::new(std::env::current_exe()?)
        .args(["--exact", &name, "--nocapture"])
        .envs(jsr_sys::environment(&root))
        .env("HOME", &root)
        .env(KEY, &root)
        .output()?;
    fs::remove_dir_all(&root)?;
    let said = String::from_utf8_lossy(&run.stderr);
    let ran = String::from_utf8_lossy(&run.stdout).contains("1 passed");
    assert!(run.status.success() && ran, "{said}");
    Ok(())
}

/// Files of these names in the folder "Trip", with a card each, looked at by a first check.
#[cfg(test)]
fn trip(root: &Path, names: &[&str]) -> Made<Window> {
    let places = jsr_sys::Places::find()?;
    assert!(places.data.starts_with(root) && places.run.starts_with(root));
    let docs = root.join("Docs");
    fs::create_dir(docs.join("Trip"))?;
    choose(&places, jsr_settings::Edit::Add(docs.clone()))?;
    let mut files = Vec::new();
    for (i, name) in names.iter().enumerate() {
        fs::write(docs.join("Trip").join(name), format!("words of {name}"))?;
        files.push(Kept {
            id: i as u64 + 1,
            fingerprint: None,
            size: 0,
            mtime: 0,
            ..kept_at(&docs.to_string_lossy(), &format!("Trip/{name}"))
        });
    }
    jsr_sys::owned::ensure(&places.run, jsr_sys::PlaceKind::Run)?;
    jsr_sys::owned::ensure(&places.data, jsr_sys::PlaceKind::Data)?;
    fs::create_dir_all(places.index(1))?;
    check(&docs, &places)?;
    let entry = json!({"form":jsr_api::personal::REGISTRY_FORM,"model_consents":[],
        "indexes":[{"number":1,"path":places.index(1),"version":"0","forms":{
            "settings":jsr_settings::FORM,"engine":jsr_engine::PERSONAL_ENGINE_FORM,
            "commit":jsr_store::COMMIT_FORM,"run_table":jsr_store::RUN_FORM}}]});
    fs::write(places.data.join("indexes.json"), entry.to_string())?;
    let space = spaces::Space {
        id: 1,
        files,
        ..Default::default()
    };
    let all = spaces::Spaces {
        current: 1,
        spaces: vec![space],
    };
    spaces::save(&places, Some(0), &all).map_err(|e| format!("not saved: {e:?}"))?;
    let mut window = Window::open(&docs, &places)?;
    window.hears()?;
    window.stands("Trip/")?;
    Ok(window)
}

#[cfg(test)]
#[test]
fn a_renamed_folder_is_offered_once_the_check_has_ended_and_its_cards_go_on_there() -> Done {
    apart(
        "a_renamed_folder_is_offered_once_the_check_has_ended_and_its_cards_go_on_there",
        |root| {
            let mut window = trip(root, &["a.txt", "b.txt", "c.txt", "d.txt"])?;
            let docs = window.docs.clone();
            fs::rename(docs.join("Trip"), docs.join("2025"))?;
            let lock = jsr_sys::owned::lock(&window.places.run.join("run-lock"), false)?;
            window.check()?;
            window.hears()?;
            assert!(!window.shelf.board().settled);
            drop(lock);
            window.hears()?;
            let told = window.until("the new folder", |told| all_in(told, 4, "2025"))?;
            assert_eq!(window.takes(&told)?, (json!(4), json!(0)));
            window.stands("2025/")?;
            // One step back and forth for all, and the same after a restart.
            window.act(Action::Undo);
            window.until("it again", |told| all_in(told, 4, "2025"))?;
            window.act(Action::Redo);
            window.stands("2025/")?;
            window.saves("2025/a.txt")?;
            window.act(Action::Undo);
            window.saves("Trip/a.txt")?;
            window.close();
            let mut window = Window::open(&docs, &window.places)?;
            window.hears()?;
            let told = window.until("it after a restart", |told| all_in(told, 4, "2025"))?;
            assert_eq!(window.takes(&told)?, (json!(4), json!(0)));
            window.stands("2025/")
        },
    )
}

#[cfg(test)]
#[test]
fn what_was_offered_is_taken_only_if_it_is_still_so() -> Done {
    apart("what_was_offered_is_taken_only_if_it_is_still_so", |root| {
        let mut window = trip(root, &["a.txt", "b.txt"])?;
        let docs = window.docs.clone();
        fs::rename(docs.join("Trip"), docs.join("2025"))?;
        window.check()?;
        window.hears()?;
        let told = window.until("the new folder", |told| all_in(told, 2, "2025"))?;
        // One is written since, and no check has seen that yet.
        fs::write(docs.join("2025/b.txt"), "other words by now")?;
        assert_eq!(window.takes(&told)?, (json!(1), json!(1)));
        window.until("that nothing is offered", |told| {
            told["files"].is_array() && offers(told).is_empty()
        })?;
        // Renamed once more, the next check says where it is, not the last one.
        window.act(Action::Undo);
        fs::write(docs.join("2025/b.txt"), "words of b.txt")?;
        fs::rename(docs.join("2025"), docs.join("Archive"))?;
        window.check()?;
        window.hears()?;
        let told = window.until("the newest folder", |told| all_in(told, 2, "Archive"))?;
        assert_eq!(window.takes(&told)?, (json!(2), json!(0)));
        window.stands("Archive/")
    })
}

#[cfg(test)]
#[test]
fn a_card_the_other_window_took_out_just_now_does_not_come_back() -> Done {
    apart(
        "a_card_the_other_window_took_out_just_now_does_not_come_back",
        |root| {
            let mut window = trip(root, &["a.txt", "b.txt"])?;
            let docs = window.docs.clone();
            fs::rename(docs.join("Trip"), docs.join("2025"))?;
            window.check()?;
            window.hears()?;
            let told = window.until("the new folder", |told| all_in(told, 2, "2025"))?;
            // What the window saves of itself is on the disk before the other one saves.
            while window.shelf.board().dirty.is_some() || window.shelf.board().saving {
                std::thread::sleep(Duration::from_millis(20));
            }
            let spaces::Found::Saved { change, mut spaces } = spaces::read(&window.places)? else {
                return Err("no Spaces".into());
            };
            let out = spaces.spaces[0].files.remove(0);
            assert_eq!(out.path.0, b"Trip/a.txt");
            spaces::save(&window.places, Some(change), &spaces).map_err(|_| "not saved")?;
            assert_eq!(window.takes(&told)?, (json!(1), json!(1)));
            window.stands("2025/")?;
            assert_eq!(window.shelf.board().whole().spaces[0].files.len(), 1);
            Ok(())
        },
    )
}

#[cfg(test)]
#[test]
fn the_index_is_passed_once_for_the_same_lost_cards() -> Done {
    apart("the_index_is_passed_once_for_the_same_lost_cards", |root| {
        let window = trip(root, &["a.txt"])?;
        let index = || Mine::new(Path::new(PROGRAMS))?.open_recorded();
        let one = |path: &str| Lost {
            place: path.into(),
            wants: Vec::new(),
            mail: false,
        };
        let mut search = Search::default();
        for _ in 0..3 {
            let index = index().map_err(|_| "no index")?;
            assert!(search.know(&index, &[one("/a")]).is_some());
        }
        assert_eq!(search.passes, 1);
        assert!(
            search
                .know(&index().map_err(|_| "")?, &[one("/b")])
                .is_some()
        );
        assert_eq!(search.passes, 2, "another card is lost");
        fs::write(window.docs.join("new.txt"), "a new one")?;
        window.check()?;
        assert!(
            search
                .know(&index().map_err(|_| "")?, &[one("/b")])
                .is_some()
        );
        assert_eq!(search.passes, 3, "there is a new index");
        Ok(())
    })
}

#[cfg(test)]
#[test]
fn a_newer_program_is_asked_for_once_a_round_and_a_choice_at_every_card() -> Done {
    apart(
        "a_newer_program_is_asked_for_once_a_round_and_a_choice_at_every_card",
        |root| {
            let window = trip(root, &["a.txt", "b.txt"])?;
            window.close();
            let files: Vec<File> = window.shelf.board().files.values().cloned().collect();
            assert_eq!(files.len(), 2);
            let (silent, mut opened) = (Default::default(), round::Opened::default());
            let mut look = |n: usize, round| {
                super::super::super::look(
                    Path::new(PROGRAMS),
                    &files[n],
                    &silent,
                    &mut opened,
                    round,
                )
                .state
            };
            assert_eq!(look(0, Some(1)), State::Same);
            let newer = window.places.index(2);
            fs::create_dir(&newer)?;
            let mut marker = jsr_store::MARKER_BYTES.to_vec();
            marker.extend(b"JSSEARCH");
            marker.extend((jsr_store::SEARCH_FORM + 1).to_le_bytes());
            fs::write(newer.join(jsr_store::MARKER_NAME), marker)?;
            assert_eq!(look(1, Some(1)), State::Same, "asked once in this round");
            assert_eq!(look(1, None), State::Waiting, "a person asks for it");
            assert_eq!(look(1, Some(2)), State::Waiting, "in the next round");
            assert_eq!(look(0, Some(2)), State::Waiting, "a refusal stands");
            let (file, away) = (window.docs.join("Trip/a.txt"), root.join("away.txt"));
            fs::rename(&file, &away)?;
            let gone = look(0, Some(3));
            assert_eq!(gone, State::Waiting, "nothing is said of a newer index");
            fs::rename(&away, &file)?;
            fs::remove_dir_all(&newer)?;
            assert_eq!(look(0, Some(2)), State::Same, "a refusal is not kept");

            let deleting = window.places.data.join("deleting");
            fs::write(&deleting, "")?;
            assert_eq!(look(1, Some(2)), State::Waiting, "everything is deleted");
            fs::remove_file(&deleting)?;
            assert_eq!(look(1, Some(2)), State::Same);
            choose(
                &window.places,
                jsr_settings::Edit::Remove(window.docs.clone()),
            )?;
            assert_eq!(look(1, Some(2)), State::LeftOut, "the choice of now");
            Ok(())
        },
    )
}
