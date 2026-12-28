//! "Read it next": which files the person wants read before the others. The request is a small
//! file beside the run's notes and outlives a run that ends early. A run says in a file of its
//! own what became of it, so neither of the two ever writes over what the other wrote.
use super::*;
use jsr_engine::plant;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) const ASKED: &str = "read-next.json";
pub(super) const ANSWER: &str = "read-next-answer.json";
const FORM: u8 = 1;
/// More at once are no choice any more.
const MOST: usize = 50;
/// Runs in a row that brought a request no further before it is given up.
const TRIES: u32 = 3;

/// A chosen folder and the way from there, as the index has them.
pub type File = (Vec<u8>, Vec<u8>);

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
struct Request {
    form: u8,
    id: String,
    files: Vec<File>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
struct Answer {
    form: u8,
    id: String,
    done: bool,
    tries: u32,
    left: Option<u64>,
}

fn kept<T: serde::de::DeserializeOwned>(places: &Places, name: &str) -> Option<T> {
    serde_json::from_slice(&owned::read(&places.run.join(name)).ok()?).ok()
}

fn write(places: &Places, name: &str, what: &impl Serialize) -> Result<()> {
    owned::ensure(&places.run, PlaceKind::Run)?;
    let bytes = serde_json::to_vec(what).map_err(io::Error::other)?;
    Ok(owned::replace(&places.run.join(name), &bytes)?)
}

fn answer(places: &Places, id: &str) -> Answer {
    let of_this = |answer: &Answer| answer.form == FORM && answer.id == id;
    kept(places, ANSWER).filter(of_this).unwrap_or(Answer {
        form: FORM,
        id: id.into(),
        ..Answer::default()
    })
}

fn open(places: &Places) -> Option<Request> {
    kept::<Request>(places, ASKED)
        .filter(|request| request.form == FORM && !answer(places, &request.id).done)
}

/// This file before all others, those asked for earlier after it.
pub fn ask(places: &Places, file: File) -> Result<()> {
    let mut files = open(places).map_or_else(Vec::new, |request| request.files);
    files.retain(|one| *one != file);
    files.insert(0, file);
    files.truncate(MOST);
    // Two within one millisecond are two requests.
    static ASKED_BEFORE: AtomicU32 = AtomicU32::new(0);
    let nth = match ASKED_BEFORE.fetch_add(1, Ordering::Relaxed) {
        _ if plant("read-next-two-with-one-name") => 0,
        nth => nth,
    };
    let id = format!("{}-{}-{nth}", jsr_engine::time_now(), std::process::id());
    write(
        places,
        ASKED,
        &Request {
            form: FORM,
            id,
            files,
        },
    )
}

/// What a window shows of the request, and whether it was answered and can go (`tidy`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    pub files: Vec<File>,
    pub answered: bool,
}

pub(super) fn standing(places: &Places) -> Standing {
    let files = open(places).map(|request| request.files);
    let asked = || jsr_sys::met::noted(fs::symlink_metadata(places.run.join(ASKED)));
    Standing {
        answered: files.is_none() && asked().is_ok(),
        files: files.unwrap_or_default(),
    }
}

/// The files still to be read first.
pub fn files(places: &Places) -> Vec<File> {
    open(places).map_or_else(Vec::new, |request| request.files)
}

/// Nothing of a request that was answered stays: it names files. Only for who writes requests.
pub fn tidy(places: &Places) {
    if open(places).is_none() && !plant("read-next-stays") {
        let _ = owned::remove_entry(&places.run.join(ASKED));
    }
}

/// A run's part in a request: it takes what is open when it begins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    id: Option<String>,
    pub files: Vec<File>,
}

impl Taken {
    /// Under the run's lock. A request that three runs brought no further is given up here, so one
    /// that ends every run can't keep all other files waiting for good.
    pub fn take(places: &Places) -> Self {
        let Some(request) = open(places) else {
            return Self::default();
        };
        let mut answer = answer(places, &request.id);
        answer.tries += 1;
        answer.done = answer.tries > TRIES && !plant("read-next-never-given-up");
        let done = answer.done;
        let id = Some(request.id);
        // Without a note of the try it might be tried for ever.
        if write(places, ANSWER, &answer).is_err() || done {
            return Self {
                id,
                files: Vec::new(),
            };
        }
        Self {
            id,
            files: request.files,
        }
    }

    /// So much of it waited before this run's turn, and so much still does.
    pub fn answer(&self, places: &Places, before: u64, left: u64) -> Result<()> {
        let Some(id) = &self.id else {
            return Ok(());
        };
        let mut answer = answer(places, id);
        let first = plant("read-next-first-run-counts-nothing") && answer.left.is_none();
        if left < answer.left.unwrap_or(before) || first {
            answer.tries = 0;
        }
        (answer.left, answer.done) = (Some(left), left == 0);
        write(places, ANSWER, &answer)
    }

    /// Another file was asked for since: this run makes room for the one that reads it. The same
    /// request never ends a second run.
    pub fn overtaken(&self, places: &Places) -> bool {
        open(places).is_some_and(|request| {
            Some(&request.id) != self.id.as_ref() || plant("read-next-ends-every-run")
        })
    }
}
