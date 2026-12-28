//! The note a run leaves about how long the rest takes (`jsr_engine::ahead`), as a file beside
//! its other notes, and what the state says of it.
use super::*;
use jsr_engine::{
    ahead::{self, CLASSES, Note},
    plant,
};
use serde::{Deserialize, Serialize};

pub const FILE: &str = "ahead.json";

#[derive(Deserialize, Serialize)]
struct Kept {
    /// The classes it counts, in their order: with others every number means something else.
    classes: String,
    pace: Value,
    note: Note,
}

fn classes() -> String {
    CLASSES.map(|(_, name, ..)| name).join(" ")
}

/// `pace`: the speed the person chose. With another one the computer is measured anew.
pub fn save(places: &Places, note: &Note, pace: &Value) -> Result<()> {
    let kept = Kept {
        classes: classes(),
        pace: pace.clone(),
        note: note.clone(),
    };
    let bytes = serde_json::to_vec(&kept).map_err(io::Error::other)?;
    if plant("ahead-note-fails") {
        return Err(Error::new(Kind::Io, "planted"));
    }
    Ok(owned::replace(&places.run.join(FILE), &bytes)?)
}

/// What the last run left about it.
pub(super) fn note(places: &Places) -> Option<Note> {
    read(places).map(|kept| kept.note)
}

fn read(places: &Places) -> Option<Kept> {
    let bytes = owned::read(&places.run.join(FILE)).ok()?;
    let kept: Kept = serde_json::from_slice(&bytes).ok()?;
    (kept.classes == classes() || plant("ahead-reads-other-classes")).then_some(kept)
}

/// What earlier runs learned at this speed.
pub fn learned(places: &Places, pace: &Value) -> Option<Note> {
    let Kept {
        pace: was,
        mut note,
        ..
    } = read(places)?;
    if was != *pace && !plant("ahead-keeps-another-pace") {
        for count in &mut note.counts {
            (count.done, count.ms) = (0.0, 0.0);
        }
    }
    Some(note)
}

/// For the state: by kind whether something waits and in how many seconds it is ready, where that
/// can be told. `going`: the number of the run that works now.
pub(super) fn state(note: Option<&Note>, going: Option<u64>) -> Value {
    let Some(note) = note else {
        return Value::Null;
    };
    let kinds: Vec<_> = ahead::ahead(note, going == Some(note.run))
        .iter()
        .map(|kind| {
            json!({"kind": kind.stage.name(), "waits": kind.waits, "able": !kind.standing.lacks,
                "stopped": kind.standing.stopped, "ready": kind.ready.map(|time| time.as_secs())})
        })
        .collect();
    json!({ "kinds": kinds })
}
