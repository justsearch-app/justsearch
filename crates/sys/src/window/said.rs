//! The few sentences the native side says by itself. They are written in English here; whoever owns
//! the window knows them in its language.
use std::sync::RwLock;

type Words = fn(&str) -> String;
static WORDS: RwLock<Option<Words>> = RwLock::new(None);

/// From now on what the dialogs say goes through `words`; none: it stays as it is written.
pub fn speak(words: Option<Words>) {
    if let Ok(mut now) = WORDS.write() {
        *now = words;
    }
}

pub(super) fn said(english: &str) -> String {
    let words = WORDS.read().ok().and_then(|now| *now);
    words.map_or_else(|| english.to_owned(), |words| words(english))
}
