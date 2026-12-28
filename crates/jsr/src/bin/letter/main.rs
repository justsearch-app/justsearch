//! JustSearch window. Portable by default, explicitly installed for desktop launchers.
#![windows_subsystem = "windows"]
mod assistants;
mod chain;
mod clues;
mod collect;
mod days;
mod delete_data;
mod desk;
mod errand;
mod events;
mod examples;
mod feedback;
mod guide;
mod heavy;
mod identity;
mod kept;
mod leave_out;
mod limits;
mod model_tools;
mod opening;
mod original;
mod paper_wire;
mod partly;
mod play;
mod preview;
mod reading;
mod resume;
mod schedule;
mod search;
mod shapes_wire;
mod sheet_wire;
mod shelf;
mod slide_wire;
mod support;
mod unread;
mod updates;
mod view;
mod views;
mod waiting;
mod worksheet;

use jsr_api::personal::one_window;
use jsr_sys::window;
use std::{
    env,
    ffi::{OsStr, OsString},
    io,
    path::PathBuf,
    process::ExitCode,
};

const USAGE: &str = "Usage: letter [--installed | --profile <absolute existing folder>]";

/// What the words it was started with ask for. The Start menu, the shortcut and the setup only ever
/// use the first; any others come from a terminal or a script and are answered there.
#[derive(Debug, PartialEq)]
enum Asked {
    Window,
    Help,
    Unknown,
}

fn asked(words: &[OsString]) -> Asked {
    let words: Vec<_> = words.iter().map(OsString::as_os_str).collect();
    let is = |word: &OsStr, name: &str| word == OsStr::new(name);
    match words[..] {
        [] => Asked::Window,
        [one] if is(one, jsr_sys::installed::OPTION) => Asked::Window,
        [flag, _] if is(flag, "--profile") => Asked::Window,
        [one] if is(one, "--help") || is(one, "-h") => Asked::Help,
        _ if jsr_engine::plant("desktop-strange-words-open-a-window") => Asked::Window,
        _ => Asked::Unknown,
    }
}

fn launch() -> Result<ExitCode, window::Failure> {
    window::renderer()?;
    window::return_memory();
    let path = env::current_exe()?;
    let programs = path
        .parent()
        .ok_or("Cannot find the JustSearch programs folder.")?;
    let mut args = env::args_os().skip(1);
    let first = args.next();
    let told = first.as_deref() == Some(OsStr::new(jsr_sys::installed::OPTION));
    if told || (first.is_none() && jsr_sys::installed::beside_list()) {
        if args.next().is_some() {
            return Err("Use --installed alone, without a portable profile.".into());
        }
        jsr_sys::installed::enter()?;
        let places = jsr_sys::Places::find()?;
        if jsr_api::personal::erase::unfinished(&places) {
            // It says when it is done; then JustSearch starts as new.
            delete_data::start(programs)?;
            return Ok(ExitCode::SUCCESS);
        }
        jsr_api::personal::refuse_newer(&places)?;
        show(programs, &places.data, &places, true)?;
        return Ok(ExitCode::SUCCESS);
    }
    let base = match (first, args.next(), args.next()) {
        (None, None, None) => programs.to_owned(),
        (Some(flag), Some(dir), None) if flag == OsStr::new("--profile") => PathBuf::from(dir),
        _ => {
            return Err(USAGE.into());
        }
    };
    if !base.is_absolute() || !base.is_dir() {
        return Err("Choose an existing folder for the portable profile.".into());
    }
    let profile = jsr_sys::canonical_form(base.canonicalize()?).join("Letter.profile");
    if let Some(code) = window::profile(&profile)? {
        return Ok(if code == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let places = jsr_sys::Places::find()?;
    if [&places.data, &places.settings, &places.models, &places.run]
        .into_iter()
        .any(|path| !path.starts_with(&profile))
    {
        return Err(io::Error::other("The portable profile could not be isolated.").into());
    }
    show(programs, &profile, &places, false)?;
    Ok(ExitCode::SUCCESS)
}

fn show(
    programs: &std::path::Path,
    profile: &std::path::Path,
    places: &jsr_sys::Places,
    installed: bool,
) -> Result<(), window::Failure> {
    let one_window::Start::Open(seat) = one_window::start(places, window::come_forward) else {
        return Ok(());
    };
    let seat = std::rc::Rc::new(seat);
    let single = window::Single {
        stands: Box::new({
            let seat = seat.clone();
            move |window| seat.stands(window)
        }),
        call: Box::new(move || seat.call()),
    };
    let _finish = jsr_api::personal::refuse_newer(places)
        .is_ok()
        .then(events::start)
        .flatten();
    let result = (|| -> Result<(), window::Failure> {
        if installed {
            jsr_settings::window::prepare_cache(places)?;
        }
        if let Ok((_, look)) = jsr_settings::window::read(places) {
            view::speak(look.speaks(jsr_sys::shown_languages));
        }
        window::run(profile, view::asset, single, |port| {
            desk::start(port, programs.to_owned(), profile.to_owned())
        })
    })();
    if result.is_err() {
        events::record(events::Event::WindowError)
    }
    result
}

fn main() -> ExitCode {
    // `jsr data delete` has ended after the window closed. Nothing is opened or made here.
    let words: Vec<_> = env::args_os().skip(1).collect();
    if let [flag, how, text, language @ ..] = &words[..]
        && flag == "--tell"
        && language.len() < 2
    {
        if language.first().is_some_and(|name| name == "de") {
            view::speak(jsr_settings::window::Spoken::De);
        }
        window::tell(&view::told(&text.to_string_lossy()), how == "done");
        return ExitCode::SUCCESS;
    }
    match asked(&words) {
        Asked::Window => {}
        Asked::Help => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Asked::Unknown => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    match launch() {
        Ok(code) => code,
        Err(e) => {
            window::failure(&view::told(&format!("JustSearch couldn't start. {e}")));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    type Made<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    /// A root of its own for one test, with these folders, and a profile in it.
    pub fn profile(name: &str, folders: &[&str]) -> Made<(PathBuf, jsr_sys::Places)> {
        let root = std::env::temp_dir().join(format!("letter-{name}-{}", std::process::id()));
        std::fs::create_dir(&root)?;
        for folder in folders {
            std::fs::create_dir_all(root.join(folder))?;
        }
        let root = root.canonicalize()?;
        let places = jsr_sys::Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("models"),
            run: root.join("run"),
        };
        Ok((root, places))
    }

    /// The choice of folders, changed as the person would.
    pub fn choose(places: &jsr_sys::Places, edit: jsr_settings::Edit) -> Made<jsr_api::Settings> {
        let seen = jsr_api::Settings::read(places)?.change;
        Ok(jsr_settings::edit(places, seen, edit)?.settings)
    }

    #[test]
    fn only_a_launcher_s_words_open_a_window_and_others_are_answered_in_the_terminal() {
        let asks = |words: &[&str]| asked(&words.iter().map(OsString::from).collect::<Vec<_>>());
        for start in [&[][..], &["--installed"], &["--profile", "/some/folder"]] {
            assert_eq!(asks(start), Asked::Window, "{start:?}");
        }
        assert_eq!(asks(&["--help"]), Asked::Help);
        assert_eq!(asks(&["-h"]), Asked::Help);
        for other in [
            &["whatever_two"][..],
            &["--exact", "tests::one"],
            &["--profile"],
            &["--installed", "--profile"],
            &["--profile", "/some/folder", "more"],
        ] {
            assert_eq!(asks(other), Asked::Unknown, "{other:?}");
        }
    }
}
