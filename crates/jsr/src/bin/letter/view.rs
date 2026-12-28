mod said;
use jsr_settings::window::Spoken;
use jsr_sys::window::Asset;
use std::sync::atomic::{AtomicU8, Ordering};

/// The language a page gets that is loaded from now on. A page that stands keeps its own: it asks to
/// come again (`Request::Anew`).
static SPEAKS: AtomicU8 = AtomicU8::new(Spoken::En as u8);

pub fn speak(language: Spoken) {
    SPEAKS.store(language as u8, Ordering::Relaxed);
    jsr_sys::window::speak(german().then_some(said::german));
}

pub fn german() -> bool {
    SPEAKS.load(Ordering::Relaxed) == Spoken::De as u8
}

/// What is said outside of the page, line by line: a line that is a path stays one.
pub fn told(words: &str) -> String {
    told_in(german(), words)
}
fn told_in(german: bool, words: &str) -> String {
    if !german || jsr_engine::plant("language-dialog-in-english") {
        return words.to_owned();
    }
    let lines: Vec<_> = words.split('\n').map(said::german).collect();
    lines.join("\n")
}

/// The page names the English file, and gets the one of its language under that name. So its words
/// are there before any other script runs.
const WORDS: &str = "/language/en.js";
const GERMAN: &[u8] = include_bytes!("language/de.js");

macro_rules! under_their_names {
    ($($name:literal)+) => {
        &[$((concat!("/", $name), include_bytes!($name))),+]
    };
}

/// The scripts and styles of the page.
const FILES: &[(&str, &[u8])] = under_their_names! {
    "language/en.js"
    "look/language.js"
    "help.js"
    "background.js"
    "model-tools.js"
    "assistants.js"
    "clues.js"
    "delete-data.js"
    "feedback.js"
    "feedback.css"
    "updates.js"
    "workspace.css"
    "workspace.js"
    "letter.js"
    "look/values.css"
    "look/draw.css"
    "look/shapes.js"
    "look/ink.js"
    "look/strokes.js"
    "look/draw.js"
    "look/base.css"
    "look/search.css"
    "look/settings.css"
    "look/finds.css"
    "look/files.css"
    "look/parts.css"
    "look/collect.css"
    "look/collect.js"
    "look/base.js"
    "look/item.js"
    "look/start.js"
    "look/empty.js"
    "look/notes.js"
    "look/search.js"
    "look/refresh.js"
    "look/choices.js"
    "look/tips.js"
    "look/parts.js"
    "look/rows.js"
    "look/rows.css"
    "look/kinds.js"
    "look/logos.js"
    "look/finds.js"
    "look/commands.js"
    "look/shelf.js"
    "look/guide.js"
    "look/files.js"
    "look/shell.css"
    "look/progress.js"
    "look/shell.js"
    "look/waiting.js"
    "look/results.css"
    "look/results.js"
    "look/rowtools.js"
    "look/settings.js"
    "look/space.js"
    "look/made.js"
    "look/cards.js"
    "look/passages.js"
    "look/ties.js"
    "look/travel.js"
    "look/move.js"
    "look/properties.js"
    "look/menu.js"
    "look/flight.js"
    "look/opened.js"
    "look/covers.js"
    "look/pictures.js"
    "look/original.js"
    "look/layout.css"
    "look/places.js"
    "look/layout.js"
    "look/steps.js"
    "view/view.css"
    "view/aside.js"
    "view/attached.js"
    "view/text.js"
    "view/slide.css"
    "view/slide.js"
    "view/sheet.css"
    "view/sheet-cells.js"
    "view/sheet.js"
    "view/paper.css"
    "view/paper-pieces.js"
    "view/paper-type.js"
    "view/paper.js"
    "view/kit.js"
    "view/life.js"
    "view/words.js"
    "view/effort.js"
    "view/view.js"
    "view/part.js"
    "view/cutout.js"
    "view/play.js"
    "view/play.css"
    "view/cover.js"
    "view/differ.js"
    "view/pair.js"
    "view/differ.css"
};

// Only these compiled assets exist in the view. A query, filename or search
// result is never interpreted as an asset, URL or native file request.
pub fn asset(path: &str) -> Option<Asset> {
    asset_in(german(), path)
}
fn asset_in(german: bool, path: &str) -> Option<Asset> {
    Some(match path {
        "/" => ("text/html; charset=utf-8", include_bytes!("index.html")),
        "/text.otf" => ("font/otf", include_bytes!("fonts/Inter-Regular.otf")),
        "/medium.otf" => ("font/otf", include_bytes!("fonts/Inter-Medium.otf")),
        "/strong.otf" => ("font/otf", include_bytes!("fonts/Inter-SemiBold.otf")),
        "/book.ttf" => ("font/ttf", include_bytes!("fonts/IBMPlexSerif-Regular.ttf")),
        "/title.ttf" => ("font/ttf", include_bytes!("fonts/IBMPlexSerif-Medium.ttf")),
        WORDS if german => ("text/javascript; charset=utf-8", GERMAN),
        _ => {
            let (name, bytes) = FILES.iter().find(|(name, _)| *name == path)?;
            let style = name.ends_with(".css");
            let kind = if style {
                "text/css; charset=utf-8"
            } else {
                "text/javascript; charset=utf-8"
            };
            (kind, bytes)
        }
    })
}

#[cfg(test)]
#[test]
fn a_file_comes_under_its_own_name_with_its_own_type_and_nothing_else_comes() {
    let kind = |path: &str| asset(path).map(|(kind, _)| kind);
    let files = |ending| FILES.iter().filter(move |(name, _)| name.ends_with(ending));
    assert!(files(".css").all(|(name, _)| kind(name) == Some("text/css; charset=utf-8")));
    assert!(files(".js").all(|(name, _)| kind(name) == Some("text/javascript; charset=utf-8")));
    let scripts = files(".js").count();
    assert_eq!(scripts + files(".css").count(), FILES.len());
    assert_eq!(
        asset("/look/base.js").unwrap().1,
        include_bytes!("look/base.js")
    );
    assert!(
        ["look/base.js", "/look/base", "/view.rs", ""]
            .iter()
            .all(|path| asset(path).is_none())
    );
}

// Never through `speak`: the other tests run beside these.
#[cfg(test)]
#[test]
fn the_words_of_the_language_come_under_the_one_name_the_page_asks_for() {
    let words = |german| asset_in(german, WORDS).map(|(_, bytes)| bytes);
    assert_eq!(words(false), Some(&include_bytes!("language/en.js")[..]));
    assert_eq!(words(true), Some(GERMAN));
    let own = asset_in(true, "/language/de.js");
    assert!(own.is_none(), "nobody asks for it");
}

#[cfg(test)]
#[test]
fn what_is_said_outside_of_the_page_is_said_line_by_line_and_a_path_stays() {
    let said = "Choose folders to search\n/home/anna/Choose folders to search";
    assert_eq!(told_in(false, said), said);
    assert_eq!(
        told_in(true, said),
        "Ordner für die Suche wählen\n/home/anna/Choose folders to search"
    );
}
