//! Admission and retry decisions have no filesystem, process, or clock access.
use crate::{
    Bounds, Place, Result,
    helper::{Answer, HelperResult},
    model::Served,
    plant,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Keep,
    Fingerprint,
    Retry,
}
pub const FINGERPRINT_TIMEOUT: &str = "failed time bound while fingerprinting";

pub fn action(
    old: Option<&Place>,
    size: u64,
    mtime: i128,
    all: bool,
    maker: &str,
    bounds: &Bounds,
) -> Action {
    let Some(p) = old else {
        return Action::Fingerprint;
    };
    if p.outcome == crate::model::OFFLINE {
        return Action::Keep;
    }
    let identity_changed = p.attempt != format!("{maker};{};ms={}", bounds.key(), bounds.ms);
    if p.outcome == FINGERPRINT_TIMEOUT
        && p.tries >= 3
        && !plant("fingerprint-keeps-retrying")
        && p.size == size
        && p.mtime == mtime
        && !identity_changed
    {
        return Action::Keep;
    }
    if p.size != size || p.mtime != mtime || all || p.again {
        return Action::Fingerprint;
    }
    if p.kind == "unread-kind" && !plant("ranking-counts-unread-kinds") {
        return Action::Keep;
    }
    if plant("resume-skips-waiting") && p.outcome == "waiting" {
        return Action::Keep;
    }
    if identity_changed {
        return Action::Retry;
    }
    // Older explicit updates could settle a composition at its previous date.
    // Verify the file again before repairing the served date, as for a new edit.
    if !p.reader_record.is_empty()
        && p.served.as_ref().is_some_and(|s| s.mtime != mtime)
        && (matches!(p.outcome.as_str(), "full" | "no-text") || p.outcome.starts_with("cut "))
    {
        return Action::Fingerprint;
    }
    if p.outcome == "waiting"
        || p.outcome == FINGERPRINT_TIMEOUT
        || p.outcome.starts_with("unopened ")
    {
        Action::Retry
    } else {
        Action::Keep
    }
}
pub fn recent(mtime: i128, now: i128) -> bool {
    mtime.abs_diff(now) <= 2_000_000_000
}
/// The record README's serving rule (`jsr_record::serves`) under the program's bounds.
pub fn serves(reader: &str, outcome: &str, old_bounds: &str, new: &Bounds) -> bool {
    jsr_record::serves(
        reader,
        outcome,
        old_bounds,
        new.chars as u64,
        new.file_bytes,
        new.memory_bytes as u64,
    )
}
pub fn retry(p: &mut Place, identity: &str) {
    if p.attempt != identity {
        p.tries = 0;
        p.deaths = 0;
        p.attempt = identity.to_owned();
    }
}
/// What a reading leaves: an answer to keep as a record, or only the place's outcome.
pub enum Taken {
    Place(String),
    Answer(Answer),
}
/// Readings that ran out of time and readings whose helper died are counted apart, each for
/// the content and the bounds tried: the third time-out is lasting for the place, the second
/// death is kept as a record. A reading that could not get the file's bytes is a circumstance:
/// nothing is kept and nothing is counted.
pub fn helper_outcome(result: HelperResult, p: &mut Place) -> Taken {
    match result {
        HelperResult::Unread(reason) if plant("unread-kept") => {
            Taken::Answer(Answer::failed(&format!("failed io: {reason}")))
        }
        HelperResult::Unread(reason) => Taken::Place(format!("unopened reading: {reason}")),
        HelperResult::Timeout => {
            p.tries += 1;
            Taken::Place(
                if p.tries < 3 {
                    "waiting"
                } else {
                    "failed time bound"
                }
                .into(),
            )
        }
        HelperResult::Died => {
            let deaths = if plant("deaths-count-as-tries") {
                p.tries += 1;
                p.tries
            } else {
                p.deaths += 1;
                p.deaths
            };
            if deaths < 2 && !plant("first-death-kept") {
                Taken::Place("waiting".into())
            } else {
                Taken::Answer(Answer::failed("died"))
            }
        }
        HelperResult::Answer(answer) => Taken::Answer(answer),
    }
}
pub fn whole_version(
    p: &mut Place,
    fingerprint: Vec<u8>,
    record: Vec<u8>,
    lengths: [u64; 2],
) -> Result<()> {
    let meaning = p
        .served
        .as_mut()
        .filter(|s| {
            (s.fingerprint == fingerprint && s.record == record)
                || plant("meaning-version-keeps-state")
                || plant("meaning-keeps-edited-state-at-publication")
        })
        .and_then(|s| s.meaning.take());
    p.served = Some(Served {
        size: p.size,
        mtime: p.mtime,
        fingerprint,
        record,
        lengths,
        meaning,
        meaning_last_try: None,
    });
    Ok(())
}

/// Is this exact place, or one of its descendants, covered by an incomplete notice?
pub fn protected(key: &[u8], notice: &[u8]) -> bool {
    key == notice
        || (key.starts_with(notice)
            && (notice.last() == Some(&0) || key.get(notice.len()) == Some(&0)))
}

/// Admit only a version whose size and time stayed the same during the read.
pub fn stable(before: (u64, i128), after: (u64, i128)) -> bool {
    before == after || plant("changed-during-read-kept")
}
