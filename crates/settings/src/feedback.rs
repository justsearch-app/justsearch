//! What a person sent to the makers of JustSearch, so that a later version can say what became
//! of it. Kept on this computer only, in the data place: "Delete all data" removes it. What became
//! of it is never asked for over a connection; a version brings the numbers of what it finished.
//! Beside it stands what was written and not sent yet, so that closing the window loses nothing.
use crate::plant;
use jsr_sys::{PlaceKind, Places, owned};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};

const FORM: u32 = 1;
pub const NAME: &str = "feedback.json";
pub const DRAFTS: &str = "feedback-drafts.json";
pub const LOCK: &str = "feedback-lock";
const MAX_BYTES: u64 = 1024 * 1024;
/// The oldest goes first.
const KEPT: usize = 100;
/// Several windows can each have one.
const DRAFTS_KEPT: usize = 20;
/// Enough to recognise what one wrote.
const LETTERS: usize = 600;
/// How much of a number a version names.
pub const NUMBER: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Sent {
    pub id: String,
    pub text: String,
    /// The person has seen that it is done.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    told: bool,
}

#[derive(Deserialize, Serialize)]
struct Record {
    form: u32,
    sent: Vec<Sent>,
}

pub fn own_name(name: &str) -> bool {
    name == NAME || name == LOCK || (name == DRAFTS && !plant("feedback-drafts-outlive-the-data"))
}

fn bytes(places: &Places, name: &str) -> io::Result<Option<Vec<u8>>> {
    owned::check(&places.data, PlaceKind::Data)?;
    let file = match owned::open_read(&places.data.join(name)) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = vec![];
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

fn read(places: &Places) -> io::Result<Vec<Sent>> {
    let Some(bytes) = bytes(places, NAME)? else {
        return Ok(vec![]);
    };
    // Unreadable, or of a newer version: left as it is, and nothing is said.
    match serde_json::from_slice::<Record>(&bytes) {
        Ok(record) if record.form == FORM => Ok(record.sent),
        _ => Err(io::Error::other(
            "The record of sent feedback can't be read.",
        )),
    }
}

fn change(places: &Places, change: impl FnOnce(&mut Vec<Sent>)) -> io::Result<()> {
    owned::ensure(&places.data, PlaceKind::Data)?;
    let _hold = owned::lock(&places.data.join(LOCK), true)?;
    let mut sent = read(places)?;
    let before = sent.clone();
    change(&mut sent);
    if sent == before {
        return Ok(());
    }
    let bytes = serde_json::to_vec_pretty(&Record { form: FORM, sent })?;
    owned::replace(&places.data.join(NAME), &bytes)
}

/// What was written and not sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Draft {
    pub text: String,
    #[serde(default)]
    pub email: String,
    /// The searches that stand in the text because the person told of them.
    #[serde(default)]
    pub asked: Vec<String>,
}

#[derive(Deserialize, Serialize)]
struct Drafts {
    form: u32,
    drafts: Vec<Draft>,
}

fn read_drafts(places: &Places) -> io::Result<Vec<Draft>> {
    let Some(bytes) = bytes(places, DRAFTS)? else {
        return Ok(vec![]);
    };
    match serde_json::from_slice::<Drafts>(&bytes) {
        Ok(kept) if kept.form == FORM => Ok(kept.drafts),
        _ => Err(io::Error::other("The unsent feedback can't be read.")),
    }
}

/// What was written last and not sent.
pub fn draft(places: &Places) -> io::Result<Option<Draft>> {
    Ok(read_drafts(places)?.pop())
}

/// `now` takes the place of `was`, what this window saved or found last. Where another window
/// has changed or sent that meanwhile, both stay. An empty text only takes `was` away.
pub fn keep_draft(places: &Places, was: Option<&Draft>, now: &Draft) -> io::Result<()> {
    owned::ensure(&places.data, PlaceKind::Data)?;
    let _hold = owned::lock(&places.data.join(LOCK), true)?;
    let mut drafts = read_drafts(places)?;
    let before = drafts.clone();
    if plant("feedback-draft-of-another-wiped") {
        drafts.clear();
    }
    if let Some(at) = drafts.iter().position(|d| Some(d) == was) {
        drafts.remove(at);
    }
    if !now.text.trim().is_empty() && !drafts.contains(now) {
        drafts.push(now.clone());
    }
    let over = drafts.len().saturating_sub(DRAFTS_KEPT);
    drafts.drain(..over);
    if drafts == before {
        return Ok(());
    }
    let path = places.data.join(DRAFTS);
    if drafts.is_empty() {
        return owned::remove_entry(&path);
    }
    owned::replace(
        &path,
        &serde_json::to_vec_pretty(&Drafts { form: FORM, drafts })?,
    )
}

/// Only what the inbox has taken. The same message sent twice is one.
pub fn remember(places: &Places, id: &str, text: &str) -> io::Result<()> {
    change(places, |sent| {
        if sent.iter().any(|s| s.id == id) {
            return;
        }
        let mut short: String = text.trim().chars().take(LETTERS).collect();
        if short.len() < text.trim().len() {
            short.push('…');
        }
        sent.push(Sent {
            id: id.into(),
            text: short,
            told: false,
        });
        let over = sent.len().saturating_sub(KEPT);
        sent.drain(..over);
    })
}

/// What this person sent and `numbers` name as done, until they have seen it. The newest first.
pub fn done(places: &Places, numbers: &[&str]) -> io::Result<Vec<Sent>> {
    let mut found = read(places)?;
    found.retain(|s| {
        !s.told
            && s.id
                .get(..NUMBER)
                .is_some_and(|start| numbers.contains(&start))
    });
    found.reverse();
    Ok(found)
}

pub fn seen(places: &Places, ids: &[String]) -> io::Result<()> {
    change(places, |sent| {
        for one in sent.iter_mut().filter(|s| ids.contains(&s.id)) {
            one.told = true;
        }
    })
}
