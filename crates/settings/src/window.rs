//! Display choices belong to the same profile as the folder settings.
//! Keep their own revision: these edits never invalidate or start a folder run.
use jsr_sys::{PlaceKind, Places, owned};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};

const FORM: u32 = 1;
pub const NAME: &str = "window.json";
const MAX_BYTES: u64 = 4096;

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// The languages the window can speak. A new one needs its words in the window's `language` folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Spoken {
    En,
    De,
}

impl Spoken {
    /// The first of these languages (`de_AT.UTF-8`, `de-AT`, `de`) the window can speak, else English.
    pub fn first(wanted: impl IntoIterator<Item = String>) -> Self {
        wanted
            .into_iter()
            .find_map(|name| {
                match name
                    .split(['_', '-', '.', '@'])
                    .next()?
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "en" | "c" | "posix" => Some(Self::En),
                    "de" => Some(Self::De),
                    _ => None,
                }
            })
            .unwrap_or(Self::En)
    }
}

/// The language the person chose, or the one of the computer. One this version doesn't know, saved
/// by a later one, counts as no choice, so that the other choices beside it still hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    De,
    #[default]
    #[serde(other)]
    System,
}

impl Language {
    fn unchosen(&self) -> bool {
        *self == Self::System
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    appearance: Appearance,
    larger: bool,
    previews: bool,
    /// Written only once one was chosen: versions before it refuse a record with a field they don't know.
    #[serde(default, skip_serializing_if = "Language::unchosen")]
    language: Language,
}

impl Look {
    /// `system`: the languages of the computer, the most wanted first. Asked only where none was chosen.
    pub fn speaks(&self, system: impl FnOnce() -> Vec<String>) -> Spoken {
        match self.language {
            Language::En => Spoken::En,
            Language::De => Spoken::De,
            Language::System => Spoken::first(system()),
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            larger: false,
            previews: true,
            language: Language::System,
        }
    }
}

/// Where the search bar and the open file lie: how far along the room there is, in thousandths,
/// and the size of the file in pixels where the person chose one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    bar: [u16; 2],
    file: [u16; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wide: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    high: Option<u16>,
}

impl Place {
    fn possible(self) -> bool {
        self.bar.iter().chain(&self.file).all(|n| *n <= 1000)
            && [self.wide, self.high]
                .into_iter()
                .flatten()
                .all(|n| (100..=20_000).contains(&n))
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    form: u32,
    change: u64,
    look: Look,
    /// Offers answered "Not now": scan languages by code, and `meaning` for searching by meaning.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    not_now: Vec<String>,
    /// The border an earlier window had between its two sides. Read, so that such a file opens.
    #[serde(default, skip_serializing, rename = "split")]
    _split: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    place: Option<Place>,
}

/// At most this many answers are kept; the oldest goes first.
const NOT_NOW: usize = 32;

fn invalid() -> io::Error {
    io::Error::other(
        "The saved display choices are unreadable or use a different format. They were left untouched.",
    )
}

fn read_record(places: &Places) -> io::Result<Record> {
    owned::check(&places.settings, PlaceKind::Settings)?;
    let file = match owned::open_read(&places.settings.join(NAME)) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Record {
                form: FORM,
                change: 0,
                look: Look::default(),
                not_now: Vec::new(),
                _split: None,
                place: None,
            });
        }
        Err(e) => return Err(e),
    };
    let mut bytes = vec![];
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    let record: Record = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if record.form != FORM || record.change == 0 {
        return Err(invalid());
    }
    Ok(record)
}

/// A decimal revision travels through the webview without numeric rounding.
pub fn read(places: &Places) -> io::Result<(String, Look)> {
    let record = read_record(places)?;
    Ok((record.change.to_string(), record.look))
}

/// Never adopt an unreadable or future record. `edit` says whether it changes anything: asked once
/// before anything is created, then again while holding the existing settings lock.
fn change(places: &Places, edit: impl Fn(&mut Record) -> io::Result<bool>) -> io::Result<bool> {
    if !edit(&mut read_record(places)?)? {
        return Ok(false);
    }
    owned::ensure(&places.settings, PlaceKind::Settings)?;
    let _hold = owned::lock(&places.settings.join("settings-lock"), false)?;
    let mut record = read_record(places)?;
    if !edit(&mut record)? {
        return Ok(false);
    }
    // A first record needs a revision; an existing one keeps its own.
    record.change = record.change.max(1);
    let bytes = serde_json::to_vec_pretty(&record)?;
    owned::replace(&places.settings.join(NAME), &bytes)?;
    Ok(true)
}

pub fn save(places: &Places, seen: &str, look: Look) -> io::Result<bool> {
    change(places, |record| {
        if record.change.to_string() != seen {
            return Err(io::Error::other(
                "Display choices changed in another window. Check the saved choices and try again.",
            ));
        }
        if record.look == look {
            return Ok(false);
        }
        record.change = record.change.checked_add(1).ok_or_else(invalid)?;
        record.look = look;
        Ok(true)
    })
}

/// Offers answered with "Not now", so they stay away after a restart.
pub fn not_now(places: &Places) -> io::Result<Vec<String>> {
    Ok(read_record(places)?.not_now)
}

/// Remember "Not now" for one offer: a scan language, or `meaning`. Display choices and their revision stay as
/// they are, so an open settings panel can still save them.
pub fn answer_not_now(places: &Places, code: &str) -> io::Result<()> {
    let valid =
        (1..=16).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    if !valid {
        return Err(io::Error::other("Not an offer this window makes."));
    }
    change(places, |record| {
        if record.not_now.iter().any(|c| c == code) {
            return Ok(false);
        }
        if record.not_now.len() >= NOT_NOW {
            record.not_now.remove(0);
        }
        record.not_now.push(code.to_owned());
        Ok(true)
    })
    .map(|_| ())
}

/// Where the person put the bar and the open file; `None` while they never did.
pub fn place(places: &Places) -> io::Result<Option<Place>> {
    Ok(read_record(places)?.place.filter(|p| p.possible()))
}

/// Remember it. Like an answered offer it leaves the revision of the display choices alone.
pub fn keep_place(places: &Places, place: Place) -> io::Result<()> {
    if !place.possible() {
        return Err(io::Error::other("Not a place in the window."));
    }
    change(places, |record| {
        Ok(record.place.replace(place) != Some(place))
    })
    .map(|_| ())
}

/// Create webview storage only inside the owned data place.
pub fn prepare_cache(places: &Places) -> io::Result<()> {
    owned::ensure(&places.data, PlaceKind::Data)?;
    let cache = places.data.join("cache");
    for dir in [&cache, &cache.join("view")] {
        if let Err(error) = owned::make_folder(dir)
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(error);
        }
        let metadata = dir.symlink_metadata()?;
        if !metadata.is_dir() || jsr_sys::linked(&metadata) {
            return Err(io::Error::other("The window cache must not be a link."));
        }
    }
    Ok(())
}

#[cfg(test)]
mod language_tests {
    use super::*;

    fn look(more: &str) -> serde_json::Result<Look> {
        serde_json::from_str(&format!(
            r#"{{"appearance":"dark","larger":true,"previews":true{more}}}"#
        ))
    }

    #[test]
    fn a_look_without_a_chosen_language_is_written_as_before() -> serde_json::Result<()> {
        let old = look("")?;
        assert_eq!(old.language, Language::System);
        let written = serde_json::to_string(&old)?;
        assert!(!written.contains("language"), "{written}");
        let chosen = serde_json::to_string(&look(r#","language":"de""#)?)?;
        assert!(chosen.contains(r#""language":"de""#), "{chosen}");
        Ok(())
    }

    #[test]
    fn a_language_of_a_later_version_costs_no_other_choice() -> serde_json::Result<()> {
        let later = look(r#","language":"fr""#)?;
        assert_eq!(later.language, Language::System);
        assert!(later.larger);
        Ok(())
    }

    #[test]
    fn a_choice_goes_before_the_computer_and_what_nobody_speaks_is_english()
    -> serde_json::Result<()> {
        let speaks = |more, system: &[&str]| {
            let system = system.iter().map(|s| (*s).to_owned()).collect();
            look(more).map(|look| look.speaks(|| system))
        };
        assert_eq!(speaks("", &["de_AT.UTF-8"])?, Spoken::De);
        assert_eq!(speaks("", &["de-CH", "en-US"])?, Spoken::De);
        assert_eq!(
            speaks("", &["nds", "de", "en"])?,
            Spoken::De,
            "the next one wanted"
        );
        assert_eq!(speaks("", &["en_US.UTF-8", "de"])?, Spoken::En);
        assert_eq!(speaks("", &["sv_SE.UTF-8"])?, Spoken::En);
        assert_eq!(speaks("", &["C.UTF-8", "de"])?, Spoken::En);
        assert_eq!(speaks("", &[])?, Spoken::En);
        assert_eq!(speaks(r#","language":"en""#, &["de_DE"])?, Spoken::En);
        assert_eq!(speaks(r#","language":"de""#, &["en_US"])?, Spoken::De);
        Ok(())
    }
}
