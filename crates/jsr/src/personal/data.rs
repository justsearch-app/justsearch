//! `jsr data`: what JustSearch keeps about a person, and deleting all of it. The window and the
//! uninstaller use the same steps (README.md, "Deleting your data").
use super::{
    programs::{self, Stop},
    ties::{self, Ties},
};
use crate::usage;
use jsr_api::personal::erase::{self, Erased};
use jsr_engine::{Result, plant};
use jsr_settings::display_path;
use jsr_sys::{PlaceKind, Places};
use std::{
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) const USAGE: &str = "data | data delete [--wait <seconds>]";
const OPEN: &str =
    "The JustSearch window is open, so nothing was deleted. Close it, then delete again.";
const NOTHING: &str = "JustSearch keeps nothing here.";
/// Characters of paths in one message: a window has to fit on the screen.
const ROOM: usize = 1500;
const DELETED: &str = "Deleted: your JustSearch settings, index, Spaces, downloaded models, history and the copy of sent feedback. Your documents were not touched.";

pub(crate) fn command(args: &[OsString]) -> Result<u8> {
    let places = Places::find()?;
    let words: Option<Vec<_>> = args.iter().map(|arg| arg.to_str()).collect();
    let (wait, window) = match words.as_deref() {
        Some([]) => return show(&places, &super::own_folder()?),
        Some(["delete"]) => (programs::WAIT, false),
        Some(["delete", "--wait", seconds]) => (
            Duration::from_secs(seconds.parse().map_err(|_| usage(USAGE))?),
            false,
        ),
        // The window starts this, then closes. Its end closes the pipe.
        Some(["delete", "--after-window"]) => {
            let _ = std::io::stdin().lock().read_to_end(&mut Vec::new());
            (programs::WAIT, true)
        }
        _ => return Err(usage(USAGE)),
    };
    let folder = super::own_folder()?;
    // Said in the window's language. Once all is deleted nothing tells which one that was.
    let german = window && speaks_german(&places);
    let (code, text) = match delete(&places, &folder, wait, window) {
        Ok(text) => (0, text),
        Err(why @ Stop::Window) => (why.code(), OPEN.to_owned()),
        Err(why) => (
            why.code(),
            // A list of paths ends as its last path does.
            match why.words() {
                words if words.contains('\n') => words.to_owned(),
                words => format!("{}.", words.trim_end_matches('.')),
            },
        ),
    };
    println!("{text}");
    if window {
        let how = if code == 0 { "done" } else { "failed" };
        // This program starts for every file that is read, so it carries nothing of a window. On Windows
        // it could not even start: a reader without rights may not open the web view's library.
        let _ = std::process::Command::new(folder.join(programs::WINDOW))
            .args(["--tell", how, &text])
            .args(german.then_some("de"))
            .status();
    }
    Ok(code)
}

fn speaks_german(places: &Places) -> bool {
    use jsr_settings::window::{Spoken, read};
    let look = read(places).map(|(_, look)| look).unwrap_or_default();
    look.speaks(jsr_sys::shown_languages) == Spoken::De && !plant("language-farewell-in-english")
}

fn show(places: &Places, folder: &Path) -> Result<u8> {
    let found = erase::look(places)?;
    let ties = ties::look(folder);
    let left = ties.left(ROOM);
    let tied = (!ties.assistants.is_empty() || ties.shortcut) && !plant("data-hides-connections");
    if found.is_empty() && !tied {
        println!("{NOTHING}");
        if let Some(left) = left {
            println!("{left}");
        }
        return Ok(0);
    }
    for place in &found {
        let what = match place.kind {
            PlaceKind::Settings => "settings",
            PlaceKind::Data => "index and Spaces",
            PlaceKind::Models => "downloaded models",
            PlaceKind::Run => "history of background runs",
        };
        let mb = place.bytes.div_ceil(1_000_000);
        println!("{what}: {mb} MB in {}", display_path(&place.path));
    }
    if tied {
        for (name, path) in &ties.assistants {
            println!("connection to {name}: in {}", display_path(path));
        }
        if ties.shortcut {
            println!("keyboard shortcut: Ctrl+Alt+J");
        }
    }
    if erase::unfinished(places) {
        println!("{}", erase::UNFINISHED);
    } else {
        println!("jsr data delete deletes all of it. Your documents are never touched.");
    }
    if let Some(left) = left {
        println!("{left}");
    }
    Ok(0)
}

/// From the command line or after the window has closed.
fn delete(
    places: &Places,
    folder: &Path,
    wait: Duration,
    closing: bool,
) -> std::result::Result<String, Stop> {
    let window = folder.join(programs::WINDOW);
    if closing {
        programs::until_unused(&window);
    }
    let open = || jsr_sys::program_in_use(&window) && !plant("data-ignores-the-window");
    if open() {
        return Err(Stop::Window);
    }
    if erase::look(places)
        .map_err(|e| Stop::Data(e.message))?
        .is_empty()
    {
        // An earlier deletion can have been cut short, or only the connections were ever made.
        return Ok(nothing(&ties::take(folder, false), ROOM));
    }
    if erase::downloading(places) && !plant("data-ignores-a-download") {
        return Err(Stop::Download);
    }
    let _hold = programs::hold(places, wait)?;
    // The wait can be long, and nothing showed that it went on.
    if open() && !plant("data-looks-once-for-the-window") {
        return Err(Stop::Window);
    }
    all(places, folder, ROOM)
}

/// The run lock is held. `room`: how many characters of paths the message may hold.
pub(super) fn all(
    places: &Places,
    folder: &Path,
    room: usize,
) -> std::result::Result<String, Stop> {
    let begun = erase::begin(places).map_err(|e| Stop::Data(e.message))?;
    let Some(begun) = begun else {
        programs::schedule_off()?;
        return Ok(nothing(&ties::take(folder, false), room));
    };
    // The note stands. A window or download that began just before it has not seen it.
    let window = folder.join(programs::WINDOW);
    programs::until_unused(&window);
    let hindered = if jsr_sys::program_in_use(&window)
        && !plant("data-ignores-the-window")
        && !plant("data-looks-once-for-the-window")
    {
        Err(Stop::Window)
    } else if erase::downloading(places) && !plant("data-ignores-a-download") {
        Err(Stop::Download)
    } else {
        programs::schedule_off()
    };
    if let Err(why) = hindered {
        begun.leave()?;
        return Err(why);
    }
    // Nothing hinders the deletion any more. The data goes after: cut short here, a second
    // deletion finds it and takes the rest.
    let ties = ties::take(folder, false);
    let erased = begun.finish();
    let other = if plant("data-hides-other-places") {
        Vec::new()
    } else {
        erase::elsewhere(folder, places)
    };
    let text = message(&erased, &other, &ties, room);
    if erased.failed.is_empty() {
        Ok(text)
    } else {
        Err(Stop::Data(text))
    }
}

/// How much of a path a sentence about another program's settings may take.
fn path_room(room: usize) -> usize {
    room / 10
}

fn nothing(ties: &Ties, room: usize) -> String {
    let mut lines = vec![ties.taken().unwrap_or_else(|| NOTHING.to_owned())];
    lines.extend(ties.left(path_room(room)));
    lines.join("\n")
}

fn message(erased: &Erased, other: &[PathBuf], ties: &Ties, room: usize) -> String {
    let Erased { kept, failed } = erased;
    let gone: Vec<_> = failed.iter().map(|(path, _)| path.clone()).collect();
    let tied: Vec<_> = [ties.taken(), ties.left(path_room(room))]
        .into_iter()
        .flatten()
        .collect();
    let tied = tied.join("\n");
    let room = if plant("data-message-forgets-its-room") {
        room
    } else {
        let left = room.saturating_sub(tied.encode_utf16().count());
        left.max(room / 5)
    };
    let mut lists = list([&gone, kept, other], room).into_iter();
    let mut next = || lists.next().unwrap_or_default();
    let (gone, kept, other) = (next(), next(), next());
    let mut text = match failed.first() {
        None => DELETED.to_owned(),
        Some((_, why)) => format!(
            "Not everything could be deleted ({}). Close other programs or restart the computer, then delete again. Still there:\n{gone}",
            why.chars().take(100).collect::<String>()
        ),
    };
    if !tied.is_empty() {
        text.push('\n');
        text.push_str(&tied);
    }
    if !kept.is_empty() {
        text.push_str(&format!(
            "\nThese are not JustSearch's own files, so they stay:\n{kept}"
        ));
    }
    if !other.is_empty() {
        text.push_str(&format!(
            "\nAnother copy of JustSearch, started from a folder of its own, keeps its data here:\n{other}"
        ));
    }
    text
}

/// A path that fits; one that is too long keeps its end.
pub(super) fn ending(path: &Path, most: usize) -> String {
    let line = display_path(path);
    let long = line.encode_utf16().count().saturating_sub(most);
    if long == 0 {
        return line;
    }
    let mut units = 0;
    let end: String = line
        .chars()
        .skip_while(|c| {
            units += c.len_utf16();
            units <= long + 1
        })
        .collect();
    format!("…{end}")
}

/// One path on each line, at least one of each list, and how many more there are. A list
/// takes the room that those after it leave; a path too long for a third keeps its end.
fn list(lists: [&[PathBuf]; 3], room: usize) -> [String; 3] {
    let third = room / 3;
    let mut left = room;
    let mut after = lists.iter().filter(|paths| !paths.is_empty()).count();
    lists.map(|paths| {
        if paths.is_empty() {
            return String::new();
        }
        after -= 1;
        let mut share = left.saturating_sub(after * third);
        let mut lines: Vec<String> = Vec::new();
        for path in paths.iter().take(12) {
            let line = ending(path, third - 1);
            let size = line.encode_utf16().count() + 1;
            if size > share && !lines.is_empty() {
                break;
            }
            share = share.saturating_sub(size);
            left = left.saturating_sub(size);
            lines.push(line);
        }
        if paths.len() > lines.len() {
            lines.push(format!("and {} more", paths.len() - lines.len()));
        }
        lines.join("\n")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The setup shows 1023 letters at most and adds a line of its own.
    #[test]
    fn a_message_with_everything_in_it_fits_the_setup() {
        let long = PathBuf::from(format!("/{}/settings.json", "ü".repeat(300)));
        for failed in [0, 9] {
            let all = jsr_settings::assistant_files::CLIENTS.len();
            for gone in 0..=all {
                let erased = Erased {
                    kept: vec![long.clone(); 9],
                    failed: vec![(long.clone(), "w".repeat(300)); failed],
                };
                let ties = ties::most(gone, &long);
                let other = vec![long.clone(); 9];
                let text = message(&erased, &other, &ties, programs::SETUP_ROOM);
                assert!(
                    text.encode_utf16().count() <= 980,
                    "{failed} {gone}: {text}"
                );
                assert!(text.contains("Ctrl+Alt+J was changed"), "{text}");
                assert_eq!(
                    text.contains("an entry named justsearch"),
                    gone < all,
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn data_lists_keep_to_their_room_and_count_the_rest() {
        let paths = |n: usize, long: usize| -> Vec<PathBuf> {
            (0..n)
                .map(|n| format!("/{n}/{}/Prüfung.pdf", "ü".repeat(long)).into())
                .collect()
        };
        for (a, b, c) in [(9, 9, 9), (1, 0, 9), (0, 40, 0), (1, 1, 1), (0, 0, 0)] {
            for long in [1, 60, 300] {
                let lists = [paths(a, long), paths(b, long), paths(c, long)];
                let told = list([&lists[0], &lists[1], &lists[2]], 500);
                let size: usize = told.iter().map(|text| text.encode_utf16().count()).sum();
                assert!(size <= 500 + 3 * 12, "{a} {b} {c} {long}: {size}");
                for (paths, text) in lists.iter().zip(&told) {
                    let shown = text.lines().filter(|line| line.ends_with("Prüfung.pdf"));
                    let shown = shown.count();
                    assert_eq!(shown == 0, paths.is_empty());
                    let more = format!("and {} more", paths.len() - shown);
                    assert_eq!(text.ends_with(&more), shown < paths.len(), "{text}");
                }
            }
        }
    }
}
