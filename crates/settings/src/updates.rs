//! What the person answered to "Keep JustSearch up to date?", or to "Tell me about new versions?"
//! where it can't install them, when that was last looked for, what was heard, and how the last
//! update ended. A file of its own: versions before it refuse `window.json` with a field they
//! don't know. Without a Yes that can be read here, JustSearch never looks by itself.
use crate::plant;
use jsr_sys::{PlaceKind, Places, owned};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    thread,
    time::{Duration, Instant},
};

const FORM: u32 = 1;
pub const NAME: &str = "updates.json";
pub const LOCK: &str = "updates-lock";
const MAX_BYTES: u64 = 64 * 1024;
const DAY: u64 = 24 * 60 * 60;
const WEEK: u64 = 7 * DAY;
const BRIEFLY: Duration = Duration::from_secs(1);

/// A version somebody can install, as its release tells of it. All of it comes from outside.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct News {
    pub version: String,
    /// What changed, in a few words, by language.
    #[serde(default)]
    pub changes: BTreeMap<String, String>,
    /// Whoever has an older version than this one gets all files read again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub again_before: Option<String>,
}

/// How the last try to put a newer version in place ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ended {
    Done,
    /// Another window of JustSearch is open, perhaps another person's.
    Window,
    /// A check or a download goes on.
    Working,
    /// Another program uses JustSearch.
    InUse,
    NoAnswer,
    Withdrawn,
    /// What lay ready isn't what the release names.
    Damaged,
    /// Refused, closed, or there is nobody to ask.
    NoPassword,
    /// The system's package manager stopped in the middle.
    HalfDone,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Updates {
    /// The answer; none as long as nobody gave one.
    pub on: Option<bool>,
    /// The last look, whatever came of it, in seconds since 1970.
    #[serde(default)]
    pub looked: Option<u64>,
    /// The last look got an answer.
    #[serde(default)]
    pub answered: bool,
    #[serde(default)]
    pub news: Option<News>,
    /// The version whose line the person put away.
    #[serde(default)]
    pub hidden: Option<String>,
    /// The version that a plain close leaves alone: the password was asked for it already, or its
    /// installation failed. A press on Restart tries it all the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
    /// Said once by the next window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
}

#[derive(Deserialize, Serialize)]
struct Record {
    form: u32,
    #[serde(flatten)]
    updates: Updates,
}

impl Updates {
    /// A look seven days ago or longer. A clock that was wrong and is right again must not stop
    /// it for good, and one that is put back a little must not start it anew.
    fn due(&self, now: u64) -> bool {
        self.looked
            .is_none_or(|at| now >= at.saturating_add(WEEK) || now.saturating_add(DAY) < at)
            || plant("updates-looked-for-again-and-again")
    }
}

pub fn own_name(name: &str) -> bool {
    (name == NAME || name == LOCK) && !plant("erase-forgets-the-updates")
}

/// One that can't be understood, damaged or of a later version, counts as never answered.
pub fn read(places: &Places) -> io::Result<Updates> {
    owned::check(&places.settings, PlaceKind::Settings)?;
    let file = match owned::open_read(&places.settings.join(NAME)) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Updates::default()),
        Err(e) => return Err(e),
    };
    let mut bytes = vec![];
    file.take(MAX_BYTES).read_to_end(&mut bytes)?;
    let known = serde_json::from_slice::<Record>(&bytes)
        .ok()
        .filter(|record| record.form == FORM);
    Ok(known.map(|record| record.updates).unwrap_or_default())
}

/// The lock, waited for only briefly: the window saves everything else on the same thread.
fn hold(places: &Places) -> io::Result<File> {
    let path = places.settings.join(LOCK);
    let began = Instant::now();
    loop {
        match owned::lock(&path, plant("updates-lock-waited-for")) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && began.elapsed() < BRIEFLY => {
                thread::sleep(Duration::from_millis(20));
            }
            held => return held,
        }
    }
}

/// `edit` says whether it is to be saved.
fn change(places: &Places, edit: impl FnOnce(&mut Updates) -> bool) -> io::Result<bool> {
    owned::ensure(&places.settings, PlaceKind::Settings)?;
    let _hold = hold(places)?;
    let mut updates = read(places)?;
    if !edit(&mut updates) {
        return Ok(false);
    }
    let bytes = serde_json::to_vec_pretty(&Record {
        form: FORM,
        updates,
    })?;
    owned::replace(&places.settings.join(NAME), &bytes)?;
    Ok(true)
}

/// Yes or No. After a No nothing is kept that was heard before, so a new Yes looks at once.
pub fn answer(places: &Places, on: bool) -> io::Result<()> {
    change(places, |updates| {
        if on && updates.on != Some(true) && !plant("updates-yes-waits-a-week") {
            updates.looked = None;
        }
        updates.on = Some(on);
        if !on {
            updates.news = None;
            updates.hidden = None;
        }
        true
    })
    .map(|_| ())
}

/// Whether JustSearch may look by itself now. Then that is written down first: of two windows
/// only one gets a Yes, and a look that never ends counts as well.
pub fn may_look(places: &Places, now: u64) -> io::Result<bool> {
    let wanted = |u: &Updates| {
        (u.on == Some(true) || u.on.is_none() && plant("updates-looked-for-unasked")) && u.due(now)
    };
    if !wanted(&read(places)?) {
        return Ok(false);
    }
    change(places, |updates| {
        let go = wanted(updates);
        if go {
            updates.looked = Some(now);
            updates.answered = false;
        }
        go
    })
}

/// The person pressed the button for it: a week begins anew.
pub fn pressed(places: &Places, now: u64) -> io::Result<()> {
    change(places, |updates| {
        updates.looked = Some(now);
        updates.answered = false;
        true
    })
    .map(|_| ())
}

/// What was heard turned out to be of no use: the next look by itself needn't wait for its week.
pub fn look_soon(places: &Places) -> io::Result<()> {
    if places.settings.join(NAME).symlink_metadata().is_err() {
        return Ok(());
    }
    change(places, |updates| updates.looked.take().is_some()).map(|_| ())
}

/// A look got its answer. Kept only while the person wants to be told, and nothing is made anew
/// where all data was deleted meanwhile.
pub fn heard(places: &Places, news: &News) -> io::Result<()> {
    if places.settings.join(NAME).symlink_metadata().is_err() {
        return Ok(());
    }
    change(places, |updates| {
        updates.answered = true;
        if updates.on == Some(true) || plant("updates-kept-after-no") {
            updates.news = Some(news.clone());
        }
        true
    })
    .map(|_| ())
}

/// Whether a closing window may try this version: not one the password was asked for already, one
/// that failed, or one that was put in place and taken back.
pub fn may_try(places: &Places, version: &str) -> io::Result<bool> {
    let tried = read(places)?.asked.as_deref() == Some(version);
    Ok(!tried || plant("updates-password-again"))
}

/// The person is asked for the password now: once for each version, so that nobody who said no to
/// it is asked at every closing. Written down first, and only here: a computer that goes down
/// before the question uses nothing up. Of two windows closed one soon after the other only one
/// gets a Yes.
pub fn asks(places: &Places, version: &str) -> io::Result<bool> {
    change(places, |updates| {
        let new = updates.asked.as_deref() != Some(version) || plant("updates-asked-by-two");
        updates.asked = Some(version.to_owned());
        new
    })
}

/// The word is said.
pub fn told(places: &Places) -> io::Result<()> {
    change(places, |updates| updates.ended.take().is_some()).map(|_| ())
}

/// Leaves a word for the next window. Nothing is made anew where all data was deleted.
pub fn ended(places: &Places, how: Ended) -> io::Result<()> {
    if places.settings.join(NAME).symlink_metadata().is_err() {
        return Ok(());
    }
    change(places, |updates| {
        updates.ended = Some(how);
        // One that failed is not tried at every close. One that was put in place and is gone again
        // was put away by the person: it comes back only when they ask for it.
        if how == Ended::Failed && !plant("updates-fail-at-every-close")
            || how == Ended::Done && !plant("updates-put-in-again-at-a-close")
        {
            updates.asked = updates.news.as_ref().map(|news| news.version.clone());
        }
        if how == Ended::Done {
            updates.news = None;
            updates.hidden = None;
        }
        true
    })
    .map(|_| ())
}

/// The line about this version is not to come again.
pub fn hide(places: &Places, version: &str) -> io::Result<()> {
    change(places, |updates| {
        let known = updates.news.as_ref().is_some_and(|n| n.version == version);
        if known {
            updates.hidden = Some(version.to_owned());
        }
        known
    })
    .map(|_| ())
}
