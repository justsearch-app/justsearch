//! The Space "How it works" in the window: the files it is made of, where they lie in it, and
//! when it is made. Their index is in jsr-api (`personal/guide.rs`); the files are printed by
//! `crates/jsr/guide/make.mjs`.
use crate::{
    desk::post,
    shelf::{Out, Shelf},
};
use jsr_api::{
    Mine,
    personal::guide::{self, Guide},
};
use jsr_settings::spaces::{self, Bytes, FRESH, Face, Found, Group, Kept, Spot};
use jsr_sys::window::Port;
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, time::Duration};

/// Its number among the Spaces. Every other one gets a number by chance, so nothing has to be
/// written beside the Spaces, where an older JustSearch would refuse it.
pub const SPACE: u32 = 1 << 31;
/// What it is called in each language, as long as nobody gives it another name.
pub const NAMES: [&str; 2] = ["How it works", "So funktioniert es"];

macro_rules! contents {
    ($in:literal: $($page:literal)+; $($photo:literal)+) => {
        &[
            $(($page, include_bytes!(concat!("../../../guide/", $in, "/", $page))),)+
            $(($photo, include_bytes!(concat!("../../../guide/files/", $photo))),)+
        ]
    };
}

/// The guide in one language.
struct Edition {
    contents: &'static [(&'static str, &'static [u8])],
    /// Names these contents.
    made: &'static str,
    /// What each card shows of its page, so that it stands at its height before the page is drawn.
    faces: &'static str,
    groups: &'static [(&'static str, &'static [Laid])],
}

const ENGLISH: Edition = Edition {
    contents: contents! {
        "files":
        "1 Find a file.pdf"
        "2 Keep a file.pdf"
        "3 Find a photo.pdf"
        "4 Keep a passage.pdf"
        "5 Copy several.pdf"
        "What Settings can add.pdf"
        "What the switches do.pdf"
        "Switch Spaces.pdf"
        "Remove a Space.pdf";
        "IMG_4870.jpg"
        "IMG_5201.jpg"
        "IMG_5204.jpg"
        "IMG_5209.jpg"
        "IMG_5213.jpg"
    },
    made: include_str!("../../../guide/files/made-of"),
    faces: include_str!("../../../guide/files/faces.json"),
    groups: &[
        (
            "",
            &[
                ("1 Find a file.pdf", 0, 0, 300, 196),
                ("3 Find a photo.pdf", 649, 0, 300, 174),
                ("4 Keep a passage.pdf", 0, LINE, 300, 186),
                ("5 Copy several.pdf", 649, LINE, 300, 175),
            ],
        ),
        (
            "Settings",
            &[
                ("What Settings can add.pdf", 0, LOW, 450, 433),
                ("What the switches do.pdf", 475, LOW, 450, 399),
            ],
        ),
        (
            "Spaces",
            &[
                ("Switch Spaces.pdf", 974, LOW, 300, 162),
                ("Remove a Space.pdf", 974, LOW + 192, 300, 174),
            ],
        ),
    ],
};

const GERMAN: Edition = Edition {
    contents: contents! {
        "files/de":
        "1 Datei finden.pdf"
        "2 Datei behalten.pdf"
        "3 Foto finden.pdf"
        "4 Textstelle behalten.pdf"
        "5 Mehrere kopieren.pdf"
        "Was Downloads bringen.pdf"
        "Was die Schalter bewirken.pdf"
        "Spaces wechseln.pdf"
        "Space entfernen.pdf";
        "IMG_4870.jpg"
        "IMG_5201.jpg"
        "IMG_5204.jpg"
        "IMG_5209.jpg"
        "IMG_5213.jpg"
    },
    made: include_str!("../../../guide/files/de/made-of"),
    faces: include_str!("../../../guide/files/de/faces.json"),
    groups: &[
        (
            "",
            &[
                ("1 Datei finden.pdf", 0, 0, 300, 197),
                ("3 Foto finden.pdf", 649, 0, 300, 197),
                ("4 Textstelle behalten.pdf", 0, LINE, 300, 217),
                ("5 Mehrere kopieren.pdf", 649, LINE, 300, 195),
            ],
        ),
        (
            "Einstellungen",
            &[
                ("Was Downloads bringen.pdf", 0, LOWER, 450, 454),
                ("Was die Schalter bewirken.pdf", 475, LOWER, 450, 447),
            ],
        ),
        (
            "Spaces",
            &[
                ("Spaces wechseln.pdf", 974, LOWER, 300, 176),
                ("Space entfernen.pdf", 974, LOWER + 192, 300, 199),
            ],
        ),
    ],
};

fn edition(guide: Guide) -> &'static Edition {
    match guide {
        Guide::English => &ENGLISH,
        Guide::German => &GERMAN,
    }
}

const LINE: i32 = 220;
const LOW: i32 = 490;
/// The fourth card has one line more in German.
const LOWER: i32 = LOW + 20;
/// Its cards, by the group they lie in: name, place, width and height. The exercises have none: a
/// frame is drawn between them, and inside a group the hand would move the group.
type Laid = (&'static str, i32, i32, i32, i32);

/// The language of a guide by the folder of its files, as the cards name it.
pub fn language(folder: &Bytes) -> Guide {
    let own = |guide: &Guide| {
        let name = jsr_sys::GUIDE_FOLDERS[*guide as usize].as_bytes();
        let above = folder.0.strip_suffix(b"files").unwrap_or_default();
        above
            .get(..above.len().saturating_sub(1))
            .is_some_and(|at| at.ends_with(name))
    };
    Guide::ALL.into_iter().find(own).unwrap_or(Guide::English)
}

/// The one a person is given who has none: in the language of the window.
fn wished() -> Guide {
    spoken(crate::view::german())
}
fn spoken(german: bool) -> Guide {
    let german = german && !jsr_engine::plant("guide-german-gets-the-english-one");
    if german {
        Guide::German
    } else {
        Guide::English
    }
}

/// The Space as it is at the beginning. Its cards have the same numbers each time, so that two
/// windows that make it at once have made one. The cards of the other language are others.
pub fn cards(folder: &Bytes) -> (String, Vec<Kept>, Vec<Group>) {
    let guide = language(folder);
    let edition = edition(guide);
    let mut faces: HashMap<String, Face> = serde_json::from_str(edition.faces).unwrap_or_default();
    let mut files = Vec::new();
    let mut groups = Vec::new();
    let mut next = FRESH + u64::from(SPACE) + 100 * guide as u64;
    let mut number = || {
        next += 1;
        next
    };
    for (name, cards) in edition.groups {
        let mut group = Group {
            id: number(),
            name: (*name).to_owned(),
            cards: Vec::new(),
        };
        for (path, x, y, w, h) in *cards {
            let id = number();
            group.cards.push(id);
            files.push(Kept {
                id,
                folder: folder.clone(),
                path: Bytes(path.as_bytes().to_vec()),
                fingerprint: None,
                size: 0,
                mtime: 0,
                view: None,
                spot: Spot {
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *h,
                    own: false,
                },
                passage: None,
                said: None,
                mail: None,
                drawn: Vec::new(),
                face: faces.remove(*path),
            });
        }
        if !name.is_empty() {
            groups.push(group);
        }
    }
    (NAMES[guide as usize].to_owned(), files, groups)
}

/// Where its files lie, as the cards name it.
pub fn folder(places: &jsr_sys::Places, guide: Guide) -> Bytes {
    Bytes(jsr_sys::choice_bytes(&guide::files(places, guide)).to_vec())
}

/// Where what is found and taken out in the exercises has its place. `.jpg` is any picture.
fn spots() -> Value {
    let spot = |x: i32, y: i32| json!({"x":x,"y":y,"w":300,"h":216});
    let kept = spot(325, 0);
    json!({"2 Keep a file.pdf":kept,"2 Datei behalten.pdf":kept,".jpg":spot(974, 0),"passage":spot(325, LINE)})
}

/// What the page is told: which Space it is and what stands for its folder in a search, in each
/// language there is one of. The Space itself says which of them lies in it.
fn tell(port: &Port, programs: &Path, making: bool) {
    let mine = Mine::new(programs).ok().filter(|_| !making);
    let scope = |guide| mine.as_ref().and_then(|mine| mine.guide_scope(guide));
    let [english, german] = Guide::ALL.map(scope);
    post(
        port,
        json!({"kind":"guide","space":SPACE,"scope":english.as_ref().or(german.as_ref()),
            "scopes":{"en":english,"de":german},"making":making,"spots":spots()}),
    );
}

/// Why it is made without anybody asking for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Why {
    /// Nothing was ever chosen or kept here.
    First,
    /// It stands among the Spaces, and its files are missing or those of another version. `front`:
    /// the window opens there, and waits for them.
    Renew { front: bool },
}

/// And in which language: that of the cards that lie there, whatever the window speaks since.
fn due(places: &jsr_sys::Places, stands: impl FnOnce(Guide) -> bool) -> Option<(Why, Guide)> {
    let Found::Saved { change, spaces } = spaces::read(places).ok()? else {
        return None;
    };
    if let Some(space) = spaces.spaces.iter().find(|space| space.id == SPACE) {
        let front = spaces.current == SPACE;
        let guide = (space.files.first()).map_or_else(wished, |file| language(&file.folder));
        return (!stands(guide)).then_some((Why::Renew { front }, guide));
    }
    let settings = jsr_api::Settings::read(places).ok()?;
    let new = change == 0 && settings.change.is_none() || jsr_engine::plant("guide-opens-again");
    new.then(|| (Why::First, wished()))
}

/// The cause is known only in the program's own words: what helps is said instead.
const NOT_MADE: &str =
    "“How it works” couldn’t be opened. Check the free space on the disk, then try again.";

/// Reading its files takes about a second. Nobody waits long before the window that was to help: then it begins without a guide. Who
/// asked for it knows what is being waited for, and a slow computer that is busy may need a minute.
const UNASKED: Duration = Duration::from_secs(10);
const ASKED: Duration = Duration::from_secs(120);

fn make(programs: &Path, guide: Guide, patience: Duration) -> Option<Bytes> {
    let mine = Mine::new(programs).ok()?;
    let edition = edition(guide);
    mine.make_guide(guide, edition.contents, edition.made, patience)
        .ok()?;
    Some(folder(mine.places(), guide))
}

/// The window opens. Only on the very first start the Space is made by itself.
pub fn start(port: &Port, programs: &Path, shelf: &Shelf) {
    let due = Mine::new(programs).ok().and_then(|mine| {
        due(mine.places(), |guide| {
            let edition = edition(guide);
            mine.guide_stands(guide, edition.contents, edition.made)
        })
    });
    let waits = matches!(due, Some((Why::First | Why::Renew { front: true }, _)));
    tell(port, programs, waits);
    let Some((why, guide)) = due else { return };
    aside(port, programs, shelf, move |port, programs, shelf, out| {
        // Without it the window begins as it does without a guide.
        match make(programs, guide, UNASKED) {
            Some(folder) if why == Why::First => shelf.lay_guide(folder, true, false, out),
            Some(_) => shelf.recheck(),
            None => {}
        }
        tell(port, programs, false);
    });
}

/// Asked for in Help, or `anew` to start over.
pub fn lay(port: &Port, programs: &Path, shelf: &Shelf, anew: bool) {
    aside(port, programs, shelf, move |port, programs, shelf, out| {
        // Started over it comes in the language of the window; one that is there stays.
        let there = shelf.guide().filter(|_| !anew);
        let guide = there.unwrap_or_else(wished);
        match make(programs, guide, ASKED) {
            Some(folder) => {
                tell(port, programs, false);
                shelf.lay_guide(folder, false, anew, out);
            }
            None => post(port, json!({"kind":"problem","message":NOT_MADE})),
        }
    });
}

/// Reading its files takes about a second: the window goes on meanwhile.
fn aside(
    port: &Port,
    programs: &Path,
    shelf: &Shelf,
    run: impl FnOnce(&Port, &Path, &Shelf, &Out) + Send + 'static,
) {
    let (port, programs, shelf) = (port.clone(), programs.to_owned(), shelf.clone());
    let told = port.clone();
    let out: Out = std::sync::Arc::new(move |data| post(&told, data));
    // One that can't be started says so to nobody: the page asks again when it is pressed.
    drop(
        std::thread::Builder::new()
            .name("letter-guide".into())
            .spawn(move || run(&port, &programs, &shelf, &out)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{choose, profile};

    type Done = Result<(), Box<dyn std::error::Error>>;

    fn save(places: &jsr_sys::Places, edit: impl FnOnce(&mut spaces::Spaces)) -> Done {
        let Found::Saved { change, mut spaces } = spaces::read(places)? else {
            return Err("not to be read".into());
        };
        edit(&mut spaces);
        spaces::save(places, Some(change), &spaces).map_err(|_| "not saved")?;
        Ok(())
    }

    #[test]
    fn it_opens_by_itself_only_where_nothing_was_ever_chosen_or_kept() -> Done {
        let (root, places) = profile("guide-due", &["Docs"])?;
        assert_eq!(due(&places, |_| false), Some((Why::First, Guide::English)));
        // Folders were chosen before there was a guide, also if they were removed since.
        choose(&places, jsr_settings::Edit::Add(root.join("Docs")))?;
        assert_eq!(due(&places, |_| false), None);
        std::fs::remove_dir_all(&places.settings)?;
        assert_eq!(due(&places, |_| false), Some((Why::First, Guide::English)));
        // A person who removed it, or kept something: another Space alone is enough.
        let renew = |front| Some((Why::Renew { front }, Guide::English));
        let keep = |mine: &mut spaces::Spaces, with: bool| {
            let (name, files, groups) = cards(&folder(&places, Guide::English));
            mine.spaces.retain(|space| space.id != SPACE);
            if with {
                mine.spaces.push(spaces::Space {
                    id: SPACE,
                    name,
                    files,
                    groups,
                    ..spaces::Space::default()
                });
            }
        };
        save(&places, |mine| keep(mine, true))?;
        assert_eq!(due(&places, |_| true), None);
        assert_eq!(due(&places, |_| false), renew(false));
        save(&places, |mine| mine.current = SPACE)?;
        assert_eq!(due(&places, |_| false), renew(true));
        save(&places, |mine| mine.current = 1)?;
        save(&places, |mine| keep(mine, false))?;
        assert_eq!(due(&places, |_| false), None);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn a_guide_that_lies_there_keeps_its_language_whatever_the_window_speaks() -> Done {
        assert_eq!([false, true].map(spoken), Guide::ALL);
        let (root, places) = profile("guide-tongue", &[])?;
        for guide in Guide::ALL {
            assert_eq!(language(&folder(&places, guide)), guide);
            save(&places, |mine| {
                let (name, files, groups) = cards(&folder(&places, guide));
                mine.spaces.retain(|space| space.id != SPACE);
                mine.spaces.push(spaces::Space {
                    id: SPACE,
                    name,
                    files,
                    groups,
                    ..spaces::Space::default()
                });
            })?;
            let due = due(&places, |asked| {
                assert_eq!(asked, guide);
                false
            });
            assert_eq!(due, Some((Why::Renew { front: false }, guide)));
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn its_cards_can_be_saved_and_know_what_they_show() {
        let mut numbers = std::collections::HashSet::new();
        for (guide, at) in Guide::ALL.into_iter().zip(jsr_sys::GUIDE_FOLDERS) {
            let (name, files, groups) = cards(&Bytes(format!("/data/{at}/files").into_bytes()));
            assert_eq!(
                (name.as_str(), files.len(), groups.len()),
                (NAMES[guide as usize], 8, 2)
            );
            let contents = edition(guide).contents;
            for file in &files {
                let face = file.face.as_ref();
                assert!(face.is_some_and(|face| face.valid() && !face.print.is_empty()));
                assert!(file.spot.valid() && !file.spot.own);
                assert!(
                    contents
                        .iter()
                        .any(|(name, _)| name.as_bytes() == file.path.0)
                );
                assert!(numbers.insert(file.id), "a card of the other language");
            }
            let names: Vec<_> = contents.iter().map(|(name, _)| *name).collect();
            assert_eq!(names, guide.names());
        }
    }
}
